// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! What the 候選清單 page edits: every reading's characters in menu order, as the table
//! (`data\cdy_bopomofo.cin`, the 預設) with the user's `order-overrides.txt` on top.
//!
//! Changing a reading rewrites only that reading's lines in the file: its old lines go and
//! one `注音 = 字 字 …` line takes their place (none when the order is back to the 預設).
//! Comments and the user's other lines stay as they were.

use std::collections::{BTreeMap, HashSet};

use cdy_bopomofo_engine::bopomofo::{code_from_bopomofo, Syllable};
use cdy_bopomofo_engine::dict::CinDict;

/// The 注音 symbols in keyboard order; readings sort by it.
const SYMBOL_ORDER: &str =
    "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙";
/// The 21 initials, in the order the groups are listed.
pub const INITIALS: &str = "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙ";

/// `"w96"` → `"ㄊㄞˊ"`.
pub fn reading(code: &str) -> String {
    let mut s = Syllable::default();
    for k in code.chars() {
        s.insert(k);
    }
    s.display()
}

/// Typed 大千 keys (`"w96"`, any case) as a code, slotted like the keyboard does.
pub fn code_from_keys(text: &str) -> Option<String> {
    let mut s = Syllable::default();
    for k in text.chars() {
        if !s.insert(k.to_ascii_lowercase()) {
            return None;
        }
    }
    (!s.is_empty()).then(|| s.code())
}

fn sort_key(reading: &str) -> Vec<usize> {
    reading
        .chars()
        .map(|c| SYMBOL_ORDER.chars().position(|s| s == c).unwrap_or(99))
        .collect()
}

fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

/// What the search box asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    All,
    /// Readings that have this character.
    Char(char),
    /// Readings starting with this 注音 prefix.
    Prefix(String),
}

impl Query {
    pub fn parse(input: &str) -> Self {
        let v = input.trim();
        if v.is_empty() {
            return Query::All;
        }
        if let Some(c) = v.chars().find(|c| is_han(*c)) {
            return Query::Char(c);
        }
        let code = code_from_bopomofo(v).or_else(|| code_from_keys(v));
        Query::Prefix(code.map_or_else(|| v.replace('ˉ', ""), |c| reading(&c)))
    }
}

/// The reading the search box names once it is a complete syllable: it ends with a tone
/// (ˊˇˋ˙, ˉ for the first tone, or the keys 6 3 4 7) or a space. `None` for characters.
pub fn complete_code(raw: &str) -> Option<String> {
    let v = raw.trim();
    if v.is_empty() || v.chars().any(is_han) {
        return None;
    }
    let ascii = v
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || ",./;-".contains(c));
    let tone_end = v.ends_with(['ˊ', 'ˇ', 'ˋ', '˙', 'ˉ'])
        || (ascii && v.ends_with(['6', '3', '4', '7']))
        || raw.ends_with(' ');
    if !tone_end {
        return None;
    }
    code_from_bopomofo(v).or_else(|| code_from_keys(v))
}

/// The code a search box entry names, complete or not (for Enter).
pub fn exact_code(raw: &str) -> Option<String> {
    let v = raw.trim();
    if v.chars().any(is_han) {
        return None;
    }
    code_from_bopomofo(v).or_else(|| code_from_keys(v))
}

#[derive(Debug, Default)]
pub struct OrderModel {
    base: BTreeMap<String, Vec<String>>,
    current: BTreeMap<String, Vec<String>>,
    /// The overrides file as it will be saved.
    file: String,
    /// Characters added in this window, per code (marked 新增 in the list).
    added: BTreeMap<String, HashSet<String>>,
    /// Every code sorted by reading.
    sorted: Vec<String>,
}

