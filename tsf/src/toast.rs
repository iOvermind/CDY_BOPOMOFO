// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The short notice next to the caret: 中/英 switches (large) and engine messages such as
//! 全形/半形 or 沒有這個音 (small). Hides itself after 1.1 s, like the demo.

use std::cell::RefCell;

use windows::core::{w, Result, PCWSTR};

use crate::layout::{toast_size, Rect, ScreenRect, BORDER, CORNER_RADIUS};
use crate::popup::{Canvas, Content, Font, Popup};
use crate::theme::Palette;

const SHOW_MS: u32 = 1100;
/// Gap below the caret, or below the candidate list when that is open.
pub const GAP: f32 = 8.0;

/// What the toast says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// 中 / 英: one large character.
    Mode(&'static str),
    /// An engine message (全形, 半形, 沒有這個音…), in the smaller font.
    Message(String),
}

impl Notice {
    fn text(&self) -> &str {
        match self {
            Notice::Mode(s) => s,
            Notice::Message(s) => s,
        }
    }

    fn font(&self) -> Font {
        match self {
            Notice::Mode(_) => Font::Toast,
            Notice::Message(_) => Font::ToastSmall,
        }
    }
}

pub struct ToastContent {
    /// The notice and the window size in DIPs.
    shown: RefCell<Option<(Notice, Rect)>>,
}

impl Content for ToastContent {
    const CLASS: PCWSTR = w!("CDY_BOPOMOFO_Toast");

    fn paint(&self, c: &Canvas) {
        let shown = self.shown.borrow();
        let Some((notice, bounds)) = shown.as_ref() else {
            return;
        };
        c.stroke_round(*bounds, CORNER_RADIUS, BORDER, c.palette.border);
        c.text(notice.text(), *bounds, notice.font(), c.palette.text);
    }
}

pub struct Toast {
    popup: Popup<ToastContent>,
}

impl Toast {
    pub fn new() -> Result<Self> {
        Ok(Self {
            popup: Popup::new(ToastContent {
                shown: RefCell::new(None),
            })?,
        })
    }

    /// Shows `notice` `GAP` below `anchor` (flipped above near the screen bottom).
    pub fn show(&self, notice: Notice, anchor: ScreenRect, palette: Palette) {
        let width = self.popup.graphics().measure(notice.text(), notice.font());
        let (w, h) = toast_size(width);
        *self.popup.content().shown.borrow_mut() = Some((notice, Rect::new(0.0, 0.0, w, h)));
        self.popup.show((w, h), h, anchor, GAP, palette);
        self.popup.hide_after(SHOW_MS);
    }

    pub fn hide(&self) {
        self.popup.hide();
    }

    #[cfg(test)]
    pub fn popup(&self) -> &Popup<ToastContent> {
        &self.popup
    }
}
