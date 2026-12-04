// SPDX-License-Identifier: GPL-3.0-or-later
//! Widgets: small windows clients keep on screen, laid out by the driver.
//! See `plan/design.md`, "ptyrc-core: widgets".
//!
//! The driver calls `touch` when the screen or the frames changed, and
//! `tick` before the scene is ticked and composed: a widget moves in the
//! same repaint.

mod border;
mod info;
mod layout;
mod rooms;
mod spec;
#[cfg(test)]
mod tests;

pub use border::{
    Align, Border, BorderPatch, BorderSpec, ChaseSpec, Chevrons, Motion, Side, TitlePatch,
    TitleSpec, chevrons_fit, compose, compose_at, presets,
};
pub use spec::{
    Asks, Declare, MAX_MARGIN, MAX_SIZE, MAX_TAGS, MAX_VARIANTS, Set, Show, VariantDecl,
    VariantInfo, WidgetConfig, WidgetError, WidgetId, WidgetInfo, WidgetState,
};

use crate::frames::{HeatClass, HeatView};
use crate::scene::{
    Anchor, ColorSpec, Content, Layer, Run, Scene, Space, SpritePatch, SpriteSpec, StyleSpec,
};
use crate::types::{FrameId, FrameSel, OwnerId, Prefer, RAW, SpriteId, SurfaceInfo, Surfaces};
use ptyrc_vt::{Color, Grid, Rect};
use serde::{Deserialize, Serialize};
use spec::bad;
use std::cmp::Reverse;
use std::time::Duration;

const FRAME_NAMES: [&str; 5] = ["raw", "active", "largest", "quietest", "idle"];

#[derive(Clone, Debug)]
struct Variant {
    name: String,
    size: [u16; 2],
    content: Option<Content>,
}

/// A border resolved: its preset name (none for an object) and spec.
#[derive(Clone, Debug)]
struct Framed {
    name: Option<String>,
    spec: BorderSpec,
}

/// What a connection declared.
#[derive(Default)]
struct Decl {
    /// In order of first declaration.
    tags: Vec<(String, Vec<Variant>)>,
    border: Option<Framed>,
}

impl Decl {
    fn variants(&self, tag: &str) -> Option<&Vec<Variant>> {
        self.tags.iter().find(|(t, _)| t == tag).map(|(_, v)| v)
    }
}

/// Where a widget is: variant, top-left in view cells, outer size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    variant: usize,
    at: (u16, u16),
    outer: (u16, u16),
    /// A modal over the text: the cells blanked around it, on the left,
    /// top, right, bottom. None: in a room.
    over: Option<[u16; 4]>,
}

impl Place {
    fn rect(&self) -> Rect {
        Rect::new(self.at.0, self.at.1, self.outer.0, self.outer.1)
    }

    /// The rect with the cells blanked around it.
    fn cover(&self) -> Rect {
        let [l, t, r, b] = self.over.unwrap_or_default();
        Rect::new(
            self.at.0 - l,
            self.at.1 - t,
            self.outer.0 + l + r,
            self.outer.1 + t + b,
        )
    }
}

/// What the sprite of a widget shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drawn {
    frame: FrameId,
    at: (u16, u16),
    layer: i32,
    rev: u64,
    motion: Motion,
}

struct Widget {
    id: WidgetId,
    owner: OwnerId,
    tag: String,
    sel: FrameSel,
    frame: Option<FrameId>,
    prefer: Prefer,
    fill: f32,
    margin: u16,
    title: Option<String>,
    border: Option<Framed>,
    layer: Layer,
    /// A layer was given at `widget.show`.
    layer_given: bool,
    modal: bool,
    /// It asks, and its rank in the order: the count of first asks.
    asks: Option<(Asks, u64)>,
    /// Ticked once: `live` is known.
    seen: bool,
    /// Size of the view a modal was laid out in.
    view: Option<(u16, u16)>,
    /// Back from a hidden owner: laid out again if its place is taken.
    recheck: bool,
    place: Option<Place>,
    /// Laid out again as a new one at the next look.
    relayout: bool,
    /// Pressed since.
    pressed: Option<Duration>,
    /// A larger place found, and since when.
    grow: Option<(Place, Duration)>,
    sprite: Option<SpriteId>,
    drawn: Option<Drawn>,
    /// Changes when what the sprite shows changes.
    rev: u64,
    /// Outer rect on screen at the last tick.
    screen: Option<[u16; 4]>,
    /// Its frame was usable at the last tick.
    live: bool,
    /// The info last returned by `tick`.
    told: Option<WidgetInfo>,
}

