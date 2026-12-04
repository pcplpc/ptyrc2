// SPDX-License-Identifier: GPL-3.0-or-later
//! Scene: sprites, anchors, animations, effects, composition.
//!
//! The driver calls `tick` then `compose` after every screen update, and
//! `tick` alone at `next_wake`; a `compose` is then due when `take_dirty`.

mod compose;
mod edit;
mod effect;
pub mod grid;
mod paint;
mod raster;
mod spec;
#[cfg(test)]
mod tests;
mod tick;

pub use compose::Composer;
pub use effect::{Effect, EffectFactory, Looks, Rng, Under, Warmth, confetti, sparkle};
pub use raster::{Canvas, MAX_CELLS};
pub use spec::*;

use crate::frames::HeatView;
use crate::types::{
    FrameId, FramePos, FrameSel, OwnerId, RAW, SpriteId, SurfaceInfo, Surfaces, TextQuery,
};
use compose::each_glyph;
use paint::{faded, is_open, on_backdrop, paint, paint_alpha};
use ptyrc_vt::palette::{self, Rgb};
use ptyrc_vt::{Attrs, Cell, Color, Grid, Rect, Style};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// Auto-placed sprites ask for a spot this often.
const PLACE_EVERY: Duration = Duration::from_millis(500);
/// A better spot must hold this long before the sprite moves.
const REPLACE_AFTER: Duration = Duration::from_millis(2000);
/// The heat shown to an effect is read again after this long.
const HEAT_EVERY: Duration = Duration::from_millis(200);
/// Step of a moving sprite.
const MOTION_STEP: Duration = Duration::from_millis(33);
/// The frames of animations and the lifetimes that end less than this
/// after others wait for it (`next_wake`), and end together: half a step
/// of motion. A tick that comes sooner ends what is due.
const LOOK_STEP: Duration = Duration::from_micros(16_500);
/// A text anchor keeps its match when one is found this close (rows).
const TEXT_STICKY_ROWS: i64 = 3;

/// Rows of a patch, decoded: all in one buffer, each `(y, its bytes)`.
type GridRows = (Vec<u8>, Vec<(u16, std::ops::Range<usize>)>);

const FRAME_NAMES: [&str; 5] = ["raw", "active", "largest", "quietest", "idle"];

struct Anim {
    frames: Vec<Canvas>,
    ms: Vec<u64>,
    cur: usize,
    since: Duration,
    /// Plays left; `None`: forever.
    plays: Option<u32>,
    /// From `frames`: ends, and is removed, when finite.
    timed: bool,
    /// Style of the first content, for `draw.list`.
    style: Option<StyleSpec>,
    /// The `style` and `opaque` of a content, for `rows` of a patch.
    base: StyleSpec,
    opaque: bool,
    /// Per row of `frames[0]`: the `Scene::rev` of its last `rows` patch.
    row_rev: Vec<u64>,
}

/// The style a content is given: its `style`, else that of its first run.
fn first_style(content: &Content) -> Option<StyleSpec> {
    let run = || content.cells.iter().flatten().flatten().next();
    content.style.or_else(|| run().map(|r| r.style))
}

struct Fx {
    name: String,
    effect: Box<dyn Effect>,
    canvas: Canvas,
    /// What the render before the last drew.
    before: Canvas,
    size: Option<[u16; 2]>,
    next: Duration,
    /// Frame position of the canvas at the last look.
    origin: Option<(i64, i64)>,
    /// The heat given at the last look, and when it was read.
    heat: Option<(Duration, HeatView)>,
}

enum Body {
    Anim(Anim),
    Fx(Box<Fx>),
}

#[derive(Default)]
struct AutoState {
    spot: Option<(u16, u16)>,
    next_check: Duration,
    /// A different spot `place` proposed, and since when.
    pending: Option<((u16, u16), Duration)>,
}

struct Mover {
    motion: Motion,
    vel: (f64, f64),
    off: (f64, f64),
    last: Duration,
}

impl Mover {
    fn moving(&self) -> bool {
        self.vel != (0.0, 0.0) || self.motion.ax != 0.0 || self.motion.ay != 0.0
    }
}

