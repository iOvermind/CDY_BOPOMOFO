// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! 產生 CDY_BOPOMOFO 的字表 (.cin)。
//!
//! 用法：
//! ```text
//! dict-builder <BPMFBase.txt> <phrase.occ> <order-overrides.txt> <輸出.cin> [參考字序.cin]
//! ```
//!
//! - `BPMFBase.txt`：小麥注音的單字讀音表（字 注音 拼音 大千碼 字集）
//! - `phrase.occ`：小麥注音的詞頻（詞 次數），這裡只用單字
//! - `order-overrides.txt`：手動指定字序，每行 `注音 字 字 字…`，列出的字排最前面；
//!   或 `注音 = 字 字 字…`，整組取代（設定視窗的候選清單用這種寫法，可刪除既有字）
//!
//! - `參考字序.cin`（可省略）：另一份注音 .cin（例如傳統注音 `bpmf.cin`），只借用它的字序：
//!   兩邊都有的字照它的順序排，只有我們有的字留在原位，它多出來的字不會加進來
//!
//! 每個讀音的字依詞頻由高到低排序，詞頻相同時保留 `BPMFBase.txt` 的原順序；有參考字序時
//! 再照上面的規則調整，最後套用 `order-overrides.txt`。

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::process::ExitCode;

use cdy_bopomofo_engine::dict::CinDict;

/// 每個查詢碼對應的字，依排序後的順序。
type Table = BTreeMap<String, Vec<String>>;

/// 讀 `phrase.occ`，只留單字的次數。
fn parse_frequencies(text: &str) -> HashMap<String, u64> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let word = parts.next()?;
            let count = parts.next()?.parse().ok()?;
            (word.chars().count() == 1).then(|| (word.to_string(), count))
        })
        .collect()
}

/// 讀 `BPMFBase.txt`，依查詢碼分組並以詞頻排序。
fn build_table(base: &str, freq: &HashMap<String, u64>) -> Table {
    let mut table = Table::new();
    for line in base.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [ch, _bpmf, _pinyin, code, ..] = fields[..] else {
            continue;
        };
        let chars = table.entry(code.to_ascii_lowercase()).or_default();
        if !chars.iter().any(|c| c == ch) {
            chars.push(ch.to_string());
        }
    }
    for chars in table.values_mut() {
        // sort_by_key 是穩定排序：同詞頻維持原檔順序
        chars.sort_by_key(|c| std::cmp::Reverse(freq.get(c).copied().unwrap_or(0)));
    }
    table
}

/// 讀參考 .cin 的 `%chardef` 區，記下每個查詢碼底下各字的順位。
fn parse_reference(text: &str) -> HashMap<String, HashMap<String, usize>> {
    let mut order: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut in_chardef = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("%chardef") {
            in_chardef = line.ends_with("begin");
            continue;
        }
        if !in_chardef || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(code), Some(ch)) = (parts.next(), parts.next()) else {
            continue;
        };
        let ranks = order.entry(code.to_ascii_lowercase()).or_default();
        let next = ranks.len();
        ranks.entry(ch.to_string()).or_insert(next);
    }
    order
}

/// 兩邊都有的字依參考順序重排，只放回它們原本佔的位置；其他字不動。
/// 傳回有變動的讀音數。
fn apply_reference(table: &mut Table, reference: &HashMap<String, HashMap<String, usize>>) -> usize {
    let mut changed = 0;
    for (code, chars) in table.iter_mut() {
        let Some(ranks) = reference.get(code) else {
            continue;
        };
        let slots: Vec<usize> = (0..chars.len()).filter(|&i| ranks.contains_key(&chars[i])).collect();
        let mut shared: Vec<String> = slots.iter().map(|&i| chars[i].clone()).collect();
        shared.sort_by_key(|c| ranks[c]);
        let mut moved = false;
        for (&i, ch) in slots.iter().zip(shared) {
            moved |= chars[i] != ch;
            chars[i] = ch;
        }
        changed += usize::from(moved);
    }
    changed
}

fn render(dict: &CinDict, source_note: &str) -> String {
    let mut out = String::new();
    out.push_str("# CDY_BOPOMOFO 字表（由 dict-builder 產生，請勿手動修改；要調整字序請改 order-overrides.txt）\n");
    out.push_str("#\n");
    for line in source_note.lines() {
        let _ = writeln!(out, "# {line}");
    }
    out.push_str("%gen_inp\n%ename CDY_BOPOMOFO\n%cname 注音\n%selkey 123456789\n%chardef begin\n");
    for (code, chars) in dict.iter() {
        for ch in chars {
            let _ = writeln!(out, "{code} {ch}");
        }
    }
    out.push_str("%chardef end\n");
    out
}

