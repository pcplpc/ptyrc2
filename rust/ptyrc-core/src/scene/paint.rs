// SPDX-License-Identifier: GPL-3.0-or-later
//! Glyphs painted on a grid: backdrops, alpha, tints.

use super::*;

/// The app left the background of this cell to whoever is behind: the
/// default colour, not inverse.
pub(super) fn is_open(app: &Cell) -> bool {
    app.style.bg == Color::Default && !app.style.attrs.contains(Attrs::INVERSE)
}

/// Style of a glyph drawn on a cell of style `below`, whose colours it
/// inherits where it sets none.
pub(super) fn on_backdrop(
    below: Style,
    fg: Option<Color>,
    bg: Option<Color>,
    attrs: Attrs,
) -> Style {
    if bg.is_none() && below.attrs.contains(Attrs::INVERSE) {
        // The background seen is the foreground of the cell below: stay
        // inverse, colours swapped.
        let mut attrs = attrs;
        attrs.insert(Attrs::INVERSE);
        Style {
            fg: below.fg,
            bg: fg.unwrap_or(below.bg),
            attrs,
            ..Style::default()
        }
    } else {
        Style {
            fg: fg.unwrap_or(below.fg),
            bg: bg.unwrap_or(below.bg),
            attrs,
            ..Style::default()
        }
    }
}

/// A wide glyph without a colour of its own takes the background below
/// it, and has one style: on two backdrops it is not drawn, by halves
/// neither.
fn splits(out: &Grid, x: u16, y: u16, glyph: &raster::Glyph) -> bool {
    glyph.cell.width == 2
        && glyph.bg.is_none()
        && x + 1 < out.cols()
        && out.cell(x, y).backdrop() != out.cell(x + 1, y).backdrop()
}

/// A front layer: over whatever is there.
pub(super) fn paint(out: &mut Grid, x: u16, y: u16, glyph: &raster::Glyph, tint_only: bool) {
    if tint_only {
        // A wide glyph below has one style: tinted from its head.
        for x in x..x + glyph.cell.width as u16 {
            match out.cell(x, y).width {
                0 => {}
                2 if x + 1 < out.cols() => {
                    tint(&mut out.cell_mut(x, y).style, glyph);
                    tint(&mut out.cell_mut(x + 1, y).style, glyph);
                }
                _ => tint(&mut out.cell_mut(x, y).style, glyph),
            }
        }
        return;
    }
    if splits(out, x, y, glyph) {
        return;
    }
    let style = on_backdrop(out.cell(x, y).style, glyph.fg, glyph.bg, glyph.attrs);
    out.put(
        x,
        y,
        Cell {
            text: glyph.cell.text.clone(),
            width: glyph.cell.width,
            style,
        },
    );
}

/// The colour `fg` at opacity `alpha` on the background `bg`.
pub(super) fn faded(bg: Color, fg: Color, alpha: f32, host: &HostColors) -> Color {
    let [r, g, b] = palette::mix(palette::rgb(bg, host.bg), palette::rgb(fg, host.fg), alpha);
    Color::Rgb(r, g, b)
}

/// `style` with the colours it shows as RGB, not inverse.
fn flat(style: Style, host: &HostColors) -> (Rgb, Rgb) {
    let fg = palette::rgb(style.fg, host.fg);
    let bg = palette::rgb(style.bg, host.bg);
    if style.attrs.contains(Attrs::INVERSE) {
        (bg, fg)
    } else {
        (fg, bg)
    }
}

/// A front layer with an `alpha` under 1: its colours are mixed with the
/// colours below.
///
/// - A glyph replaces the glyph below; its `fg` is mixed with the
///   background it stands on, its `bg` with the background below.
/// - A blank with a `bg` is glass: the glyph below stays, both its
///   colours mixed with the `bg`.
/// - A tint mixes `fg` with the foreground below, `bg` with the
///   background below.
/// - Glass and a tint over a wide glyph: over its head, both halves
///   are mixed; over its other half alone, none.
pub(super) fn paint_alpha(
    out: &mut Grid,
    x: u16,
    y: u16,
    glyph: &raster::Glyph,
    tint_only: bool,
    alpha: f32,
    host: &HostColors,
) {
    let color = |[r, g, b]: Rgb| Color::Rgb(r, g, b);
    // Mix the colours of the cell `(x, y)` with `fg` and `bg`. A wide
    // glyph below has one style: veiled from its head.
    let mut veil = |x: u16, fg: Option<Rgb>, bg: Option<Rgb>, attrs: Attrs| {
        let width = out.cell(x, y).width;
        if width == 0 {
            return;
        }
        let style = &mut out.cell_mut(x, y).style;
        let (below_fg, below_bg) = flat(*style, host);
        if style.attrs.contains(Attrs::INVERSE) {
            style.attrs.remove(Attrs::INVERSE);
            style.fg = color(below_fg);
            style.bg = color(below_bg);
        }
        if let Some(fg) = fg {
            style.fg = color(palette::mix(below_fg, fg, alpha));
        }
        if let Some(bg) = bg {
            style.bg = color(palette::mix(below_bg, bg, alpha));
        }
        style.attrs.insert(attrs.0);
        let style = *style;
        if width == 2 && x + 1 < out.cols() {
            out.cell_mut(x + 1, y).style = style;
        }
    };
    let fg = glyph.fg.map(|c| palette::rgb(c, host.fg));
    let bg = glyph.bg.map(|c| palette::rgb(c, host.bg));
    if tint_only {
        for x in x..x + glyph.cell.width as u16 {
            veil(x, fg, bg, glyph.attrs);
        }
        return;
    }
    if glyph.cell.is_blank() {
        match bg {
            Some(bg) => veil(x, Some(bg), Some(bg), Attrs::default()),
            None => paint(out, x, y, glyph, false),
        }
        return;
    }
    if splits(out, x, y, glyph) {
        return;
    }
    let below = out.cell(x, y).style;
    let (below_fg, below_bg) = flat(below, host);
    let ground = bg.map_or(below_bg, |bg| palette::mix(below_bg, bg, alpha));
    // Colours unchanged stay as the app wrote them.
    let keep = !below.attrs.contains(Attrs::INVERSE);
    let style = Style {
        fg: match fg {
            Some(fg) => color(palette::mix(ground, fg, alpha)),
            None if keep => below.fg,
            None => color(below_fg),
        },
        bg: match bg {
            None if keep => below.bg,
            _ => color(ground),
        },
        attrs: glyph.attrs,
        ..Style::default()
    };
    out.put(
        x,
        y,
        Cell {
            text: glyph.cell.text.clone(),
            width: glyph.cell.width,
            style,
        },
    );
}

fn tint(style: &mut Style, glyph: &raster::Glyph) {
    if let Some(fg) = glyph.fg {
        style.fg = fg;
    }
    if let Some(bg) = glyph.bg {
        style.bg = bg;
    }
    style.attrs.insert(glyph.attrs.0);
}
