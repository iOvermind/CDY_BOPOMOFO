// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! CDY_BOPOMOFO 的 Windows 輸入法 DLL：TSF text service、候選清單、中/英提示、工作列的
//! 中/英指示與設定視窗（`rundll32 cdy_bopomofo.dll,OpenSettings`）。按鍵邏輯全在
//! `cdy-bopomofo-engine`，這裡只把 TSF 的呼叫轉給引擎，再把引擎的狀態套用到文件與畫面上。
//!
//! Install with `regsvr32` (see `install/install.ps1`): [`com`] holds the COM exports.

mod backup;
mod candidate_window;
mod com;
mod credits;
mod dictionary;
mod keyboard;
mod langbar;
mod layout;
mod menu;
mod order;
mod popup;
mod register;
mod service;
mod settings;
mod settings_window;
mod setup_ui;
mod theme;
mod toast;

#[cfg(test)]
mod preview;

use windows::core::GUID;

/// The COM class TSF creates (`HKLM\Software\Classes\CLSID\{…}`).
pub const CLSID_TEXT_SERVICE: GUID = GUID::from_u128(0x60948eee_3fb4_40bd_9bbc_519ec0aafde3);
/// The name Windows shows in its keyboard lists.
pub const DISPLAY_NAME: &str = "注音輸入法 (CDY_BOPOMOFO)";
/// The 中文(台灣) keyboard profile.
pub const GUID_PROFILE: GUID = GUID::from_u128(0xa7fbf93a_1ecb_458b_8648_a7a7e08127e1);