impl Widget {
    /// Laid out as a modal: shown as one, or focused.
    fn modal(&self, focus: Option<WidgetId>) -> bool {
        self.modal || focus == Some(self.id)
    }
}

/// Bright cyan, bold or not: the border of a widget that asks.
fn cyan(bold: bool) -> StyleSpec {
    StyleSpec {
        fg: Some(ColorSpec(Color::Indexed(14))),
        bold,
        ..StyleSpec::default()
    }
}

/// The unlit chevrons of a widget that asks: bright cyan when loud;
/// cyan, dim, when quiet.
fn accent(asks: Asks) -> StyleSpec {
    match asks {
        Asks::Loud => cyan(false),
        Asks::Quiet => StyleSpec {
            fg: Some(ColorSpec(Color::Indexed(6))),
            dim: true,
            ..StyleSpec::default()
        },
    }
}
/// Every widget of every connection, and the layout.
pub struct Widgets {
    cfg: WidgetConfig,
    borders: Vec<(String, BorderSpec)>,
    decls: std::collections::BTreeMap<OwnerId, Decl>,
    /// Oldest first.
    widgets: Vec<Widget>,
    next_id: WidgetId,
    /// Widgets gone since the last tick: their info, their sprite.
    gone: Vec<(WidgetInfo, Option<SpriteId>)>,
    /// The screen, an obstacle or a declaration changed.
    dirty: bool,
    /// A look at the next tick, whatever the pace.
    urgent: bool,
    /// A sprite to update at the next tick.
    pending: bool,
    last_look: Option<Duration>,
    last_tick: Duration,
    /// Next timer: an eviction, a move, cells turning quiet.
    due: Option<Duration>,
    /// When the next cell of a view turns quiet.
    quiet_due: Option<Duration>,
    /// When the chase of a border or the chevrons next move.
    chase_due: Option<Duration>,
    /// Owners whose widgets are not drawn (`hide_owner`).
    hidden: std::collections::BTreeSet<OwnerId>,
    /// The widget that has the keyboard.
    focus: Option<WidgetId>,
    /// First asks so far.
    asked: u64,
}

fn ms(n: u32) -> Duration {
    Duration::from_millis(n as u64)
}

impl Widgets {
    pub fn new(cfg: WidgetConfig) -> Widgets {
        let mut widgets = Widgets {
            cfg,
            borders: Vec::new(),
            decls: Default::default(),
            widgets: Vec::new(),
            next_id: 1,
            gone: Vec::new(),
            dirty: false,
            urgent: false,
            pending: false,
            last_look: None,
            last_tick: Duration::ZERO,
            due: None,
            quiet_due: None,
            chase_due: None,
            hidden: Default::default(),
            focus: None,
            asked: 0,
        };
        for (name, spec) in presets() {
            widgets.register_border(name, spec);
        }
        widgets
    }

    pub fn config(&self) -> &WidgetConfig {
        &self.cfg
    }

