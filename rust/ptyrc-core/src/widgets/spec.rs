// SPDX-License-Identifier: GPL-3.0-or-later
//! The wire types of widgets: declarations, requests, answers, errors.

use super::*;

pub type WidgetId = u64;

/// Tags a connection declares, at most.
pub const MAX_TAGS: usize = 64;
/// Variants of a tag, at most.
pub const MAX_VARIANTS: usize = 16;
/// Largest inner size of a variant.
pub const MAX_SIZE: [u16; 2] = [200, 60];

/// Largest margin of a widget.
pub const MAX_MARGIN: u16 = 4;

/// Tunables. Times in milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct WidgetConfig {
    /// A cell is open after this long without a visible change.
    pub quiet_ms: u32,
    /// Columns and rows kept between a widget and what is around it.
    pub gap: (u16, u16),
    /// Cells kept between a widget and the edges of its view, when
    /// `widget.show` gives none.
    pub margin: u16,
    /// A widget pressed this long is laid out again.
    pub evict_ms: u32,
    /// A larger variant elsewhere must be found this long before the
    /// widget moves there.
    pub replace_ms: u32,
    /// Least time between two looks.
    pub look_ms: u32,
}

impl Default for WidgetConfig {
    fn default() -> WidgetConfig {
        WidgetConfig {
            quiet_ms: 1000,
            gap: (2, 1),
            margin: 1,
            evict_ms: 300,
            replace_ms: 2000,
            look_ms: 250,
        }
    }
}

/// One variant of a tag, as declared.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariantDecl {
    pub tag: String,
    /// `WxH` when absent; unique in the tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Inner size `[w, h]`.
    pub size: [u16; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Content>,
}

/// `widget.declare`: variants, grouped by tag; `border`: the default of
/// the connection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declare {
    #[serde(default, deserialize_with = "or_default")]
    pub widgets: Vec<VariantDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<Border>,
}

fn default_fill() -> f32 {
    0.5
}

/// A member given as null is absent.
fn or_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

fn or_fill<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    Ok(Option::<f32>::deserialize(d)?.unwrap_or_else(default_fill))
}

/// `widget.show`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Show {
    pub tag: String,
    #[serde(default, deserialize_with = "or_default")]
    pub frame: FrameSel,
    #[serde(default, deserialize_with = "or_default")]
    pub prefer: Prefer,
    #[serde(default = "default_fill", deserialize_with = "or_fill")]
    pub fill: f32,
    /// Cells kept from the edges of the view, `0..=MAX_MARGIN`; absent:
    /// `WidgetConfig::margin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin: Option<u16>,
    /// The tag when absent; `""`: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<Border>,
    /// `back` when absent; `hud` for a modal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<Layer>,
    /// Always shown: over the text when no room takes it.
    #[serde(default, deserialize_with = "or_default")]
    pub modal: bool,
}

impl Show {
    pub fn new(tag: &str) -> Show {
        Show {
            tag: tag.into(),
            frame: FrameSel::default(),
            prefer: Prefer::Any,
            fill: default_fill(),
            margin: None,
            title: None,
            border: None,
            layer: None,
            modal: false,
        }
    }
}

/// `widget.set`: the content of a variant, the title, or both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Set {
    pub id: WidgetId,
    /// Absent: the variant shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Content>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetState {
    Placed,
    Hidden,
    Gone,
}

/// How a widget asks for the keyboard: `loud` waits for an answer,
/// `quiet` does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Asks {
    Loud,
    Quiet,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantInfo {
    pub name: String,
    pub size: [u16; 2],
}

/// A widget, as on the wire. `size`: inner, of the variant shown;
/// `rect`: outer, screen cells; `border`: null for an object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetInfo {
    pub id: WidgetId,
    pub owner: OwnerId,
    pub tag: String,
    pub frame: Option<FrameId>,
    pub state: WidgetState,
    pub variant: Option<String>,
    pub size: Option<[u16; 2]>,
    pub rect: Option<[u16; 4]>,
    pub sprite: Option<SpriteId>,
    pub title: String,
    pub border: Option<String>,
    pub variants: Vec<VariantInfo>,
    pub modal: bool,
    /// A modal put over the text, for want of a room.
    pub over: bool,
    /// It asks for the keyboard.
    pub asks: Option<Asks>,
    /// It has the keyboard.
    pub focused: bool,
}

/// Widget failure; `code` is the wire error code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WidgetError {
    /// No widget of that id for this connection.
    NoWidget(WidgetId),
    NoFrame(String),
    NotUsable(String),
    BadParams(String),
}

impl WidgetError {
    pub fn code(&self) -> &'static str {
        match self {
            WidgetError::NoWidget(_) => "no-sprite",
            WidgetError::NoFrame(_) => "no-frame",
            WidgetError::NotUsable(_) => "not-usable",
            WidgetError::BadParams(_) => "bad-params",
        }
    }
}

impl std::fmt::Display for WidgetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WidgetError::NoWidget(id) => write!(f, "no such widget: {id}"),
            WidgetError::NoFrame(name) => write!(f, "no such frame: {name}"),
            WidgetError::NotUsable(why) | WidgetError::BadParams(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for WidgetError {}

pub(super) fn bad<T>(why: impl Into<String>) -> Result<T, WidgetError> {
    Err(WidgetError::BadParams(why.into()))
}
