// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The candidate list: Windows 11 微軟注音 layout, a vertical list of "number + text" rows,
//! the selected row filled with the accent and marked with a pill, and a "1 / 4" footer
//! with page chevrons. Geometry comes from [`crate::layout`].

use std::cell::{Cell, RefCell};

use windows::core::{w, Result, PCWSTR};

use crate::layout::{
    candidate_layout, CandidateLayout, CandidateView, Hit, Rect, ScreenRect, BORDER, CORNER_RADIUS,
    PADDING, PILL_HEIGHT, PILL_WIDTH, ROW_RADIUS,
};
use crate::popup::{Canvas, Content, Font, Popup};
use crate::theme::Palette;

/// Gap between the composition and the list (`place(candEl, 6)` in the demo).
const GAP: f32 = 6.0;

struct Shown {
    view: CandidateView,
    layout: CandidateLayout,
}

pub struct Candidates {
    shown: RefCell<Option<Shown>>,
    hover: Cell<Option<Hit>>,
    on_pick: Box<dyn Fn(Hit)>,
}

impl Content for Candidates {
    const CLASS: PCWSTR = w!("CDY_BOPOMOFO_Candidates");

    fn paint(&self, c: &Canvas) {
        let shown = self.shown.borrow();
        let Some(Shown { view, layout }) = shown.as_ref() else {
            return;
        };
        let p = &c.palette;
        let hover = self.hover.get();
        c.stroke_round(
            Rect::new(0.0, 0.0, layout.width, layout.height),
            CORNER_RADIUS,
            BORDER,
            p.border,
        );
        for (i, (row, text)) in layout.rows.iter().zip(&view.items).enumerate() {
            if i == view.cursor {
                c.fill_round(row.rect, ROW_RADIUS, p.selected);
                let pill = Rect::new(
                    row.rect.left,
                    row.rect.center_y() - PILL_HEIGHT / 2.0,
                    PILL_WIDTH,
                    PILL_HEIGHT,
                );
                c.fill_round(pill, PILL_WIDTH / 2.0, p.pill);
            } else if hover == Some(Hit::Row(i)) {
                c.fill_round(row.rect, ROW_RADIUS, p.hover);
            }
            // 選字鍵 1–0 labels the tenth row 0.
            c.text(
                &((i + 1) % 10).to_string(),
                row.number,
                Font::Small,
                p.text_secondary,
            );
            c.text(text, row.text, Font::Candidate, p.text);
        }
        if let Some(f) = &layout.footer {
            let inset = BORDER + PADDING;
            c.fill_rect(
                Rect::new(inset, f.divider_y, layout.width - 2.0 * inset, 1.0),
                p.divider,
            );
            c.text(&view.page_label(), f.label, Font::Small, p.text_secondary);
            for (button, hit, up) in [
                (f.prev, Hit::PrevPage, true),
                (f.next, Hit::NextPage, false),
            ] {
                let hovered = hover == Some(hit);
                if hovered {
                    c.fill_round(button, ROW_RADIUS, p.hover);
                }
                // The demo's 12x12 chevron icons, centered in the 26x24 button.
                let (x, y) = (button.left + 7.0, button.top + 6.0);
                let (tip, ends) = if up { (4.0, 7.5) } else { (8.0, 4.5) };
                c.polyline(
                    &[(x + 2.5, y + ends), (x + 6.0, y + tip), (x + 9.5, y + ends)],
                    1.3,
                    if hovered { p.text } else { p.text_secondary },
                );
            }
        }
    }

    fn hover(&self, at: Option<(f32, f32)>) -> bool {
        let hit = at.and_then(|(x, y)| {
            self.shown
                .borrow()
                .as_ref()
                .and_then(|s| s.layout.hit(x, y))
        });
        self.hover.replace(hit) != hit
    }

    fn click(&self, x: f32, y: f32) {
        let hit = self
            .shown
            .borrow()
            .as_ref()
            .and_then(|s| s.layout.hit(x, y));
        if let Some(hit) = hit {
            (self.on_pick)(hit);
        }
    }
}

pub struct CandidateWindow {
    popup: Popup<Candidates>,
}

impl CandidateWindow {
    /// `on_pick` runs when a row or a page chevron is clicked.
    pub fn new(on_pick: impl Fn(Hit) + 'static) -> Result<Self> {
        Ok(Self {
            popup: Popup::new(Candidates {
                shown: RefCell::new(None),
                hover: Cell::new(None),
                on_pick: Box::new(on_pick),
            })?,
        })
    }

    pub fn show(&self, view: CandidateView, anchor: ScreenRect, palette: Palette, char_size: f32) {
        let gfx = self.popup.graphics();
        gfx.set_candidate_size(char_size);
        let widest = view
            .items
            .iter()
            .map(|s| gfx.measure(s, Font::Candidate))
            .fold(0.0, f32::max);
        let layout = candidate_layout(view.items.len(), widest, view.paged(), char_size);
        let size = (layout.width, layout.height);
        // A full page's height picks the side, so a short page does not jump below the caret.
        let page = crate::settings::Settings::load().selection_keys.page_size();
        let room = candidate_layout(page.max(view.items.len()), widest, true, char_size).height;
        let content = self.popup.content();
        *content.shown.borrow_mut() = Some(Shown { view, layout });
        content.hover.set(None);
        self.popup.show(size, room, anchor, GAP, palette);
    }

    pub fn hide(&self) {
        self.popup.hide();
    }

    pub fn rect(&self) -> Option<ScreenRect> {
        self.popup.rect()
    }

    #[cfg(test)]
    pub fn popup(&self) -> &Popup<Candidates> {
        &self.popup
    }
}
