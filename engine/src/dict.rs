// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! Candidate sources: where the characters for a Bopomofo reading come from.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use crate::bopomofo::code_from_bopomofo;

/// Looks up the candidates for a reading code (keys in 大千 layout, e.g. `"w96"` for ㄊㄞˊ).
///
/// The engine only depends on this trait, so the source can be swapped (a .cin table now,
/// possibly the system IME later) without touching the key handling.
pub trait CandidateSource: Send + Sync {
    fn lookup(&self, code: &str) -> Vec<String>;
}

/// A dictionary loaded from one or more `.cin` tables, keyed by reading code in sorted order.
#[derive(Clone, Debug, Default)]
pub struct CinDict {
    map: BTreeMap<String, Vec<String>>,
}

impl From<BTreeMap<String, Vec<String>>> for CinDict {
    fn from(map: BTreeMap<String, Vec<String>>) -> Self {
        Self { map }
    }
}

/// One line of an order-overrides file.
enum Override {
    /// `注音 字 字…`: the listed characters move to the front, the rest keep their order.
    Front(Vec<String>),
    /// `注音 = 字 字…`: the reading gets exactly these characters (can add and delete).
    Replace(Vec<String>),
}

impl CinDict {
    /// Applies an order-overrides file (see `data/order-overrides.txt` for the format).
    /// `#` starts a comment. Returns the number of lines applied.
    ///
    /// The whole file is checked first: if any line has an invalid reading, nothing is
    /// applied and the error names the 1-based line.
    pub fn apply_overrides(&mut self, text: &str) -> Result<usize, String> {
        let mut parsed = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_start_matches('\u{feff}');
            let line = line.split('#').next().unwrap_or("").trim();
            let mut parts = line.split_whitespace();
            let Some(reading) = parts.next() else {
                continue;
            };
            let code = code_from_bopomofo(reading)
                .ok_or_else(|| format!("第 {} 行：不是有效的注音「{reading}」", n + 1))?;
            let mut chars: Vec<String> = parts.map(str::to_string).collect();
            let rule = if chars.first().map(String::as_str) == Some("=") {
                chars.remove(0);
                Override::Replace(chars)
            } else {
                Override::Front(chars)
            };
            parsed.push((code, rule));
        }
        let applied = parsed.len();
        for (code, rule) in parsed {
            let chars = self.map.entry(code).or_default();
            match rule {
                Override::Replace(list) => *chars = list,
                Override::Front(list) => {
                    chars.retain(|c| !list.contains(c));
                    chars.splice(0..0, list);
                }
            }
        }
        Ok(applied)
    }

    /// All readings in code order, with their characters in menu order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.map.iter().map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    /// Parses the `%chardef` section of a .cin table.
    pub fn parse(text: &str) -> Self {
        let mut dict = Self::default();
        dict.merge_text(text);
        dict
    }

    /// Loads the given tables in order. Characters already present for a reading keep
    /// their earlier position, so the first table decides the ordering and later tables
    /// only add characters it lacks. Missing files are skipped.
    pub fn load_files<P: AsRef<Path>>(paths: &[P]) -> io::Result<Self> {
        let mut dict = Self::default();
        let mut loaded = 0;
        for path in paths {
            match fs::read_to_string(path) {
                Ok(text) => {
                    dict.merge_text(&text);
                    loaded += 1;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            }
        }
        if loaded == 0 {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no .cin table found",
            ));
        }
        Ok(dict)
    }

    fn merge_text(&mut self, text: &str) {
        let mut seen: HashMap<String, HashSet<String>> = HashMap::new();
        let mut in_chardef = false;
        for line in text.lines() {
            let line = line.trim_start_matches('\u{feff}').trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(directive) = line.strip_prefix('%') {
                let mut parts = directive.split_whitespace();
                if parts.next() == Some("chardef") {
                    in_chardef = parts.next() == Some("begin");
                }
                continue;
            }
            if !in_chardef {
                continue;
            }
            let mut parts = line.split_whitespace();
            let (Some(code), Some(value)) = (parts.next(), parts.next()) else {
                continue;
            };
            let code = code.to_ascii_lowercase();
            let entry = self.map.entry(code.clone()).or_default();
            let seen = seen
                .entry(code)
                .or_insert_with(|| entry.iter().cloned().collect());
            if seen.insert(value.to_string()) {
                entry.push(value.to_string());
            }
        }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

impl CandidateSource for CinDict {
    fn lookup(&self, code: &str) -> Vec<String> {
        self.map.get(code).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE_A: &str = "%gen_inp\n%keyname begin\nw ㄊ\n%keyname end\n%chardef begin\nw96 台\nw96 臺\nw96 台\n%chardef end\n";
    const TABLE_B: &str = "%chardef begin\nw96 抬\nw96 臺\nsu3 你\n%chardef end\n";

    #[test]
    fn parses_chardef_only_and_dedupes() {
        let d = CinDict::parse(TABLE_A);
        assert_eq!(d.lookup("w96"), vec!["台", "臺"]);
        assert!(d.lookup("w").is_empty());
    }

    fn tai() -> CinDict {
        CinDict::parse("%chardef begin\nw96 台\nw96 抬\nw96 颱\nw96 檯\nw96 臺\n%chardef end\n")
    }

    #[test]
    fn overrides_move_chars_to_front() {
        let mut d = tai();
        let n = d
            .apply_overrides("\u{feff}# 微軟注音\nㄊㄞˊ 台 抬 檯 臺  # 註解\n\n")
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(d.lookup("w96"), vec!["台", "抬", "檯", "臺", "颱"]);
    }

    #[test]
    fn full_replacement_can_delete_and_add() {
        let mut d = tai();
        d.apply_overrides("ㄊㄞˊ = 台 檯 枱\nㄋㄧˇ = 你\n").unwrap();
        assert_eq!(d.lookup("w96"), vec!["台", "檯", "枱"]);
        assert_eq!(d.lookup("su3"), vec!["你"]);
    }

    #[test]
    fn invalid_override_reports_line_and_applies_nothing() {
        let mut d = tai();
        let err = d.apply_overrides("ㄊㄞˊ = 台\nㄊㄆ 台\n").unwrap_err();
        assert!(err.contains("第 2 行"), "{err}");
        assert_eq!(d.lookup("w96").len(), 5);
    }

    #[test]
    fn iterates_in_code_order() {
        let d = CinDict::parse(TABLE_B);
        let codes: Vec<&str> = d.iter().map(|(code, _)| code).collect();
        assert_eq!(codes, vec!["su3", "w96"]);
    }

    #[test]
    fn later_tables_only_append() {
        let mut d = CinDict::parse(TABLE_A);
        d.merge_text(TABLE_B);
        assert_eq!(d.lookup("w96"), vec!["台", "臺", "抬"]);
        assert_eq!(d.lookup("su3"), vec!["你"]);
    }
}
