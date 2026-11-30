// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! 注音輸入引擎：微軟注音的操作方式，但不自動選字——
//! 每打完一個音（按下聲調鍵或空白鍵）就跳出候選清單讓使用者自己選。
//!
//! 中文模式下沒在打注音時按 ` 開符號表（[`crate::symbols`]），也用同一個選單選。
//!
//! 這裡不碰任何輸入法框架（TSF 等），只處理按鍵與狀態，方便測試。

use std::sync::Arc;

use crate::bopomofo::{classify, Slot, Syllable};
use crate::dict::CandidateSource;
use crate::keys::*;
use crate::symbols::{self, SYMBOL_TABLE};

/// 選字鍵：選單開著時用哪些數字鍵選字，也決定每頁幾個候選字。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionKeys {
    /// 1–9，每頁 9 個。
    #[default]
    OneToNine,
    /// 1–0，每頁 10 個，0 選第 10 個。
    OneToZero,
}

impl SelectionKeys {
    pub fn page_size(self) -> usize {
        match self {
            Self::OneToNine => 9,
            Self::OneToZero => 10,
        }
    }

    /// 數字鍵 `digit` 選的是這一頁的第幾個（從 0 開始）；不是選字鍵時為 `None`。
    pub fn index(self, digit: u8) -> Option<usize> {
        match (self, digit) {
            (_, 1..=9) => Some(usize::from(digit) - 1),
            (Self::OneToZero, 0) => Some(9),
            _ => None,
        }
    }
}

/// 一次按鍵處理的結果。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Effects {
    /// 要送出到應用程式的文字。
    pub commit: Option<String>,
    /// 要短暫顯示的提示訊息。
    pub message: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum KeyResult {
    /// 不處理，交給應用程式。
    Pass,
    /// 輸入法吃掉這個按鍵。
    Consumed(Effects),
}

impl KeyResult {
    fn consumed() -> Self {
        Self::Consumed(Effects::default())
    }

    fn commit(text: impl Into<String>) -> Self {
        Self::Consumed(Effects {
            commit: Some(text.into()),
            message: None,
        })
    }

    fn message(text: impl Into<String>) -> Self {
        Self::Consumed(Effects {
            commit: None,
            message: Some(text.into()),
        })
    }

    pub fn is_consumed(&self) -> bool {
        matches!(self, Self::Consumed(_))
    }
}

/// 畫面該顯示的狀態。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ui {
    pub composition: String,
    pub show_candidates: bool,
    /// 目前這一頁的選項（候選字，或符號表的分類、符號），照畫面上顯示的文字。
    pub candidates: Vec<String>,
    pub candidate_cursor: usize,
    /// 目前頁碼（從 0 開始）與總頁數；沒有選單時都是 0。
    pub page: usize,
    pub page_count: usize,
}

/// 選單列的是什麼，決定選了一項之後做什麼。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    /// 讀音的候選字：選了就送出。
    Syllable,
    /// 符號表的分類：選了就列出那一類的符號。
    SymbolCategories,
    /// 符號表第 n 類的符號：選了就送出。
    Symbols(usize),
}

#[derive(Clone, Debug)]
struct Candidates {
    menu: Menu,
    /// 選了要送出的文字（分類清單則是分類名稱）。
    items: Vec<String>,
    page_size: usize,
    page: usize,
    /// 目前頁面中被反白的項目。
    cursor: usize,
}

impl Candidates {
    fn page_count(&self) -> usize {
        self.items.len().div_ceil(self.page_size)
    }

    fn page_items(&self) -> &[String] {
        let start = self.page * self.page_size;
        let end = (start + self.page_size).min(self.items.len());
        &self.items[start..end]
    }

    fn next_page(&mut self) {
        self.page = (self.page + 1) % self.page_count();
        self.cursor = 0;
    }

    fn prev_page(&mut self) {
        let n = self.page_count();
        self.page = (self.page + n - 1) % n;
        self.cursor = 0;
    }

    fn cursor_down(&mut self) {
        if self.cursor + 1 < self.page_items().len() {
            self.cursor += 1;
        } else {
            self.next_page();
        }
    }

    fn cursor_up(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
        } else {
            self.prev_page();
            self.cursor = self.page_items().len().saturating_sub(1);
        }
    }

    /// 目前頁面第 `index_on_page` 個是整份選單的第幾個；超出這一頁時為 `None`。
    fn index(&self, index_on_page: usize) -> Option<usize> {
        (index_on_page < self.page_items().len())
            .then(|| self.page * self.page_size + index_on_page)
    }
}

