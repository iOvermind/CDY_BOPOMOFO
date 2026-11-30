// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! 匯出／匯入設定: one UTF-8 text file holding the 一般 settings and the order overrides,
//! for moving them to another computer.
//!
//! ```text
//! # 注音輸入法 (CDY_BOPOMOFO) 設定檔
//! [settings]
//! ColorMode=0
//! …
//! [order-overrides]
//! (order-overrides.txt as it is, to the end of the file)
//! ```

use crate::settings::Settings;

/// The first line; a file without it is not ours.
const HEADER: &str = "# 注音輸入法 (CDY_BOPOMOFO) 設定檔";
const SETTINGS: &str = "[settings]";
const OVERRIDES: &str = "[order-overrides]";
/// The exported file's extension (no dot).
pub const EXTENSION: &str = "cdybopomofo";

/// What an exported file holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Backup {
    pub settings: Settings,
    /// The order overrides file's text.
    pub overrides: String,
}

pub fn export(settings: &Settings, overrides: &str) -> String {
    let mut out = format!("{HEADER}\n{SETTINGS}\n");
    for (name, value) in settings.values() {
        out.push_str(&format!("{name}={value}\n"));
    }
    out.push_str(OVERRIDES);
    out.push('\n');
    out.push_str(overrides);
    if !overrides.is_empty() && !overrides.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Reads an exported file. Settings it leaves out (an older version's file) take their
/// defaults; names it does not know (a newer version's) are skipped.
pub fn parse(text: &str) -> Result<Backup, String> {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.split_inclusive('\n');
    if lines.next().map(str::trim) != Some(HEADER) {
        return Err("這不是注音輸入法的設定檔".into());
    }
    let mut values = Vec::new();
    let mut in_settings = false;
    let mut overrides = None;
    // byte offset just past the line being read
    let mut end = text.split_inclusive('\n').next().map_or(0, str::len);
    for line in lines {
        end += line.len();
        let t = line.trim();
        if t == OVERRIDES {
            overrides = Some(text[end..].to_string());
            break;
        }
        if t == SETTINGS {
            in_settings = true;
        } else if in_settings && !t.is_empty() && !t.starts_with('#') {
            let (name, value) = t
                .split_once('=')
                .ok_or_else(|| format!("設定檔的「{t}」看不懂"))?;
            let value = value
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("設定檔的「{t}」看不懂"))?;
            values.push((name.trim().to_string(), value));
        }
    }
    let overrides = overrides.ok_or("設定檔裡沒有字序修正的段落")?;
    let settings =
        Settings::from_values(|name| values.iter().find(|(n, _)| n == name).map(|v| v.1));
    Ok(Backup {
        settings,
        overrides: overrides.replace("\r\n", "\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Accent, ColorMode};

    const OVERRIDES_TEXT: &str = "# 我的修正\nㄊㄞˊ 臺 台\nㄋㄧˇ = 你 妳\n";

    fn custom() -> Settings {
        Settings {
            color_mode: ColorMode::Light,
            accent: Accent::Custom(0x00CC6A),
            popup_opacity: 82,
            ..Settings::default()
        }
    }

    #[test]
    fn export_then_import_gives_back_the_same() {
        let text = export(&custom(), OVERRIDES_TEXT);
        assert!(text.starts_with(HEADER));
        let back = parse(&text).unwrap();
        assert_eq!(back.settings, custom());
        assert_eq!(back.overrides, OVERRIDES_TEXT);
    }

    #[test]
    fn a_file_saved_with_a_bom_and_crlf_still_imports() {
        let text = format!("\u{feff}{}", export(&custom(), OVERRIDES_TEXT)).replace('\n', "\r\n");
        let back = parse(&text).unwrap();
        assert_eq!(back.settings, custom());
        assert_eq!(back.overrides, OVERRIDES_TEXT);
    }

    #[test]
    fn missing_settings_take_defaults_and_unknown_ones_are_skipped() {
        let text = format!("{HEADER}\n[settings]\nColorMode=2\nFutureThing=5\n[order-overrides]\n");
        let back = parse(&text).unwrap();
        assert_eq!(back.settings.color_mode, ColorMode::Dark);
        assert_eq!(
            back.settings.popup_opacity,
            Settings::default().popup_opacity
        );
        assert_eq!(back.overrides, "");
    }

    #[test]
    fn other_files_are_refused() {
        assert!(parse("ㄊㄞˊ 臺 台\n").is_err());
        assert!(parse(&format!(
            "{HEADER}\n[settings]\nColorMode=dark\n[order-overrides]\n"
        ))
        .is_err());
        assert!(
            parse(&format!("{HEADER}\n[settings]\n")).is_err(),
            "no overrides part"
        );
    }
}