struct Sprite {
    id: SpriteId,
    owner: OwnerId,
    sel: FrameSel,
    frame: Option<FrameId>,
    anchor: Anchor,
    body: Body,
    /// Never 0: the app's.
    layer: i32,
    /// Given by the client; otherwise the layer follows the blend.
    layer_set: bool,
    blend: Blend,
    /// Drawn only on app cells of this backdrop.
    panel: Option<Color>,
    /// Opacity, `0..=1`; 1: colours as given.
    alpha: f32,
    z: i32,
    persist: bool,
    /// Drawn at least once. Until then the clocks of an animation and of
    /// an effect are held.
    shown: bool,
    born: Duration,
    expires: Option<Duration>,
    mover: Option<Mover>,
    auto: AutoState,
    /// Frame position of the match a text anchor holds.
    text_at: Option<(FramePos, u16)>,
    /// Top-left screen cell at the last tick; `None`: hidden.
    screen: Option<(i64, i64)>,
    /// View of its frame at the last tick: what it is clipped to.
    clip: Rect,
    /// Its owner is hidden, since then: not ticked, not drawn.
    hidden: Option<Duration>,
    /// The `Scene::rev` of the last change of what it draws, its place
    /// aside (`Composer`).
    rev: u64,
}

impl Sprite {
    fn canvas(&self) -> &Canvas {
        match &self.body {
            Body::Anim(a) => &a.frames[a.cur],
            Body::Fx(f) => &f.canvas,
        }
    }

    /// Largest extent over the frames: what placement reserves.
    fn size(&self) -> (u16, u16) {
        match &self.body {
            Body::Anim(a) => (
                a.frames.iter().map(Canvas::width).max().unwrap_or(0),
                a.frames.iter().map(Canvas::height).max().unwrap_or(0),
            ),
            Body::Fx(f) => (f.canvas.width(), f.canvas.height()),
        }
    }

    /// Top-left screen cell, from the anchor state held and the surface.
    fn locate(&self, info: &SurfaceInfo, cursor: (u16, u16)) -> Option<(i64, i64)> {
        let (w, h) = self.size();
        let (w, h) = (w as i64, h as i64);
        let rect = info.rect;
        let of_frame = |x: i64, y: i64| {
            (
                rect.x as i64 + x - info.origin.x,
                rect.y as i64 + y - info.origin.y,
            )
        };
        let of_view = |x: i64, y: i64| (rect.x as i64 + x, rect.y as i64 + y);
        let (x, y) = match &self.anchor {
            Anchor::At {
                at,
                space: Space::Frame,
            } => of_frame(at[0], at[1]),
            Anchor::At {
                at,
                space: Space::View,
            } => {
                let x = if at[0] < 0 {
                    rect.w as i64 - w + at[0] + 1
                } else {
                    at[0]
                };
                let y = if at[1] < 0 {
                    rect.h as i64 - h + at[1] + 1
                } else {
                    at[1]
                };
                of_view(x, y)
            }
            Anchor::Text {
                side, gap, slide, ..
            } => {
                let (pos, len) = self.text_at?;
                let len = len as i64;
                let side_gap = gap.unwrap_or(1) as i64;
                let stack_gap = gap.unwrap_or(0) as i64;
                let mid_y = pos.y - (h - 1) / 2;
                let mid_x = pos.x + (len - w) / 2;
                let (x, y) = match side {
                    Side::Right => (pos.x + len + side_gap, mid_y),
                    Side::Left => (pos.x - side_gap - w, mid_y),
                    Side::Above => (mid_x, pos.y - stack_gap - h),
                    Side::Below => (mid_x, pos.y + 1 + stack_gap),
                    Side::Over => (pos.x, pos.y),
                };
                let (mut x, mut y) = of_frame(x, y);
                let row = of_frame(pos.x, pos.y).1;
                let seen = row >= rect.y as i64 && row < rect.bottom() as i64;
                if *slide && seen {
                    // Along the centred axis only: never onto the match.
                    match side {
                        Side::Right | Side::Left if h <= rect.h as i64 => {
                            y = y.clamp(rect.y as i64, rect.bottom() as i64 - h);
                        }
                        Side::Above | Side::Below if w <= rect.w as i64 => {
                            x = x.clamp(rect.x as i64, rect.right() as i64 - w);
                        }
                        _ => {}
                    }
                }
                (x, y)
            }
            Anchor::Auto { .. } => {
                let (x, y) = self.auto.spot?;
                of_view(x as i64, y as i64)
            }
            Anchor::Cursor { cursor: c } => {
                (cursor.0 as i64 + c.dx as i64, cursor.1 as i64 + c.dy as i64)
            }
        };
        let (ox, oy) = match &self.mover {
            Some(m) => (m.off.0.round() as i64, m.off.1.round() as i64),
            None => (0, 0),
        };
        Some((x + ox, y + oy))
    }
}

