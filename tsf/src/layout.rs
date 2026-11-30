// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! Geometry of the popups, in DIPs (1/96 inch), without any drawing: the candidate
//! list (Win11 微軟注音 layout from the demo page's `.cand` CSS), hit-testing, and where a
//! popup goes next to the caret.

use cdy_bopomofo_engine::engine::Ui;

/// What the candidate window shows: one page of the engine's menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CandidateView {
    pub items: Vec<String>,
    pub cursor: usize,
    pub page: usize,
    pub page_count: usize,
}

impl CandidateView {
    pub fn from_ui(ui: &Ui) -> Option<Self> {
        ui.show_candidates.then(|| Self {
            items: ui.candidates.clone(),
            cursor: ui.candidate_cursor,
            page: ui.page,
            page_count: ui.page_count,
        })
    }

    /// The footer ("1 / 4" and the page chevrons) only appears when there is more than one page.
    pub fn paged(&self) -> bool {
        self.page_count > 1
    }

    pub fn page_label(&self) -> String {
        format!("{} / {}", self.page + 1, self.page_count)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub fn new(left: f32, top: f32, width: f32, height: f32) -> Self {
        Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn center_y(&self) -> f32 {
        (self.top + self.bottom) / 2.0
    }
}

/// `.cand`: 1px border + 4px padding, 8px corner radius, at least 132px wide.
pub const BORDER: f32 = 1.0;
pub const PADDING: f32 = 4.0;
pub const CORNER_RADIUS: f32 = 8.0;
const MIN_WIDTH: f32 = 132.0;
/// `.cand` grid gap between rows (and before the footer).
const ROW_GAP: f32 = 2.0;
/// `.cand-row`: `min-height: calc(var(--cand-size) + 16px)`, padding 0 12px 0 10px,
/// columns `22px 1fr` with a 4px gap.
pub const CHAR_SIZE: f32 = 20.0;
const ROW_PAD_LEFT: f32 = 10.0;
const ROW_PAD_RIGHT: f32 = 12.0;
const NUMBER_COLUMN: f32 = 22.0;
const COLUMN_GAP: f32 = 4.0;
pub const ROW_RADIUS: f32 = 4.0;
/// `.cand-row.sel::before`: the 3x16 accent pill on the left edge.
pub const PILL_WIDTH: f32 = 3.0;
pub const PILL_HEIGHT: f32 = 16.0;
/// `.cand-foot`: margin-top 2px, 1px top divider, padding 4px 4px 2px 10px;
/// `.icon-btn`: 26x24 with 2px between the two buttons.
const FOOTER_MARGIN: f32 = 2.0;
const FOOTER_PAD_TOP: f32 = 4.0;
const FOOTER_PAD_RIGHT: f32 = 4.0;
const FOOTER_PAD_BOTTOM: f32 = 2.0;
const FOOTER_PAD_LEFT: f32 = 10.0;
const BUTTON_WIDTH: f32 = 26.0;
const BUTTON_HEIGHT: f32 = 24.0;
const BUTTON_GAP: f32 = 2.0;

/// One candidate row: the whole clickable row, the number column and the text column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub rect: Rect,
    pub number: Rect,
    pub text: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footer {
    /// y of the 1px divider line's top edge.
    pub divider_y: f32,
    pub label: Rect,
    pub prev: Rect,
    pub next: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CandidateLayout {
    pub width: f32,
    pub height: f32,
    pub rows: Vec<Row>,
    pub footer: Option<Footer>,
}

/// What a point in the candidate window is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Row(usize),
    PrevPage,
    NextPage,
}

/// Lays out `rows` candidates of `char_size` DIPs whose widest text measures `text_width`,
/// with a footer if `paged`.
pub fn candidate_layout(
    rows: usize,
    text_width: f32,
    paged: bool,
    char_size: f32,
) -> CandidateLayout {
    let row_height = char_size + 16.0;
    let inset = BORDER + PADDING;
    let row_width = ROW_PAD_LEFT + NUMBER_COLUMN + COLUMN_GAP + text_width.ceil() + ROW_PAD_RIGHT;
    let width = (row_width + 2.0 * inset).max(MIN_WIDTH);
    let inner = width - 2.0 * inset;
    let rows: Vec<Row> = (0..rows)
        .map(|i| {
            let rect = Rect::new(
                inset,
                inset + i as f32 * (row_height + ROW_GAP),
                inner,
                row_height,
            );
            let number = Rect::new(
                rect.left + ROW_PAD_LEFT,
                rect.top,
                NUMBER_COLUMN,
                row_height,
            );
            let text_left = number.right + COLUMN_GAP;
            let text = Rect {
                left: text_left,
                top: rect.top,
                right: rect.right - ROW_PAD_RIGHT,
                bottom: rect.bottom,
            };
            Row { rect, number, text }
        })
        .collect();
    let mut bottom = rows.last().map_or(inset, |r| r.rect.bottom);
    let footer = paged.then(|| {
        let divider_y = bottom + ROW_GAP + FOOTER_MARGIN;
        let top = divider_y + 1.0 + FOOTER_PAD_TOP;
        let next = Rect::new(
            width - inset - FOOTER_PAD_RIGHT - BUTTON_WIDTH,
            top,
            BUTTON_WIDTH,
            BUTTON_HEIGHT,
        );
        let prev = Rect::new(
            next.left - BUTTON_GAP - BUTTON_WIDTH,
            top,
            BUTTON_WIDTH,
            BUTTON_HEIGHT,
        );
        let label = Rect {
            left: inset + FOOTER_PAD_LEFT,
            top,
            right: prev.left,
            bottom: top + BUTTON_HEIGHT,
        };
        bottom = top + BUTTON_HEIGHT + FOOTER_PAD_BOTTOM;
        Footer {
            divider_y,
            label,
            prev,
            next,
        }
    });
    CandidateLayout {
        width,
        height: bottom + inset,
        rows,
        footer,
    }
}

impl CandidateLayout {
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(i) = self.rows.iter().position(|r| r.rect.contains(x, y)) {
            return Some(Hit::Row(i));
        }
        let footer = self.footer.as_ref()?;
        if footer.prev.contains(x, y) {
            Some(Hit::PrevPage)
        } else if footer.next.contains(x, y) {
            Some(Hit::NextPage)
        } else {
            None
        }
    }
}

/// `.toast`: 44px tall, at least 44px wide, 12px side padding.
pub fn toast_size(text_width: f32) -> (f32, f32) {
    ((text_width.ceil() + 24.0).max(44.0), 44.0)
}

/// A rectangle in physical screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    pub fn union(&self, other: &ScreenRect) -> ScreenRect {
        ScreenRect {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// Top-left corner for a `width`x`height` popup next to `anchor` (the composition or caret):
/// `gap` below it, or above it when `room` (at least `height`) would cross the bottom of the
/// `work` area, then kept inside `work`. Deciding by `room` keeps a popup on one side while
/// its height changes, such as the 候選清單 on a short last page.
pub fn place(
    anchor: ScreenRect,
    width: i32,
    height: i32,
    room: i32,
    gap: i32,
    work: ScreenRect,
) -> (i32, i32) {
    let mut y = anchor.bottom + gap;
    if y + room.max(height) > work.bottom {
        y = anchor.top - gap - height;
    }
    let y = y.min(work.bottom - height).max(work.top);
    let x = anchor.left.min(work.right - width).max(work.left);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(items: usize, page_count: usize) -> CandidateView {
        CandidateView {
            items: (0..items).map(|i| i.to_string()).collect(),
            cursor: 0,
            page: 0,
            page_count,
        }
    }

    #[test]
    fn view_follows_engine_ui() {
        assert_eq!(CandidateView::from_ui(&Ui::default()), None);
        let ui = Ui {
            composition: "ㄊㄞˊ".into(),
            show_candidates: true,
            candidates: vec!["台".into(), "抬".into()],
            candidate_cursor: 1,
            page: 1,
            page_count: 4,
        };
        let v = CandidateView::from_ui(&ui).unwrap();
        assert_eq!(v.cursor, 1);
        assert_eq!(v.page_label(), "2 / 4");
        assert!(v.paged());
        assert!(!view(3, 1).paged());
    }

    #[test]
    fn nine_rows_without_footer() {
        let l = candidate_layout(9, 20.0, false, CHAR_SIZE);
        assert_eq!(l.width, 132.0);
        // 1 + 4 + 9 rows of 36 + 8 gaps of 2 + 4 + 1
        assert_eq!(l.height, 1.0 + 4.0 + 9.0 * 36.0 + 8.0 * 2.0 + 4.0 + 1.0);
        assert_eq!(l.rows[0].rect, Rect::new(5.0, 5.0, 122.0, 36.0));
        assert_eq!(l.rows[1].rect.top, 43.0);
        assert_eq!(l.rows[0].number.left, 15.0);
        assert_eq!(l.rows[0].text.left, 41.0);
        assert!(l.footer.is_none());
    }

    #[test]
    fn wide_text_grows_the_window() {
        let l = candidate_layout(2, 80.4, false, CHAR_SIZE);
        assert_eq!(l.width, 5.0 + 10.0 + 22.0 + 4.0 + 81.0 + 12.0 + 5.0);
        assert_eq!(l.rows[1].text.right, l.width - 5.0 - 12.0);
    }

    #[test]
    fn footer_sits_under_the_rows_with_chevrons_on_the_right() {
        let l = candidate_layout(3, 20.0, true, CHAR_SIZE);
        let f = l.footer.unwrap();
        let last = l.rows[2].rect.bottom;
        assert_eq!(f.divider_y, last + 4.0);
        assert_eq!(f.next.right, l.width - 5.0 - 4.0);
        assert_eq!(f.prev.right, f.next.left - 2.0);
        assert_eq!(f.label.left, 15.0);
        assert_eq!(l.height, f.next.bottom + 2.0 + 5.0);
    }

    #[test]
    fn hit_testing() {
        let l = candidate_layout(3, 20.0, true, CHAR_SIZE);
        let f = l.footer.unwrap();
        assert_eq!(l.hit(20.0, 10.0), Some(Hit::Row(0)));
        assert_eq!(l.hit(100.0, l.rows[2].rect.center_y()), Some(Hit::Row(2)));
        // the 2px gap between rows and the border are not rows
        assert_eq!(l.hit(20.0, 42.0), None);
        assert_eq!(l.hit(1.0, 10.0), None);
        assert_eq!(
            l.hit(f.prev.left + 1.0, f.prev.top + 1.0),
            Some(Hit::PrevPage)
        );
        assert_eq!(
            l.hit(f.next.right - 1.0, f.next.bottom - 1.0),
            Some(Hit::NextPage)
        );
        assert_eq!(l.hit(f.label.left + 1.0, f.label.top + 1.0), None);
    }

    #[test]
    fn toast_is_at_least_square() {
        assert_eq!(toast_size(20.0), (44.0, 44.0));
        assert_eq!(toast_size(40.2), (65.0, 44.0));
    }

    const WORK: ScreenRect = ScreenRect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };

    fn at(left: i32, top: i32, bottom: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right: left + 30,
            bottom,
        }
    }