    /// Add a preset, or replace the one of that name.
    pub fn register_border(&mut self, name: &str, border: BorderSpec) {
        match self.borders.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = border,
            None => self.borders.push((name.to_string(), border)),
        }
    }

    /// Preset names: the core's, then the extensions'.
    pub fn borders(&self) -> Vec<String> {
        self.borders.iter().map(|(n, _)| n.clone()).collect()
    }

    fn preset(&self, name: &str) -> Result<&BorderSpec, WidgetError> {
        match self.borders.iter().find(|(n, _)| n == name) {
            Some((_, spec)) => Ok(spec),
            None => bad(format!("no such border: {name}")),
        }
    }

    fn resolve_border(&self, border: &Border) -> Result<Framed, WidgetError> {
        match border {
            Border::Name(name) => Ok(Framed {
                name: Some(name.clone()),
                spec: self.preset(name)?.clone(),
            }),
            Border::Object(patch) => {
                let base = self.preset(patch.base.as_deref().unwrap_or("plain"))?;
                let spec = patch.apply(base);
                spec.check().map_err(WidgetError::BadParams)?;
                Ok(Framed { name: None, spec })
            }
        }
    }

    /// Checked; a `grid` taken as the `cells` it spells.
    fn check_content(content: &mut Option<Content>) -> Result<(), WidgetError> {
        let Some(c) = content else {
            return Ok(());
        };
        if let Some(rows) = c.grid.take() {
            if c.rows.is_some() || c.cells.is_some() {
                return bad("content: rows, cells and grid are exclusive");
            }
            c.cells = Some(grid_cells(&rows)?);
        }
        match (&c.rows, &c.cells) {
            (Some(_), Some(_)) => bad("content: rows and cells are exclusive"),
            (None, None) => bad("content: rows, cells or grid"),
            _ => Ok(()),
        }
    }

    /// Declare variants for the connection. A tag declared again has its
    /// variants replaced, and its widget is laid out again; a variant of
    /// the same name and size, given no content, keeps its own. Returns the
    /// tags of the connection, in order of first declaration. Nothing is
    /// applied on error.
    pub fn declare(&mut self, owner: OwnerId, decl: Declare) -> Result<Vec<String>, WidgetError> {
        let border = decl
            .border
            .as_ref()
            .map(|b| self.resolve_border(b))
            .transpose()?;
        let mut tags: Vec<(String, Vec<Variant>)> = Vec::new();
        for mut v in decl.widgets {
            if v.tag.is_empty() || v.tag.chars().count() > 64 {
                return bad(format!("tag: 1 to 64 characters, not {:?}", v.tag));
            }
            let [w, h] = v.size;
            if w == 0 || h == 0 || w > MAX_SIZE[0] || h > MAX_SIZE[1] {
                return bad(format!(
                    "size of {}: from 1x1 to {}x{}, not {w}x{h}",
                    v.tag, MAX_SIZE[0], MAX_SIZE[1]
                ));
            }
            Widgets::check_content(&mut v.content)?;
            let name = v.name.unwrap_or_else(|| format!("{w}x{h}"));
            if name.is_empty() {
                return bad(format!("variant of {}: an empty name", v.tag));
            }
            let at = match tags.iter().position(|(t, _)| *t == v.tag) {
                Some(at) => at,
                None => {
                    tags.push((v.tag.clone(), Vec::new()));
                    tags.len() - 1
                }
            };
            let list = &mut tags[at].1;
            if list.iter().any(|x| x.name == name) {
                return bad(format!("variant {name} of {}: declared twice", v.tag));
            }
            if list.len() == MAX_VARIANTS {
                return bad(format!("variants of {}: {MAX_VARIANTS} at most", v.tag));
            }
            list.push(Variant {
                name,
                size: v.size,
                content: v.content,
            });
        }
        let own = self.decls.entry(owner).or_default();
        let new = tags
            .iter()
            .filter(|(t, _)| own.variants(t).is_none())
            .count();
        if own.tags.len() + new > MAX_TAGS {
            return bad(format!("tags: {MAX_TAGS} a connection at most"));
        }
        let border_changed = border.is_some();
        if let Some(border) = border {
            own.border = Some(border);
        }
        // Per tag replaced: the index in the new variants of each old one
        // of the same name and size.
        let mut touched: Vec<(String, Vec<Option<usize>>)> = Vec::new();
        for (tag, variants) in tags {
            let map = match own.tags.iter_mut().find(|(t, _)| *t == tag) {
                Some(slot) => {
                    let mut old = std::mem::replace(&mut slot.1, variants);
                    for v in slot.1.iter_mut().filter(|v| v.content.is_none()) {
                        v.content = old
                            .iter_mut()
                            .find(|o| o.name == v.name && o.size == v.size)
                            .and_then(|o| o.content.take());
                    }
                    old.iter()
                        .map(|o| {
                            slot.1
                                .iter()
                                .position(|v| v.name == o.name && v.size == o.size)
                        })
                        .collect()
                }
                None => {
                    own.tags.push((tag.clone(), variants));
                    Vec::new()
                }
            };
            touched.push((tag, map));
        }
        let names = own.tags.iter().map(|(t, _)| t.clone()).collect();
        for w in self.widgets.iter_mut().filter(|w| w.owner == owner) {
            let map = touched.iter().find(|(t, _)| *t == w.tag).map(|(_, m)| m);
            if let Some(map) = map {
                // The variant shown, at its new index; gone: no place
                // until the look.
                let kept = w
                    .place
                    .and_then(|p| Some((p, map.get(p.variant).copied()??)));
                w.place = kept.map(|(p, variant)| Place { variant, ..p });
                if w.place.is_none() {
                    w.screen = None;
                    w.pressed = None;
                    self.urgent = true;
                }
                w.grow = None;
            }
            if map.is_some() || (border_changed && w.border.is_none()) {
                w.relayout = true;
                w.rev += 1;
            }
        }
        self.dirty = true;
        self.pending = true;
        Ok(names)
    }

    /// Show a declared tag: one widget per connection and tag. Shown
    /// again, the same widget with the new options, laid out again.
    pub fn show(&mut self, owner: OwnerId, show: Show) -> Result<WidgetId, WidgetError> {
        if self
            .decls
            .get(&owner)
            .and_then(|d| d.variants(&show.tag))
            .is_none()
        {
            return bad(format!("no such tag: {}", show.tag));
        }
        if !(0.1..=1.0).contains(&show.fill) {
            return bad(format!("fill: 0.1 to 1, not {}", show.fill));
        }
        let margin = show.margin.unwrap_or(self.cfg.margin);
        if margin > MAX_MARGIN {
            return bad(format!("margin: 0 to {MAX_MARGIN}, not {margin}"));
        }
        let border = show
            .border
            .as_ref()
            .map(|b| self.resolve_border(b))
            .transpose()?;
        let frame = match &show.frame {
            FrameSel::Id(id) => Some(*id),
            FrameSel::Name(name) if name == "raw" => Some(RAW),
            FrameSel::Name(name) if FRAME_NAMES.contains(&name.as_str()) => None,
            FrameSel::Name(name) => return Err(WidgetError::NoFrame(name.clone())),
        };
        let layer = show
            .layer
            .unwrap_or(if show.modal { Layer::HUD } else { Layer::BACK });
        let id = match self
            .widgets
            .iter_mut()
            .find(|w| w.owner == owner && w.tag == show.tag)
        {
            Some(w) => {
                w.sel = show.frame;
                w.frame = frame;
                w.prefer = show.prefer;
                w.fill = show.fill;
                w.margin = margin;
                w.title = show.title;
                w.border = border;
                w.layer = layer;
                w.layer_given = show.layer.is_some();
                w.modal = show.modal;
                w.relayout = true;
                w.rev += 1;
                w.id
            }
            None => {
                let id = self.next_id;
                self.next_id += 1;
                self.widgets.push(Widget {
                    id,
                    owner,
                    tag: show.tag,
                    sel: show.frame,
                    frame,
                    prefer: show.prefer,
                    fill: show.fill,
                    margin,
                    title: show.title,
                    border,
                    layer,
                    layer_given: show.layer.is_some(),
                    modal: show.modal,
                    asks: None,
                    seen: false,
                    view: None,
                    recheck: false,
                    place: None,
                    relayout: true,
                    pressed: None,
                    grow: None,
                    sprite: None,
                    drawn: None,
                    rev: 0,
                    screen: None,
                    live: false,
                    told: None,
                });
                id
            }
        };
        self.urgent = true;
        self.dirty = true;
        Ok(id)
    }

    /// Set the content of a variant (absent: the one shown) and, or, the
    /// title. Kept by the driver; a variant never set is blank.
    pub fn set(&mut self, owner: OwnerId, mut set: Set) -> Result<(), WidgetError> {
        let Some(w) = self
            .widgets
            .iter_mut()
            .find(|w| w.id == set.id && w.owner == owner)
        else {
            return Err(WidgetError::NoWidget(set.id));
        };
        if set.content.is_none() && set.title.is_none() {
            return bad("content or title: one at least");
        }
        Widgets::check_content(&mut set.content)?;
        let Some(variants) = self
            .decls
            .get_mut(&owner)
            .and_then(|d| d.tags.iter_mut().find(|(t, _)| *t == w.tag))
            .map(|(_, v)| v)
        else {
            return bad(format!("no such tag: {}", w.tag));
        };
        if let Some(content) = set.content {
            let index = match &set.variant {
                Some(name) => match variants.iter().position(|v| v.name == *name) {
                    Some(i) => i,
                    None => return bad(format!("no such variant: {name}")),
                },
                None => match w.place {
                    Some(p) => p.variant,
                    None => {
                        return Err(WidgetError::NotUsable(format!(
                            "widget {} shows no variant: name one with `variant`",
                            w.id
                        )));
                    }
                },
            };
            let Some(v) = variants.get_mut(index) else {
                return Err(WidgetError::NotUsable(format!(
                    "widget {} shows no variant: name one with `variant`",
                    w.id
                )));
            };
            v.content = Some(content);
            if w.place.is_some_and(|p| p.variant == index) {
                w.rev += 1;
            }
        } else if let Some(name) = &set.variant
            && !variants.iter().any(|v| v.name == *name)
        {
            return bad(format!("no such variant: {name}"));
        }
        if let Some(title) = set.title {
            w.title = Some(title);
            w.rev += 1;
        }
        self.pending = true;
        Ok(())
    }

    /// The widget goes; the declaration stays. False: no such widget
    /// for this owner.
    pub fn hide(&mut self, owner: OwnerId, id: WidgetId) -> bool {
        let Some(at) = self
            .widgets
            .iter()
            .position(|w| w.id == id && w.owner == owner)
        else {
            return false;
        };
        let w = self.widgets.remove(at);
        self.focus.take_if(|f| *f == id);
        self.gone.push((self.gone_info(&w), w.sprite));
        self.dirty = true;
        true
    }

    /// The widget asks for the keyboard: the user can focus it. Asked
    /// again: loud or quiet as now told, its rank in the order kept.
    pub fn ask(&mut self, owner: OwnerId, id: WidgetId, quiet: bool) -> Result<(), WidgetError> {
        let Some(w) = self
            .widgets
            .iter_mut()
            .find(|w| w.id == id && w.owner == owner)
        else {
            return Err(WidgetError::NoWidget(id));
        };
        let asks = if quiet { Asks::Quiet } else { Asks::Loud };
        let rank = match w.asks {
            Some((_, rank)) => rank,
            None => {
                self.asked += 1;
                self.asked
            }
        };
        if w.asks != Some((asks, rank)) {
            w.asks = Some((asks, rank));
            w.rev += 1;
            self.pending = true;
        }
        Ok(())
    }

    /// The widget asks no more; focused, the focus is dropped. False:
    /// no such widget for this owner.
    pub fn release(&mut self, owner: OwnerId, id: WidgetId) -> bool {
        if !self.widgets.iter().any(|w| w.id == id && w.owner == owner) {
            return false;
        }
        if self.focus == Some(id) {
            self.blur();
        }
        let w = self.widgets.iter_mut().find(|w| w.id == id).expect("found");
        if w.asks.take().is_some() {
            w.rev += 1;
            self.pending = true;
        }
        true
    }

    /// It can be drawn: its owner is not hidden, its frame is usable
    /// (or not looked at yet). The raw frame always counts: the screen
    /// is there, a widget on it shows as soon as it settles.
    fn drawable(&self, w: &Widget) -> bool {
        !self.hidden.contains(&w.owner)
            && (w.live || !w.seen || w.frame == Some(RAW))
            && !self.variants_of(w).is_empty()
    }

    /// The widgets the user can focus: the loud ones, then the quiet
    /// ones, each by the time they first asked. Those that cannot be
    /// drawn are left out.
    pub fn order(&self) -> Vec<WidgetId> {
        let mut asking: Vec<(bool, u64, WidgetId)> = self
            .widgets
            .iter()
            .filter(|w| self.drawable(w))
            .filter_map(|w| {
                let (asks, rank) = w.asks?;
                Some((asks == Asks::Quiet, rank, w.id))
            })
            .collect();
        asking.sort();
        asking.into_iter().map(|(_, _, id)| id).collect()
    }

    /// The widget after the focused one in the order; the first when
    /// none is focused. None past the last.
    pub fn next(&self) -> Option<WidgetId> {
        let order = self.order();
        match self.focus {
            None => order.first().copied(),
            Some(id) => {
                let at = order.iter().position(|o| *o == id)?;
                order.get(at + 1).copied()
            }
        }
    }

    /// Give the keyboard to a widget that asks: it is zoomed, laid out
    /// again at once as a modal, the largest variant centred in its
    /// view, while it has it. Another one focused loses it.
    pub fn focus(&mut self, id: WidgetId) -> Result<(), WidgetError> {
        let Some(w) = self.widgets.iter().find(|w| w.id == id) else {
            return Err(WidgetError::NoWidget(id));
        };
        if w.asks.is_none() {
            return Err(WidgetError::NotUsable(format!(
                "widget {id} does not ask for the keyboard"
            )));
        }
        if !self.drawable(w) {
            return Err(WidgetError::NotUsable(format!(
                "widget {id} cannot be drawn"
            )));
        }
        if self.focus == Some(id) {
            return Ok(());
        }
        self.blur();
        self.focus = Some(id);
        let w = self.widgets.iter_mut().find(|w| w.id == id).expect("found");
        w.relayout = true;
        w.rev += 1;
        self.urgent = true;
        self.dirty = true;
        Ok(())
    }

    /// Drop the focus: the widget is laid out again as a new one, by its
    /// own rules and options. Returns it.
    pub fn blur(&mut self) -> Option<WidgetId> {
        let id = self.focus.take()?;
        if let Some(w) = self.widgets.iter_mut().find(|w| w.id == id) {
            w.relayout = true;
            w.rev += 1;
        }
        self.urgent = true;
        self.dirty = true;
        Some(id)
    }

    /// The widget that has the keyboard, and its owner.
    pub fn focused(&self) -> Option<(WidgetId, OwnerId)> {
        let id = self.focus?;
        let w = self.widgets.iter().find(|w| w.id == id)?;
        Some((id, w.owner))
    }

    /// The owner is gone: its widgets and its declarations.
    pub fn drop_owner(&mut self, owner: OwnerId) {
        let (gone, kept): (Vec<Widget>, Vec<Widget>) = std::mem::take(&mut self.widgets)
            .into_iter()
            .partition(|w| w.owner == owner);
        self.widgets = kept;
        for w in gone {
            self.focus.take_if(|f| *f == w.id);
            self.gone.push((self.gone_info(&w), w.sprite));
            self.dirty = true;
        }
        self.decls.remove(&owner);
        self.hidden.remove(&owner);
    }

    /// Hide or show again every widget of an owner. Hidden, a widget is
    /// not drawn, keeps its place and variant, and is no obstacle to the
    /// others; shown again, it is where it was, or laid out again when
    /// that place was taken.
    pub fn hide_owner(&mut self, owner: OwnerId, hidden: bool) {
        let changed = match hidden {
            true => self.hidden.insert(owner),
            false => self.hidden.remove(&owner),
        };
        if !changed {
            return;
        }
        if hidden && self.focused().is_some_and(|(_, o)| o == owner) {
            self.blur();
        }
        for w in self.widgets.iter_mut().filter(|w| w.owner == owner) {
            w.recheck = !hidden;
            w.pressed = None;
            w.grow = None;
        }
        self.dirty = true;
        self.urgent = true;
    }

    /// The widgets of `owner` on frame `from` are on `to` (the pane that
    /// took its place): laid out there again, at the next look. The
    /// count moved.
    pub fn move_owner(&mut self, owner: OwnerId, from: FrameId, to: FrameId) -> usize {
        let mut n = 0;
        for w in (self.widgets.iter_mut()).filter(|w| w.owner == owner && w.frame == Some(from)) {
            w.sel = FrameSel::Id(to);
            w.frame = Some(to);
            w.place = None;
            w.pressed = None;
            w.grow = None;
            w.relayout = true;
            n += 1;
        }
        if n > 0 {
            self.dirty = true;
            self.urgent = true;
        }
        n
    }

    /// The widgets of this owner are hidden by `hide_owner`.
    pub fn owner_hidden(&self, owner: OwnerId) -> bool {
        self.hidden.contains(&owner)
    }

    /// The screen or the frames changed: a look is due, `look_ms` after
    /// the last at the earliest.
    pub fn touch(&mut self) {
        self.dirty = true;
    }

    pub fn is_empty(&self) -> bool {
        self.widgets.is_empty() && self.gone.is_empty()
    }

    /// When `tick` is next due; `None`: nothing changes by itself.
    pub fn next_wake(&self) -> Option<Duration> {
        if self.is_empty() {
            return None;
        }
        let mut wake = self.due;
        let mut at = |t: Duration| wake = Some(wake.map_or(t, |w| w.min(t)));
        if let Some(t) = self.chase_due {
            at(t);
        }
        if self.pending || self.urgent || !self.gone.is_empty() {
            at(self.last_tick);
        }
        if self.dirty {
            at(self
                .last_look
                .map_or(self.last_tick, |l| l + ms(self.cfg.look_ms)));
        }
        wake
    }
}

