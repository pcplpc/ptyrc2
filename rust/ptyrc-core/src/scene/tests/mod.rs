// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use crate::frames::HeatClass;
use crate::types::{CursorSample, FrameKind, FrameState, Prefer, TextMatch};
use ptyrc_vt::Color;
use serde_json::json;
use std::cell::RefCell;

mod compose;
mod effects;
mod kept;
mod layers;
mod sprites;

const PANE: FrameId = 7;

/// Frames as the tests want them. `lines` is the content of `PANE` in
/// frame coordinates, row 0 first.
struct Mock {
    infos: Vec<SurfaceInfo>,
    lines: Vec<String>,
    heat: Option<HeatView>,
    cursor: (u16, u16),
    spot: Option<(u16, u16)>,
    taken_seen: RefCell<Vec<Vec<Rect>>>,
}

fn surface(id: FrameId, rect: Rect, origin: (i64, i64)) -> SurfaceInfo {
    SurfaceInfo {
        id,
        kind: if id == RAW {
            FrameKind::Raw
        } else {
            FrameKind::Pane
        },
        state: FrameState::Stable,
        rect,
        origin: FramePos {
            x: origin.0,
            y: origin.1,
        },
        usable: true,
    }
}

impl Mock {
    /// A 20x6 screen; `PANE` is its right half, rows 1..5.
    fn new() -> Mock {
        Mock {
            infos: vec![
                surface(RAW, Rect::new(0, 0, 20, 6), (0, 0)),
                surface(PANE, Rect::new(10, 1, 10, 4), (0, 0)),
            ],
            lines: Vec::new(),
            heat: None,
            cursor: (0, 0),
            spot: Some((0, 0)),
            taken_seen: RefCell::new(Vec::new()),
        }
    }

    fn pane(&mut self) -> &mut SurfaceInfo {
        &mut self.infos[1]
    }
}

impl Surfaces for Mock {
    fn info(&self, id: FrameId) -> Option<SurfaceInfo> {
        self.infos.iter().find(|i| i.id == id).copied()
    }

    fn resolve(&self, sel: &FrameSel) -> Option<FrameId> {
        match sel {
            FrameSel::Id(id) => self.info(*id).map(|i| i.id),
            FrameSel::Name(n) if n == "raw" => Some(RAW),
            FrameSel::Name(n) if n == "active" => Some(PANE),
            FrameSel::Name(_) => None,
        }
    }

    fn find(&self, id: FrameId, query: &TextQuery, _known: bool) -> Vec<TextMatch> {
        let mut out = Vec::new();
        if id != PANE {
            return out;
        }
        for (y, line) in self.lines.iter().enumerate() {
            for (x, _) in line.match_indices(&query.pattern) {
                out.push(TextMatch {
                    frame: id,
                    x: x as i64,
                    y: y as i64,
                    len: query.pattern.len() as u16,
                    text: query.pattern.clone(),
                    screen: None,
                });
            }
        }
        out
    }

    fn place(
        &self,
        _id: FrameId,
        _w: u16,
        _h: u16,
        _prefer: Prefer,
        taken: &[Rect],
    ) -> Option<(u16, u16)> {
        self.taken_seen.borrow_mut().push(taken.to_vec());
        self.spot
    }

    fn heat(&self, id: FrameId, _now: Duration) -> Option<HeatView> {
        self.heat.clone().filter(|_| id == PANE)
    }

    fn cursor(&self) -> (u16, u16) {
        self.cursor
    }

    fn cursor_trail(&self) -> Vec<CursorSample> {
        Vec::new()
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn spec(v: serde_json::Value) -> SpriteSpec {
    serde_json::from_value(v).unwrap()
}

fn base() -> Grid {
    Grid::new(20, 6)
}

/// Tick at `now`, compose over `base`, return the text rows.
fn show(scene: &mut Scene, mock: &Mock, base: &Grid, now: u64) -> Vec<String> {
    scene.tick_on(ms(now), base, mock);
    scene.compose(base, mock).text()
}

fn red() -> Style {
    Style {
        fg: Color::Indexed(1),
        bg: Color::Indexed(4),
        ..Style::default()
    }
}

fn styled(fg: u8, bg: Color) -> Style {
    Style {
        fg: Color::Indexed(fg),
        bg,
        ..Style::default()
    }
}

fn below(rng: &mut Rng, n: u64) -> u64 {
    rng.next_u64() % n
}

/// Tick and compose.
fn render(scene: &mut Scene, mock: &Mock, grid: &Grid, now: u64) -> Grid {
    scene.tick(ms(now), mock);
    scene.compose(grid, mock)
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

fn host() -> HostColors {
    HostColors {
        fg: [200, 200, 200],
        bg: [20, 20, 40],
    }
}

/// Draws the first letter under it at the cursor's cell; notes what it
/// was shown.
#[derive(Default)]
struct Echo {
    letter: String,
    cursor: Option<(u16, u16)>,
    looks: Option<Looks>,
    seen: std::sync::Arc<std::sync::Mutex<Seen>>,
}

#[derive(Default, Debug, PartialEq)]
struct Seen {
    looks: u32,
    inked: Vec<(u16, u16)>,
    origin: (i64, i64),
    size: (u16, u16),
    hot: Vec<(u16, u16)>,
    params: serde_json::Value,
}

impl Effect for Echo {
    fn render(&mut self, _t: Duration, canvas: &mut Canvas) -> bool {
        if let Some((x, y)) = self.cursor {
            canvas.put(x as i32, y as i32, &self.letter, &StyleSpec::default());
        }
        true
    }

    fn looks(&self) -> Looks {
        self.looks.unwrap_or(Looks::Cells)
    }

    fn look(&mut self, under: &Under) {
        let (w, h) = under.size;
        let cells = || (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
        let mut seen = self.seen.lock().unwrap();
        seen.looks += 1;
        seen.inked = cells().filter(|(x, y)| under.ink(*x, *y)).collect();
        seen.hot = cells()
            .filter(|(x, y)| {
                under
                    .heat(*x, *y)
                    .is_some_and(|w| w.class == HeatClass::Hot)
            })
            .collect();
        seen.origin = under.origin;
        seen.size = under.size;
        self.letter = seen
            .inked
            .first()
            .and_then(|(x, y)| under.cell(*x, *y))
            .map(|c| c.text.to_string())
            .unwrap_or_default();
        self.cursor = under.cursor;
    }

    fn tune(&mut self, params: &serde_json::Value) -> Result<(), String> {
        if params.get("bad").is_some() {
            return Err("echo: bad".into());
        }
        self.seen.lock().unwrap().params = params.clone();
        Ok(())
    }
}

/// A scene with the `echo` effect; what its last instance was shown.
fn echo_scene(looks: Looks) -> (Scene, std::sync::Arc<std::sync::Mutex<Seen>>) {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Seen::default()));
    let mut scene = Scene::new();
    let shared = seen.clone();
    scene.register_effect(
        "echo",
        Box::new(move |_| {
            *shared.lock().unwrap() = Seen::default();
            Ok(Box::new(Echo {
                looks: Some(looks),
                seen: shared.clone(),
                ..Echo::default()
            }))
        }),
    );
    (scene, seen)
}