    #[test]
    fn placed_below_the_caret() {
        assert_eq!(place(at(100, 200, 220), 132, 300, 300, 6, WORK), (100, 226));
    }

    #[test]
    fn flipped_above_near_the_bottom() {
        assert_eq!(place(at(100, 900, 920), 132, 300, 300, 6, WORK), (100, 594));
    }

    #[test]
    fn clamped_into_the_work_area() {
        assert_eq!(
            place(at(1900, 200, 220), 132, 300, 300, 6, WORK),
            (1788, 226)
        );
        assert_eq!(place(at(-50, 200, 220), 132, 300, 300, 6, WORK), (0, 226));
        // too tall for either side: stays inside, top first
        assert_eq!(place(at(100, 500, 520), 132, 1100, 1100, 6, WORK), (100, 0));
    }

    #[test]
    fn a_short_list_stays_on_the_side_a_full_page_needs() {
        // a full page (300) does not fit below the caret at 820, so it goes above...
        assert_eq!(place(at(100, 800, 820), 132, 300, 300, 6, WORK), (100, 494));
        // ...and a 2-row list goes above too, its bottom edge at the same place
        assert_eq!(place(at(100, 800, 820), 132, 100, 300, 6, WORK), (100, 694));
        // with room below, both go below
        assert_eq!(place(at(100, 200, 220), 132, 100, 300, 6, WORK), (100, 226));
    }

    #[test]
    fn union_covers_both() {
        let a = at(100, 200, 220);
        let b = ScreenRect {
            left: 90,
            top: 226,
            right: 222,
            bottom: 526,
        };
        assert_eq!(
            a.union(&b),
            ScreenRect {
                left: 90,
                top: 200,
                right: 222,
                bottom: 526
            }
        );
    }
}