/// Every sprite, and what they add to the screen.
pub struct Scene {
    /// Sorted by `(layer, z, id)`: paint order.
    sprites: Vec<Sprite>,
    next_id: SpriteId,
    effects: BTreeMap<String, EffectFactory>,
    dirty: bool,
    last_tick: Duration,
    /// When the sprites with a `motion` last moved: all at once, a
    /// `MOTION_STEP` apart, however often the scene is ticked.
    moved: Duration,
    /// When a frame of an animation or a lifetime last ended: the next
    /// asks for a tick `LOOK_STEP` later at the soonest.
    looked: Duration,
    host: HostColors,
    /// Layer names declared by clients.
    layers: BTreeMap<String, i32>,
    /// Owners whose sprites are hidden (`hide_owner`).
    hidden: BTreeSet<OwnerId>,
    /// Count of the changes to what sprites draw: `Sprite::rev`.
    rev: u64,
}

impl Default for Scene {
    fn default() -> Scene {
        Scene::new()
    }
}

impl Scene {
    /// An empty scene with the built-in effects.
    pub fn new() -> Scene {
        let mut scene = Scene {
            sprites: Vec::new(),
            next_id: 1,
            effects: BTreeMap::new(),
            dirty: false,
            last_tick: Duration::ZERO,
            moved: Duration::ZERO,
            looked: Duration::ZERO,
            host: HostColors::default(),
            layers: BTreeMap::new(),
            hidden: BTreeSet::new(),
            rev: 0,
        };
        scene.register_effect("confetti", Box::new(confetti));
        scene.register_effect("sparkle", Box::new(sparkle));
        scene
    }

    /// The default colours of the host: what a sprite with `alpha` is
    /// blended with where the app set no colour.
    pub fn set_host_colors(&mut self, host: HostColors) {
        if self.host != host {
            self.host = host;
            self.dirty = true;
        }
    }

    pub fn host_colors(&self) -> HostColors {
        self.host
    }

    /// Declare the layer `name` at `z`, for every client. A name of the
    /// fixed table, `app`, an integer and 0 are refused. Declared again,
    /// a name moves: the sprites already there stay where they are.
    pub fn define_layer(&mut self, name: &str, z: i32) -> Result<(), SceneError> {
        let bad = |why: String| Err(SceneError::BadParams(why));
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if name.is_empty() || name.len() > 32 || !name.chars().all(plain) {
            return bad(format!(
                "layer name: 1 to 32 of a-z, 0-9, - and _, not {name:?}"
            ));
        }
        if name == "app" || name.parse::<i64>().is_ok() {
            return bad(format!("layer name: {name} is taken"));
        }
        if let Some((_, layer)) = Layer::NAMES.iter().find(|(n, _)| *n == name) {
            return bad(format!("layer name: {name} is fixed at {}", layer.0));
        }
        if z == 0 {
            return bad("layer 0 is the app: use a negative or a positive layer".into());
        }
        if self.layers.len() >= 64 && !self.layers.contains_key(name) {
            return bad("layer names: 64 at most".into());
        }
        self.layers.insert(name.to_string(), z);
        Ok(())
    }

    /// The layer names, fixed and declared, back to front.
    pub fn layers(&self) -> Vec<(String, i32)> {
        let fixed = Layer::NAMES.iter().map(|(n, l)| (n.to_string(), l.0));
        let mut all: Vec<(String, i32)> = fixed
            .chain(self.layers.iter().map(|(n, z)| (n.clone(), *z)))
            .collect();
        all.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
        all
    }

