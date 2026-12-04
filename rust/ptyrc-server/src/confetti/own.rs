// SPDX-License-Identifier: GPL-3.0-or-later
//! An app sees its own (`plan/store-model.md`, principle 5): for a
//! connection bound to an app that does not hold the whole session,
//! the lists hold its own objects alone, and an id of another's is
//! answered as one that does not exist. A store app, besides: its own
//! band of layers, behind unless it holds `front`; its surface (a
//! draw put on its frame, or nowhere); the limits of the driver.

use super::identity::Who;
use crate::engine::ConnId;
use crate::layer::{Hit, Lx, Start};
use ptyrc_proto::{ErrorCode, RpcError};
use ptyrc_rules::grants::{Degree, Hand, Permission};
use ptyrc_rules::lower;
use ptyrc_rules::surface::Surface;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Frame names resolved by the cursor or the heat: of `shape`.
const OF_SHAPE: [&str; 3] = ["active", "quietest", "idle"];

/// Layers of the top band, `hud` and above: the driver's.
const TOP_BAND: i64 = 100;

/// Lines of the double border, of the driver's pop-up.
const DOUBLE: &str = "╔╗╚╝═║╠╣╦╩╬";

/// A border on the wire that only the driver may show: `alert`; double
/// lines on a background, the look of its pop-up.
fn reserved(border: &Value) -> bool {
    let named = |name: Option<&str>| matches!(name, Some("alert"));
    let Some(object) = border.as_object() else {
        return named(border.as_str());
    };
    let base = object.get("base").and_then(Value::as_str);
    let lines = ["corners", "top", "bottom", "left", "right"];
    let given = lines.iter().filter_map(|m| object.get(*m)?.as_str());
    let double =
        base == Some("double") || given.clone().any(|l| l.chars().any(|c| DOUBLE.contains(c)));
    let filled = |style: Option<&Value>| {
        style.is_some_and(|s| {
            s.get("bg").is_some_and(|b| !b.is_null())
                || s.get("inverse") == Some(&Value::Bool(true))
        })
    };
    let title = object.get("title").and_then(|t| t.get("style"));
    named(base) || (double && (filled(object.get("style")) || filled(title)))
}

/// The limits of a store app, all its connections.
const MAX_SPRITES: usize = 256;
const MAX_WIDGETS: usize = 16;
const MAX_TOPICS: usize = 32;

/// Of a store app: its layer, one band of its own between those of the
/// driver: behind, between `wallpaper` and `back` (-98 to -2); in
/// front, between `front` and `hud` (2 to 98).
fn band(app: u64, front: bool) -> i32 {
    let band = 2 + (app % 97) as i32;
    if front { band } else { -band }
}

/// A layer on the wire asks to be in front of the text.
fn in_front(layer: &Value) -> bool {
    match layer {
        Value::String(name) => matches!(name.as_str(), "front" | "hud"),
        layer => layer.as_i64().is_some_and(|z| z > 0),
    }
}

fn limit(method: &str, what: &str, max: usize) -> RpcError {
    RpcError::new(
        ErrorCode::NotUsable,
        format!("{method}: {max} {what} at most for a store app"),
    )
    .with_hint(format!(
        "the limit of {what} of the driver ({max}): remove one first"
    ))
}

fn absent(id: &Value) -> RpcError {
    RpcError::new(ErrorCode::NoSprite, format!("no such sprite: {id}"))
}

/// What a narrowed connection may see of the table: its app, its
/// connections, its degree.
pub(super) struct Own {
    pub app: u64,
    pub conns: BTreeSet<ConnId>,
    pub degree: Degree,
    pub front: bool,
    pub front_widget: bool,
    pub screen_wide: bool,
    /// A store app (its band, the limits), its surface, the launcher's
    /// options.
    pub start: Start,
}

impl Own {
    /// `Some` when `conn` is bound to an app that does not hold the
    /// whole session.
    pub fn of(who: &Who, conn: ConnId, lx: &Lx) -> Option<Own> {
        let app = who.app(conn)?;
        let (_, held) = lx.identity(app)?;
        held.narrowed().then(|| Own {
            app,
            conns: lx.conns_of(app).into_iter().collect(),
            degree: held.degree(),
            front: held.holds(Permission::Front),
            front_widget: held.holds(Permission::Front) || held.holds(Permission::FrontWidget),
            screen_wide: held.holds(Permission::ScreenWide),
            start: lx.start(app).unwrap_or_default(),
        })
    }

