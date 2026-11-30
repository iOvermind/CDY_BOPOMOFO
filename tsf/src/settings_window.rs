// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The settings window (the 設定視窗 of the demo page): 一般 (色彩模式, 輔色, 候選字大小,
//! Shift 切換) and 候選清單 (browse every reading; reorder, add and delete characters).
//!
//! It runs in its own process, `rundll32 cdy_bopomofo.dll,OpenSettings`, started by
//! [`launch`] from the taskbar menu or from Windows Settings (`ITfFnConfigure`), so it
//! never lives inside the application the user is typing in. Only one is open at a time.
//!
//! Drawing is Direct2D like the popups. Each paint and each mouse event builds a
//! [`Scene`]: the shapes to draw and the regions that react to the mouse.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use windows::core::{w, PCSTR, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, BOOL, ERROR_CLASS_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR,
    VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateCaret, CreateWindowExW, DefWindowProcW, DestroyCaret,
    DispatchMessageW, FindWindowW, GetClientRect, GetMessageW, GetWindowLongPtrW, IsIconic,
    KillTimer, LoadCursorW, PostQuitMessage, RegisterClassExW, SendMessageW, SetCaretPos,
    SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, ASFW_ANY, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT,
    GWLP_USERDATA, HTCLIENT, ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZENS,
    MINMAXINFO, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SW_RESTORE, SW_SHOW, WM_CHAR,
    WM_DESTROY, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SETCURSOR, WM_SETFOCUS, WM_SETICON, WM_SETTINGCHANGE,
    WM_SIZE, WM_THEMECHANGED, WM_TIMER, WNDCLASSEXW, WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
};

use crate::com;
use crate::dictionary;
use crate::layout::Rect;
use crate::order::{self, OrderModel, Query};
use crate::popup::{Canvas, Font, Graphics};
use crate::settings::{ColorMode, Settings};
use crate::theme::{Palette, Rgba, WindowPalette};

pub const CLASS: PCWSTR = w!("CDY_BOPOMOFO_Settings");
const TITLE: &str = "CDY_BOPOMOFO 設定";

const NAV_W: f32 = 220.0;
const PAD_L: f32 = 20.0;
const PAD_R: f32 = 28.0;
const START_SIZE: (f32, f32) = (980.0, 700.0);
const MIN_SIZE: (f32, f32) = (860.0, 520.0);
const ROW_H: f32 = 44.0;
const ROW_GAP: f32 = 2.0;
const CARET_TIMER: usize = 1;
const COPY_TIMER: usize = 2;
const CF_UNICODETEXT: u32 = 13;

/// Starts the settings window in its own process (or brings the open one forward).
pub fn launch() {
    let Some(dll) = com::module_path() else {
        com::log("settings: cannot find the DLL");
        return;
    };
    let system = std::env::var_os("SystemRoot").map_or_else(
        || std::path::PathBuf::from("C:\\Windows"),
        std::path::PathBuf::from,
    );
    let rundll = system.join("System32").join("rundll32.exe");
    // SAFETY: plain Win32 call; lets the new process take the foreground.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    use std::os::windows::process::CommandExt;
    let spawned = std::process::Command::new(rundll)
        .raw_arg(format!("\"{}\",OpenSettings", dll.display()))
        .spawn();
    match spawned {
        Ok(_) => com::log("settings window launched"),
        Err(e) => com::log(&format!("cannot start the settings window: {e}")),
    }
}

/// `rundll32 cdy_bopomofo.dll,OpenSettings`: runs the settings window until it closes.
///
/// # Safety
/// Called by rundll32 with its usual arguments (none are used).
#[no_mangle]
pub unsafe extern "system" fn OpenSettings(_hwnd: HWND, _inst: HINSTANCE, _cmd: PCSTR, _show: i32) {
    com::guard("OpenSettings", || (), || {
        // SAFETY: plain Win32 calls on this process's own new thread state.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            if let Ok(existing) = FindWindowW(CLASS, PCWSTR::null()) {
                if !existing.is_invalid() {
                    if IsIconic(existing).as_bool() {
                        let _ = ShowWindow(existing, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(existing);
                    return;
                }
            }
        }
        if let Err(e) = run() {
            com::log(&format!("settings window: {e}"));
        }
    });
}

fn run() -> windows::core::Result<()> {
    let window = Rc::new(Window::new()?);
    let instance = HINSTANCE(com::module().0);
    // SAFETY: class and window creation with valid arguments. The window keeps one Rc
    // (lpParam, stored at WM_NCCREATE, released at WM_NCDESTROY).
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(windows::core::Error::from_win32());
        }
        let raw = Rc::into_raw(window.clone());
        let title: Vec<u16> = com::wide(TITLE);
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            CLASS,
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            HWND::default(),
            None,
            instance,
            Some(raw as *const _),
        );
        let hwnd = match hwnd {
            Ok(h) => h,
            Err(e) => {
                if Rc::strong_count(&window) > 1 {
                    drop(Rc::from_raw(raw));
                }
                return Err(e);
            }
        };
        window.hwnd.set(hwnd);
        let dpi = GetDpiForWindow(hwnd).max(96);
        window.gfx.set_dpi(dpi);
        let scale = dpi as f32 / 96.0;
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            0,
            0,
            (START_SIZE.0 * scale) as i32,
            (START_SIZE.1 * scale) as i32,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        window.apply_frame_colors();
        if let Ok(icon) = crate::langbar::tile_icon("注", (32.0 * scale) as i32) {
            SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(icon.0 as isize));
        }
        if let Ok(icon) = crate::langbar::tile_icon("注", (16.0 * scale) as i32) {
            SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(icon.0 as isize));
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- state

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    General,
    List,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusId {
    Search,
    AddChar,
    AddPos,
    PosEdit,
}

/// What a click or hover can land on.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Nav(Page),
    ColorMode(usize),
    Size(usize),
    ShiftToggle,
    Chip(String),
    Back,
    Reset,
    Add,
    Copy,
    Handle(usize),
    Pos(usize),
    Up(usize),
    Down(usize),
    Del(usize),
    Field(FocusId),
}

/// A one-line text box; `caret` is a byte offset on a char boundary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Field {
    text: String,
    caret: usize,
}

impl Field {
    fn with(text: String) -> Self {
        let caret = text.len();
        Self { text, caret }
    }

    fn insert(&mut self, s: &str) {
        self.text.insert_str(self.caret, s);
        self.caret += s.len();
    }