const SOURCE_NOTE: &str = "\
讀音與詞頻資料來自小麥注音輸入法 (McBopomofo)：
  https://github.com/openvanilla/McBopomofo  Source/Data/BPMFBase.txt, phrase.occ
MIT License, Copyright (c) 2011-2026 Mengjuei Hsieh et al.
完整授權條文見 data/source/mcbopomofo/LICENSE.txt";

fn run(args: &[String]) -> Result<(), String> {
    let (base_path, occ_path, overrides_path, out_path, reference_path) = match args {
        [b, o, r, w] => (b, o, r, w, None),
        [b, o, r, w, x] => (b, o, r, w, Some(x)),
        _ => {
            return Err("用法：dict-builder <BPMFBase.txt> <phrase.occ> <order-overrides.txt> <輸出.cin> [參考字序.cin]".into())
        }
    };
    let read = |p: &str| fs::read_to_string(p).map_err(|e| format!("讀取 {p} 失敗：{e}"));
    let freq = parse_frequencies(&read(occ_path)?);
    let mut table = build_table(&read(base_path)?, &freq);
    let mut note = SOURCE_NOTE.to_string();
    if let Some(path) = reference_path {
        let changed = apply_reference(&mut table, &parse_reference(&read(path)?));
        println!("參考字序 {path}：調整了 {changed} 個讀音");
        note.push_str("\n字序參考傳統注音 (OpenVanilla bpmf.cin)：只調整兩邊都有的字的先後，收字範圍不變。");
    }
    let mut dict = CinDict::from(table);
    let applied = dict.apply_overrides(&read(overrides_path)?)?;
    fs::write(out_path, render(&dict, &note))
        .map_err(|e| format!("寫入 {out_path} 失敗：{e}"))?;
    let entries: usize = dict.iter().map(|(_, chars)| chars.len()).sum();
    println!(
        "{} 個讀音、{entries} 筆字，套用 {applied} 條字序修正 → {out_path}",
        dict.len()
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "台 ㄊㄞˊ tai2 w96 big5\n臺 ㄊㄞˊ tai2 w96 big5\n抬 ㄊㄞˊ tai2 w96 big5\n颱 ㄊㄞˊ tai2 w96 big5\n檯 ㄊㄞˊ tai2 w96 big5\n中 ㄓㄨㄥ zhong1 5j/ big5\n";
    const OCC: &str = "台 53731\n臺 0\n抬 662\n颱 657\n檯 206\n台灣 999999\n";

    #[test]
    fn sorts_by_single_char_frequency() {
        let table = build_table(BASE, &parse_frequencies(OCC));
        assert_eq!(table["w96"], vec!["台", "抬", "颱", "檯", "臺"]);
        assert_eq!(table["5j/"], vec!["中"]);
    }

    #[test]
    fn reference_reorders_shared_chars_and_keeps_our_extras_in_place() {
        // 我們：台 抬 颱 檯 臺；參考：臺 台 檯 抬 邰（沒有颱，多了邰）
        let mut table = build_table(BASE, &parse_frequencies(OCC));
        let reference = parse_reference("%chardef begin\nw96 臺\nw96 台\nw96 檯\nw96 抬\nw96 邰\n%chardef end\n");
        assert_eq!(apply_reference(&mut table, &reference), 1);
        assert_eq!(table["w96"], vec!["臺", "台", "颱", "檯", "抬"], "颱 stays third, 邰 not added");
        assert_eq!(table["5j/"], vec!["中"], "readings the reference lacks are untouched");
    }

    #[test]
    fn rendered_table_with_overrides_loads_in_engine() {
        use cdy_bopomofo_engine::dict::CandidateSource;
        let mut dict = CinDict::from(build_table(BASE, &parse_frequencies(OCC)));
        dict.apply_overrides("ㄊㄞˊ 台 抬 檯 臺\n").unwrap();
        let loaded = CinDict::parse(&render(&dict, "note"));
        assert_eq!(loaded.lookup("w96"), vec!["台", "抬", "檯", "臺", "颱"]);
        assert_eq!(loaded.lookup("5j/"), vec!["中"]);
    }
}