    /// The frame of its surface, when it has one.
    pub fn frame(&self) -> Option<u32> {
        self.start.surface?.frame()
    }

    /// Below `layout`, of `surface = "widget"`: its widgets are told in
    /// their own cells (`lower::own_widget`, `lower::on_widget`).
    fn widget_cells(&self) -> bool {
        self.degree < Degree::Layout && matches!(self.start.surface, Some(Surface::Widget(_)))
    }

    /// The frame a draw of a store app is put on, whatever it named
    /// (`ptyrc_rules::surface::clip`). None: as named.
    fn clip(&self, method: &str, params: &Value) -> Option<u32> {
        let layout = self.degree >= Degree::Layout;
        ptyrc_rules::surface::clip(
            self.start.surface?,
            self.screen_wide,
            layout,
            method,
            params,
        )
    }

    /// The frame it reads below `layout`, that of its draws
    /// (`Surface::read`); `None`: the raw one.
    pub fn read(&self) -> Option<u32> {
        let frame = self.start.surface?.read(self.screen_wide);
        (frame != ptyrc_core::RAW).then_some(frame)
    }

    fn mine(&self, item: &Value) -> bool {
        let owner = item.get("owner").and_then(Value::as_u64);
        owner.is_some_and(|o| self.conns.contains(&ConnId(o)))
    }
}

/// What the layer keeps of the objects of narrowed connections.
#[derive(Default)]
pub(super) struct Objects {
    /// The sprites each put.
    drawn: HashMap<ConnId, HashSet<u64>>,
    /// Told the last `hover` it was offered: told of the leave.
    hovered: HashSet<ConnId>,
}

impl Objects {
    pub fn forget(&mut self, conn: ConnId) {
        self.drawn.remove(&conn);
        self.hovered.remove(&conn);
    }

    /// Before the request: a sprite of another, absent; `draw.clear
    /// {all}`, its own; a frame it may not resolve, the surface.
    pub fn params(&self, own: &Own, method: &str, params: &mut Value) -> Result<(), RpcError> {
        let by_id = matches!(method, "draw.update" | "draw.remove")
            || (method == "draw.ext" && params.get("id").is_some());
        if by_id {
            let id = params.get("id").cloned().unwrap_or(Value::Null);
            let mine = id.as_u64().is_some_and(|id| {
                (own.conns.iter()).any(|c| self.drawn.get(c).is_some_and(|d| d.contains(&id)))
            });
            if !mine && !id.is_null() {
                return Err(absent(&id));
            }
        }
        let Some(object) = params.as_object_mut() else {
            return Ok(());
        };
        if method == "draw.clear" {
            object.remove("all");
        }
        // The composed picture: its own sprites alone.
        if lower::composes_own(method) {
            let owners: Vec<u64> = own.conns.iter().map(|c| c.0).collect();
            object.insert("owners".into(), json!(owners));
        }
        // A store app names no layer: its band; in front with the
        // permission, else behind (the lesser form); `--front`,
        // `--back`: as the user said.
        let start = &own.start;
        if start.store {
            let asked = object.get("layer").filter(|l| !l.is_null()).cloned();
            let front = asked.as_ref().is_some_and(in_front);
            let modal = object.get("modal") == Some(&Value::Bool(true));
            let by_hand = start.front;
            let new = matches!(method, "draw.put")
                || (method == "draw.ext" && !object.contains_key("id"));
            let layer = match method {
                _ if new => Some(by_hand.unwrap_or(front && own.front)),
                "draw.update" | "draw.ext" if asked.is_some() => {
                    Some(by_hand.unwrap_or(front && own.front))
                }
                "widget.show" if by_hand.is_some() => by_hand,
                "widget.show" if asked.is_some() || modal => {
                    Some((front || modal) && own.front_widget)
                }
                // Not raised by the focus above the text.
                "widget.show" if !own.front_widget => Some(false),
                _ => None,
            };
            if let Some(front) = layer {
                object.insert("layer".into(), json!(band(own.app, front)));
            }
            // `--alpha`: the opacity of its sprites, multiplied.
            if let Some(alpha) = start.alpha {
                let asked = object.get("alpha").and_then(Value::as_f64);
                if new || (asked.is_some() && matches!(method, "draw.update" | "draw.ext")) {
                    object.insert("alpha".into(), json!(alpha * asked.unwrap_or(1.0)));
                }
            }
            // `--prefer`: of its widgets, of an anchor placed by the heat.
            if let Some(prefer) = &start.prefer {
                if method == "widget.show" {
                    object.insert("prefer".into(), json!(prefer));
                }
                let auto = (object.get_mut("anchor"))
                    .and_then(|a| a.get_mut("auto"))
                    .and_then(Value::as_object_mut);
                if let Some(auto) = auto {
                    auto.insert("prefer".into(), json!(prefer));
                }
            }
            // `--border`: of its widgets.
            if let Some(border) = &start.border {
                let declared = method == "widget.declare" && object.contains_key("border");
                if method == "widget.show" || declared {
                    object.insert("border".into(), json!(border));
                }
            }
        }
        // The driver's looks: lowered, not refused.
        if let Some(border) = object.get_mut("border").filter(|b| reserved(b)) {
            *border = json!("plain");
        }
        if !start.store
            && matches!(
                method,
                "draw.put" | "draw.ext" | "draw.update" | "widget.show"
            )
        {
            let top =
                |l: &Value| l.as_str() == Some("hud") || l.as_i64().is_some_and(|z| z >= TOP_BAND);
            let modal = object.get("modal") == Some(&Value::Bool(true));
            let layer = object.get("layer").filter(|l| !l.is_null());
            if layer.is_some_and(top) || (method == "widget.show" && modal && layer.is_none()) {
                object.insert("layer".into(), json!(TOP_BAND - 1));
            }
        }
        // Below `layout` one frame, the surface (`read`: its draws');
        // below `shape` no name that the cursor or the heat resolves.
        let member = if method == "frame.at" {
            "name"
        } else {
            "frame"
        };
        if let Some(frame) = object.get_mut(member).filter(|f| !f.is_null()) {
            let of_shape = frame.as_str().is_some_and(|f| OF_SHAPE.contains(&f));
            if own.degree < Degree::Layout || (own.degree < Degree::Shape && of_shape) {
                let read = own.read().filter(|_| own.degree < Degree::Layout);
                *frame = match member {
                    "name" => json!("raw"),
                    _ => json!(read.unwrap_or(0)),
                };
            }
        }
        // Its surface: clipped, never refused, nothing told.
        if start.surface.is_some()
            && let Some(frame) = own.clip(method, &Value::Object(object.clone()))
        {
            object.insert("frame".into(), json!(frame));
        }
        Ok(())
    }

