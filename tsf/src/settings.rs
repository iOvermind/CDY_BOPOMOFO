// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The 一般 settings, kept as DWORDs in `HKCU\Software\CDY_BOPOMOFO`. The settings window
//! writes them; every input method instance reads them when it needs them (a few registry
//! reads per popup), so a change applies right away in every application.

use cdy_bopomofo_engine::engine::SelectionKeys;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{
    RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD,
};

const KEY: PCWSTR = w!("Software\\CDY_BOPOMOFO");

/// 色彩模式.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorMode {
    #[default]
    System,
    Light,
    Dark,
}

/// 輔色: Windows's accent color, or one the user picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    #[default]
    System,
    /// 0xRRGGBB.
    Custom(u32),
}

/// The `AccentColor` DWORD's top byte for a custom color (the rest is its 0xRRGGBB).
const CUSTOM_ACCENT: u32 = 0x0100_0000;

/// `AccentColor`: absent or 0 follows Windows, `0x01RRGGBB` is a custom color.
fn decode_accent(value: Option<u32>) -> Accent {
    match value {
        Some(v) if v & 0xFF00_0000 == CUSTOM_ACCENT => Accent::Custom(v & 0xFF_FFFF),
        _ => Accent::System,
    }
}

fn encode_accent(accent: Accent) -> u32 {
    match accent {
        Accent::System => 0,
        Accent::Custom(rgb) => CUSTOM_ACCENT | (rgb & 0xFF_FFFF),
    }
}

/// `SelectionKeys`: the page size, 9 or 10.
fn decode_selection_keys(value: Option<u32>) -> SelectionKeys {
    match value {
        Some(9) => SelectionKeys::OneToNine,
        Some(10) => SelectionKeys::OneToZero,
        _ => SelectionKeys::default(),
    }
}

fn encode_selection_keys(keys: SelectionKeys) -> u32 {
    keys.page_size() as u32
}

/// The 不透明度 sliders' range, in percent.
pub const OPACITY_RANGE: std::ops::RangeInclusive<u8> = 50..=90;
pub const DEFAULT_OPACITY: u8 = 70;

/// A stored 不透明度; anything outside [`OPACITY_RANGE`] (or missing) is the default.
fn decode_opacity(v: Option<u32>) -> u8 {
    v.and_then(|v| u8::try_from(v).ok())
        .filter(|v| OPACITY_RANGE.contains(v))
        .unwrap_or(DEFAULT_OPACITY)
}

/// 候選字大小: 小 / 中 / 大.
pub const CANDIDATE_SIZES: [f32; 3] = [18.0, 20.0, 24.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub color_mode: ColorMode,
    /// Index into [`CANDIDATE_SIZES`].
    pub candidate_size: usize,
    /// 按 Shift 切換中/英.
    pub shift_toggle: bool,
    pub accent: Accent,
    pub selection_keys: SelectionKeys,
    /// 候選清單不透明度, percent in [`OPACITY_RANGE`]: the 候選清單 and the 中/英 hint.
    pub popup_opacity: u8,
    /// 設定視窗不透明度, percent in [`OPACITY_RANGE`]: the settings and installer windows.
    pub window_opacity: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            color_mode: ColorMode::System,
            candidate_size: 1,
            shift_toggle: true,
            accent: Accent::System,
            selection_keys: SelectionKeys::OneToNine,
            popup_opacity: DEFAULT_OPACITY,
            window_opacity: DEFAULT_OPACITY,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::from_values(read)
    }

    pub fn save(&self) {
        for (name, value) in self.values() {
            write(name, value);
        }
    }

    /// Reads the settings from named DWORDs (`get` gives `None` for a missing one); what is
    /// missing or out of range takes its default.
    pub fn from_values(get: impl Fn(&str) -> Option<u32>) -> Self {
        let d = Self::default();
        Self {
            color_mode: match get("ColorMode") {
                Some(1) => ColorMode::Light,
                Some(2) => ColorMode::Dark,
                _ => ColorMode::System,
            },
            candidate_size: get("CandidateSize")
                .map(|v| v as usize)
                .filter(|v| *v < CANDIDATE_SIZES.len())
                .unwrap_or(d.candidate_size),
            shift_toggle: get("ShiftToggle").map_or(d.shift_toggle, |v| v != 0),
            accent: decode_accent(get("AccentColor")),
            selection_keys: decode_selection_keys(get("SelectionKeys")),
            popup_opacity: decode_opacity(get("PopupOpacity")),
            window_opacity: decode_opacity(get("WindowOpacity")),
        }
    }

    /// The settings as named DWORDs: the registry values, and the lines of an exported file.
    pub fn values(&self) -> [(&'static str, u32); 7] {
        let mode = match self.color_mode {
            ColorMode::System => 0,
            ColorMode::Light => 1,
            ColorMode::Dark => 2,
        };
        [
            ("ColorMode", mode),
            ("CandidateSize", self.candidate_size as u32),
            ("ShiftToggle", u32::from(self.shift_toggle)),
            ("AccentColor", encode_accent(self.accent)),
            ("SelectionKeys", encode_selection_keys(self.selection_keys)),
            ("PopupOpacity", u32::from(self.popup_opacity)),
            ("WindowOpacity", u32::from(self.window_opacity)),
        ]
    }

    pub fn char_size(&self) -> f32 {
        CANDIDATE_SIZES[self.candidate_size.min(CANDIDATE_SIZES.len() - 1)]
    }

    /// Dark mode after applying the 色彩模式 choice to the system's app mode.
    pub fn dark(&self, system_dark: bool) -> bool {
        match self.color_mode {
            ColorMode::System => system_dark,
            ColorMode::Light => false,
            ColorMode::Dark => true,
        }
    }
}