    /// Replace a declared name in the `layer` of a sprite on the wire by
    /// its integer.
    pub fn name_layer(&self, sprite: &mut serde_json::Value) {
        if let Some(layer) = sprite.get_mut("layer")
            && let Some(z) = layer.as_str().and_then(|name| self.layers.get(name))
        {
            *layer = (*z).into();
        }
    }

    fn check_alpha(alpha: Option<f32>) -> Result<f32, SceneError> {
        match alpha {
            None => Ok(1.0),
            Some(a) if (0.0..=1.0).contains(&a) => Ok(a),
            Some(a) => Err(SceneError::BadParams(format!("alpha: 0 to 1, not {a}"))),
        }
    }

    pub fn register_effect(&mut self, name: &str, make: EffectFactory) {
        self.effects.insert(name.to_string(), make);
    }

    /// Names of the registered effects, sorted.
    pub fn effects(&self) -> Vec<String> {
        self.effects.keys().cloned().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    pub fn contains(&self, id: SpriteId) -> bool {
        self.sprites.iter().any(|s| s.id == id)
    }

    /// Something visible may have changed since the last `take_dirty`.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    fn bump(&mut self) -> u64 {
        self.rev += 1;
        self.rev
    }

    pub fn remove(&mut self, id: SpriteId) -> bool {
        let before = self.sprites.len();
        self.sprites.retain(|s| s.id != id);
        self.note_removed(before) > 0
    }

    /// Remove the sprites of `owner`, or all of them. Returns the count.
    pub fn clear(&mut self, owner: Option<OwnerId>) -> usize {
        let before = self.sprites.len();
        self.sprites.retain(|s| owner.is_some_and(|o| s.owner != o));
        self.note_removed(before)
    }

    /// Hide or show again what `owner` has. Hidden, a sprite is neither
    /// ticked nor drawn, and its clocks stand still: animation, effect,
    /// `ttl_ms` and motion go on from where they were when it is shown
    /// again. A sprite added by a hidden owner is hidden.
    pub fn hide_owner(&mut self, owner: OwnerId, hidden: bool, now: Duration) {
        let changed = match hidden {
            true => self.hidden.insert(owner),
            false => self.hidden.remove(&owner),
        };
        if !changed {
            return;
        }
        for sprite in self.sprites.iter_mut().filter(|s| s.owner == owner) {
            match (hidden, sprite.hidden) {
                (true, None) => {
                    sprite.hidden = Some(now);
                    sprite.screen = None;
                }
                (false, Some(since)) => {
                    sprite.hidden = None;
                    let away = now.saturating_sub(since);
                    sprite.born += away;
                    if let Some(at) = &mut sprite.expires {
                        *at += away;
                    }
                    if let Some(mover) = &mut sprite.mover {
                        mover.last += away;
                    }
                    match &mut sprite.body {
                        Body::Anim(anim) => anim.since += away,
                        Body::Fx(fx) => fx.next += away,
                    }
                }
                _ => {}
            }
        }
        self.dirty = true;
    }

    /// Whether what `owner` has is hidden.
    pub fn owner_hidden(&self, owner: OwnerId) -> bool {
        self.hidden.contains(&owner)
    }

    /// The owner is gone: remove its sprites but the `persist` ones.
    pub fn drop_owner(&mut self, owner: OwnerId) {
        self.hidden.remove(&owner);
        for sprite in self.sprites.iter_mut().filter(|s| s.owner == owner) {
            // What stays is shown: nobody is left to show it again.
            sprite.hidden = None;
        }
        let before = self.sprites.len();
        self.sprites.retain(|s| s.owner != owner || s.persist);
        self.note_removed(before);
    }