    fn prev(&self) -> usize {
        self.text[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.text[self.caret..]
            .chars()
            .next()
            .map_or(self.caret, |c| self.caret + c.len_utf8())
    }

    fn backspace(&mut self) {
        let p = self.prev();
        self.text.replace_range(p..self.caret, "");
        self.caret = p;
    }

    fn delete(&mut self) {
        let n = self.next();
        self.text.replace_range(self.caret..n, "");
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    from: usize,
    to: usize,
    /// Mouse y minus the row's top when the drag started.
    grab: f32,
    /// Mouse y in window DIPs.
    y: f32,
}

struct State {
    /// Write changes to the overrides file (off in tests).
    persist: bool,
    settings: Settings,
    page: Page,
    model: OrderModel,
    /// `Some(code)` while a reading is open for editing.
    editing: Option<String>,
    search: Field,
    add_char: Field,
    add_pos: Field,
    pos_edit: Option<(usize, Field)>,
    focus: Option<FocusId>,
    hover: Option<Target>,
    pressed: Option<Target>,
    drag: Option<Drag>,
    scroll: f32,
    add_msg: (String, bool),
    copied: bool,
    caret_on: bool,
    /// Chip label widths per code: (reading width, sample text, sample width).
    chips: HashMap<String, ChipMetrics>,
    /// Client size in DIPs.
    size: (f32, f32),
    /// A UTF-16 high surrogate waiting for its pair (WM_CHAR sends them one by one).
    surrogate: Option<u16>,
}

/// A chip's reading width, sample text (first characters and count) and its width.
type ChipMetrics = (f32, String, f32);

const ADD_HINT: &str = "不填位置就放在最後";

impl State {
    fn new() -> Self {
        let table = dictionary::load_table();
        let model = OrderModel::new(&table, dictionary::read_overrides());
        Self {
            persist: true,
            settings: Settings::load(),
            ..Self::with_model(model)
        }
    }

    /// A state that never touches the registry or the overrides file.
    fn with_model(model: OrderModel) -> Self {
        Self {
            persist: false,
            settings: Settings::default(),
            page: Page::General,
            model,
            editing: None,
            search: Field::default(),
            add_char: Field::default(),
            add_pos: Field::default(),
            pos_edit: None,
            focus: None,
            hover: None,
            pressed: None,
            drag: None,
            scroll: 0.0,
            add_msg: (ADD_HINT.into(), false),
            copied: false,
            caret_on: true,
            chips: HashMap::new(),
            size: START_SIZE,
            surrogate: None,
        }
    }

    fn field(&self, id: FocusId) -> Option<&Field> {
        match id {
            FocusId::Search => Some(&self.search),
            FocusId::AddChar => Some(&self.add_char),
            FocusId::AddPos => Some(&self.add_pos),
            FocusId::PosEdit => self.pos_edit.as_ref().map(|(_, f)| f),
        }
    }

    fn field_mut(&mut self, id: FocusId) -> Option<&mut Field> {
        match id {
            FocusId::Search => Some(&mut self.search),
            FocusId::AddChar => Some(&mut self.add_char),
            FocusId::AddPos => Some(&mut self.add_pos),
            FocusId::PosEdit => self.pos_edit.as_mut().map(|(_, f)| f),
        }
    }

    /// Writes the overrides file after a change and forgets cached chip widths.
    fn changed(&mut self, code: &str) {
        self.chips.remove(code);
        if !self.persist {
            return;
        }
        if let Err(e) = dictionary::write_overrides(self.model.file_text()) {
            com::log(&format!("cannot save order-overrides.txt: {e}"));
            self.add_msg = (format!("無法儲存修正檔：{e}"), true);
        }
    }

    fn open(&mut self, code: String) {
        if self.editing.as_deref() != Some(code.as_str()) {
            self.add_char.clear();
            self.add_pos.clear();
            self.add_msg = (ADD_HINT.into(), false);
            self.pos_edit = None;
            self.scroll = 0.0;
        }
        self.editing = Some(code);
    }

    fn browse(&mut self) {
        if self.editing.take().is_some() {
            self.scroll = 0.0;
        }
        self.pos_edit = None;
    }

    fn search_changed(&mut self) {
        match order::complete_code(&self.search.text).filter(|c| self.model.exists(c)) {
            Some(code) => self.open(code),
            None => {
                self.browse();
                self.scroll = 0.0;
            }
        }
    }

    fn add(&mut self) {
        let Some(code) = self.editing.clone() else {
            return;
        };
        let text = self.add_char.text.trim().to_string();
        if text.chars().count() != 1 {
            self.add_msg = ("請輸入一個字".into(), true);
            return;
        }
        let at = self
            .add_pos
            .text
            .trim()
            .parse::<usize>()
            .ok()
            .map(|n| n.max(1) - 1);
        match self.model.add(&code, &text, at) {
            Ok(i) => {
                self.add_msg = (format!("已把「{text}」放在第 {} 個", i + 1), false);
                self.add_char.clear();
                self.add_pos.clear();
                self.changed(&code);
            }
            Err(i) => self.add_msg = (format!("「{text}」已經在第 {} 個", i + 1), true),
        }
    }

    /// Ends position editing: moves the character when `apply` and the number is valid.
    fn finish_pos_edit(&mut self, apply: bool) {
        let Some((index, field)) = self.pos_edit.take() else {
            return;
        };
        if self.focus == Some(FocusId::PosEdit) {
            self.focus = None;
        }
        let (Some(code), true) = (self.editing.clone(), apply) else {
            return;
        };
        if let Ok(n) = field.text.trim().parse::<usize>() {
            if n >= 1 {
                self.model.move_char(&code, index, n - 1);
                self.changed(&code);
            }
        }
    }

    fn set_focus(&mut self, id: Option<FocusId>) {
        if self.focus == Some(FocusId::PosEdit) && id != Some(FocusId::PosEdit) {
            self.finish_pos_edit(true);
        }
        self.focus = id;
        self.caret_on = true;
    }
}

// ---------------------------------------------------------------- scene

#[derive(Clone, Copy, Debug, PartialEq)]
enum Icon {
    Gear,
    Grid,
    Up,
    Down,
    Left,
    Close,
    Handle,
}

enum Draw {
    Fill(Rect, f32, Rgba),
    Stroke(Rect, f32, f32, Rgba),
    Text(String, Rect, Font, Rgba),
    Icon(Icon, f32, f32, Rgba),
    Dot(f32, f32, f32, Rgba),
    Clip(Rect),
    Unclip,
}

#[derive(Default)]
struct Scene {
    draws: Vec<Draw>,
    hits: Vec<(Rect, Target)>,
    /// Page content height (for the scroll range).
    content: f32,
    /// Field rectangles, for placing the caret on click: (id, box, font, centered).
    fields: Vec<(FocusId, Rect, Font, bool)>,
    caret: Option<Rect>,
    /// Content-space top of the first order row and how many rows there are.
    rows: Option<(f32, usize)>,
}

impl Scene {
    fn fill(&mut self, r: Rect, radius: f32, c: Rgba) {
        self.draws.push(Draw::Fill(r, radius, c));
    }

    fn stroke(&mut self, r: Rect, radius: f32, c: Rgba) {
        self.draws.push(Draw::Stroke(r, radius, 1.0, c));
    }

    fn text(&mut self, s: impl Into<String>, r: Rect, font: Font, c: Rgba) {
        self.draws.push(Draw::Text(s.into(), r, font, c));
    }

    fn hit(&mut self, r: Rect, t: Target) {
        self.hits.push((r, t));
    }

    fn at(&self, x: f32, y: f32) -> Option<Target> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, t)| t.clone())
    }
}

fn rect(l: f32, t: f32, w: f32, h: f32) -> Rect {
    Rect::new(l, t, w, h)
}

fn overlap(r: Rect, view: (f32, f32)) -> bool {
    r.bottom >= view.0 && r.top <= view.1
}

struct Builder<'a> {
    st: &'a State,
    gfx: &'a Graphics,
    p: WindowPalette,
    sc: Scene,
    /// Page content left edge and width.
    left: f32,
    width: f32,
    /// Chip widths measured while building, for the cache.
    measured: Vec<(String, ChipMetrics)>,
}