#[derive(Clone)]
pub struct Engine {
    source: Arc<dyn CandidateSource>,
    keys: SelectionKeys,
    syllable: Syllable,
    candidates: Option<Candidates>,
    chinese: bool,
    full_width: bool,
}

impl Engine {
    pub fn new(source: Arc<dyn CandidateSource>) -> Self {
        Self {
            source,
            keys: SelectionKeys::default(),
            syllable: Syllable::default(),
            candidates: None,
            chinese: true,
            full_width: false,
        }
    }

    /// 換用另一份字表（例如使用者改了字序）；中/英、全/半形不變，正在組的字取消。
    pub fn set_source(&mut self, source: Arc<dyn CandidateSource>) {
        self.source = source;
        self.reset();
    }

    /// 換選字鍵；有改變時和 [`Engine::set_source`] 一樣取消正在組的字，沒變就什麼都不做。
    pub fn set_selection_keys(&mut self, keys: SelectionKeys) {
        if self.keys != keys {
            self.keys = keys;
            self.reset();
        }
    }

    pub fn is_chinese(&self) -> bool {
        self.chinese
    }

    pub fn is_full_width(&self) -> bool {
        self.full_width
    }

    pub fn is_composing(&self) -> bool {
        !self.syllable.is_empty() || self.candidates.is_some()
    }

    /// 清掉組字與選單。
    pub fn reset(&mut self) {
        self.syllable.clear();
        self.candidates = None;
    }

    /// 中/英切換（單按 Shift 或點語言列）。切換時取消正在組的字。
    pub fn toggle_chinese(&mut self) {
        self.chinese = !self.chinese;
        self.reset();
    }

    /// 全形/半形切換（Shift+Space 或點語言列）。
    pub fn toggle_full_width(&mut self) {
        self.full_width = !self.full_width;
    }

    pub fn ui(&self) -> Ui {
        match &self.candidates {
            Some(c) => Ui {
                composition: self.syllable.display(),
                show_candidates: true,
                candidates: c
                    .page_items()
                    .iter()
                    .map(|s| symbols::label(s).to_owned())
                    .collect(),
                candidate_cursor: c.cursor,
                page: c.page,
                page_count: c.page_count(),
            },
            None => Ui {
                composition: self.syllable.display(),
                ..Ui::default()
            },
        }
    }

    /// 處理一個按下的按鍵。
    pub fn process_key(&mut self, k: &KeyEvent) -> KeyResult {
        if k.is_modifier() {
            return KeyResult::Pass;
        }
        if k.ctrl() && !k.alt() && self.chinese && !self.is_composing() {
            // 和微軟注音一樣：Ctrl + 標點鍵 直接打出中文標點（不分全形/半形）
            if let Some(p) = k.base_char().and_then(|b| ctrl_punctuation(b, k.shift())) {
                return KeyResult::commit(p);
            }
        }
        if k.ctrl() || k.alt() {
            // 組字中不讓快捷鍵穿過去，以免打亂組字狀態
            return if self.is_composing() {
                KeyResult::consumed()
            } else {
                KeyResult::Pass
            };
        }
        if k.key_code == VK_SPACE && k.shift() {
            self.toggle_full_width();
            let msg = if self.full_width { "全形" } else { "半形" };
            return KeyResult::message(msg);
        }
        if self.candidates.is_some() {
            return self.key_in_candidates(k);
        }
        if !self.chinese {
            return self.ascii(k);
        }
        self.key_in_chinese(k)
    }

    fn key_in_candidates(&mut self, k: &KeyEvent) -> KeyResult {
        let Some(c) = self.candidates.as_mut() else {
            return KeyResult::Pass;
        };
        if let Some(i) = k.digit().and_then(|d| self.keys.index(d)) {
            return self.select(i);
        }
        match k.key_code {
            VK_RETURN => {
                let i = c.cursor;
                return self.select(i);
            }
            VK_SPACE | VK_NEXT | VK_RIGHT => c.next_page(),
            VK_PRIOR | VK_LEFT => c.prev_page(),
            VK_DOWN => c.cursor_down(),
            VK_UP => c.cursor_up(),
            VK_HOME => {
                c.page = 0;
                c.cursor = 0;
            }
            VK_END => {
                c.page = c.page_count() - 1;
                c.cursor = 0;
            }
            VK_ESCAPE => self.reset(),
            VK_BACK => match c.menu {
                // 回到注音，去掉聲調重新輸入
                Menu::Syllable => {
                    self.candidates = None;
                    self.syllable.clear_tone();
                }
                Menu::SymbolCategories => self.candidates = None,
                // 回到分類清單，反白剛才那一類
                Menu::Symbols(i) => self.open_menu(Menu::SymbolCategories, category_names(), i),
            },
            // 其他按鍵一律忽略：不自動選字
            _ => {}
        }
        KeyResult::consumed()
    }

