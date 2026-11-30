// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The 一般 settings, kept as DWORDs in `HKCU\Software\CDY_BOPOMOFO`. The settings window
//! writes them; every input method instance reads them when it needs them (a few registry
//! reads per popup), so a change applies right away in every application.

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

/// 候選字大小: 小 / 中 / 大.
pub const CANDIDATE_SIZES: [f32; 3] = [18.0, 20.0, 24.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub color_mode: ColorMode,
    /// Index into [`CANDIDATE_SIZES`].
    pub candidate_size: usize,
    /// 按 Shift 切換中/英.
    pub shift_toggle: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            color_mode: ColorMode::System,
            candidate_size: 1,
            shift_toggle: true,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let d = Self::default();
        Self {
            color_mode: match read(w!("ColorMode")) {
                Some(1) => ColorMode::Light,
                Some(2) => ColorMode::Dark,
                _ => ColorMode::System,
            },
            candidate_size: read(w!("CandidateSize"))
                .map(|v| v as usize)
                .filter(|v| *v < CANDIDATE_SIZES.len())
                .unwrap_or(d.candidate_size),
            shift_toggle: read(w!("ShiftToggle")).map_or(d.shift_toggle, |v| v != 0),
        }
    }

    pub fn save(&self) {
        let mode = match self.color_mode {
            ColorMode::System => 0,
            ColorMode::Light => 1,
            ColorMode::Dark => 2,
        };
        write(w!("ColorMode"), mode);
        write(w!("CandidateSize"), self.candidate_size as u32);
        write(w!("ShiftToggle"), u32::from(self.shift_toggle));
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

fn read(name: PCWSTR) -> Option<u32> {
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

fn write(name: PCWSTR, value: u32) {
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
        crate::com::log(&format!("cannot save setting: {status:?}"));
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
    fn default_size_is_medium() {
        assert_eq!(Settings::default().char_size(), 20.0);
        let s = Settings {
            candidate_size: 2,
            ..Settings::default()
        };
        assert_eq!(s.char_size(), 24.0);
    }
}