impl Builder<'_> {
    fn hovered(&self, t: &Target) -> bool {
        self.st.drag.is_none() && self.st.hover.as_ref() == Some(t)
    }

    /// Content y to window y.
    fn y(&self, y: f32) -> f32 {
        y - self.st.scroll
    }

    fn visible(&self, top: f32, h: f32) -> bool {
        overlap(rect(0.0, self.y(top), 1.0, h), (0.0, self.st.size.1))
    }

    fn build(mut self) -> (Scene, Vec<(String, ChipMetrics)>) {
        self.nav();
        let page = rect(NAV_W, 0.0, self.st.size.0 - NAV_W, self.st.size.1);
        self.sc.draws.push(Draw::Clip(page));
        let title = match self.st.page {
            Page::General => "一般",
            Page::List => "候選清單",
        };
        let y0 = self.y(10.0);
        self.sc
            .text(title, rect(self.left, y0, self.width, 36.0), Font::Title, self.p.text);
        let bottom = match self.st.page {
            Page::General => self.general(64.0),
            Page::List => self.list(64.0),
        };
        self.sc.content = bottom + 28.0;
        self.sc.draws.push(Draw::Unclip);
        (self.sc, self.measured)
    }

    fn nav(&mut self) {
        let p = self.p;
        for (i, (page, label, icon)) in [
            (Page::General, "一般", Icon::Gear),
            (Page::List, "候選清單", Icon::Grid),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect(6.0, 6.0 + i as f32 * 38.0, NAV_W - 12.0, 36.0);
            let t = Target::Nav(page);
            if self.st.page == page || self.hovered(&t) {
                self.sc.fill(r, 4.0, p.hover);
            }
            if self.st.page == page {
                self.sc
                    .fill(rect(r.left, r.center_y() - 8.0, 3.0, 16.0), 1.5, p.accent);
            }
            self.sc
                .draws
                .push(Draw::Icon(icon, r.left + 12.0, r.center_y() - 8.0, p.text));
            self.sc.text(
                label,
                rect(r.left + 40.0, r.top, r.right - r.left - 40.0, 36.0),
                Font::Body,
                p.text,
            );
            self.sc.hit(r, t);
        }
    }

    // ------------------------------------------------------------ 一般

    fn general(&mut self, mut y: f32) -> f32 {
        let s = self.st.settings;
        let mode = match s.color_mode {
            ColorMode::System => 0,
            ColorMode::Light => 1,
            ColorMode::Dark => 2,
        };
        y = self.card(y, "色彩模式", "輸入法跟隨 Windows 的淺色或深色模式", |b, r| {
            b.segments(r, &["跟隨系統", "淺色", "深色"], mode, Target::ColorMode)
        });
        y = self.card(
            y,
            "輔色",
            "選字清單、中/英提示和設定視窗整個都帶上 Windows 的輔色（設定 > 個人化 > 色彩）",
            |b, r| {
                let sw = rect(r.right - 28.0, r.center_y() - 14.0, 28.0, 28.0);
                b.sc.fill(sw, 4.0, b.p.system_accent);
                let w = b.gfx.measure("跟隨 Windows", Font::Caption);
                b.sc.text(
                    "跟隨 Windows",
                    rect(sw.left - 10.0 - w, r.top, w + 2.0, r.bottom - r.top),
                    Font::Caption,
                    b.p.text2,
                );
            },
        );
        y = self.card(y, "候選字大小", "選單裡字的大小", |b, r| {
            b.segments(r, &["小", "中", "大"], s.candidate_size, Target::Size)
        });
        y = self.card(
            y,
            "按 Shift 切換中/英",
            "單按 Shift 放開時切換；關閉後只能點工作列圖示切換",
            |b, r| b.toggle(r, s.shift_toggle),
        );
        y = self.card(y, "選字鍵", "每頁 9 個候選字，數字鍵 1 到 9 選字", |b, r| {
            let w = b.gfx.measure("1 – 9", Font::Body);
            b.sc.text(
                "1 – 9",
                rect(r.right - w - 2.0, r.top, w + 4.0, r.bottom - r.top),
                Font::Body,
                b.p.text2,
            );
        });
        y
    }

    /// A `.scard`: title and description on the left, `control` drawn into the right part.
    fn card(&mut self, y: f32, title: &str, desc: &str, control: impl FnOnce(&mut Self, Rect)) -> f32 {
        let r = rect(self.left, self.y(y), self.width, 68.0);
        self.sc.fill(r, 6.0, self.p.card);
        self.sc.stroke(r, 6.0, self.p.stroke);
        let inner = rect(r.left + 16.0, r.top, self.width - 32.0, 68.0);
        self.sc.text(
            title,
            rect(inner.left, r.top + 13.0, inner.right - inner.left, 22.0),
            Font::Body,
            self.p.text,
        );
        self.sc.text(
            desc,
            rect(inner.left, r.top + 35.0, inner.right - inner.left, 18.0),
            Font::Caption,
            self.p.text2,
        );
        control(self, inner);
        y + 68.0 + 4.0
    }

    /// A `.seg` group right-aligned in `r`; `make` turns an index into its target.
    fn segments(&mut self, r: Rect, labels: &[&str], selected: usize, make: fn(usize) -> Target) {
        let widths: Vec<f32> = labels
            .iter()
            .map(|l| self.gfx.measure(l, Font::Button13).ceil() + 28.0)
            .collect();
        let total: f32 = widths.iter().sum();
        let h = 30.0;
        let outer = rect(r.right - total, r.center_y() - h / 2.0, total, h);
        // Opaque-looking clear area under the rounded control.
        self.sc.fill(outer, 6.0, self.p.control);
        let mut x = outer.left;
        for (i, (label, w)) in labels.iter().zip(&widths).enumerate() {
            let b = rect(x, outer.top, *w, h);
            let t = make(i);
            if i == selected {
                let radius = if i == 0 || i == labels.len() - 1 { 6.0 } else { 0.0 };
                self.sc.fill(b, radius, self.p.accent);
                // square off the inner corners of the end buttons
                if i == 0 && labels.len() > 1 {
                    self.sc.fill(rect(b.right - 6.0, b.top, 6.0, h), 0.0, self.p.accent);
                } else if i == labels.len() - 1 && labels.len() > 1 {
                    self.sc.fill(rect(b.left, b.top, 6.0, h), 0.0, self.p.accent);
                }
            } else if self.hovered(&t) {
                self.sc.fill(b, 0.0, self.p.control_hover);
            }
            if i > 0 {
                self.sc
                    .fill(rect(b.left, b.top + 1.0, 1.0, h - 2.0), 0.0, self.p.stroke);
            }
            let color = if i == selected { self.p.on_accent } else { self.p.text };
            self.sc.text(*label, b, Font::Button13, color);
            self.sc.hit(b, t);
            x += w;
        }
        self.sc.stroke(outer, 6.0, self.p.stroke_strong);
    }

    fn toggle(&mut self, r: Rect, on: bool) {
        let p = self.p;
        let sw = rect(r.right - 40.0, r.center_y() - 10.0, 40.0, 20.0);
        let label = if on { "開啟" } else { "關閉" };
        let lw = self.gfx.measure(label, Font::Body);
        let lr = rect(sw.left - 12.0 - lw, r.center_y() - 11.0, lw + 2.0, 22.0);
        self.sc.text(label, lr, Font::Body, p.text);
        if on {
            self.sc.fill(sw, 10.0, p.accent);
            self.sc
                .draws
                .push(Draw::Dot(sw.right - 9.0, sw.center_y(), 6.0, p.on_accent));
        } else {
            self.sc.fill(sw, 10.0, p.control);
            self.sc.stroke(sw, 10.0, p.text2);
            self.sc
                .draws
                .push(Draw::Dot(sw.left + 9.0, sw.center_y(), 6.0, p.text2));
        }
        let hit = Rect {
            left: lr.left,
            ..sw
        };
        self.sc.hit(hit, Target::ShiftToggle);
    }

    // ------------------------------------------------------------ fields and buttons

    fn field(&mut self, id: FocusId, r: Rect, font: Font, placeholder: &str) {
        let p = self.p;
        let focused = self.st.focus == Some(id);
        let text = self.st.field(id).map(|f| f.text.clone()).unwrap_or_default();
        self.sc
            .fill(r, 4.0, if focused { p.layer } else { p.control });
        self.sc.stroke(r, 4.0, p.stroke);
        let line = if focused { 2.0 } else { 1.0 };
        self.sc.fill(
            rect(r.left + 1.0, r.bottom - line, r.right - r.left - 2.0, line),
            0.0,
            if focused { p.accent } else { p.text2 },
        );
        let centered = matches!(font, Font::FieldChar | Font::Button13);
        let pad = if centered { 4.0 } else { 11.0 };
        let inner = rect(r.left + pad, r.top, r.right - r.left - 2.0 * pad, r.bottom - r.top);
        self.sc.draws.push(Draw::Clip(Rect {
            left: r.left + 1.0,
            right: r.right - 1.0,
            ..r
        }));
        if text.is_empty() && !focused {
            self.sc.text(placeholder, inner, font, p.text3);
        } else {
            self.sc.text(text.clone(), inner, font, p.text);
        }
        if focused {
            let caret = self.st.field(id).map_or(0, |f| f.caret);
            let x = caret_x(self.gfx, &text, caret, inner, font, centered);
            let c = rect(x, r.top + 7.0, 1.0, r.bottom - r.top - 14.0);
            if self.st.caret_on {
                self.sc.fill(c, 0.0, p.text);
            }
            self.sc.caret = Some(c);
        }
        self.sc.draws.push(Draw::Unclip);
        self.sc.fields.push((id, inner, font, centered));
        self.sc.hit(r, Target::Field(id));
    }

    /// A `.btn` at (x, y) sized to its label; returns its rectangle.
    fn button(&mut self, x: f32, y: f32, label: &str, t: Target, primary: bool, enabled: bool) -> Rect {
        let w = self.gfx.measure(label, Font::BodyCenter).ceil() + 28.0;
        let r = rect(x, y, w, 32.0);
        self.button_at(r, label, t, primary, enabled);
        r
    }

    fn button_at(&mut self, r: Rect, label: &str, t: Target, primary: bool, enabled: bool) {
        let p = self.p;
        let fade = |c: Rgba| if enabled { c } else { c.with_alpha(c.a * 0.45) };
        let hovered = enabled && self.hovered(&t);
        if primary {
            let fill = if hovered {
                crate::theme::mix(p.accent, 0.9, p.text)
            } else {
                p.accent
            };
            self.sc.fill(r, 4.0, fade(fill));
            self.sc.text(label, r, Font::BodyCenter, fade(p.on_accent));
        } else {
            self.sc
                .fill(r, 4.0, fade(if hovered { p.control_hover } else { p.control }));
            self.sc.stroke(r, 4.0, fade(p.stroke_strong));
            self.sc.text(label, r, Font::BodyCenter, fade(p.text));
        }
        if enabled {
            self.sc.hit(r, t);
        }
    }

    fn icon_button(&mut self, r: Rect, icon: Icon, t: Target, enabled: bool) {
        let p = self.p;
        let hovered = enabled && self.hovered(&t);
        if hovered {
            self.sc.fill(r, 4.0, p.hover);
        }
        let color = if !enabled {
            p.text3.with_alpha(p.text3.a * 0.6)
        } else if hovered {
            p.text
        } else {
            p.text2
        };
        self.sc.draws.push(Draw::Icon(
            icon,
            r.left + (r.right - r.left - 12.0) / 2.0,
            r.center_y() - 6.0,
            color,
        ));
        if enabled {
            self.sc.hit(r, t);
        }
    }

    fn heading(&mut self, y: f32, text: &str, hint: Option<&str>) -> f32 {
        let y = y + 18.0;
        let wy = self.y(y);
        let w = self.gfx.measure(text, Font::BodyStrong);
        self.sc
            .text(text, rect(self.left, wy, w + 4.0, 20.0), Font::BodyStrong, self.p.text);
        if let Some(hint) = hint {
            self.sc.text(
                hint,
                rect(self.left + w + 10.0, wy, self.width - w - 10.0, 20.0),
                Font::Caption,
                self.p.text2,
            );
        }
        y + 20.0 + 6.0
    }

    // ------------------------------------------------------------ 候選清單

    fn list(&mut self, mut y: f32) -> f32 {
        let fr = rect(self.left, self.y(y), 320.0_f32.min(self.width), 32.0);
        self.field(FocusId::Search, fr, Font::Body, "找字或注音，例如 台、ㄅㄢˋ、10");
        let note = match &self.st.editing {
            Some(_) => String::new(),
            None => self.browse_note(),
        };
        self.sc.text(
            note,
            rect(fr.right + 10.0, fr.top, self.width - 330.0, 32.0),
            Font::Caption,
            self.p.text2,
        );
        y += 32.0 + 16.0;
        match self.st.editing.clone() {
            Some(code) => self.edit(y, &code),
            None => self.browse(y),
        }
    }

    fn browse_note(&self) -> String {
        let query = Query::parse(&self.st.search.text);
        let n: usize = self
            .st
            .model
            .groups(&query)
            .iter()
            .map(|(_, v)| v.len())
            .sum();
        match query {
            Query::All => format!("{} 個讀音", self.st.model.reading_count()),
            Query::Char(c) if n == 0 => format!("字表裡找不到「{c}」"),
            Query::Char(c) => format!("「{c}」有 {n} 個讀音"),
            Query::Prefix(_) if n == 0 => "沒有符合的讀音".into(),
            Query::Prefix(_) => format!("{n} 個讀音"),
        }
    }

    fn chip_metrics(&self, code: &str) -> ChipMetrics {
        if let Some(m) = self.st.chips.get(code) {
            return m.clone();
        }
        let chars = self.st.model.list(code);
        let mut sample: String = chars.iter().take(4).map(String::as_str).collect();
        if chars.len() > 4 {
            sample.push('…');
        }
        sample.push_str(&format!(" {}", chars.len()));
        let rw = self.gfx.measure(&order::reading(code), Font::Body).ceil();
        let sw = self.gfx.measure(&sample, Font::Caption).ceil();
        (rw, sample, sw)
    }

    fn browse(&mut self, mut y: f32) -> f32 {
        let query = Query::parse(&self.st.search.text);
        let groups = self.st.model.groups(&query);
        let right = self.left + self.width;
        let mut measured = Vec::new();
        for (head, codes) in groups {
            let label = head.map_or_else(|| "無聲母".to_string(), |c| c.to_string());
            if self.visible(y, 20.0) {
                self.sc.text(
                    label,
                    rect(self.left, self.y(y), self.width, 20.0),
                    Font::GroupHead,
                    self.p.text2,
                );
            }
            y += 26.0;
            let mut x = self.left;
            for code in codes {
                let (rw, sample, sw) = self.chip_metrics(&code);
                if !self.st.chips.contains_key(&code) {
                    measured.push((code.clone(), (rw, sample.clone(), sw)));
                }
                let w = 10.0 + rw + 6.0 + sw + 10.0;
                if x > self.left && x + w > right {
                    x = self.left;
                    y += 36.0;
                }
                if self.visible(y, 30.0) {
                    let r = rect(x, self.y(y), w, 30.0);
                    let t = Target::Chip(code.clone());
                    let modified = self.st.model.modified(&code);
                    self.sc.fill(r, 4.0, self.p.card);
                    if self.hovered(&t) {
                        self.sc.fill(r, 4.0, self.p.hover);
                    }
                    let border = if modified {
                        self.p.accent
                    } else if self.hovered(&t) {
                        self.p.stroke_strong
                    } else {
                        self.p.stroke
                    };
                    self.sc.stroke(r, 4.0, border);
                    self.sc.text(
                        order::reading(&code),
                        rect(x + 10.0, r.top, rw + 2.0, 30.0),
                        Font::Body,
                        self.p.text,
                    );
                    self.sc.text(
                        sample,
                        rect(x + 16.0 + rw, r.top + 1.0, sw + 2.0, 30.0),
                        Font::Caption,
                        self.p.text2,
                    );
                    self.sc.hit(r, t);
                }
                x += w + 6.0;
            }
            y += 30.0 + 14.0;
        }
        self.measured = measured;
        y
    }

    fn edit(&mut self, mut y: f32, code: &str) -> f32 {
        let p = self.p;
        let list: Vec<String> = self.st.model.list(code).to_vec();
        let modified = self.st.model.modified(code);

        // back button
        let bw = 6.0 + 12.0 + 6.0 + self.gfx.measure("所有讀音", Font::Button13).ceil() + 10.0;
        let br = rect(self.left, self.y(y), bw, 30.0);
        if self.hovered(&Target::Back) {
            self.sc.fill(br, 4.0, p.hover);
        }
        self.sc
            .draws
            .push(Draw::Icon(Icon::Left, br.left + 6.0, br.center_y() - 6.0, p.text));
        self.sc.text(
            "所有讀音",
            rect(br.left + 22.0, br.top, bw - 22.0, 30.0),
            Font::Button13,
            p.text,
        );
        self.sc.hit(br, Target::Back);
        y += 30.0 + 6.0;

        // reading head
        let hy = self.y(y);
        let rd = order::reading(code);
        let rw = self.gfx.measure(&rd, Font::Reading).ceil();
        self.sc
            .text(rd, rect(self.left, hy, rw + 4.0, 40.0), Font::Reading, p.text);
        let ct = format!("{} 個字・大千鍵 {code}", list.len());
        let cw = self.gfx.measure(&ct, Font::Caption).ceil();
        let cx = self.left + rw + 14.0;
        self.sc
            .text(ct, rect(cx, hy + 6.0, cw + 4.0, 34.0), Font::Caption, p.text2);
        if modified {
            let w = self.gfx.measure("已修正", Font::Caption).ceil() + 16.0;
            let b = rect(cx + cw + 14.0, hy + 14.0, w, 20.0);
            self.sc.fill(b, 10.0, p.accent_soft);
            self.sc.text("已修正", rect(b.left + 8.0, b.top, w, 20.0), Font::Caption, p.text);
        }
        let rw2 = self.gfx.measure("還原預設", Font::BodyCenter).ceil() + 28.0;
        self.button(
            self.left + self.width - rw2,
            hy + 4.0,
            "還原預設",
            Target::Reset,
            false,
            modified,
        );
        y += 40.0;

        // add
        y = self.heading(y, "新增字", None);
        let ay = self.y(y);
        self.field(FocusId::AddChar, rect(self.left, ay, 84.0, 32.0), Font::FieldChar, "字");
        self.field(
            FocusId::AddPos,
            rect(self.left + 92.0, ay, 84.0, 32.0),
            Font::Body,
            "第幾個",
        );
        let add = self.button(self.left + 184.0, ay, "新增", Target::Add, true, true);
        let (msg, err) = self.st.add_msg.clone();
        self.sc.text(
            msg,
            rect(add.right + 10.0, ay, self.width - (add.right + 10.0 - self.left), 32.0),
            Font::Caption,
            if err { p.mark } else { p.text2 },
        );
        y += 32.0;

        // order list
        y = self.heading(
            y,
            "順序",
            Some("拖曳把手、按上下箭頭，或點數字輸入要放第幾個；按 × 刪除"),
        );
        let n = list.len();
        let list_h = if n == 0 {
            8.0 + 44.0
        } else {
            8.0 + n as f32 * ROW_H + (n - 1) as f32 * ROW_GAP
        };
        let box_r = rect(self.left, self.y(y), self.width, list_h);
        self.sc.fill(box_r, 6.0, p.card);
        self.sc.stroke(box_r, 6.0, p.stroke);
        let rows_top = y + 4.0;
        self.sc.rows = Some((rows_top, n));
        if n == 0 {
            self.sc.text(
                "這個音目前沒有字，可以從上面新增。",
                rect(self.left + 18.0, self.y(rows_top), self.width - 36.0, 44.0),
                Font::Body,
                p.text2,
            );
        }
        // While dragging, the other rows close up around where the dragged one would land.
        let drag = self.st.drag;
        let order: Vec<usize> = match drag {
            Some(d) => {
                let mut o: Vec<usize> = (0..n).filter(|i| *i != d.from).collect();
                o.insert(d.to.min(o.len()), d.from);
                o
            }
            None => (0..n).collect(),
        };
        for (slot, &i) in order.iter().enumerate() {
            let top = rows_top + slot as f32 * (ROW_H + ROW_GAP);
            if drag.is_some_and(|d| d.from == i) {
                continue;
            }
            if self.visible(top, ROW_H) {
                self.order_row(i, &list[i], code, self.y(top), false, slot);
            }
        }
        if let Some(d) = drag {
            if d.from < n {
                let top = d.y - d.grab;
                self.order_row(d.from, &list[d.from], code, top, true, d.to);
            }
        }
        y += list_h;

        // overrides preview
        y = self.heading(y, "修正檔內容（order-overrides.txt）", None);
        let preview = self.st.model.overrides_preview();
        let text = if preview.is_empty() {
            "（還沒有修正）".to_string()
        } else {
            preview
        };
        let lines = text.lines().count().max(1);
        let h = (lines as f32 * 21.0 + 24.0).min(220.0);
        let pr = rect(self.left, self.y(y), self.width, h);
        self.sc.fill(pr, 6.0, p.layer);
        self.sc.stroke(pr, 6.0, p.stroke);
        self.sc.draws.push(Draw::Clip(rect(
            pr.left + 1.0,
            pr.top + 1.0,
            pr.right - pr.left - 2.0,
            h - 2.0,
        )));
        self.sc.text(
            text,
            rect(pr.left + 14.0, pr.top + 10.0, self.width - 28.0, h - 12.0),
            Font::Mono,
            p.text,
        );
        self.sc.draws.push(Draw::Unclip);
        y += h + 8.0;
        let by = self.y(y);
        let label = if self.st.copied { "已複製" } else { "複製" };
        let cw = self.gfx.measure(label, Font::BodyCenter).ceil() + 28.0;
        self.button(self.left + self.width - cw, by, label, Target::Copy, false, true);
        self.sc.text(
            "設定視窗把這些修正存進 %APPDATA%\\CDY_BOPOMOFO\\order-overrides.txt，下一個音就會套用",
            rect(self.left, by, self.width - cw - 10.0, 32.0),
            Font::Caption,
            p.text2,
        );
        y + 32.0
    }

    /// One `.orow` at window y `top`; `slot` is the position number it shows.
    fn order_row(&mut self, i: usize, ch: &str, code: &str, top: f32, floating: bool, slot: usize) {
        let p = self.p;
        let n = self.st.model.list(code).len();
        let r = rect(self.left + 4.0, top, self.width - 8.0, ROW_H);
        if floating {
            self.sc.fill(
                rect(r.left - 1.0, r.top + 2.0, r.right - r.left + 2.0, ROW_H + 2.0),
                5.0,
                Rgba::new(0, 0, 0, if p.dark { 0.35 } else { 0.12 }),
            );
            self.sc.fill(r, 4.0, p.background);
            self.sc.fill(r, 4.0, p.accent_soft);
        } else if self.st.drag.is_none()
            && self
                .st
                .hover
                .as_ref()
                .is_some_and(|t| row_of(t) == Some(i))
        {
            self.sc.fill(r, 4.0, p.hover);
        }
        // handle
        let h = rect(r.left + 6.0, r.center_y() - 16.0, 28.0, 32.0);
        let hh = !floating && self.hovered(&Target::Handle(i));
        if hh {
            self.sc.fill(h, 4.0, p.hover);
        }
        self.sc.draws.push(Draw::Icon(
            Icon::Handle,
            h.left + 8.0,
            h.top + 8.0,
            if hh || floating { p.text } else { p.text3 },
        ));
        if !floating {
            self.sc.hit(h, Target::Handle(i));
        }
        // position
        let pb = rect(h.right + 6.0, r.center_y() - 14.0, 46.0, 28.0);
        let editing = !floating && self.st.pos_edit.as_ref().is_some_and(|(j, _)| *j == i);
        if editing {
            self.field(FocusId::PosEdit, pb, Font::Button13, "");
        } else {
            let t = Target::Pos(i);
            self.sc.fill(pb, 4.0, p.control);
            self.sc.stroke(
                pb,
                4.0,
                if self.hovered(&t) { p.stroke_strong } else { p.stroke },
            );
            self.sc
                .text((slot + 1).to_string(), pb, Font::Button13, p.text);
            if !floating {
                self.sc.hit(pb, t);
            }
        }
        // character
        let cx = pb.right + 6.0 + 6.0;
        let cw = self.gfx.measure(ch, Font::RowChar).ceil();
        self.sc
            .text(ch, rect(cx, r.top, cw + 4.0, ROW_H), Font::RowChar, p.text);
        if self.st.model.is_added(code, ch) {
            self.sc.text(
                "新增",
                rect(cx + cw + 8.0, r.top, 40.0, ROW_H),
                Font::Caption,
                p.accent,
            );
        }
        if floating {
            return;
        }
        // up / down / delete
        let mut x = r.right - 6.0 - 26.0;
        for (icon, t, enabled) in [
            (Icon::Close, Target::Del(i), true),
            (Icon::Down, Target::Down(i), i + 1 < n),
            (Icon::Up, Target::Up(i), i > 0),
        ] {
            self.icon_button(rect(x, r.center_y() - 12.0, 26.0, 24.0), icon, t, enabled);
            x -= 28.0;
        }
    }
}