    /// 選目前頁面的第 `index_on_page` 個（選字鍵或滑鼠點選）：分類就列出那一類的符號，
    /// 候選字或符號就送出。沒有選單或超出範圍時不做事。
    pub fn select(&mut self, index_on_page: usize) -> KeyResult {
        let Some(c) = &self.candidates else {
            return KeyResult::consumed();
        };
        let Some(i) = c.index(index_on_page) else {
            return KeyResult::consumed();
        };
        match c.menu {
            Menu::SymbolCategories => {
                let items = SYMBOL_TABLE[i].symbols.iter().map(|s| (*s).to_owned());
                self.open_menu(Menu::Symbols(i), items.collect(), 0);
                KeyResult::consumed()
            }
            Menu::Syllable | Menu::Symbols(_) => {
                let text = c.items[i].clone();
                self.reset();
                KeyResult::commit(text)
            }
        }
    }

    /// 打開選單，反白第 `highlight` 項（翻到它所在的那一頁）。
    fn open_menu(&mut self, menu: Menu, items: Vec<String>, highlight: usize) {
        let page_size = self.keys.page_size();
        self.candidates = Some(Candidates {
            menu,
            items,
            page_size,
            page: highlight / page_size,
            cursor: highlight % page_size,
        });
    }

    fn key_in_chinese(&mut self, k: &KeyEvent) -> KeyResult {
        let empty = self.syllable.is_empty();
        match k.key_code {
            VK_BACK | VK_DELETE if !empty => {
                self.syllable.pop();
                return KeyResult::consumed();
            }
            VK_ESCAPE if !empty => {
                self.reset();
                return KeyResult::consumed();
            }
            VK_SPACE if !empty => return self.open_candidates(),
            _ => {}
        }
        // 按住 Shift 的字母打英文，大小寫看 Caps Lock：關著是小寫、開著是大寫。
        // 不按 Shift 時 Caps Lock 不影響注音（使用者確認）。
        if let Some(letter) = shifted_letter(k) {
            if !empty {
                return KeyResult::consumed();
            }
            let c = if self.full_width {
                to_full_width(letter).unwrap_or(letter)
            } else {
                letter
            };
            return KeyResult::commit(c.to_string());
        }
        if let Some(base) = k.base_char() {
            if k.shift() {
                if !empty {
                    return KeyResult::consumed();
                }
                // 中文模式下 Shift + 標點一律是中文標點（與微軟注音相同），全形半形都一樣
                return match shifted_punctuation(base) {
                    Some(p) => KeyResult::commit(p),
                    None => self.ascii(k),
                };
            }
            // 符號表，全形半形都一樣；打注音到一半時和其他非注音鍵一樣忽略
            if base == '`' && empty {
                self.open_menu(Menu::SymbolCategories, category_names(), 0);
                return KeyResult::consumed();
            }
            if let Some((slot, _)) = classify(base) {
                self.syllable.insert(base);
                return if slot == Slot::Tone {
                    self.open_candidates()
                } else {
                    KeyResult::consumed()
                };
            }
            if empty && self.full_width {
                if let Some(p) = punctuation(base) {
                    return KeyResult::commit(p);
                }
            }
        }
        if empty {
            self.ascii(k)
        } else {
            // 注音還沒打完，其他按鍵不處理
            KeyResult::consumed()
        }
    }

    fn open_candidates(&mut self) -> KeyResult {
        let mut items = self.source.lookup(&self.syllable.code());
        if items.is_empty() {
            if self.syllable.is_tone_only() {
                self.syllable.clear();
            } else {
                self.syllable.clear_tone();
            }
            return KeyResult::message("沒有這個音");
        }
        // 注音本身也是一個選項，排在最後（例如 ㄟˋ：欸、ㄟˋ）
        let reading = self.syllable.display();
        if !items.contains(&reading) {
            items.push(reading);
        }
        // 只有一個選項時直接送出，不跳選單（例如 ㄋ、ˊ，字就是注音本身）
        if let [only] = items.as_slice() {
            let text = only.clone();
            self.reset();
            return KeyResult::commit(text);
        }
        self.open_menu(Menu::Syllable, items, 0);
        KeyResult::consumed()
    }