    /// After the request: the lists cut to its own; the sprites it
    /// drew noted. `cut`: its degree, words and hand when its answers
    /// are cut.
    pub fn answer(
        &mut self,
        conn: ConnId,
        own: &Own,
        method: &str,
        answer: &mut Value,
        cut: Option<(Degree, &[String], &Hand)>,
    ) {
        let (member, keep): (&str, &dyn Fn(&Value) -> bool) = match method {
            "draw.list" => ("sprites", &|item| own.mine(item)),
            "widget.list" => ("widgets", &|item| own.mine(item)),
            "app.list" => ("apps", &|a: &Value| a["id"].as_u64() == Some(own.app)),
            "draw.put" | "draw.ext" => {
                if let Some(id) = answer.get("id").and_then(Value::as_u64) {
                    self.drawn.entry(conn).or_default().insert(id);
                }
                return;
            }
            "widget.show" | "widget.ask" => {
                if let Some(info) = answer.get_mut("widget") {
                    told_widget(own, info);
                }
                return;
            }
            _ => return,
        };
        if let Some(Value::Array(items)) = answer.get_mut(member) {
            items.retain(|item| keep(item));
            if method == "widget.list" {
                items.iter_mut().for_each(|item| told_widget(own, item));
            }
            if method == "draw.list" && own.widget_cells() {
                // Its bare sprites alone: its widgets are `widget.list`'s.
                items.retain(|item| item["frame"] == json!(ptyrc_core::NOWHERE));
            }
            if method == "draw.list" {
                let surface = own.start.store.then(|| own.frame().unwrap_or(0));
                for item in items.iter_mut() {
                    lower::landing(item, cut, surface);
                }
            }
        }
    }