/// A colour of a grid cell (`scene::grid`): kind 1 default, 2 palette,
/// 3 RGB; another: none.
fn grid_color(b: &[u8]) -> Option<ColorSpec> {
    match b[0] {
        1 => Some(ColorSpec(Color::Default)),
        2 => Some(ColorSpec(Color::Indexed(b[1]))),
        3 => Some(ColorSpec(Color::Rgb(b[1], b[2], b[3]))),
        _ => None,
    }
}

/// The `cells` a `grid` spells, cut to `MAX_SIZE`: a run a cell; a hole
/// (scalar 0) or a glyph not drawn, a blank; the column after a wide
/// glyph, skipped.
fn grid_cells(rows: &[String]) -> Result<Vec<Vec<Run>>, WidgetError> {
    let mut bytes = Vec::new();
    let mut out = Vec::new();
    for row in rows.iter().take(MAX_SIZE[1] as usize) {
        crate::scene::grid::decode_row(row, &mut bytes)
            .map_err(|e| WidgetError::BadParams(e.to_string()))?;
        let mut runs = Vec::new();
        let mut cells = bytes.chunks_exact(crate::scene::grid::CELL);
        let mut x = 0;
        while let Some(b) = cells.next().filter(|_| x < MAX_SIZE[0] as usize) {
            let ch = char::from_u32(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let ch = ch.and_then(ptyrc_vt::drawn);
            let ch = ch.filter(|c| ptyrc_vt::char_width(*c) > 0).unwrap_or(' ');
            let bits = u16::from_le_bytes([b[12], b[13]]);
            let style = StyleSpec {
                fg: grid_color(&b[4..8]),
                bg: grid_color(&b[8..12]),
                bold: bits & 1 != 0,
                dim: bits & 2 != 0,
                italic: bits & 4 != 0,
                underline: bits & 8 != 0,
                inverse: bits & 16 != 0,
                strike: bits & 32 != 0,
                blink: bits & 64 != 0,
            };
            runs.push(Run {
                t: ch.into(),
                style,
            });
            x += ptyrc_vt::char_width(ch);
            if ptyrc_vt::char_width(ch) == 2 {
                cells.next();
            }
        }
        out.push(runs);
    }
    Ok(out)
}

/// The screen rect `rect` in the cells of `view`, if it meets it.
fn obstacle(rect: [u16; 4], view: Rect) -> Option<Rect> {
    let [x, y, w, h] = rect;
    let r = Rect::new(x, y, w, h).intersect(&view);
    (!r.is_empty()).then(|| Rect::new(r.x - view.x, r.y - view.y, r.w, r.h))
}
