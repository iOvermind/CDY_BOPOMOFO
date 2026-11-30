// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! 注音輸入引擎：微軟注音的操作方式，但不自動選字——
//! 每打完一個音（按下聲調鍵或空白鍵）就跳出候選字選單讓使用者自己選。
//!
//! 這裡不碰任何輸入法框架（TSF 等），只處理按鍵與狀態，方便測試。

use std::sync::Arc;

use crate::bopomofo::{classify, Slot, Syllable};
use crate::dict::CandidateSource;
use crate::keys::*;

/// 每頁候選字數，對應選字鍵 1-9。
pub const PAGE_SIZE: usize = 9;
pub const SEL_KEYS: &str = "123456789";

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
    /// 目前這一頁的候選字。
    pub candidates: Vec<String>,
    pub candidate_cursor: usize,
    /// 目前頁碼（從 0 開始）與總頁數；沒有選單時都是 0。
    pub page: usize,
    pub page_count: usize,
}

#[derive(Clone, Debug)]
struct Candidates {
    items: Vec<String>,
    page: usize,
    /// 目前頁面中被反白的項目。
    cursor: usize,
}

impl Candidates {
    fn page_count(&self) -> usize {
        self.items.len().div_ceil(PAGE_SIZE)
    }

    fn page_items(&self) -> &[String] {
        let start = self.page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(self.items.len());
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

    /// 取得目前頁面第 `index` 個候選字。
    fn on_page(&self, index: usize) -> Option<&str> {
        self.page_items().get(index).map(String::as_str)
    }
}

#[derive(Clone)]
pub struct Engine {
    source: Arc<dyn CandidateSource>,
    syllable: Syllable,
    candidates: Option<Candidates>,
    chinese: bool,
    full_width: bool,
}

impl Engine {
    pub fn new(source: Arc<dyn CandidateSource>) -> Self {
        Self {
            source,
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
                candidates: c.page_items().to_vec(),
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
        if let Some(i) = k.selection_index() {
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
            VK_BACK => {
                // 回到注音，去掉聲調重新輸入
                self.candidates = None;
                self.syllable.clear_tone();
            }
            // 其他按鍵一律忽略：不自動選字
            _ => {}
        }
        KeyResult::consumed()
    }

    /// 選目前頁面的第 `index_on_page` 個候選字（選字鍵或滑鼠點選）。沒有選單或超出範圍時不做事。
    pub fn select(&mut self, index_on_page: usize) -> KeyResult {
        let chosen = self
            .candidates
            .as_ref()
            .and_then(|c| c.on_page(index_on_page))
            .map(str::to_owned);
        match chosen {
            Some(text) => {
                self.reset();
                KeyResult::commit(text)
            }
            None => KeyResult::consumed(),
        }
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
        // 大寫鎖定時打英文（與微軟注音相同）
        let letter = (0x41..=0x5A).contains(&k.key_code);
        if letter && (k.shift() || k.caps_lock()) {
            return if empty {
                self.ascii(k)
            } else {
                KeyResult::consumed()
            };
        }
        if let Some(base) = k.base_char() {
            if k.shift() {
                if !empty {
                    return KeyResult::consumed();
                }
                // 中文標點只在全形時使用；半形就送出原本的半形符號
                return match shifted_punctuation(base).filter(|_| self.full_width) {
                    Some(p) => KeyResult::commit(p),
                    None => self.ascii(k),
                };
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
        self.candidates = Some(Candidates {
            items,
            page: 0,
            cursor: 0,
        });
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
        ',' => Some("，"),
        '.' => Some("。"),
        '/' => Some("？"),
        ';' => Some("："),
        '1' => Some("！"),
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
        assert_eq!(ui.candidates.len(), PAGE_SIZE);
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
    fn caps_lock_and_shift_letters_type_english() {
        let mut e = engine();
        let caps_a = KeyEvent::new(0x41, 'A' as u32).with_toggled(VK_CAPITAL);
        assert_eq!(e.process_key(&caps_a), KeyResult::Pass);
        let shift_a = KeyEvent::new(0x41, 'A' as u32).with_down(VK_SHIFT);
        assert_eq!(e.process_key(&shift_a), KeyResult::Pass);
        assert!(!e.is_composing());
    }

    #[test]
    fn punctuation_full_width() {
        let mut e = engine();
        e.toggle_full_width();
        let shift_comma = KeyEvent::new(0xBC, '<' as u32).with_down(VK_SHIFT);
        assert_eq!(committed(&e.process_key(&shift_comma)), Some("，"));
        assert_eq!(committed(&e.process_key(&key('['))), Some("「"));
        let shift_2 = KeyEvent::new(0x32, '@' as u32).with_down(VK_SHIFT);
        assert_eq!(committed(&e.process_key(&shift_2)), Some("＠"));
    }

    #[test]
    fn punctuation_half_width_passes_ascii() {
        let mut e = engine();
        let shift_1 = KeyEvent::new(0x31, '!' as u32).with_down(VK_SHIFT);
        assert_eq!(e.process_key(&shift_1), KeyResult::Pass);
        let shift_2 = KeyEvent::new(0x32, '@' as u32).with_down(VK_SHIFT);
        assert_eq!(e.process_key(&shift_2), KeyResult::Pass);
        assert_eq!(e.process_key(&key('[')), KeyResult::Pass);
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
    fn toggle_language_clears_composition() {
        let mut e = engine();
        type_keys(&mut e, "w96");
        e.toggle_chinese();
        assert!(!e.is_composing());
        assert!(!e.is_chinese());
    }
}
