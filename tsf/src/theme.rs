// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! Popup colors: the 輔色 (the user's pick, else the Windows accent color) and light/dark
//! mode, mixed the way the demo page's CSS does it (`color-mix(in oklab, …)`).

use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

use crate::settings::{Accent, Settings};

/// A straight-alpha sRGB color, components in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 1.0)
    }

    pub const fn new(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// The `AccentColor` registry DWORD is 0xAABBGGRR.
    pub fn from_abgr(v: u32) -> Self {
        Self::rgb(v as u8, (v >> 8) as u8, (v >> 16) as u8)
    }

    /// From 0xRRGGBB.
    pub fn from_rgb24(v: u32) -> Self {
        Self::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// To 0xRRGGBB.
    pub fn to_rgb24(self) -> u32 {
        let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u32;
        (q(self.r) << 16) | (q(self.g) << 8) | q(self.b)
    }

    #[cfg(test)]
    pub fn to_bytes(self) -> [u8; 3] {
        let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        [q(self.r), q(self.g), q(self.b)]
    }
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn to_oklab(c: Rgba) -> [f32; 3] {
    let (r, g, b) = (to_linear(c.r), to_linear(c.g), to_linear(c.b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab([lab_l, lab_a, lab_b]: [f32; 3], alpha: f32) -> Rgba {
    let l = (lab_l + 0.396_337_78 * lab_a + 0.215_803_76 * lab_b).powi(3);
    let m = (lab_l - 0.105_561_346 * lab_a - 0.063_854_17 * lab_b).powi(3);
    let s = (lab_l - 0.089_484_18 * lab_a - 1.291_485_5 * lab_b).powi(3);
    let channel = |v: f32| from_linear(v).clamp(0.0, 1.0);
    Rgba {
        r: channel(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        g: channel(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s),
        b: channel(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s),
        a: alpha,
    }
}

/// `color-mix(in oklab, a weight, b)` for opaque colors: `weight` of `a`, the rest `b`.
pub fn mix(a: Rgba, weight: f32, b: Rgba) -> Rgba {
    let (pa, pb) = (to_oklab(a), to_oklab(b));
    let lerp = |i: usize| pa[i] * weight + pb[i] * (1.0 - weight);
    from_oklab([lerp(0), lerp(1), lerp(2)], 1.0)
}

/// Everything the popups paint with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Window fill: the surface with the accent mixed in (`--tint`).
    pub background: Rgba,
    /// Outer 1px border (`--stroke-strong`).
    pub border: Rgba,
    /// Footer divider (`--stroke`).
    pub divider: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    /// Selected row fill: accent at 24%.
    pub selected: Rgba,
    /// The selected row's pill (`--accent`).
    pub pill: Rgba,
    pub hover: Rgba,
}

/// How opaque the tinted background is over a backdrop (0–1), from a 不透明度 setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintOpacity(pub f32);

impl TintOpacity {
    pub fn percent(p: u8) -> Self {
        Self(f32::from(p) / 100.0)
    }
}

pub const DEFAULT_ACCENT: Rgba = Rgba::rgb(0x00, 0x78, 0xd4);

impl Palette {
    pub fn new(accent: Rgba, dark: bool) -> Self {
        if dark {
            Self {
                dark,
                background: mix(accent, 0.30, Rgba::rgb(0x2c, 0x2c, 0x2c)),
                border: Rgba::new(255, 255, 255, 0.16),
                divider: Rgba::new(255, 255, 255, 0.0698),
                text: Rgba::rgb(255, 255, 255),
                text_secondary: Rgba::new(255, 255, 255, 0.786),
                selected: accent.with_alpha(0.24),
                pill: mix(accent, 0.52, Rgba::rgb(255, 255, 255)),
                hover: Rgba::new(255, 255, 255, 0.0605),
            }
        } else {
            Self {
                dark,
                background: mix(accent, 0.20, Rgba::rgb(0xfc, 0xfc, 0xfc)),
                border: Rgba::new(0, 0, 0, 0.16),
                divider: Rgba::new(0, 0, 0, 0.0578),
                text: Rgba::rgb(0x1b, 0x1b, 0x1b),
                text_secondary: Rgba::rgb(0x5f, 0x5f, 0x5f),
                selected: accent.with_alpha(0.24),
                pill: mix(accent, 0.82, Rgba::rgb(0, 0, 0)),
                hover: Rgba::new(0, 0, 0, 0.037),
            }
        }
    }

    /// Reads the current 輔色 and light/dark mode (the 色彩模式 setting, else the app
    /// mode); cheap, done on every show.
    pub fn current() -> Self {
        Self::new(accent(), is_dark())
    }
}

/// Whether the input method's windows are dark (色彩模式 applied to the system app mode).
pub fn is_dark() -> bool {
    Settings::load().dark(!apps_use_light_theme())
}

/// The settings window's colors (the demo's `.settings` CSS, both modes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowPalette {
    pub dark: bool,
    /// Window fill: Mica with the accent mixed in (`--tint-mica`).
    pub background: Rgba,
    /// Title bar: a little more accent.
    pub title: Rgba,
    pub card: Rgba,
    pub stroke: Rgba,
    pub stroke_strong: Rgba,
    pub text: Rgba,
    pub text2: Rgba,
    pub text3: Rgba,
    pub hover: Rgba,
    pub control: Rgba,
    pub control_hover: Rgba,
    pub layer: Rgba,
    pub accent: Rgba,
    pub accent_soft: Rgba,
    pub on_accent: Rgba,
    pub mark: Rgba,
    /// The 輔色 itself, unmixed (`system-accent`): only for swatches that show it.
    pub raw_accent: Rgba,
}

impl WindowPalette {
    pub fn new(accent: Rgba, dark: bool) -> Self {
        if dark {
            let mica = Rgba::rgb(0x20, 0x20, 0x20);
            Self {
                dark,
                background: mix(accent, 0.18, mica),
                title: mix(accent, 0.24, mica),
                card: Rgba::new(255, 255, 255, 0.0512),
                stroke: Rgba::new(255, 255, 255, 0.0698),
                stroke_strong: Rgba::new(255, 255, 255, 0.16),
                text: Rgba::rgb(255, 255, 255),
                text2: Rgba::new(255, 255, 255, 0.786),
                text3: Rgba::new(255, 255, 255, 0.5),
                hover: Rgba::new(255, 255, 255, 0.0605),
                control: Rgba::new(255, 255, 255, 0.0605),
                control_hover: Rgba::new(255, 255, 255, 0.0837),
                layer: mix(accent, 0.10, Rgba::rgb(0x27, 0x27, 0x27)),
                accent: mix(accent, 0.52, Rgba::rgb(255, 255, 255)),
                accent_soft: accent.with_alpha(0.26),
                on_accent: Rgba::rgb(0, 0, 0),
                mark: Rgba::rgb(0xff, 0x99, 0xa4),
                raw_accent: accent,
            }
        } else {
            let mica = Rgba::rgb(0xf3, 0xf3, 0xf3);
            Self {
                dark,
                background: mix(accent, 0.12, mica),
                title: mix(accent, 0.18, mica),
                card: Rgba::new(255, 255, 255, 0.72),
                stroke: Rgba::new(0, 0, 0, 0.0578),
                stroke_strong: Rgba::new(0, 0, 0, 0.16),
                text: Rgba::rgb(0x1b, 0x1b, 0x1b),
                text2: Rgba::rgb(0x5f, 0x5f, 0x5f),
                text3: Rgba::rgb(0x8b, 0x8b, 0x8b),
                hover: Rgba::new(0, 0, 0, 0.037),
                control: Rgba::new(255, 255, 255, 0.7),
                control_hover: Rgba::new(249, 249, 249, 0.5),
                layer: Rgba::rgb(0xfb, 0xfb, 0xfb),
                accent: mix(accent, 0.82, Rgba::rgb(0, 0, 0)),
                accent_soft: accent.with_alpha(0.14),
                on_accent: Rgba::rgb(255, 255, 255),
                mark: Rgba::rgb(0xc4, 0x2b, 0x1c),
                raw_accent: accent,
            }
        }
    }

    pub fn current() -> Self {
        Self::new(accent(), is_dark())
    }
}

impl Rgba {
    /// 0x00BBGGRR, for DWM caption colors.
    pub fn to_colorref(self) -> u32 {
        let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u32;
        q(self.r) | (q(self.g) << 8) | (q(self.b) << 16)
    }
}

/// The 輔色 in use: the one picked in the settings window, else the Windows accent color.
pub fn accent() -> Rgba {
    match Settings::load().accent {
        Accent::Custom(rgb) => Rgba::from_rgb24(rgb),
        Accent::System => system_accent(),
    }
}

/// The Windows accent color (設定 > 個人化 > 色彩): what 跟隨 Windows gives.
pub fn system_accent() -> Rgba {
    read_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"))
        .map_or(DEFAULT_ACCENT, Rgba::from_abgr)
}

fn apps_use_light_theme() -> bool {
    read_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
    )
    .is_none_or(|v| v != 0)
}

/// Whether the taskbar is light (`SystemUsesLightTheme`); the 中/英 icon is drawn to match it.
pub fn system_uses_light_theme() -> bool {
    read_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("SystemUsesLightTheme"),
    )
    .is_some_and(|v| v != 0)
}

fn read_dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: `data` and `size` outlive the call and `size` matches `data`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_dword_is_abgr() {
        assert_eq!(Rgba::from_abgr(0xffd4_7800).to_bytes(), [0x00, 0x78, 0xd4]);
    }

    #[test]
    fn rgb24_round_trips() {
        assert_eq!(Rgba::from_rgb24(0xC3_0052).to_bytes(), [0xC3, 0x00, 0x52]);
        assert_eq!(Rgba::from_rgb24(0xC3_0052).to_rgb24(), 0xC3_0052);
    }

    #[test]
    fn mix_endpoints_and_midpoint() {
        let accent = DEFAULT_ACCENT;
        let white = Rgba::rgb(255, 255, 255);
        assert_eq!(mix(accent, 1.0, white).to_bytes(), accent.to_bytes());
        assert_eq!(mix(accent, 0.0, white).to_bytes(), [255, 255, 255]);
        // color-mix(in oklab, black 50%, white) is rgb(99, 99, 99)
        assert_eq!(mix(Rgba::rgb(0, 0, 0), 0.5, white).to_bytes(), [99, 99, 99]);
    }

    #[test]
    fn whole_window_is_tinted_with_the_accent() {
        let light = Palette::new(DEFAULT_ACCENT, false);
        let dark = Palette::new(DEFAULT_ACCENT, true);
        let [r, g, b] = light.background.to_bytes();
        // light surface pulled towards blue, still light
        assert!(b > r && b > 230 && r < 0xfc, "{r} {g} {b}");
        let [r, _, b] = dark.background.to_bytes();
        assert!(b > r && b < 140, "{r} {b}");
        assert_eq!(light.selected.a, 0.24);
        assert_ne!(light.pill, dark.pill);
    }
}
