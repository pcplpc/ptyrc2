// SPDX-License-Identifier: GPL-3.0-or-later

use super::rooms::rooms;
use super::*;
use crate::frames::HeatView;
use crate::scene::{Run, StyleSpec};
use crate::types::{CursorSample, FrameKind, FramePos, FrameState, TextMatch, TextQuery};
use ptyrc_vt::{Cell, Color, Style};
use std::collections::HashMap;

mod asks;
mod borders;
mod layout;
mod modal;
mod room;

const PANE: FrameId = 3;

/// Frames, and when each screen cell last changed.
struct Mock {
    infos: Vec<SurfaceInfo>,
    changed: HashMap<(u16, u16), Duration>,
    panel: Vec<Rect>,
}

fn surface(id: FrameId, rect: Rect) -> SurfaceInfo {
    SurfaceInfo {
        id,
        kind: if id == RAW {
            FrameKind::Raw
        } else {
            FrameKind::Pane
        },
        state: FrameState::Stable,
        rect,
        origin: FramePos::default(),
        usable: true,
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
            FrameSel::Name(_) => Some(PANE).filter(|id| self.info(*id).is_some()),
        }
    }

    fn find(&self, _id: FrameId, _query: &TextQuery, _known: bool) -> Vec<TextMatch> {
        Vec::new()
    }

    fn place(&self, _: FrameId, _: u16, _: u16, _: Prefer, _: &[Rect]) -> Option<(u16, u16)> {
        None
    }

    fn heat(&self, id: FrameId, now: Duration) -> Option<HeatView> {
        let r = self.info(id)?.rect;
        let n = r.w as usize * r.h as usize;
        let mut view = HeatView {
            cols: r.w,
            rows: r.h,
            safe: vec![1.0; n],
            activity: vec![0.0; n],
            occupancy: vec![0.0; n],
            still: Vec::with_capacity(n),
            class: Vec::with_capacity(n),
        };
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let at = self.changed.get(&(x, y)).copied().unwrap_or_default();
                let still = now.saturating_sub(at).as_secs_f32();
                view.still.push(still);
                view.class.push(if still < 10.0 && at > Duration::ZERO {
                    HeatClass::Hot
                } else if self.panel.iter().any(|p| p.contains(x, y)) {
                    HeatClass::Panel
                } else {
                    HeatClass::Free
                });
            }
        }
        Some(view)
    }

    fn cursor(&self) -> (u16, u16) {
        (0, 0)
    }

    fn cursor_trail(&self) -> Vec<CursorSample> {
        Vec::new()
    }
}

struct Rig {
    w: Widgets,
    scene: Scene,
    grid: Grid,
    mock: Mock,
    now: Duration,
    cursor: Option<(u16, u16)>,
    /// Every info `tick` returned.
    events: Vec<WidgetInfo>,
}

impl Rig {
    fn new(cols: u16, rows: u16) -> Rig {
        Rig {
            w: Widgets::new(WidgetConfig::default()),
            scene: Scene::new(),
            grid: Grid::new(cols, rows),
            mock: Mock {
                infos: vec![surface(RAW, Rect::new(0, 0, cols, rows))],
                changed: HashMap::new(),
                panel: Vec::new(),
            },
            now: Duration::from_secs(20),
            cursor: None,
            events: Vec::new(),
        }
    }

    fn tick(&mut self) -> Vec<WidgetInfo> {
        let out = self.w.tick(
            self.now,
            &self.grid,
            self.cursor,
            &self.mock,
            &mut self.scene,
        );
        self.scene.tick(self.now, &self.mock);
        self.events.extend(out.iter().cloned());
        out
    }

    /// Let `ms` pass, ticking at every deadline.
    fn run(&mut self, ms: u64) {
        let end = self.now + Duration::from_millis(ms);
        let mut n = 0;
        while let Some(wake) = self.w.next_wake() {
            if wake > end {
                break;
            }
            self.now = wake.max(self.now);
            self.tick();
            n += 1;
            assert!(n < 1000, "the loop spins");
        }
        self.now = end;
    }

    /// The app writes `text` at a screen cell.
    fn write(&mut self, x: u16, y: u16, text: &str) {
        self.grid.put_ascii(x, y, text.as_bytes(), Style::default());
        for i in 0..text.len() as u16 {
            self.mock.changed.insert((x + i, y), self.now);
        }
        self.w.touch();
        self.tick();
    }

    /// The app clears a row.
    fn clear(&mut self, y: u16) {
        self.grid.clear_row(y, &Cell::blank(Style::default()));
        for x in 0..self.grid.cols() {
            self.mock.changed.insert((x, y), self.now);
        }
        self.w.touch();
        self.tick();
    }

    fn declare(&mut self, owner: OwnerId, tag: &str, sizes: &[[u16; 2]]) {
        let decl = Declare {
            widgets: sizes
                .iter()
                .map(|s| VariantDecl {
                    tag: tag.into(),
                    size: *s,
                    ..VariantDecl::default()
                })
                .collect(),
            border: None,
        };
        self.w.declare(owner, decl).unwrap();
    }

    fn show(&mut self, owner: OwnerId, show: Show) -> WidgetId {
        let id = self.w.show(owner, show).unwrap();
        self.tick();
        id
    }

    fn info(&self, id: WidgetId) -> WidgetInfo {
        self.w.info(id).unwrap()
    }

    fn rect(&self, id: WidgetId) -> Option<[u16; 4]> {
        self.info(id).rect
    }

    /// The composed screen as text.
    fn shown(&self) -> Vec<String> {
        self.scene.compose(&self.grid, &self.mock).text()
    }
}

fn text_of(content: &Content) -> Vec<String> {
    content
        .cells
        .as_ref()
        .unwrap()
        .iter()
        .map(|runs| runs.iter().map(|r| r.t.as_str()).collect())
        .collect()
}

fn overlaps(a: [u16; 4], b: [u16; 4]) -> bool {
    Rect::new(a[0], a[1], a[2], a[3]).intersects(&Rect::new(b[0], b[1], b[2], b[3]))
}

/// A screen with text on every cell.
fn full(cols: u16, rows: u16) -> Rig {
    let mut rig = Rig::new(cols, rows);
    for y in 0..rows {
        rig.grid
            .put_ascii(0, y, "x".repeat(cols as usize).as_bytes(), Style::default());
    }
    rig
}