fn row_of(t: &Target) -> Option<usize> {
    match t {
        Target::Handle(i) | Target::Pos(i) | Target::Up(i) | Target::Down(i) | Target::Del(i) => {
            Some(*i)
        }
        _ => None,
    }
}

/// x of the caret at byte `caret` of `text` drawn in `inner`.
fn caret_x(gfx: &Graphics, text: &str, caret: usize, inner: Rect, font: Font, centered: bool) -> f32 {
    let before = gfx.measure(&text[..caret.min(text.len())], font);
    if centered {
        let full = gfx.measure(text, font);
        (inner.left + inner.right) / 2.0 - full / 2.0 + before
    } else {
        inner.left + before
    }
}

/// The caret position nearest to x.
fn caret_at(gfx: &Graphics, text: &str, x: f32, inner: Rect, font: Font, centered: bool) -> usize {
    let mut best = (f32::MAX, text.len());
    for (i, _) in text.char_indices().chain(Some((text.len(), ' '))) {
        let d = (caret_x(gfx, text, i, inner, font, centered) - x).abs();
        if d < best.0 {
            best = (d, i);
        }
    }
    best.1
}

// ---------------------------------------------------------------- the window

struct Window {
    hwnd: Cell<HWND>,
    gfx: Graphics,
    st: RefCell<State>,
    tracking: Cell<bool>,
}

