// SPDX-License-Identifier: GPL-3.0-or-later
//! What a widget shows, and how it is listed.

use super::*;

impl Widgets {
    pub(super) fn border_of(&self, w: &Widget) -> Framed {
        w.border
            .clone()
            .or_else(|| self.decls.get(&w.owner).and_then(|d| d.border.clone()))
            .unwrap_or_else(|| Framed {
                name: Some("plain".into()),
                spec: BorderSpec::default(),
            })
    }

    /// The border as drawn: the widget's, in the look of one that asks.
    /// Loud: bright cyan, the title bold. Focused: bright cyan, bold,
    /// the title too, a bright white chase. The glyphs are its own.
    pub(super) fn spec_of(&self, w: &Widget) -> BorderSpec {
        let mut spec = self.border_of(w).spec;
        if self.focus == Some(w.id) {
            spec.style = cyan(true);
            spec.title.style = cyan(true);
            spec.chase = Some(ChaseSpec {
                len: 6,
                ms: 50,
                runs: 2,
                style: StyleSpec {
                    fg: Some(ColorSpec(Color::Indexed(15))),
                    bold: true,
                    ..StyleSpec::default()
                },
            });
        } else if matches!(w.asks, Some((Asks::Loud, _))) {
            spec.style = cyan(false);
            spec.title.style.bold = true;
        }
        spec
    }

    pub(super) fn title_of(&self, w: &Widget) -> String {
        w.title.clone().unwrap_or_else(|| w.tag.clone())
    }

    pub(super) fn variants_of(&self, w: &Widget) -> &[Variant] {
        self.decls
            .get(&w.owner)
            .and_then(|d| d.variants(&w.tag))
            .map_or(&[], |v| v.as_slice())
    }

    pub(super) fn info_of(&self, w: &Widget) -> WidgetInfo {
        let variants = self.variants_of(w);
        let place = w.place.filter(|_| !self.hidden.contains(&w.owner));
        let shown = place.and_then(|p| variants.get(p.variant));
        WidgetInfo {
            id: w.id,
            owner: w.owner,
            tag: w.tag.clone(),
            frame: w.frame,
            state: if place.is_some() {
                WidgetState::Placed
            } else {
                WidgetState::Hidden
            },
            variant: shown.map(|v| v.name.clone()),
            size: shown.map(|v| v.size),
            rect: place.and(w.screen),
            sprite: place.and(w.sprite),
            title: self.title_of(w),
            border: self.border_of(w).name,
            variants: variants
                .iter()
                .map(|v| VariantInfo {
                    name: v.name.clone(),
                    size: v.size,
                })
                .collect(),
            modal: w.modal,
            over: place.is_some_and(|p| p.over.is_some()),
            asks: w.asks.map(|(asks, _)| asks),
            focused: self.focus == Some(w.id),
        }
    }

    pub(super) fn gone_info(&self, w: &Widget) -> WidgetInfo {
        WidgetInfo {
            state: WidgetState::Gone,
            variant: None,
            size: None,
            rect: None,
            sprite: None,
            over: false,
            focused: false,
            ..self.info_of(w)
        }
    }

    /// Every widget, oldest first.
    pub fn list(&self) -> Vec<WidgetInfo> {
        self.widgets.iter().map(|w| self.info_of(w)).collect()
    }

    pub fn info(&self, id: WidgetId) -> Option<WidgetInfo> {
        self.widgets
            .iter()
            .find(|w| w.id == id)
            .map(|w| self.info_of(w))
    }

    /// Ids of the widgets of an owner.
    pub fn ids_of(&self, owner: OwnerId) -> Vec<WidgetId> {
        self.widgets
            .iter()
            .filter(|w| w.owner == owner)
            .map(|w| w.id)
            .collect()
    }

    /// Tags an owner declared.
    pub fn tags_of(&self, owner: OwnerId) -> Vec<String> {
        self.decls
            .get(&owner)
            .map(|d| d.tags.iter().map(|(t, _)| t.clone()).collect())
            .unwrap_or_default()
    }

    /// Variant names of a widget's tag.
    pub fn variants_named(&self, id: WidgetId) -> Vec<String> {
        self.widgets
            .iter()
            .find(|w| w.id == id)
            .map(|w| self.variants_of(w).iter().map(|v| v.name.clone()).collect())
            .unwrap_or_default()
    }
}