/// Where the settings window was when it last closed: its restored rectangle as
/// `GetWindowPlacement` gives it (pixels), and whether it was maximized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPlace {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub maximized: bool,
}

impl WindowPlace {
    /// `None` unless all of it was saved and the rectangle has room for a window.
    fn decode(v: [Option<u32>; 5]) -> Option<Self> {
        let [l, t, r, b, m] = v;
        let place = Self {
            left: l? as i32,
            top: t? as i32,
            right: r? as i32,
            bottom: b? as i32,
            maximized: m? != 0,
        };
        (place.right - place.left >= 200 && place.bottom - place.top >= 150).then_some(place)
    }

    pub fn load() -> Option<Self> {
        Self::decode([
            read("SettingsLeft"),
            read("SettingsTop"),
            read("SettingsRight"),
            read("SettingsBottom"),
            read("SettingsMaximized"),
        ])
    }

    pub fn save(&self) {
        write("SettingsLeft", self.left as u32);
        write("SettingsTop", self.top as u32);
        write("SettingsRight", self.right as u32);
        write("SettingsBottom", self.bottom as u32);
        write("SettingsMaximized", u32::from(self.maximized));
    }
}

fn read(name: &str) -> Option<u32> {
    let name = crate::com::wide(name);
    let name = PCWSTR(name.as_ptr());
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: `data` and `size` outlive the call and `size` matches `data`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}

fn write(name: &str, value: u32) {
    let name = crate::com::wide(name);
    let name = PCWSTR(name.as_ptr());
    // SAFETY: the key path and value are valid for the call; creates the key if needed.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            KEY,
            name,
            REG_DWORD.0,
            Some(&value as *const u32 as *const _),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if status.is_err() {
        crate::com::error(&format!("cannot save setting: {status:?}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_mode_overrides_the_system() {
        let mut s = Settings::default();
        assert!(s.dark(true));
        assert!(!s.dark(false));
        s.color_mode = ColorMode::Light;
        assert!(!s.dark(true));
        s.color_mode = ColorMode::Dark;
        assert!(s.dark(false));
    }

    #[test]
    fn window_place_needs_every_value_and_a_usable_size() {
        let neg = |v: i32| Some(v as u32);
        let place = WindowPlace::decode([neg(-1800), neg(120), neg(-800), neg(900), Some(1)]);
        assert_eq!(
            place,
            Some(WindowPlace {
                left: -1800,
                top: 120,
                right: -800,
                bottom: 900,
                maximized: true,
            }),
            "a monitor left of the main one has negative coordinates"
        );
        assert_eq!(
            WindowPlace::decode([neg(0), neg(0), neg(800), None, Some(0)]),
            None
        );
        assert_eq!(
            WindowPlace::decode([neg(0), neg(0), neg(100), neg(100), Some(0)]),
            None,
            "too small to use"
        );
    }

    #[test]
    fn settings_round_trip_through_their_values() {
        let s = Settings {
            color_mode: ColorMode::Dark,
            candidate_size: 2,
            shift_toggle: false,
            accent: Accent::Custom(0xC30052),
            selection_keys: SelectionKeys::OneToZero,
            popup_opacity: 55,
            window_opacity: 88,
        };
        let values = s.values();
        let get = |name: &str| values.iter().find(|(n, _)| *n == name).map(|v| v.1);
        assert_eq!(Settings::from_values(get), s);
        assert_eq!(Settings::from_values(|_| None), Settings::default());
    }

    #[test]
    fn opacity_outside_the_range_reads_as_the_default() {
        assert_eq!(decode_opacity(None), DEFAULT_OPACITY);
        assert_eq!(decode_opacity(Some(50)), 50);
        assert_eq!(decode_opacity(Some(90)), 90);
        assert_eq!(decode_opacity(Some(49)), DEFAULT_OPACITY);
        assert_eq!(decode_opacity(Some(91)), DEFAULT_OPACITY);
        assert_eq!(decode_opacity(Some(0x1_0046)), DEFAULT_OPACITY);
    }

    #[test]
    fn accent_round_trips_through_its_dword() {
        for accent in [Accent::System, Accent::Custom(0x0078D7), Accent::Custom(0)] {
            assert_eq!(decode_accent(Some(encode_accent(accent))), accent);
        }
        assert_eq!(encode_accent(Accent::Custom(0xC30052)), 0x01C3_0052);
    }

    #[test]
    fn unknown_accent_dwords_follow_windows() {
        assert_eq!(decode_accent(None), Accent::System);
        assert_eq!(decode_accent(Some(0)), Accent::System);
        assert_eq!(decode_accent(Some(0x00C3_0052)), Accent::System);
        assert_eq!(decode_accent(Some(0xFF00_78D7)), Accent::System);
    }

    #[test]
    fn selection_keys_round_trip_and_default_to_one_to_nine() {
        for keys in [SelectionKeys::OneToNine, SelectionKeys::OneToZero] {
            let dword = encode_selection_keys(keys);
            assert_eq!(decode_selection_keys(Some(dword)), keys);
        }
        assert_eq!(encode_selection_keys(SelectionKeys::OneToZero), 10);
        for bad in [None, Some(0), Some(1), Some(11)] {
            assert_eq!(decode_selection_keys(bad), SelectionKeys::OneToNine);
        }
    }

    #[test]
    fn default_size_is_medium() {
        assert_eq!(Settings::default().char_size(), 20.0);
        let s = Settings {
            candidate_size: 2,
            ..Settings::default()
        };
        assert_eq!(s.char_size(), 24.0);
    }
}