impl Window {
    fn new() -> windows::core::Result<Self> {
        Ok(Self {
            hwnd: Cell::new(HWND::default()),
            gfx: Graphics::new()?,
            st: RefCell::new(State::new()),
            tracking: Cell::new(false),
        })
    }

    fn scale(&self) -> f32 {
        self.gfx.dpi() as f32 / 96.0
    }

    fn palette(&self) -> WindowPalette {
        WindowPalette::current()
    }

    fn scene(&self) -> Scene {
        let st = self.st.borrow();
        let left = NAV_W + PAD_L;
        let width = (st.size.0 - left - PAD_R).max(200.0);
        let b = Builder {
            st: &st,
            gfx: &self.gfx,
            p: self.palette(),
            sc: Scene::default(),
            left,
            width,
            measured: Vec::new(),
        };
        let (scene, measured) = b.build();
        drop(st);
        if !measured.is_empty() {
            let mut st = self.st.borrow_mut();
            st.chips.extend(measured);
        }
        scene
    }

    fn invalidate(&self) {
        // SAFETY: our own live window.
        unsafe {
            let _ = InvalidateRect(self.hwnd.get(), None, false);
        }
    }

    fn apply_frame_colors(&self) {
        let p = self.palette();
        let hwnd = self.hwnd.get();
        let dark = BOOL::from(p.dark);
        let caption = p.title.to_colorref();
        let text = p.text.to_colorref();
        // SAFETY: DWM attributes with values that outlive the calls. 20 = immersive dark
        // mode, 35 = caption color, 36 = caption text color (Windows 11; ignored before).
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(20),
                &dark as *const _ as *const _,
                4,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(35),
                &caption as *const _ as *const _,
                4,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(36),
                &text as *const _ as *const _,
                4,
            );
        }
        self.invalidate();
    }

    fn paint(&self) {
        let mut scene = self.scene();
        if self.clamp_scroll(scene.content) {
            scene = self.scene();
        }
        let wp = self.palette();
        let mut palette = Palette::current();
        palette.background = wp.background;
        self.gfx.set_palette(palette);
        self.place_system_caret(scene.caret);
        let hwnd = self.hwnd.get();
        self.gfx.render(hwnd, &|c: &Canvas| {
            for d in &scene.draws {
                draw(c, d);
            }
        });
    }

    /// Keeps the scroll inside the content; returns whether it had to move.
    fn clamp_scroll(&self, content: f32) -> bool {
        let mut st = self.st.borrow_mut();
        let max = (content - st.size.1).max(0.0);
        let clamped = st.scroll.clamp(0.0, max);
        let moved = clamped != st.scroll;
        st.scroll = clamped;
        moved
    }

    /// Keeps an invisible system caret on the text caret, so input methods (including this
    /// one) put their candidate list next to it.
    fn place_system_caret(&self, caret: Option<Rect>) {
        let s = self.scale();
        if let Some(c) = caret {
            // SAFETY: caret calls for our own focused window.
            unsafe {
                let _ = SetCaretPos((c.left * s) as i32, (c.top * s) as i32);
            }
        }
    }

    fn mouse(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        (x / self.scale(), y / self.scale())
    }

    fn on_move(&self, x: f32, y: f32) {
        let dragging = self.st.borrow().drag.is_some();
        if dragging {
            self.drag_to(y);
            return;
        }
        let hit = self.scene().at(x, y);
        let changed = {
            let mut st = self.st.borrow_mut();
            let changed = st.hover != hit;
            st.hover = hit;
            changed
        };
        if changed {
            self.invalidate();
        }
    }

    fn drag_to(&self, y: f32) {
        let scene = self.scene();
        let mut st = self.st.borrow_mut();
        let Some((rows_top, n)) = scene.rows else {
            return;
        };
        let scroll = st.scroll;
        let viewport = st.size.1;
        let Some(d) = st.drag.as_mut() else {
            return;
        };
        d.y = y;
        let top = y - d.grab + scroll;
        let slot = ((top - rows_top + (ROW_H + ROW_GAP) / 2.0) / (ROW_H + ROW_GAP)).floor();
        d.to = (slot.max(0.0) as usize).min(n.saturating_sub(1));
        // scroll when dragging near the window's top or bottom edge
        if y < 24.0 {
            st.scroll -= 12.0;
        } else if y > viewport - 24.0 {
            st.scroll += 12.0;
        }
        drop(st);
        self.clamp_scroll(scene.content);
        self.invalidate();
    }

    fn on_down(&self, x: f32, y: f32) {
        let hwnd = self.hwnd.get();
        // SAFETY: our own window.
        unsafe {
            let _ = SetFocus(hwnd);
        }
        let scene = self.scene();
        let hit = scene.at(x, y);
        let mut st = self.st.borrow_mut();
        match &hit {
            Some(Target::Field(id)) => {
                let id = *id;
                st.set_focus(Some(id));
                if let Some((_, inner, font, centered)) =
                    scene.fields.iter().find(|(f, ..)| *f == id).copied()
                {
                    let text = st.field(id).map(|f| f.text.clone()).unwrap_or_default();
                    let caret = caret_at(&self.gfx, &text, x, inner, font, centered);
                    if let Some(f) = st.field_mut(id) {
                        f.caret = caret;
                    }
                }
            }
            Some(Target::Handle(i)) => {
                st.set_focus(None);
                if let Some((rows_top, _)) = scene.rows {
                    let row_top = rows_top + *i as f32 * (ROW_H + ROW_GAP) - st.scroll;
                    st.drag = Some(Drag {
                        from: *i,
                        to: *i,
                        grab: y - row_top,
                        y,
                    });
                    // SAFETY: our own window.
                    unsafe {
                        SetCapture(hwnd);
                    }
                }
            }
            _ => {
                st.set_focus(None);
                st.pressed = hit.clone();
            }
        }
        drop(st);
        self.invalidate();
    }

    fn on_up(&self, x: f32, y: f32) {
        let drag = self.st.borrow_mut().drag.take();
        if let Some(d) = drag {
            // SAFETY: we hold the capture from the drag start.
            unsafe {
                let _ = ReleaseCapture();
            }
            let mut st = self.st.borrow_mut();
            if let Some(code) = st.editing.clone() {
                if d.from != d.to {
                    st.model.move_char(&code, d.from, d.to);
                    st.changed(&code);
                }
            }
            drop(st);
            self.invalidate();
            return;
        }
        let hit = self.scene().at(x, y);
        let pressed = self.st.borrow_mut().pressed.take();
        if let (Some(t), true) = (hit.clone(), hit == pressed) {
            self.activate(t);
        }
    }

    fn activate(&self, t: Target) {
        let mut copy = None;
        {
            let mut st = self.st.borrow_mut();
            match t.clone() {
                Target::Nav(page) => {
                    if st.page != page {
                        st.page = page;
                        st.scroll = 0.0;
                    }
                    if page == Page::List {
                        st.set_focus(Some(FocusId::Search));
                    }
                }
                Target::ColorMode(i) => {
                    st.settings.color_mode = [ColorMode::System, ColorMode::Light, ColorMode::Dark][i];
                    st.settings.save();
                }
                Target::Size(i) => {
                    st.settings.candidate_size = i;
                    st.settings.save();
                }
                Target::ShiftToggle => {
                    st.settings.shift_toggle = !st.settings.shift_toggle;
                    st.settings.save();
                }
                Target::Chip(code) => {
                    st.search = Field::with(order::reading(&code));
                    st.open(code);
                }
                Target::Back => {
                    st.search.clear();
                    st.browse();
                    st.set_focus(Some(FocusId::Search));
                }
                Target::Reset => {
                    if let Some(code) = st.editing.clone() {
                        st.model.reset(&code);
                        st.changed(&code);
                    }
                }
                Target::Add => st.add(),
                Target::Copy => {
                    let text = st.model.overrides_preview();
                    st.copied = true;
                    copy = Some(text);
                }
                Target::Pos(i) => {
                    st.pos_edit = Some((i, Field::with((i + 1).to_string())));
                    st.set_focus(Some(FocusId::PosEdit));
                }
                Target::Up(i) | Target::Down(i) => {
                    if let Some(code) = st.editing.clone() {
                        let to = if matches!(t, Target::Up(_)) {
                            i.saturating_sub(1)
                        } else {
                            i + 1
                        };
                        st.model.move_char(&code, i, to);
                        st.changed(&code);
                    }
                }
                Target::Del(i) => {
                    if let Some(code) = st.editing.clone() {
                        st.model.delete(&code, i);
                        st.changed(&code);
                    }
                }
                Target::Handle(_) | Target::Field(_) => {}
            }
        }
        if matches!(t, Target::ColorMode(_)) {
            self.apply_frame_colors();
        }
        if let Some(text) = copy {
            set_clipboard(self.hwnd.get(), &text);
            // SAFETY: our own window; WM_TIMER restores the label.
            unsafe { SetTimer(self.hwnd.get(), COPY_TIMER, 1600, None) };
        }
        self.invalidate();
    }

    fn on_char(&self, unit: u16) {
        let mut st = self.st.borrow_mut();
        let c = if (0xD800..0xDC00).contains(&unit) {
            st.surrogate = Some(unit);
            return;
        } else if (0xDC00..0xE000).contains(&unit) {
            let Some(high) = st.surrogate.take() else {
                return;
            };
            char::decode_utf16([high, unit]).next().and_then(Result::ok)
        } else {
            st.surrogate = None;
            char::from_u32(u32::from(unit))
        };
        let Some(c) = c else {
            return;
        };
        let Some(id) = st.focus else {
            return;
        };
        st.caret_on = true;
        match c {
            '\u{8}' => {
                if let Some(f) = st.field_mut(id) {
                    f.backspace();
                }
            }
            '\r' => match id {
                FocusId::Search => {
                    if let Some(code) =
                        order::exact_code(&st.search.text).filter(|c| st.model.exists(c))
                    {
                        st.open(code);
                    }
                    drop(st);
                    self.invalidate();
                    return;
                }
                FocusId::AddChar | FocusId::AddPos => {
                    st.add();
                    drop(st);
                    self.invalidate();
                    return;
                }
                FocusId::PosEdit => {
                    st.finish_pos_edit(true);
                    drop(st);
                    self.invalidate();
                    return;
                }
            },
            '\u{1b}' => {
                if id == FocusId::PosEdit {
                    st.finish_pos_edit(false);
                } else {
                    st.set_focus(None);
                }
                drop(st);
                self.invalidate();
                return;
            }
            '\t' => {
                let order: &[FocusId] = if st.editing.is_some() {
                    &[FocusId::Search, FocusId::AddChar, FocusId::AddPos]
                } else {
                    &[FocusId::Search]
                };
                let i = order.iter().position(|f| *f == id).map_or(0, |i| (i + 1) % order.len());
                st.set_focus(Some(order[i]));
                drop(st);
                self.invalidate();
                return;
            }
            '\u{16}' => {
                drop(st);
                let pasted = get_clipboard(self.hwnd.get());
                let mut st = self.st.borrow_mut();
                let line: String = pasted.lines().next().unwrap_or("").to_string();
                if let Some(f) = st.field_mut(id) {
                    f.insert(&line);
                }
                if id == FocusId::Search {
                    st.search_changed();
                }
                drop(st);
                self.invalidate();
                return;
            }
            c if c.is_control() => return,
            c => {
                if (id == FocusId::AddPos || id == FocusId::PosEdit) && !c.is_ascii_digit() {
                    return;
                }
                let mut buf = [0u8; 4];
                if let Some(f) = st.field_mut(id) {
                    f.insert(c.encode_utf8(&mut buf));
                }
            }
        }
        if id == FocusId::Search {
            st.search_changed();
        }
        drop(st);
        self.invalidate();
    }

    fn on_key(&self, vk: u16) -> bool {
        let mut st = self.st.borrow_mut();
        if let Some(id) = st.focus {
            let Some(f) = st.field_mut(id) else {
                return false;
            };
            match vk {
                v if v == VK_LEFT.0 => f.caret = f.prev(),
                v if v == VK_RIGHT.0 => f.caret = f.next(),
                v if v == VK_HOME.0 => f.caret = 0,
                v if v == VK_END.0 => f.caret = f.text.len(),
                v if v == VK_DELETE.0 => {
                    f.delete();
                    if id == FocusId::Search {
                        st.search_changed();
                    }
                }
                _ => return false,
            }
            st.caret_on = true;
            drop(st);
            self.invalidate();
            return true;
        }
        let page = st.size.1 - 80.0;
        let delta = match vk {
            v if v == VK_UP.0 => -48.0,
            v if v == VK_DOWN.0 => 48.0,
            v if v == VK_PRIOR.0 => -page,
            v if v == VK_NEXT.0 => page,
            v if v == VK_HOME.0 => -1e9,
            v if v == VK_END.0 => 1e9,
            _ => return false,
        };
        st.scroll += delta;
        drop(st);
        self.invalidate();
        true
    }

    fn on_wheel(&self, delta: i16) {
        self.st.borrow_mut().scroll -= f32::from(delta) / 120.0 * 64.0;
        self.invalidate();
    }
}

