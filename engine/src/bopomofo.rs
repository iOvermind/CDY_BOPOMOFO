// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! 標準（大千）注音鍵盤配置與音節組字。

/// 注音符號在一個音節中的位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// 聲母 ㄅ-ㄙ
    Initial = 0,
    /// 介音 ㄧㄨㄩ
    Medial = 1,
    /// 韻母 ㄚ-ㄦ
    Final = 2,
    /// 聲調 ˊˇˋ˙（一聲不打）
    Tone = 3,
}

use Slot::*;

/// 大千式配置：(按鍵, 注音符號, 位置)
const LAYOUT: &[(char, char, Slot)] = &[
    ('1', 'ㄅ', Initial),
    ('q', 'ㄆ', Initial),
    ('a', 'ㄇ', Initial),
    ('z', 'ㄈ', Initial),
    ('2', 'ㄉ', Initial),
    ('w', 'ㄊ', Initial),
    ('s', 'ㄋ', Initial),
    ('x', 'ㄌ', Initial),
    ('e', 'ㄍ', Initial),
    ('d', 'ㄎ', Initial),
    ('c', 'ㄏ', Initial),
    ('r', 'ㄐ', Initial),
    ('f', 'ㄑ', Initial),
    ('v', 'ㄒ', Initial),
    ('5', 'ㄓ', Initial),
    ('t', 'ㄔ', Initial),
    ('g', 'ㄕ', Initial),
    ('b', 'ㄖ', Initial),
    ('y', 'ㄗ', Initial),
    ('h', 'ㄘ', Initial),
    ('n', 'ㄙ', Initial),
    ('u', 'ㄧ', Medial),
    ('j', 'ㄨ', Medial),
    ('m', 'ㄩ', Medial),
    ('8', 'ㄚ', Final),
    ('i', 'ㄛ', Final),
    ('k', 'ㄜ', Final),
    (',', 'ㄝ', Final),
    ('9', 'ㄞ', Final),
    ('o', 'ㄟ', Final),
    ('l', 'ㄠ', Final),
    ('.', 'ㄡ', Final),
    ('0', 'ㄢ', Final),
    ('p', 'ㄣ', Final),
    (';', 'ㄤ', Final),
    ('/', 'ㄥ', Final),
    ('-', 'ㄦ', Final),
    ('6', 'ˊ', Tone),
    ('3', 'ˇ', Tone),
    ('4', 'ˋ', Tone),
    ('7', '˙', Tone),
];

/// 查詢按鍵對應的注音符號與位置。
pub fn classify(key: char) -> Option<(Slot, char)> {
    LAYOUT
        .iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, sym, slot)| (*slot, *sym))
}

/// 把注音符號寫法（例如 `"ㄊㄞˊ"`）轉成字表查詢碼（`"w96"`）。
/// 一聲可以寫 `ˉ` 或不寫。不是合法音節時回傳 `None`。
pub fn code_from_bopomofo(reading: &str) -> Option<String> {
    let mut syllable = Syllable::default();
    for sym in reading.chars().filter(|c| *c != 'ˉ') {
        let (key, slot) = LAYOUT
            .iter()
            .find(|(_, s, _)| *s == sym)
            .map(|(k, _, slot)| (*k, *slot))?;
        if syllable.keys[slot as usize].is_some() {
            return None;
        }
        syllable.keys[slot as usize] = Some(key);
    }
    (!syllable.is_empty()).then(|| syllable.code())
}

/// 正在輸入中的一個音節，每個位置記錄對應的按鍵。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Syllable {
    keys: [Option<char>; 4],
}

impl Syllable {
    pub fn is_empty(&self) -> bool {
        self.keys.iter().all(Option::is_none)
    }

    /// 放入一個注音按鍵；同位置已有符號時直接取代（與微軟注音相同）。
    /// 回傳 `false` 表示不是注音按鍵。
    pub fn insert(&mut self, key: char) -> bool {
        match classify(key) {
            Some((slot, _)) => {
                self.keys[slot as usize] = Some(key);
                true
            }
            None => false,
        }
    }

    /// 刪除最後一個位置的符號（聲調 → 韻 → 介 → 聲）。
    pub fn pop(&mut self) {
        if let Some(k) = self.keys.iter_mut().rev().find(|k| k.is_some()) {
            *k = None;
        }
    }

    pub fn clear(&mut self) {
        self.keys = [None; 4];
    }

    pub fn clear_tone(&mut self) {
        self.keys[Tone as usize] = None;
    }

    /// 只有聲調、沒有其他符號。
    pub fn is_tone_only(&self) -> bool {
        self.keys[..3].iter().all(Option::is_none) && self.keys[Tone as usize].is_some()
    }

    /// 字表 (.cin) 用的查詢碼：依位置串接按鍵，一聲不加聲調鍵。
    pub fn code(&self) -> String {
        self.keys.iter().flatten().collect()
    }

    /// 顯示在組字區的注音符號。
    pub fn display(&self) -> String {
        self.keys
            .iter()
            .flatten()
            .filter_map(|k| classify(*k).map(|(_, sym)| sym))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn syllable(keys: &str) -> Syllable {
        let mut s = Syllable::default();
        for k in keys.chars() {
            assert!(s.insert(k));
        }
        s
    }

    #[test]
    fn builds_code_in_slot_order() {
        // 打字順序不同，查詢碼仍依聲/介/韻/調排列
        let s = syllable("96w");
        assert_eq!(s.code(), "w96");
        assert_eq!(s.display(), "ㄊㄞˊ");
    }

    #[test]
    fn same_slot_replaces() {
        let s = syllable("wq9");
        assert_eq!(s.display(), "ㄆㄞ");
    }

    #[test]
    fn pop_removes_last_slot() {
        let mut s = syllable("5j/4");
        s.pop();
        assert_eq!(s.display(), "ㄓㄨㄥ");
        s.pop();
        s.pop();
        s.pop();
        assert!(s.is_empty());
        s.pop();
        assert!(s.is_empty());
    }

    #[test]
    fn bopomofo_to_code() {
        assert_eq!(code_from_bopomofo("ㄊㄞˊ").as_deref(), Some("w96"));
        assert_eq!(code_from_bopomofo("ㄓㄨㄥ").as_deref(), Some("5j/"));
        assert_eq!(code_from_bopomofo("ㄓㄨㄥˉ").as_deref(), Some("5j/"));
        assert_eq!(code_from_bopomofo("ㄊㄆ"), None);
        assert_eq!(code_from_bopomofo("abc"), None);
        assert_eq!(code_from_bopomofo(""), None);
    }

    #[test]
    fn non_bopomofo_key_rejected() {
        let mut s = Syllable::default();
        assert!(!s.insert('['));
        assert!(s.is_empty());
    }
}