    /// A report of the host mouse on a sprite (`mouse`, `hover`), or of
    /// a leave (no `owner`), to `conn` of a narrowed app. `None`: not
    /// narrowed, the driver's rule.
    pub fn hit(
        &mut self,
        who: &Who,
        conn: ConnId,
        topic: &str,
        data: &Value,
        lx: &Lx,
    ) -> Option<Hit> {
        let app = who.app(conn)?;
        let held = lx.identity(app).map(|(_, held)| held);
        if held.is_some_and(|held| !held.narrowed()) {
            return None;
        }
        let also = topic == "hover" && self.hovered.contains(&conn);
        let (hears, takes) = match held {
            None => (false, false),
            Some(held) => pointer_heard(held, &lx.conns_of(app), topic, data),
        };
        let mut bare = data.clone();
        if let Some(object) = bare.as_object_mut() {
            HIT.iter().for_each(|m| drop(object.remove(*m)));
        }
        let told = (hears || also)
            .then(|| match Own::of(who, conn, lx) {
                Some(own) => {
                    let widget = data.get("widget") == Some(&Value::Bool(true));
                    let ours = widget && own.mine(data);
                    pointer_told(&own, &bare, ours, lx)
                }
                None => Some(bare),
            })
            .flatten();
        if topic == "hover" {
            match told.is_some() {
                true => self.hovered.insert(conn),
                false => self.hovered.remove(&conn),
            };
        }
        let takes = told.is_some() && hears && takes;
        Some(Hit { told, takes })
    }
}

/// A `widgets` event to a narrowed app: its own widget alone, `frame` 0
/// below `layout`, as `move` and `frame.get` tell it; of `surface =
/// "widget"`, in its own cells. `None`: not told.
pub(super) fn widget_to(own: &Own, data: &Value) -> Option<Value> {
    own.mine(data).then(|| {
        let mut told = data.clone();
        told_widget(own, &mut told);
        told
    })
}

/// A widget info of its own, as told to it: below `layout`, `frame` 0;
/// of `surface = "widget"`, in its own cells (`lower::own_widget`).
fn told_widget(own: &Own, info: &mut Value) {
    if own.degree < Degree::Layout && !info["frame"].is_null() {
        info["frame"] = json!(0);
    }
    if own.widget_cells() {
        lower::own_widget(info);
    }
}

/// The limits of a store app: sprites, widgets, topics.
pub(super) fn limits(
    conn: ConnId,
    own: &Own,
    method: &str,
    params: &Value,
    lx: &mut Lx,
) -> Result<(), RpcError> {
    if !own.start.store {
        return Ok(());
    }
    match method {
        "draw.put" | "draw.ext" if params.get("id").is_none() => {
            let sprites: usize = own.conns.iter().map(|c| lx.owned(*c).sprites).sum();
            if sprites >= MAX_SPRITES {
                return Err(limit(method, "sprites", MAX_SPRITES));
            }
        }
        "widget.show" => {
            let tag = params.get("tag");
            let widgets = lx.call(conn, "widget.list", json!({}));
            let widgets = widgets.as_ref().ok().and_then(|w| w["widgets"].as_array());
            let mine: Vec<&Value> = (widgets.into_iter().flatten())
                .filter(|w| own.mine(w))
                .collect();
            let again = mine.iter().any(|w| w.get("tag") == tag);
            if !again && mine.len() >= MAX_WIDGETS {
                return Err(limit(method, "widgets", MAX_WIDGETS));
            }
        }
        "subscribe" => {
            let held: usize = own.conns.iter().map(|c| lx.topics_of(*c).len()).sum();
            let have = lx.topics_of(conn);
            let asked = params.get("topics").and_then(Value::as_array);
            let asked = asked.into_iter().flatten().filter_map(Value::as_str);
            let mut new: Vec<&str> = asked.filter(|t| !have.iter().any(|h| h == t)).collect();
            new.sort_unstable();
            new.dedup();
            if held + new.len() > MAX_TOPICS {
                return Err(limit(method, "subscriptions", MAX_TOPICS));
            }
        }
        _ => {}
    }
    Ok(())
}

/// Members of a report on a sprite for the driver alone.
const HIT: [&str; 3] = ["owner", "widget", "layer"];

/// Heard, and taken from the program. On its own widget or its own
/// sprite in front of the text: by default. Else `pointer` (`hover`) or
/// `clicks` (`mouse`) to hear it; `clicks-grab` besides to take it.
fn pointer_heard(
    held: &ptyrc_rules::grants::Grants,
    conns: &[ConnId],
    topic: &str,
    data: &Value,
) -> (bool, bool) {
    let owner = data.get("owner").and_then(Value::as_u64);
    let own = owner.is_some_and(|o| conns.contains(&ConnId(o)));
    let widget = data.get("widget") == Some(&Value::Bool(true));
    let front = (data.get("layer").and_then(Value::as_i64)).is_some_and(|l| l > 0);
    if own && (widget || front) {
        return (true, true);
    }
    let needs = match topic {
        "hover" => Permission::Pointer,
        _ => Permission::Clicks,
    };
    let heard = held.holds(needs);
    (heard, heard && held.holds(Permission::ClicksGrab))
}