fn draw(c: &Canvas, d: &Draw) {
    match d {
        Draw::Fill(r, radius, color) => {
            if *radius > 0.0 {
                c.fill_round(*r, *radius, *color);
            } else {
                c.fill_rect(*r, *color);
            }
        }
        Draw::Stroke(r, radius, width, color) => c.stroke_round(*r, *radius, *width, *color),
        Draw::Text(s, r, font, color) => c.text(s, *r, *font, *color),
        Draw::Dot(x, y, d, color) => c.fill_ellipse(*x, *y, d / 2.0, *color),
        Draw::Clip(r) => c.push_clip(*r),
        Draw::Unclip => c.pop_clip(),
        Draw::Icon(icon, x, y, color) => draw_icon(c, *icon, *x, *y, *color),
    }
}

fn draw_icon(c: &Canvas, icon: Icon, x: f32, y: f32, color: Rgba) {
    let p = |a: f32, b: f32| (x + a, y + b);
    match icon {
        Icon::Up => c.polyline(&[p(2.5, 7.5), p(6.0, 4.0), p(9.5, 7.5)], 1.3, color),
        Icon::Down => c.polyline(&[p(2.5, 4.5), p(6.0, 8.0), p(9.5, 4.5)], 1.3, color),
        Icon::Left => c.polyline(&[p(7.5, 2.5), p(4.0, 6.0), p(7.5, 9.5)], 1.3, color),
        Icon::Close => {
            c.polyline(&[p(3.0, 3.0), p(9.0, 9.0)], 1.3, color);
            c.polyline(&[p(9.0, 3.0), p(3.0, 9.0)], 1.3, color);
        }
        Icon::Handle => {
            for (a, b) in [(3.5, 3.0), (8.5, 3.0), (3.5, 8.0), (8.5, 8.0), (3.5, 13.0), (8.5, 13.0)] {
                c.fill_ellipse(x + a - 2.0, y + b - 2.0, 1.3, color);
            }
        }
        Icon::Gear => {
            c.stroke_ellipse(x + 8.0, y + 8.0, 2.2, 1.0, color);
            for seg in [
                [(8.0, 1.5), (8.0, 3.5)],
                [(8.0, 12.5), (8.0, 14.5)],
                [(1.5, 8.0), (3.5, 8.0)],
                [(12.5, 8.0), (14.5, 8.0)],
                [(3.4, 3.4), (4.8, 4.8)],
                [(11.2, 11.2), (12.6, 12.6)],
                [(3.4, 12.6), (4.8, 11.2)],
                [(11.2, 4.8), (12.6, 3.4)],
            ] {
                c.polyline(&[p(seg[0].0, seg[0].1), p(seg[1].0, seg[1].1)], 1.0, color);
            }
        }
        Icon::Grid => {
            for (a, b) in [(1.5, 1.5), (9.5, 1.5), (1.5, 9.5), (9.5, 9.5)] {
                c.stroke_round(rect(x + a - 0.5, y + b - 0.5, 6.0, 6.0), 1.5, 1.0, color);
            }
        }
    }
}