impl OrderModel {
    /// `table` is the 預設; `file` the user's overrides (applied on top when valid).
    pub fn new(table: &CinDict, file: String) -> Self {
        let base: BTreeMap<String, Vec<String>> = table
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_vec()))
            .collect();
        let mut current = CinDict::from(base.clone());
        if let Err(e) = current.apply_overrides(&file) {
            crate::com::warn(&format!("order-overrides.txt ignored: {e}"));
        }
        let current: BTreeMap<String, Vec<String>> = current
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_vec()))
            .collect();
        let mut model = Self {
            base,
            current,
            file,
            added: BTreeMap::new(),
            sorted: Vec::new(),
        };
        model.resort();
        model
    }

    fn resort(&mut self) {
        let mut codes: Vec<String> = self.current.keys().cloned().collect();
        codes.sort_by_cached_key(|c| sort_key(&reading(c)));
        self.sorted = codes;
    }

    /// How many readings `file` changes, or why it does not apply to the 預設 table.
    pub fn check_file(&self, file: &str) -> Result<usize, String> {
        CinDict::from(self.base.clone()).apply_overrides(file)
    }

    /// Takes `file` as the whole overrides file (an import), replacing every change.
    pub fn replace_file(&mut self, file: String) -> Result<usize, String> {
        let mut current = CinDict::from(self.base.clone());
        let n = current.apply_overrides(&file)?;
        self.current = current
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_vec()))
            .collect();
        self.file = file;
        self.added.clear();
        self.resort();
        Ok(n)
    }

    pub fn file_text(&self) -> &str {
        &self.file
    }

    pub fn reading_count(&self) -> usize {
        self.sorted.len()
    }

    pub fn exists(&self, code: &str) -> bool {
        self.current.contains_key(code)
    }

    pub fn list(&self, code: &str) -> &[String] {
        self.current.get(code).map_or(&[], Vec::as_slice)
    }

    pub fn base(&self, code: &str) -> &[String] {
        self.base.get(code).map_or(&[], Vec::as_slice)
    }

    pub fn modified(&self, code: &str) -> bool {
        self.list(code) != self.base(code)
    }

    pub fn is_added(&self, code: &str, ch: &str) -> bool {
        self.added.get(code).is_some_and(|s| s.contains(ch))
    }

    /// The readings matching `query`, grouped by initial (`None` = 無聲母), in order.
    pub fn groups(&self, query: &Query) -> Vec<(Option<char>, Vec<String>)> {
        let mut groups: Vec<(Option<char>, Vec<String>)> = INITIALS
            .chars()
            .map(Some)
            .chain(Some(None))
            .map(|g| (g, Vec::new()))
            .collect();
        for code in &self.sorted {
            let r = reading(code);
            let keep = match query {
                Query::All => true,
                Query::Char(c) => {
                    let s = c.to_string();
                    self.list(code).contains(&s)
                }
                Query::Prefix(p) => r.starts_with(p.as_str()),
            };
            if !keep {
                continue;
            }
            let first = r.chars().next().filter(|c| INITIALS.contains(*c));
            if let Some(g) = groups.iter_mut().find(|(g, _)| *g == first) {
                g.1.push(code.clone());
            }
        }
        groups.retain(|(_, v)| !v.is_empty());
        groups
    }

    /// Makes `code` show `list`, and rewrites the file to match.
    pub fn set(&mut self, code: &str, list: Vec<String>) {
        let reading = reading(code);
        let mut file: Vec<&str> = self
            .file
            .lines()
            .filter(|line| {
                let body = line.trim_start_matches('\u{feff}');
                let body = body.split('#').next().unwrap_or("");
                let first = body.split_whitespace().next();
                first.and_then(code_from_bopomofo).as_deref() != Some(code)
            })
            .collect();
        let line = format!("{reading} = {}", list.join(" "));
        if list.as_slice() != self.base(code) {
            file.push(&line);
        }
        let mut text = file.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        self.file = text;
        let had = self.current.contains_key(code);
        if list.is_empty() && self.base(code).is_empty() {
            self.current.remove(code);
        } else {
            self.current.insert(code.to_string(), list);
        }
        if had != self.current.contains_key(code) {
            self.resort();
        }
    }

    pub fn reset(&mut self, code: &str) {
        let base = self.base(code).to_vec();
        self.added.remove(code);
        self.set(code, base);
    }

    /// Moves the character at `from` to `to` (clamped).
    pub fn move_char(&mut self, code: &str, from: usize, to: usize) {
        let mut list = self.list(code).to_vec();
        if from >= list.len() {
            return;
        }
        let to = to.min(list.len() - 1);
        if from == to {
            return;
        }
        let ch = list.remove(from);
        list.insert(to, ch);
        self.set(code, list);
    }

    /// Adds `ch` at `at` (0-based, clamped; `None` = last). Returns its 0-based position,
    /// or the position it already has as the error.
    pub fn add(&mut self, code: &str, ch: &str, at: Option<usize>) -> Result<usize, usize> {
        let mut list = self.list(code).to_vec();
        if let Some(i) = list.iter().position(|c| c == ch) {
            return Err(i);
        }
        let at = at.unwrap_or(list.len()).min(list.len());
        list.insert(at, ch.to_string());
        self.added
            .entry(code.to_string())
            .or_default()
            .insert(ch.to_string());
        self.set(code, list);
        Ok(at)
    }

    pub fn delete(&mut self, code: &str, index: usize) {
        let mut list = self.list(code).to_vec();
        if index >= list.len() {
            return;
        }
        let ch = list.remove(index);
        if let Some(s) = self.added.get_mut(code) {
            s.remove(&ch);
        }
        self.set(code, list);
    }

    /// The 修正 lines for every reading that differs from the 預設 (the preview box).
    pub fn overrides_preview(&self) -> String {
        let mut lines: Vec<(Vec<usize>, String)> = self
            .current
            .keys()
            .chain(self.base.keys())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter(|c| self.modified(c))
            .map(|c| {
                let r = reading(c);
                (sort_key(&r), format!("{r} = {}", self.list(c).join(" ")))
            })
            .collect();
        lines.sort();
        lines
            .into_iter()
            .map(|(_, l)| l)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> CinDict {
        CinDict::parse(
            "%chardef begin\nw96 台\nw96 抬\nw96 颱\nw96 檯\nw96 臺\nsu3 你\nsu3 擬\no4 欸\n%chardef end\n",
        )
    }

    #[test]
    fn readings_and_keys() {
        assert_eq!(reading("w96"), "ㄊㄞˊ");
        assert_eq!(code_from_keys("W96").as_deref(), Some("w96"));
        assert_eq!(code_from_keys("9w6").as_deref(), Some("w96"));
        assert_eq!(code_from_keys("wx"), Some("x".into()), "same slot replaces");
        assert_eq!(code_from_keys("w!"), None);
    }

    #[test]
    fn queries() {
        assert_eq!(Query::parse("  "), Query::All);
        assert_eq!(Query::parse("台"), Query::Char('台'));
        assert_eq!(Query::parse("ㄊㄞ"), Query::Prefix("ㄊㄞ".into()));
        assert_eq!(Query::parse("w9"), Query::Prefix("ㄊㄞ".into()));
        assert_eq!(Query::parse("10"), Query::Prefix("ㄅㄢ".into()));
    }

    #[test]
    fn complete_syllables_jump() {
        assert_eq!(complete_code("ㄊㄞˊ").as_deref(), Some("w96"));
        assert_eq!(complete_code("w96").as_deref(), Some("w96"));
        assert_eq!(complete_code("ㄊㄞ "), Some("w9".into()));
        assert_eq!(complete_code("ㄊㄞ"), None);
        assert_eq!(complete_code("台"), None);
        assert_eq!(exact_code("ㄊㄞ"), Some("w9".into()));
    }

    #[test]
    fn groups_by_initial_with_no_initial_last() {
        let m = OrderModel::new(&table(), String::new());
        let g = m.groups(&Query::All);
        let heads: Vec<Option<char>> = g.iter().map(|(h, _)| *h).collect();
        assert_eq!(heads, vec![Some('ㄊ'), Some('ㄋ'), None]);
        let g = m.groups(&Query::Char('擬'));
        assert_eq!(g, vec![(Some('ㄋ'), vec!["su3".to_string()])]);
    }

    #[test]
    fn user_file_applies_and_edits_replace_only_that_reading() {
        let file = "# 我的字序\nㄊㄞˊ 臺\nㄋㄧˇ 擬 # 註解\n".to_string();
        let mut m = OrderModel::new(&table(), file);
        assert_eq!(m.list("w96")[0], "臺");
        assert!(m.modified("w96"));
        m.move_char("w96", 0, 1);
        assert_eq!(
            m.file_text(),
            "# 我的字序\nㄋㄧˇ 擬 # 註解\nㄊㄞˊ = 台 臺 抬 颱 檯\n"
        );
        // back to the table order: the line goes away
        m.move_char("w96", 1, 4);
        assert!(!m.modified("w96"));
        assert_eq!(m.file_text(), "# 我的字序\nㄋㄧˇ 擬 # 註解\n");
        m.move_char("w96", 0, 1);
        m.reset("w96");
        assert_eq!(m.file_text(), "# 我的字序\nㄋㄧˇ 擬 # 註解\n");
        assert_eq!(m.list("w96"), m.base("w96"));
    }

    #[test]
    fn add_and_delete() {
        let mut m = OrderModel::new(&table(), String::new());
        assert_eq!(m.add("w96", "枱", Some(1)), Ok(1));
        assert_eq!(m.add("w96", "台", None), Err(0));
        assert!(m.is_added("w96", "枱"));
        m.delete("w96", 1);
        assert!(!m.is_added("w96", "枱"));
        assert_eq!(m.file_text(), "");
        m.delete("su3", 0);
        assert_eq!(m.file_text(), "ㄋㄧˇ = 擬\n");
        assert_eq!(m.overrides_preview(), "ㄋㄧˇ = 擬");
        // a reading the table lacks
        assert_eq!(m.add("j", "屋", None), Ok(0));
        assert!(m.exists("j"));
        assert!(m.overrides_preview().contains("ㄨ = 屋"));
    }

    #[test]
    fn file_round_trips_through_the_dictionary() {
        let mut m = OrderModel::new(&table(), String::new());
        m.move_char("w96", 4, 0);
        let mut d = table();
        d.apply_overrides(m.file_text()).unwrap();
        use cdy_bopomofo_engine::dict::CandidateSource;
        assert_eq!(d.lookup("w96"), m.list("w96"));
    }
}