/// A report of the pointer to an app, as told to it: below `shape`, in
/// its cells (`lower::unscrolled`; below `layout`, `lower::on_surface`;
/// of `surface = "widget"`, `lower::in_widget`, on its widget or
/// elsewhere). `ours`: the report names a widget of its own. `None`:
/// not told (of `surface = "widget"`, no widget placed).
fn pointer_told(own: &Own, data: &Value, ours: bool, lx: &Lx) -> Option<Value> {
    if own.degree >= Degree::Shape {
        return Some(data.clone());
    }
    let mut told = data.clone();
    if own.widget_cells() {
        let placed: Vec<(u64, [i64; 2])> = (lx.placed_widgets().into_iter())
            .filter(|(owner, ..)| own.conns.contains(&ConnId(*owner)))
            .map(|(_, sprite, corner)| (sprite, corner))
            .collect();
        return lower::in_widget(&mut told, ours, &placed).then_some(told);
    }
    let origin = |f: u64| Some(lx.view_of(u32::try_from(f).ok()?)?.1);
    lower::unscrolled(&mut told, &origin);
    if own.degree < Degree::Layout {
        let view = own.read().and_then(|frame| lx.view_of(frame));
        lower::on_surface(&mut told, view.map_or([0, 0], |(at, _)| at));
    }
    Some(told)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_band_of_its_own_between_the_drivers() {
        assert_eq!((band(1, false), band(1, true)), (-3, 3));
        for app in [0, 95, 96, 97, 1000] {
            assert!((-98..=-2).contains(&band(app, false)));
            assert!((2..=98).contains(&band(app, true)));
        }
        assert!(in_front(&json!("hud")) && in_front(&json!(5)));
        assert!(!in_front(&json!("back")) && !in_front(&json!(-5)) && !in_front(&json!("x")));
    }

    #[test]
    fn where_an_anchor_landed_is_told_at_its_degree() {
        let nowhere = ptyrc_core::NOWHERE;
        let sprite = |anchor: Value| {
            json!({"anchor": anchor, "screen": [3, 4], "visible": true, "covered": 0.5,
                   "frame": nowhere})
        };
        let hand = Hand {
            words: vec!["Rose".into()],
            ..Default::default()
        };
        let words = ["fish".to_string()];
        let told = |anchor: Value, degree: Degree| {
            let mut item = sprite(anchor);
            lower::landing(&mut item, Some((degree, &words, &hand)), Some(5));
            (item["screen"] != Value::Null, item["frame"].clone())
        };
        let text = |t: &str| json!({"text": t});
        assert_eq!(told(text("fish"), Degree::Shape), (false, json!(5)));
        assert_eq!(told(text("fish"), Degree::Words), (true, json!(5)));
        assert!(!told(text("cat"), Degree::Words).0);
        assert!(told(text("cat"), Degree::Text).0);
        assert!(!told(json!({"text": "fish", "regex": true}), Degree::Words).0);
        assert!(told(text("rose"), Degree::Shape).0);
        let cursor = json!({"cursor": {"dx": 1}});
        assert_eq!(told(cursor.clone(), Degree::None), (false, json!(0)));
        assert!(told(cursor, Degree::Shape).0);
        assert!(!told(json!({"auto": {}}), Degree::Layout).0);
        assert_eq!(told(json!({"at": [1, 1]}), Degree::None), (true, json!(0)));
        // The whole screen held: all told; `NOWHERE` is still its frame.
        let mut item = sprite(text("cat"));
        lower::landing(&mut item, None, Some(5));
        assert_eq!(
            (item["visible"].clone(), item["frame"].clone()),
            (json!(true), json!(5))
        );
    }

    #[test]
    fn the_drivers_looks_are_reserved() {
        assert!(reserved(&json!("alert")) && reserved(&json!({"base": "alert"})));
        let blue = json!({"bg": 4, "fg": 15, "bold": true});
        assert!(reserved(&json!({"base": "double", "style": blue})));
        assert!(reserved(
            &json!({"corners": "╔╗╚╝", "style": {"inverse": true}})
        ));
        assert!(reserved(&json!({"top": "═", "title": {"style": blue}})));
        assert!(!reserved(&json!("double")) && !reserved(&json!("plain")));
        assert!(!reserved(&json!({"base": "double", "style": {"fg": 4}})));
        assert!(!reserved(&json!({"base": "heavy", "style": blue})));
    }
}
