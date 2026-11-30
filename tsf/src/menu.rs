// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The right-click menu of the taskbar 中/英 indicator.

use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DestroyMenu, DestroyWindow, PostMessageW,
    SetForegroundWindow, TrackPopupMenuEx, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL, WS_EX_TOOLWINDOW,
    WS_POPUP,
};

/// What a menu item does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Chinese,
    English,
    FullWidth,
    HalfWidth,
    Settings,
}

/// One row of the menu; `None` is a separator.
type Item = Option<(Command, &'static str, bool)>;

/// The menu for the current mode: the active choices are checked.
pub fn items(chinese: bool, full_width: bool) -> Vec<Item> {
    vec![
        Some((Command::Chinese, "中文模式", chinese)),
        Some((Command::English, "英文模式", !chinese)),
        None,
        Some((Command::FullWidth, "全形", full_width)),
        Some((Command::HalfWidth, "半形", !full_width)),
        None,
        Some((Command::Settings, "設定…", false)),
    ]
}

fn command_id(index: usize) -> usize {
    index + 1
}

/// The command for an id `TrackPopupMenuEx` returned (0 = dismissed).
pub fn command_for(items: &[Item], id: usize) -> Option<Command> {
    let index = id.checked_sub(1)?;
    items.get(index).copied().flatten().map(|(c, _, _)| c)
}

/// Shows the menu at `pt` (screen coordinates) and returns the chosen command.
pub fn show(items: &[Item], pt: POINT) -> Option<Command> {
    // SAFETY: Win32 calls on a menu and a hidden owner window created and destroyed here.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (i, item) in items.iter().enumerate() {
            let _ = match item {
                None => AppendMenuW(menu, MF_SEPARATOR, 0, None),
                Some((_, label, checked)) => AppendMenuW(
                    menu,
                    MF_STRING | if *checked { MF_CHECKED } else { MF_UNCHECKED },
                    command_id(i),
                    &HSTRING::from(*label),
                ),
            };
        }
        // A menu needs a foreground owner window in this process, or it never closes when
        // the user clicks elsewhere (the documented notification-area pattern).
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            HWND::default(),
            None,
            None,
            None,
        );
        if let Err(e) = &owner {
            crate::com::error(&format!("menu owner window: {e}"));
        }
        let chosen = match owner {
            Ok(owner) => {
                let _ = SetForegroundWindow(owner);
                let id = TrackPopupMenuEx(
                    menu,
                    (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN).0,
                    pt.x,
                    pt.y,
                    owner,
                    None,
                );
                crate::com::debug(&format!(
                    "menu returned {} (last error {:?})",
                    id.0,
                    windows::Win32::Foundation::GetLastError()
                ));
                let _ = PostMessageW(owner, WM_NULL, WPARAM(0), LPARAM(0));
                let _ = DestroyWindow(owner);
                command_for(items, id.0 as usize)
            }
            Err(_) => None,
        };
        let _ = DestroyMenu(menu);
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_modes_are_checked() {
        let checked: Vec<_> = items(true, false)
            .into_iter()
            .flatten()
            .filter(|(_, _, c)| *c)
            .map(|(c, _, _)| c)
            .collect();
        assert_eq!(checked, [Command::Chinese, Command::HalfWidth]);
    }

    #[test]
    fn ids_map_back_to_commands() {
        let menu = items(false, true);
        assert_eq!(command_for(&menu, 0), None, "dismissed");
        assert_eq!(command_for(&menu, 1), Some(Command::Chinese));
        assert_eq!(command_for(&menu, 3), None, "separator");
        assert_eq!(command_for(&menu, 5), Some(Command::HalfWidth));
        assert_eq!(command_for(&menu, 7), Some(Command::Settings));
        assert_eq!(command_for(&menu, 99), None);
    }
}