    /// Rows `from..=to` of `frame` moved by `dy` in frame space (a splice,
    /// an island merge): sprites fixed on those rows move with them, and
    /// the effects on the frame are told.
    pub fn shift(&mut self, frame: FrameId, from: i64, to: i64, dy: i64) {
        let rows = from..=to;
        for sprite in self.sprites.iter_mut().filter(|s| s.frame == Some(frame)) {
            if let Body::Fx(fx) = &mut sprite.body {
                fx.effect.shift(from, to, dy);
                fx.next = Duration::ZERO;
                self.dirty = true;
            }
            if let Anchor::At {
                at,
                space: Space::Frame,
            } = &mut sprite.anchor
                && rows.contains(&at[1])
            {
                at[1] += dy;
                self.dirty = true;
            }
            if let Some((pos, _)) = &mut sprite.text_at
                && rows.contains(&pos.y)
            {
                pos.y += dy;
                self.dirty = true;
            }
        }
    }

    /// Rows `from..=to` of `frame` are forgotten: the sprites fixed on
    /// them are removed, their ids returned; a text anchor held there
    /// loses its match.
    pub fn forget_rows(&mut self, frame: FrameId, from: i64, to: i64) -> Vec<SpriteId> {
        let rows = from..=to;
        let mut gone = Vec::new();
        for sprite in self.sprites.iter_mut().filter(|s| s.frame == Some(frame)) {
            if let Anchor::At {
                at,
                space: Space::Frame,
            } = &sprite.anchor
                && rows.contains(&at[1])
            {
                gone.push(sprite.id);
                self.dirty = true;
            }
            if let Some((pos, _)) = &sprite.text_at
                && rows.contains(&pos.y)
            {
                sprite.text_at = None;
                self.dirty = true;
            }
        }
        self.sprites.retain(|s| !gone.contains(&s.id));
        gone
    }

    /// `frame` is forgotten: remove the sprites on it; their ids.
    pub fn drop_frame(&mut self, frame: FrameId) -> Vec<SpriteId> {
        let gone: Vec<SpriteId> = self
            .sprites
            .iter()
            .filter(|s| s.frame == Some(frame))
            .map(|s| s.id)
            .collect();
        self.sprites.retain(|s| s.frame != Some(frame));
        self.dirty |= !gone.is_empty();
        gone
    }

    fn note_removed(&mut self, before: usize) -> usize {
        let removed = before - self.sprites.len();
        self.dirty |= removed > 0;
        removed
    }

    /// Sprites in paint order.
    pub fn list(&self) -> Vec<SpriteInfo> {
        self.sprites
            .iter()
            .map(|s| {
                let (w, h) = s.size();
                SpriteInfo {
                    id: s.id,
                    owner: s.owner,
                    frame: s.frame,
                    anchor: s.anchor.clone(),
                    kind: match &s.body {
                        Body::Anim(a) if a.timed => "animation".into(),
                        Body::Anim(_) => "content".into(),
                        Body::Fx(f) => format!("effect:{}", f.name),
                    },
                    size: [w, h],
                    style: match &s.body {
                        Body::Anim(a) => a.style,
                        Body::Fx(_) => None,
                    },
                    layer: s.layer,
                    blend: s.blend,
                    panel: s.panel.map(ColorSpec),
                    alpha: s.alpha,
                    z: s.z,
                    persist: s.persist,
                    screen: s.screen.map(|(x, y)| [x, y]),
                    visible: false,
                    covered: 0.0,
                }
            })
            .collect()
    }

    /// `list`, with what shows on the app grid `base`: `visible` and
    /// `covered`, as `compose` would draw now.
    pub fn list_on(&self, base: &Grid, surfaces: &dyn Surfaces) -> Vec<SpriteInfo> {
        let cursor = surfaces.cursor();
        let mut out = self.list();
        for (sprite, info) in self.sprites.iter().zip(&mut out) {
            let (mut glyphs, mut under) = (0u32, 0u32);
            each_glyph(sprite, base, surfaces, cursor, |x, y, glyph| {
                glyphs += 1;
                let width = glyph.cell.width.max(1) as u16;
                let ink = (x..x + width).any(|x| base.cell(x, y).has_ink());
                under += ink as u32;
            });
            info.visible = glyphs > 0;
            if sprite.layer < 0 && glyphs > 0 {
                info.covered = under as f32 / glyphs as f32;
            }
        }
        out
    }
}