    /// 英文（或沒有對應注音的按鍵）：半形直接交給應用程式，全形則轉成全形字。
    fn ascii(&self, k: &KeyEvent) -> KeyResult {
        if self.is_composing() {
            return KeyResult::consumed();
        }
        match (self.full_width, k.printable_char()) {
            (true, Some(c)) => match to_full_width(c) {
                Some(w) => KeyResult::commit(w.to_string()),
                None => KeyResult::Pass,
            },
            _ => KeyResult::Pass,
        }
    }
}

/// Shift + 字母鍵在中文模式打出的英文字母：Caps Lock 關著是小寫，開著是大寫。
fn shifted_letter(k: &KeyEvent) -> Option<char> {
    if !k.shift() || !(0x41..=0x5A).contains(&k.key_code) {
        return None;
    }
    let upper = char::from_u32(k.key_code)?;
    Some(if k.caps_lock() {
        upper
    } else {
        upper.to_ascii_lowercase()
    })
}

fn category_names() -> Vec<String> {
    SYMBOL_TABLE.iter().map(|c| c.name.to_owned()).collect()
}

/// 中文模式下不按 Shift 的標點。
fn punctuation(base: char) -> Option<&'static str> {
    match base {
        '[' => Some("「"),
        ']' => Some("」"),
        _ => None,
    }
}

/// 中文模式下 Shift + 按鍵的標點。
fn shifted_punctuation(base: char) -> Option<&'static str> {
    match base {
        ',' => Some("《"),
        '.' => Some("》"),
        '/' => Some("？"),
        ';' => Some("："),
        '\'' => Some("＂"),
        '1' => Some("！"),
        '2' => Some("＠"),
        '3' => Some("＃"),
        '4' => Some("＄"),
        '5' => Some("％"),
        '6' => Some("＾"),
        '7' => Some("＆"),
        '8' => Some("＊"),
        '9' => Some("（"),
        '0' => Some("）"),
        '[' => Some("『"),
        ']' => Some("』"),
        _ => None,
    }
}

/// 中文模式下 Ctrl (+ Shift) + 按鍵的標點。
fn ctrl_punctuation(base: char, shift: bool) -> Option<&'static str> {
    if shift {
        return match base {
            ';' => Some("："),
            '/' => Some("？"),
            '1' => Some("！"),
            '9' => Some("（"),
            '0' => Some("）"),
            '[' => Some("『"),
            ']' => Some("』"),
            _ => None,
        };
    }
    match base {
        ',' => Some("，"),
        '.' => Some("。"),
        '\'' => Some("、"),
        ';' => Some("；"),
        '[' => Some("「"),
        ']' => Some("」"),
        _ => None,
    }
}