fn set_clipboard(hwnd: HWND, text: &str) {
    let wide = com::wide(text);
    // SAFETY: standard clipboard sequence; the global memory is handed to the clipboard.
    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let ptr = GlobalLock(mem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(mem);
                let _ = SetClipboardData(CF_UNICODETEXT, HANDLE(mem.0));
            }
        }
        let _ = CloseClipboard();
    }
}

fn get_clipboard(hwnd: HWND) -> String {
    // SAFETY: standard clipboard sequence; the data is only read while locked.
    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return String::new();
        }
        let mut out = String::new();
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
            let mem = windows::Win32::Foundation::HGLOBAL(h.0);
            let ptr = GlobalLock(mem) as *const u16;
            if !ptr.is_null() {
                let mut len = 0;
                while *ptr.add(len) != 0 && len < 4096 {
                    len += 1;
                }
                out = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                let _ = GlobalUnlock(mem);
            }
        }
        let _ = CloseClipboard();
        out
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY (whole body): standard window procedure; GWLP_USERDATA holds the Rc<Window>
    // installed at WM_NCCREATE and released at WM_NCDESTROY.
    let default = || unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    com::guard("settings window", default, || unsafe {
        if msg == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            return default();
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Window;
        if ptr.is_null() {
            return default();
        }
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            return default();
        }
        let w = &*ptr;
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                w.paint();
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_SIZE => {
                let mut r = RECT::default();
                let _ = GetClientRect(hwnd, &mut r);
                let s = w.scale();
                w.st.borrow_mut().size = ((r.right - r.left) as f32 / s, (r.bottom - r.top) as f32 / s);
                w.invalidate();
                LRESULT(0)
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                let s = w.scale();
                info.ptMinTrackSize.x = (MIN_SIZE.0 * s) as i32;
                info.ptMinTrackSize.y = (MIN_SIZE.1 * s) as i32;
                LRESULT(0)
            }
            WM_DPICHANGED => {
                w.gfx.set_dpi(u32::from((wparam.0 & 0xFFFF) as u16));
                w.gfx.reset_target();
                let r = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    HWND::default(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                LRESULT(0)
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
                w.apply_frame_colors();
                default()
            }
            WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
                let hover = w.st.borrow().hover.clone();
                let dragging = w.st.borrow().drag.is_some();
                let cursor = match hover {
                    _ if dragging => IDC_SIZENS,
                    Some(Target::Field(_)) => IDC_IBEAM,
                    Some(Target::Handle(_)) => IDC_SIZENS,
                    Some(Target::Pos(_)) => IDC_IBEAM,
                    Some(Target::Chip(_)) => IDC_HAND,
                    _ => IDC_ARROW,
                };
                if let Ok(c) = LoadCursorW(None, cursor) {
                    SetCursor(c);
                }
                LRESULT(1)
            }
            WM_MOUSEMOVE => {
                if !w.tracking.replace(true) {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut track);
                }
                let (x, y) = w.mouse(lparam);
                w.on_move(x, y);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                w.tracking.set(false);
                if w.st.borrow().drag.is_none() {
                    w.st.borrow_mut().hover = None;
                    w.invalidate();
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = w.mouse(lparam);
                w.on_down(x, y);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = w.mouse(lparam);
                w.on_up(x, y);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                w.on_wheel(((wparam.0 >> 16) & 0xFFFF) as i16);
                LRESULT(0)
            }
            WM_CHAR => {
                w.on_char(wparam.0 as u16);
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
                if !ctrl && w.on_key(wparam.0 as u16) {
                    LRESULT(0)
                } else {
                    default()
                }
            }
            WM_SETFOCUS => {
                let s = w.scale();
                let _ = CreateCaret(hwnd, None, 1, (18.0 * s) as i32);
                SetTimer(hwnd, CARET_TIMER, 530, None);
                w.invalidate();
                LRESULT(0)
            }
            WM_KILLFOCUS => {
                let _ = DestroyCaret();
                let _ = KillTimer(hwnd, CARET_TIMER);
                w.st.borrow_mut().caret_on = false;
                w.invalidate();
                LRESULT(0)
            }
            WM_TIMER => {
                match wparam.0 {
                    CARET_TIMER => {
                        let mut st = w.st.borrow_mut();
                        if st.focus.is_some() {
                            st.caret_on = !st.caret_on;
                            drop(st);
                            w.invalidate();
                        }
                    }
                    COPY_TIMER => {
                        let _ = KillTimer(hwnd, COPY_TIMER);
                        w.st.borrow_mut().copied = false;
                        w.invalidate();
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => default(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_editing_keeps_char_boundaries() {
        let mut f = Field::default();
        f.insert("ㄊㄞ");
        f.insert("ˊ");
        assert_eq!(f.text, "ㄊㄞˊ");
        f.caret = f.prev();
        f.backspace();
        assert_eq!(f.text, "ㄊˊ");
        f.caret = 0;
        f.delete();
        assert_eq!(f.text, "ˊ");
        assert_eq!(f.next(), "ˊ".len());
    }

    fn state() -> State {
        let table = cdy_bopomofo_engine::dict::CinDict::parse(
            "%chardef begin\nw96 台\nw96 抬\nw96 臺\n%chardef end\n",
        );
        State::with_model(OrderModel::new(&table, String::new()))
    }

    #[test]
    fn typing_a_whole_reading_opens_it() {
        let mut st = state();
        st.search = Field::with("ㄊㄞ".into());
        st.search_changed();
        assert_eq!(st.editing, None);
        st.search.insert("ˊ");
        st.search_changed();
        assert_eq!(st.editing.as_deref(), Some("w96"));
        st.search = Field::with("台".into());
        st.search_changed();
        assert_eq!(st.editing, None, "a character searches instead");
    }

    #[test]
    fn adding_validates_input() {
        let mut st = state();
        st.open("w96".into());
        st.add_char = Field::with("颱風".into());
        st.add();
        assert_eq!(st.add_msg, ("請輸入一個字".into(), true));
        st.add_char = Field::with("抬".into());
        st.add();
        assert_eq!(st.add_msg, ("「抬」已經在第 2 個".into(), true));
    }

    #[test]
    fn position_edit_moves_on_commit_only() {
        let mut st = state();
        st.open("w96".into());
        st.pos_edit = Some((0, Field::with("3".into())));
        st.focus = Some(FocusId::PosEdit);
        st.finish_pos_edit(false);
        assert_eq!(st.model.list("w96")[0], "台");
        st.pos_edit = Some((0, Field::with("3".into())));
        st.focus = Some(FocusId::PosEdit);
        st.set_focus(None);
        assert_eq!(st.model.list("w96")[2], "台", "leaving the box commits");
        assert!(st.pos_edit.is_none());
    }
}