fn to_full_width(c: char) -> Option<char> {
    match c {
        ' ' => Some('\u{3000}'),
        '!'..='~' => char::from_u32(c as u32 + 0xFEE0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::CinDict;

    const TABLE: &str = "%chardef begin\nw96 台\nw96 臺\nw96 抬\nw96 苔\nw96 颱\nw96 檯\nw96 跆\nw96 邰\nw96 駘\nw96 鮐\nw96 炱\n5j/ 中\n5j/ 鐘\n3 ˇ\ns ㄋ\no4 欸\n%chardef end\n";

    fn engine() -> Engine {
        Engine::new(Arc::new(CinDict::parse(TABLE)))
    }

    /// 依按鍵字元產生事件（只含不需 Shift 的按鍵）。
    fn key(c: char) -> KeyEvent {
        let vk = match c {
            'a'..='z' => c.to_ascii_uppercase() as u32,
            '0'..='9' => c as u32,
            ',' => 0xBC,
            '-' => 0xBD,
            '.' => 0xBE,
            '/' => 0xBF,
            ';' => 0xBA,
            '[' => 0xDB,
            ']' => 0xDD,
            '`' => 0xC0,
            ' ' => VK_SPACE,
            _ => panic!("unsupported key {c}"),
        };
        KeyEvent::new(vk, c as u32)
    }

    fn vk(code: u32) -> KeyEvent {
        KeyEvent::new(code, 0)
    }

    fn type_keys(e: &mut Engine, keys: &str) -> Vec<KeyResult> {
        keys.chars().map(|c| e.process_key(&key(c))).collect()
    }

    fn committed(r: &KeyResult) -> Option<&str> {
        match r {
            KeyResult::Consumed(Effects {
                commit: Some(s), ..
            }) => Some(s),
            _ => None,
        }
    }

    #[test]
    fn tone_key_opens_menu_without_auto_select() {
        let mut e = engine();
        let results = type_keys(&mut e, "w96");
        assert!(results.iter().all(KeyResult::is_consumed));
        assert!(results.iter().all(|r| committed(r).is_none()));
        let ui = e.ui();
        assert_eq!(ui.composition, "ㄊㄞˊ");
        assert!(ui.show_candidates);
        assert_eq!(ui.candidates.len(), 9);
        assert_eq!(ui.candidates[0], "台");
    }

    #[test]
    fn single_candidate_commits_without_menu() {
        let mut e = engine();
        // ˇ 單獨打：只有一個候選字
        let r = e.process_key(&key('3'));
        assert_eq!(committed(&r), Some("ˇ"));
        assert!(!e.is_composing());
        // ㄋ + 空白（一聲）：只有一個候選字
        type_keys(&mut e, "s");
        let r = e.process_key(&key(' '));
        assert_eq!(committed(&r), Some("ㄋ"));
        assert_eq!(e.ui(), Ui::default());
    }

    #[test]
    fn reading_itself_is_an_option() {
        let mut e = engine();
        // ㄟˋ 只有「欸」一個字，但注音本身也能選，所以跳選單
        type_keys(&mut e, "o4");
        assert_eq!(e.ui().candidates, vec!["欸", "ㄟˋ"]);
        let r = e.process_key(&key('2'));
        assert_eq!(committed(&r), Some("ㄟˋ"));
    }

    #[test]
    fn number_key_selects_and_commits() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        let r = e.process_key(&key('2'));
        assert_eq!(committed(&r), Some("臺"));
        assert!(!e.is_composing());
        assert_eq!(e.ui(), Ui::default());
    }

    #[test]
    fn space_is_first_tone() {
        let mut e = engine();
        type_keys(&mut e, "5j/ ");
        assert_eq!(e.ui().candidates, vec!["中", "鐘", "ㄓㄨㄥ"]);
    }

    #[test]
    fn space_pages_and_wraps_in_menu() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        e.process_key(&key(' '));
        assert_eq!(e.ui().candidates, vec!["鮐", "炱", "ㄊㄞˊ"]);
        let r = e.process_key(&key('2'));
        assert_eq!(committed(&r), Some("炱"));
        type_keys(&mut e, "w96");
        e.process_key(&key(' '));
        e.process_key(&key(' '));
        assert_eq!(e.ui().candidates[0], "台");
    }

    #[test]
    fn ui_reports_page_position() {
        let mut e = engine();
        assert_eq!((e.ui().page, e.ui().page_count), (0, 0));
        type_keys(&mut e, "w96");
        assert_eq!((e.ui().page, e.ui().page_count), (0, 2));
        e.process_key(&vk(VK_NEXT));
        assert_eq!((e.ui().page, e.ui().page_count), (1, 2));
    }

    #[test]
    fn select_picks_from_current_page() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        e.process_key(&vk(VK_NEXT));
        assert_eq!(committed(&e.select(5)), None);
        assert!(e.ui().show_candidates);
        assert_eq!(committed(&e.select(1)), Some("炱"));
        assert!(!e.is_composing());
    }

    #[test]
    fn arrows_and_enter_select() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        e.process_key(&vk(VK_DOWN));
        e.process_key(&vk(VK_DOWN));
        assert_eq!(e.ui().candidate_cursor, 2);
        e.process_key(&vk(VK_UP));
        let r = e.process_key(&vk(VK_RETURN));
        assert_eq!(committed(&r), Some("臺"));
    }

    #[test]
    fn other_keys_never_auto_select() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        // 打下一個字的注音不會把第一個候選字送出
        let r = e.process_key(&key('w'));
        assert_eq!(r, KeyResult::consumed());
        assert!(e.ui().show_candidates);
    }

    #[test]
    fn one_to_zero_pages_by_ten_and_zero_picks_the_tenth() {
        let mut e = engine();
        e.set_selection_keys(SelectionKeys::OneToZero);
        type_keys(&mut e, "w96");
        let ui = e.ui();
        assert_eq!(ui.candidates.len(), 10);
        assert_eq!((ui.page, ui.page_count), (0, 2));
        e.process_key(&vk(VK_NEXT));
        assert_eq!(e.ui().candidates, vec!["炱", "ㄊㄞˊ"]);
        e.process_key(&vk(VK_PRIOR));
        let r = e.process_key(&key('0'));
        assert_eq!(committed(&r), Some("鮐"));
        // the number pad's 0 too
        type_keys(&mut e, "w96");
        assert_eq!(committed(&e.process_key(&vk(0x60))), Some("鮐"));
    }

    #[test]
    fn zero_is_ignored_with_one_to_nine() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        let r = e.process_key(&key('0'));
        assert_eq!(r, KeyResult::consumed());
        let ui = e.ui();
        assert!(ui.show_candidates);
        assert_eq!((ui.page, ui.candidates.len()), (0, 9));
    }

    #[test]
    fn changing_selection_keys_cancels_only_when_they_change() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        e.set_selection_keys(SelectionKeys::OneToNine);
        assert!(e.ui().show_candidates, "the same keys keep the menu");
        e.set_selection_keys(SelectionKeys::OneToZero);
        assert!(!e.is_composing());
        type_keys(&mut e, "w96");
        assert_eq!(e.ui().candidates.len(), 10);
    }

    #[test]
    fn selection_key_beyond_page_is_ignored() {
        let mut e = engine();
        type_keys(&mut e, "5j/ ");
        let r = e.process_key(&key('5'));
        assert_eq!(committed(&r), None);
        assert!(e.ui().show_candidates);
    }

    #[test]
    fn backspace_in_menu_returns_to_bopomofo() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        e.process_key(&vk(VK_BACK));
        let ui = e.ui();
        assert!(!ui.show_candidates);
        assert_eq!(ui.composition, "ㄊㄞ");
        e.process_key(&vk(VK_BACK));
        assert_eq!(e.ui().composition, "ㄊ");
    }

    #[test]
    fn escape_cancels() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        e.process_key(&vk(VK_ESCAPE));
        assert!(!e.is_composing());
        type_keys(&mut e, "w9");
        e.process_key(&vk(VK_ESCAPE));
        assert!(!e.is_composing());
        assert_eq!(e.process_key(&vk(VK_ESCAPE)), KeyResult::Pass);
    }

    #[test]
    fn unknown_reading_keeps_syllable_without_tone() {
        let mut e = engine();
        let r = type_keys(&mut e, "w94").pop();
        assert!(matches!(
            r,
            Some(KeyResult::Consumed(Effects {
                message: Some(_),
                ..
            }))
        ));
        assert_eq!(e.ui().composition, "ㄊㄞ");
        assert!(!e.ui().show_candidates);
    }

    #[test]
    fn empty_keys_pass_through() {
        let mut e = engine();
        assert_eq!(e.process_key(&key(' ')), KeyResult::Pass);
        assert_eq!(e.process_key(&vk(VK_RETURN)), KeyResult::Pass);
        assert_eq!(e.process_key(&vk(VK_BACK)), KeyResult::Pass);
        assert_eq!(e.process_key(&vk(VK_SHIFT)), KeyResult::Pass);
    }

    #[test]
    fn english_mode_passes_and_full_width_converts() {
        let mut e = engine();
        e.toggle_chinese();
        assert_eq!(e.process_key(&key('a')), KeyResult::Pass);
        let shift_space = KeyEvent::new(VK_SPACE, ' ' as u32).with_down(VK_SHIFT);
        assert!(e.process_key(&shift_space).is_consumed());
        assert!(e.is_full_width());
        assert_eq!(committed(&e.process_key(&key('a'))), Some("ａ"));
    }

    #[test]
    fn caps_lock_leaves_letters_typing_bopomofo() {
        let mut e = engine();
        let caps_w = KeyEvent::new(0x57, 'W' as u32).with_toggled(VK_CAPITAL);
        assert!(e.process_key(&caps_w).is_consumed());
        assert!(e.is_composing());
    }

    #[test]
    fn shift_letters_type_english_cased_by_caps_lock() {
        let mut e = engine();
        let shift_a = KeyEvent::new(0x41, 'A' as u32).with_down(VK_SHIFT);
        assert_eq!(committed(&e.process_key(&shift_a)), Some("a"));
        let shift_caps_a = KeyEvent::new(0x41, 'a' as u32)
            .with_down(VK_SHIFT)
            .with_toggled(VK_CAPITAL);
        assert_eq!(committed(&e.process_key(&shift_caps_a)), Some("A"));
        assert!(!e.is_composing());
        e.toggle_full_width();
        assert_eq!(committed(&e.process_key(&shift_a)), Some("ａ"));
        assert_eq!(committed(&e.process_key(&shift_caps_a)), Some("Ａ"));
    }

    #[test]
    fn shift_letters_wait_while_a_syllable_is_typed() {
        let mut e = engine();
        e.process_key(&key('w'));
        let shift_a = KeyEvent::new(0x41, 'A' as u32).with_down(VK_SHIFT);
        assert!(e.process_key(&shift_a).is_consumed());
        assert!(e.is_composing());
    }

    #[test]
    fn punctuation_full_width() {
        let mut e = engine();
        e.toggle_full_width();
        let shift_comma = KeyEvent::new(0xBC, '<' as u32).with_down(VK_SHIFT);
        assert_eq!(committed(&e.process_key(&shift_comma)), Some("《"));
        assert_eq!(committed(&e.process_key(&key('['))), Some("「"));
        let shift_2 = KeyEvent::new(0x32, '@' as u32).with_down(VK_SHIFT);
        assert_eq!(committed(&e.process_key(&shift_2)), Some("＠"));
    }

    #[test]
    fn chinese_shift_symbols_are_full_width_even_in_half_width() {
        let mut e = engine();
        let typed = |e: &mut Engine, vk: u32, c: char| {
            let k = KeyEvent::new(vk, c as u32).with_down(VK_SHIFT);
            committed(&e.process_key(&k)).map(str::to_owned)
        };
        let keys = [
            (0xBC, '<'),
            (0xBE, '>'),
            (0xBF, '?'),
            (0xBA, ':'),
            (0xDE, '"'),
            (0x31, '!'),
            (0x32, '@'),
            (0x33, '#'),
            (0x34, '$'),
            (0x35, '%'),
            (0x36, '^'),
            (0x37, '&'),
            (0x38, '*'),
            (0x39, '('),
            (0x30, ')'),
        ];
        let out: String = keys
            .iter()
            .map(|&(vk, c)| typed(&mut e, vk, c).unwrap_or_default())
            .collect();
        assert_eq!(out, "《》？：＂！＠＃＄％＾＆＊（）");
        assert_eq!(e.process_key(&key('[')), KeyResult::Pass);
    }

    #[test]
    fn english_shift_symbols_stay_half_width() {
        let mut e = engine();
        e.toggle_chinese();
        let shift_comma = KeyEvent::new(0xBC, '<' as u32).with_down(VK_SHIFT);
        assert_eq!(e.process_key(&shift_comma), KeyResult::Pass);
        let shift_2 = KeyEvent::new(0x32, '@' as u32).with_down(VK_SHIFT);
        assert_eq!(e.process_key(&shift_2), KeyResult::Pass);
    }

    #[test]
    fn ctrl_punctuation_in_chinese_mode() {
        let mut e = engine();
        let ctrl_comma = KeyEvent::new(0xBC, 0).with_down(VK_CONTROL);
        assert_eq!(committed(&e.process_key(&ctrl_comma)), Some("，"));
        let ctrl_period = KeyEvent::new(0xBE, 0).with_down(VK_CONTROL);
        assert_eq!(committed(&e.process_key(&ctrl_period)), Some("。"));
        let ctrl_shift_slash = KeyEvent::new(0xBF, 0)
            .with_down(VK_CONTROL)
            .with_down(VK_SHIFT);
        assert_eq!(committed(&e.process_key(&ctrl_shift_slash)), Some("？"));
        // 英文模式不攔，讓應用程式的 Ctrl+, 快捷鍵照常
        e.toggle_chinese();
        assert_eq!(e.process_key(&ctrl_comma), KeyResult::Pass);
    }

    #[test]
    fn ctrl_shortcuts_pass_when_idle() {
        let mut e = engine();
        let ctrl_c = KeyEvent::new(0x43, 3).with_down(VK_CONTROL);
        assert_eq!(e.process_key(&ctrl_c), KeyResult::Pass);
        type_keys(&mut e, "w");
        assert!(e.process_key(&ctrl_c).is_consumed());
    }

    #[test]
    fn backtick_opens_the_symbol_categories() {
        let mut e = engine();
        assert_eq!(e.process_key(&key('`')), KeyResult::consumed());
        let ui = e.ui();
        assert_eq!(ui.composition, "");
        assert!(ui.show_candidates);
        assert_eq!(
            ui.candidates.join(" "),
            "標點 括號 直式括號 圖形 箭頭 單位 數學 框線 方塊"
        );
        assert_eq!((ui.page, ui.page_count), (0, 2));
    }

    #[test]
    fn picking_a_category_lists_its_symbols_and_picking_a_symbol_commits_it() {
        let mut e = engine();
        e.process_key(&key('`'));
        assert_eq!(e.process_key(&key('2')), KeyResult::consumed());
        assert_eq!(
            e.ui().candidates,
            vec!["（", "）", "《", "》", "〈", "〉", "【", "】", "｛"]
        );
        let r = e.process_key(&key('3'));
        assert_eq!(committed(&r), Some("《"));
        assert!(!e.is_composing());
        assert_eq!(e.ui(), Ui::default());
    }

    #[test]
    fn clicking_and_enter_work_in_the_symbol_table() {
        let mut e = engine();
        e.process_key(&key('`'));
        assert_eq!(committed(&e.select(4)), None);
        assert_eq!(e.ui().candidates[0], "→");
        e.process_key(&vk(VK_DOWN));
        assert_eq!(committed(&e.process_key(&vk(VK_RETURN))), Some("←"));
    }

    #[test]
    fn backspace_steps_back_through_the_symbol_table() {
        let mut e = engine();
        e.process_key(&key('`'));
        e.process_key(&vk(VK_NEXT));
        e.process_key(&key('2'));
        assert_eq!(e.ui().candidates[0], "Α");
        e.process_key(&vk(VK_BACK));
        // back on the categories, at the one it came from
        let ui = e.ui();
        assert_eq!(ui.candidates, vec!["數字", "希臘字母"]);
        assert_eq!((ui.page, ui.candidate_cursor), (1, 1));
        e.process_key(&vk(VK_BACK));
        assert!(!e.is_composing());
        assert_eq!(e.ui(), Ui::default());
        assert_eq!(e.process_key(&vk(VK_BACK)), KeyResult::Pass);
    }

    #[test]
    fn escape_closes_the_symbol_table() {
        let mut e = engine();
        e.process_key(&key('`'));
        e.process_key(&key('1'));
        assert!(e.process_key(&vk(VK_ESCAPE)).is_consumed());
        assert!(!e.is_composing());
        assert_eq!(e.ui(), Ui::default());
    }

    #[test]
    fn backtick_is_ignored_while_typing_a_syllable() {
        let mut e = engine();
        type_keys(&mut e, "w9");
        assert_eq!(e.process_key(&key('`')), KeyResult::consumed());
        let ui = e.ui();
        assert_eq!(ui.composition, "ㄊㄞ");
        assert!(!ui.show_candidates);
    }

    #[test]
    fn backtick_passes_with_shift_and_in_english_mode() {
        let mut e = engine();
        let tilde = KeyEvent::new(0xC0, '~' as u32).with_down(VK_SHIFT);
        assert_eq!(e.process_key(&tilde), KeyResult::Pass);
        e.toggle_chinese();
        assert_eq!(e.process_key(&key('`')), KeyResult::Pass);
        assert!(!e.is_composing());
    }

    #[test]
    fn symbol_table_wins_over_full_width_in_chinese_mode() {
        let mut e = engine();
        e.toggle_full_width();
        e.process_key(&key('`'));
        assert!(e.ui().show_candidates);
        e.toggle_chinese();
        assert_eq!(committed(&e.process_key(&key('`'))), Some("｀"));
    }

    #[test]
    fn symbol_categories_page_with_the_selection_keys() {
        let mut e = engine();
        e.process_key(&key('`'));
        e.process_key(&vk(VK_NEXT));
        let ui = e.ui();
        assert_eq!(ui.candidates, vec!["數字", "希臘字母"]);
        assert_eq!((ui.page, ui.page_count), (1, 2));
        e.process_key(&key('1'));
        assert_eq!(e.ui().candidates[0], "〡");

        let mut e = engine();
        e.set_selection_keys(SelectionKeys::OneToZero);
        e.process_key(&key('`'));
        let ui = e.ui();
        assert_eq!(ui.candidates.len(), 10);
        assert_eq!((ui.page, ui.page_count), (0, 2));
        e.process_key(&key('0'));
        assert_eq!(e.ui().candidates[0], "〡");
        e.process_key(&vk(VK_BACK));
        e.process_key(&vk(VK_NEXT));
        assert_eq!(e.ui().candidates, vec!["希臘字母"]);
    }

    #[test]
    fn ideographic_space_shows_a_label_but_commits_the_space() {
        let mut e = engine();
        e.process_key(&key('`'));
        e.process_key(&key('1'));
        assert_eq!(e.ui().candidates[..3], ["（全形空白）", "，", "、"]);
        assert_eq!(committed(&e.process_key(&key('1'))), Some("\u{3000}"));
    }

    #[test]
    fn toggle_language_clears_composition() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        e.toggle_chinese();
        assert!(!e.is_composing());
        assert!(!e.is_chinese());
    }
}
