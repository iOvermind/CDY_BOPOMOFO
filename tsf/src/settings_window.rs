// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The settings window (the 設定視窗 of the demo page): 一般 (色彩模式, 輔色, 候選字大小,
//! Shift 切換, 選字鍵) and 候選清單 (browse every reading; reorder, add and delete characters).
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

use cdy_bopomofo_engine::engine::SelectionKeys;
use windows::core::{w, PCSTR, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, BOOL, ERROR_CLASS_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, MonitorFromRect, MONITOR_DEFAULTTONULL, PAINTSTRUCT,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCandidateWindow,
    ImmSetCompositionWindow, CANDIDATEFORM, CFS_EXCLUDE, CFS_FORCE_POSITION, COMPOSITIONFORM,
    GCS_COMPSTR, GCS_RESULTSTR, IME_COMPOSITION_STRING,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT,
    VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateCaret, CreateWindowExW, DefWindowProcW, DestroyCaret,
    DispatchMessageW, FindWindowW, GetClientRect, GetMessageW, GetWindowLongPtrW,
    GetWindowPlacement, IsIconic, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassExW,
    SendMessageW, SetCaretPos, SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPlacement, SetWindowPos, ShowWindow, TranslateMessage, ASFW_ANY, CREATESTRUCTW,
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, GWLP_USERDATA, HTCLIENT, ICON_BIG, ICON_SMALL,
    IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZENS, MINMAXINFO, MSG, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOZORDER, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWMAXIMIZED, WINDOWPLACEMENT, WM_CHAR,
    WM_DESTROY, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT,
    WM_SETCURSOR, WM_SETFOCUS, WM_SETICON, WM_SETTINGCHANGE, WM_SIZE, WM_THEMECHANGED, WM_TIMER,
    WNDCLASSEXW, WPF_RESTORETOMAXIMIZED, WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
};

use crate::backup::{self, Backup};
use crate::com;
use crate::credits::CREDITS;
use crate::dictionary;
use crate::layout::Rect;
use crate::order::{self, OrderModel, Query};
use crate::popup::{Canvas, Font, Graphics};
use crate::register;
use crate::settings::{Accent, ColorMode, Settings, WindowPlace, OPACITY_RANGE};
use crate::theme::{system_accent, Palette, Rgba, WindowPalette};

pub const CLASS: PCWSTR = w!("CDY_BOPOMOFO_Settings");
/// The project's display name, then 設定 (docs/rules/DESIGN_RULES.md §4.11).
const TITLE: &str = "《注音輸入法》(CDY_BOPOMOFO) 設定";

const NAV_W: f32 = 220.0;
/// Space on both sides of the page content (between the nav and the window edge).
const PAGE_INSET: f32 = 24.0;
const START_SIZE: (f32, f32) = (980.0, 700.0);
const MIN_SIZE: (f32, f32) = (860.0, 520.0);
const ROW_H: f32 = 44.0;
const ROW_GAP: f32 = 2.0;
const CARET_TIMER: usize = 1;
const COPY_TIMER: usize = 2;
const CF_UNICODETEXT: u32 = 13;
/// `.scard` left and right padding, and the 輔色 panel's padding all round.
const CARD_INSET: f32 = 16.0;
const SWATCH: f32 = 36.0;
const SWATCH_GAP: f32 = 6.0;

/// The Windows accent presets (設定 > 個人化 > 色彩 > Windows 色彩) as 0xRRGGBB, row by
/// row, 8 to a row.
const ACCENT_PRESETS: [u32; 48] = [
    0xFFB900, 0xFF8C00, 0xF7630C, 0xCA5010, 0xDA3B01, 0xEF6950, 0xD13438, 0xFF4343, //
    0xE74856, 0xE81123, 0xEA005E, 0xC30052, 0xE3008C, 0xBF0077, 0xC239B3, 0x9A0089, //
    0x0078D7, 0x0063B1, 0x8E8CD8, 0x6B69D6, 0x8764B8, 0x744DA9, 0xB146C2, 0x881798, //
    0x0099BC, 0x2D7D9A, 0x00B7C3, 0x038387, 0x00B294, 0x018574, 0x00CC6A, 0x10893E, //
    0x7A7574, 0x5D5A58, 0x68768A, 0x515C6B, 0x567C73, 0x486860, 0x498205, 0x107C10, //
    0x767676, 0x4C4A48, 0x69797E, 0x4A5459, 0x647C64, 0x525E54, 0x847545, 0x7E735F, //
];

/// The 輔色 segments: index 0 follows the system (Windows) accent, 1 is a custom color.
const ACCENT_MODES: [&str; 2] = ["跟隨系統", "自訂"];

/// The 選字鍵 segments: the keys, the label and the card's description.
const SELECTION_KEYS: [(SelectionKeys, &str, &str); 2] = [
    (
        SelectionKeys::OneToNine,
        "1 – 9",
        "每頁 9 個候選字，數字鍵 1 到 9 選字",
    ),
    (
        SelectionKeys::OneToZero,
        "1 – 0",
        "每頁 10 個候選字，數字鍵 1 到 9 和 0 選字",
    ),
];

const HEX_HINT: &str = "按 Enter 套用";
const HEX_ERROR: &str = "請輸入 #RRGGBB，例如 #0078D7";

/// Starts the settings window in its own process (or brings the open one forward).
pub fn launch() {
    // The registered DLL, not this one: after an upgrade this process may still run the old
    // version, whose folder the upgrade removed.
    let registered = register::registered_dll().filter(|p| p.exists());
    let Some(dll) = registered.or_else(com::module_path) else {
        com::error("settings: cannot find the DLL");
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
        Ok(_) => com::info("settings window launched"),
        Err(e) => com::error(&format!("cannot start the settings window: {e}")),
    }
}

/// `rundll32 cdy_bopomofo.dll,OpenSettings`: runs the settings window until it closes.
///
/// # Safety
/// Called by rundll32 with its usual arguments (none are used).
#[no_mangle]
pub unsafe extern "system" fn OpenSettings(_hwnd: HWND, _inst: HINSTANCE, _cmd: PCSTR, _show: i32) {
    com::guard(
        "OpenSettings",
        || (),
        || {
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
                com::error(&format!("settings window: {e}"));
            }
        },
    );
}

/// Puts the (still hidden) window where it was when it last closed, if that is still on a
/// screen. Returns whether it was maximized.
fn restore_place(hwnd: HWND) -> bool {
    let Some(place) = WindowPlace::load() else {
        return false;
    };
    let rc = RECT {
        left: place.left,
        top: place.top,
        right: place.right,
        bottom: place.bottom,
    };
    // SAFETY: plain queries and a placement for our own window, with valid structs.
    unsafe {
        if MonitorFromRect(&rc, MONITOR_DEFAULTTONULL).is_invalid() {
            return false; // that screen is gone
        }
        let wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: SW_HIDE.0 as u32,
            rcNormalPosition: rc,
            ..Default::default()
        };
        if SetWindowPlacement(hwnd, &wp).is_err() {
            return false;
        }
    }
    place.maximized
}

/// Remembers where the window is (its restored rectangle) and whether it is maximized.
fn save_place(hwnd: HWND) {
    let mut wp = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: our own live window and a valid struct.
    if unsafe { GetWindowPlacement(hwnd, &mut wp) }.is_err() {
        return;
    }
    let r = wp.rcNormalPosition;
    let maximized =
        wp.showCmd == SW_SHOWMAXIMIZED.0 as u32 || (wp.flags.0 & WPF_RESTORETOMAXIMIZED.0) != 0;
    WindowPlace {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
        maximized,
    }
    .save();
}

/// The system's 另存新檔 (`save`) or 開啟 dialog for an exported settings file; `None`
/// when canceled.
fn pick_file(owner: HWND, save: bool) -> Option<std::path::PathBuf> {
    use windows::core::Interface;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog,
        SIGDN_FILESYSPATH,
    };
    let filter_name = com::wide(&format!("注音輸入法設定檔 (*.{})", backup::EXTENSION));
    let filter_spec = com::wide(&format!("*.{}", backup::EXTENSION));
    let extension = com::wide(backup::EXTENSION);
    let file_name = com::wide("注音輸入法設定");
    let title = com::wide(if save { "匯出設定" } else { "匯入設定" });
    // SAFETY: COM calls on this thread with strings that outlive them; the path string is
    // freed with CoTaskMemFree as the dialog requires.
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let picked = (|| -> windows::core::Result<std::path::PathBuf> {
            let dialog: IFileDialog = if save {
                CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?
                    .cast()?
            } else {
                CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?
                    .cast()?
            };
            let filters = [COMDLG_FILTERSPEC {
                pszName: PCWSTR(filter_name.as_ptr()),
                pszSpec: PCWSTR(filter_spec.as_ptr()),
            }];
            dialog.SetFileTypes(&filters)?;
            dialog.SetDefaultExtension(PCWSTR(extension.as_ptr()))?;
            dialog.SetTitle(PCWSTR(title.as_ptr()))?;
            if save {
                dialog.SetFileName(PCWSTR(file_name.as_ptr()))?;
            }
            dialog.Show(owner)?;
            let item = dialog.GetResult()?;
            let raw = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = raw.to_string();
            CoTaskMemFree(Some(raw.0 as *const _));
            Ok(std::path::PathBuf::from(path?))
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        picked.ok()
    }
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
        if crate::popup::enable_backdrop(hwnd, crate::popup::Backdrop::Acrylic) {
            let opacity = window.st.borrow().settings.window_opacity;
            window
                .gfx
                .set_backdrop(Some(crate::theme::TintOpacity::percent(opacity)));
        }
        window.apply_frame_colors(&window.palette());
        if let Ok(icon) = crate::langbar::tile_icon("注", (32.0 * scale) as i32) {
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_BIG as usize),
                LPARAM(icon.0 as isize),
            );
        }
        if let Ok(icon) = crate::langbar::tile_icon("注", (16.0 * scale) as i32) {
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL as usize),
                LPARAM(icon.0 as isize),
            );
        }
        let maximized = restore_place(hwnd);
        let _ = ShowWindow(hwnd, if maximized { SW_SHOWMAXIMIZED } else { SW_SHOW });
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
    /// 版權聲明: this project's license and the third-party notices ([`crate::credits`]).
    Credits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusId {
    Search,
    AddChar,
    AddPos,
    PosEdit,
    AccentHex,
}

/// What a click or hover can land on.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Nav(Page),
    ColorMode(usize),
    /// Index into [`ACCENT_MODES`].
    AccentMode(usize),
    /// Index into [`ACCENT_PRESETS`].
    Preset(usize),
    Size(usize),
    ShiftToggle,
    /// Index into [`SELECTION_KEYS`].
    Keys(usize),
    Chip(String),
    Back,
    Reset,
    Add,
    Copy,
    /// 版權聲明's 複製 under the [`CREDITS`] entry at this index.
    CopyCredit(usize),
    Handle(usize),
    Pos(usize),
    Up(usize),
    Down(usize),
    Del(usize),
    Field(FocusId),
    /// The strip along the window's right edge holding the scroll bar.
    ScrollBar,
    /// A 不透明度 slider's track.
    Slider(Slider),
    /// 匯出… / 匯入… and the import confirmation's 取代 / 取消.
    Export,
    Import,
    ImportConfirm,
    ImportCancel,
}

/// A file dialog a press asked for; the window runs it (it needs the window).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileRequest {
    Export,
    Import,
}

/// A read, checked file waiting for 取代: its name, what it holds and how many readings
/// its order overrides change.
#[derive(Clone, Debug, PartialEq)]
struct PendingImport {
    name: String,
    backup: Backup,
    readings: usize,
}

/// The 不透明度 sliders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slider {
    Popup,
    Window,
}

/// A slider's thumb travels this far (DIPs); the hit box adds [`THUMB_R`] at each end.
const SLIDER_W: f32 = 200.0;
const THUMB_R: f32 = 10.0;

/// The slider value under `x` on a track whose hit box is `hit`.
fn slider_value(hit: Rect, x: f32) -> u8 {
    let (lo, hi) = (*OPACITY_RANGE.start(), *OPACITY_RANGE.end());
    let left = hit.left + THUMB_R;
    let width = hit.right - hit.left - 2.0 * THUMB_R;
    let frac = ((x - left) / width).clamp(0.0, 1.0);
    lo + (frac * f32::from(hi - lo)).round() as u8
}

impl Target {
    /// A member of a pick-one group (the segments, the presets): Tab stops only at the one
    /// picked, and the arrow keys pick another.
    fn pick_one(&self) -> bool {
        matches!(
            self,
            Self::ColorMode(_)
                | Self::AccentMode(_)
                | Self::Preset(_)
                | Self::Size(_)
                | Self::Keys(_)
        )
    }
}

fn same_group(a: &Target, b: &Target) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// Where Tab (Shift+Tab when `back`) moves from `current` in the tab `order`, wrapping
/// around. From nothing, or from a control not in the order, it starts at the first (last).
fn next_focus(order: &[Target], current: Option<&Target>, back: bool) -> Option<Target> {
    let n = order.len();
    let at = current.and_then(|c| order.iter().position(|t| t == c));
    let i = match (at, back) {
        (None, false) => 0,
        (None, true) => n.checked_sub(1)?,
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
    };
    order.get(i).cloned()
}

/// Member `i` of a pick-one group of `n` laid out `per_row` to a row, moved `dx` columns
/// and `dy` rows; None past an edge.
fn step(i: usize, n: usize, per_row: usize, dx: isize, dy: isize) -> Option<usize> {
    let per_row = per_row.max(1) as isize;
    let (row, col) = (i as isize / per_row + dy, i as isize % per_row + dx);
    if row < 0 || !(0..per_row).contains(&col) {
        return None;
    }
    let j = (row * per_row + col) as usize;
    (j < n).then_some(j)
}

/// The Windows 11 focus ring around control `r` of target `t`: a 2px ring whose outer edge
/// is 3px out, its corners following the control's. A preset swatch already has a
/// selection ring, so its focus ring goes just outside that. Text fields show focus with
/// their underline instead.
fn focus_ring(t: &Target, r: Rect) -> Option<(Rect, f32)> {
    let (out, radius) = match t {
        Target::Field(_) => return None,
        Target::Preset(_) => (6.0, 4.0),
        t if t.pick_one() => (3.0, 6.0),
        _ => (3.0, 4.0),
    };
    let ring = rect(
        r.left - out,
        r.top - out,
        r.right - r.left + 2.0 * out,
        r.bottom - r.top + 2.0 * out,
    );
    Some((ring, radius + out))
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

/// `#RRGGBB` (the `#` may be left out, any case) as 0xRRGGBB.
fn parse_hex(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

fn hex(rgb: u32) -> String {
    format!("#{rgb:06X}")
}

/// The hex box for `accent`: the custom color, or empty.
fn hex_field(accent: Accent) -> Field {
    match accent {
        Accent::Custom(rgb) => Field::with(hex(rgb)),
        Accent::System => Field::default(),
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
    /// The 輔色 hex box: the custom color, or what is typed until it is committed. Kept
    /// while following Windows, so 自訂 comes back to the last custom color.
    accent_hex: Field,
    /// The hex box did not hold a color when last committed.
    hex_invalid: bool,
    /// What the keyboard is on: a text field (typing goes there) or any other control
    /// (Enter and Space press it). Only the keyboard puts it on a control that is not a
    /// field, and any click takes it off one, so a control's focus ring shows only after
    /// keyboard use, as in Windows.
    focus: Option<Target>,
    hover: Option<Target>,
    pressed: Option<Target>,
    drag: Option<Drag>,
    /// While the scroll bar's thumb is dragged: mouse y minus the thumb's top.
    thumb_grab: Option<f32>,
    /// While a slider's thumb is dragged: which one and its hit box.
    slider_drag: Option<(Slider, Rect)>,
    /// A file dialog to open once the press that asked for it returns.
    request: Option<FileRequest>,
    import_pending: Option<PendingImport>,
    /// The last export or import's result (error when `.1`).
    backup_msg: Option<(String, bool)>,
    scroll: f32,
    add_msg: (String, bool),
    /// The 複製 button showing 「已複製」 for a moment.
    copied: Option<Target>,
    caret_on: bool,
    /// Chip label widths per code: (reading width, sample text, sample width).
    chips: HashMap<String, ChipMetrics>,
    /// Client size in DIPs.
    size: (f32, f32),
    /// A UTF-16 high surrogate waiting for its pair (WM_CHAR sends them one by one).
    surrogate: Option<u16>,
    /// Text an input method is composing in the focused field (not yet part of it), drawn
    /// at the caret; the window draws it itself instead of the system's composition window.
    preedit: String,
}

/// A chip's reading width, sample text (first characters and count) and its width.
type ChipMetrics = (f32, String, f32);

const ADD_HINT: &str = "不填位置就放在最後";

impl State {
    fn new() -> Self {
        let table = dictionary::load_table();
        let model = OrderModel::new(&table, dictionary::read_overrides());
        let settings = Settings::load();
        Self {
            persist: true,
            settings,
            accent_hex: hex_field(settings.accent),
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
            accent_hex: Field::default(),
            hex_invalid: false,
            focus: None,
            hover: None,
            thumb_grab: None,
            slider_drag: None,
            request: None,
            import_pending: None,
            backup_msg: None,
            pressed: None,
            drag: None,
            scroll: 0.0,
            add_msg: (ADD_HINT.into(), false),
            copied: None,
            caret_on: true,
            chips: HashMap::new(),
            size: START_SIZE,
            surrogate: None,
            preedit: String::new(),
        }
    }

    fn field(&self, id: FocusId) -> Option<&Field> {
        match id {
            FocusId::Search => Some(&self.search),
            FocusId::AddChar => Some(&self.add_char),
            FocusId::AddPos => Some(&self.add_pos),
            FocusId::PosEdit => self.pos_edit.as_ref().map(|(_, f)| f),
            FocusId::AccentHex => Some(&self.accent_hex),
        }
    }

    fn field_mut(&mut self, id: FocusId) -> Option<&mut Field> {
        match id {
            FocusId::Search => Some(&mut self.search),
            FocusId::AddChar => Some(&mut self.add_char),
            FocusId::AddPos => Some(&mut self.add_pos),
            FocusId::PosEdit => self.pos_edit.as_mut().map(|(_, f)| f),
            FocusId::AccentHex => Some(&mut self.accent_hex),
        }
    }

    /// Writes the 一般 settings to the registry (not in tests).
    fn save_settings(&self) {
        if self.persist {
            self.settings.save();
        }
    }

    fn opacity(&self, which: Slider) -> u8 {
        match which {
            Slider::Popup => self.settings.popup_opacity,
            Slider::Window => self.settings.window_opacity,
        }
    }

    /// Sets a 不透明度, kept inside [`OPACITY_RANGE`]; saved when it changes.
    fn set_opacity(&mut self, which: Slider, value: i32) {
        let lo = i32::from(*OPACITY_RANGE.start());
        let hi = i32::from(*OPACITY_RANGE.end());
        let v = value.clamp(lo, hi) as u8;
        let slot = match which {
            Slider::Popup => &mut self.settings.popup_opacity,
            Slider::Window => &mut self.settings.window_opacity,
        };
        if *slot != v {
            *slot = v;
            self.save_settings();
        }
    }

    /// Checks an exported file's text before asking to 取代 with it.
    fn stage_import(&mut self, name: String, text: &str) {
        self.import_pending = None;
        let checked = backup::parse(text).and_then(|backup| {
            let readings = self
                .model
                .check_file(&backup.overrides)
                .map_err(|e| format!("檔案裡的字序修正有問題：{e}"))?;
            Ok(PendingImport {
                name,
                backup,
                readings,
            })
        });
        match checked {
            Ok(pending) => {
                self.backup_msg = None;
                self.import_pending = Some(pending);
            }
            Err(e) => self.backup_msg = Some((e, true)),
        }
    }

    /// 取代: the pending file's settings and order overrides replace the current ones. The
    /// current overrides file is kept as `order-overrides.backup.txt` first.
    fn apply_import(&mut self) {
        let Some(pending) = self.import_pending.take() else {
            return;
        };
        let Backup {
            settings,
            overrides,
        } = pending.backup;
        if let Err(e) = self.model.replace_file(overrides) {
            self.backup_msg = Some((format!("檔案裡的字序修正有問題：{e}"), true));
            return;
        }
        if self.persist {
            if let Some(path) = dictionary::user_overrides_path().filter(|p| p.exists()) {
                let _ = std::fs::copy(&path, path.with_file_name("order-overrides.backup.txt"));
            }
            if let Err(e) = dictionary::write_overrides(self.model.file_text()) {
                com::error(&format!("cannot save order-overrides.txt: {e}"));
                self.backup_msg = Some((format!("無法儲存字序修正：{e}"), true));
                return;
            }
        }
        self.settings = settings;
        self.accent_hex = hex_field(settings.accent);
        self.hex_invalid = false;
        self.save_settings();
        self.editing = None;
        self.chips.clear();
        self.backup_msg = Some((format!("已匯入「{}」", pending.name), false));
    }

    /// Makes `accent` the 輔色; a custom color also goes into the hex box.
    fn set_accent(&mut self, accent: Accent) {
        if let Accent::Custom(rgb) = accent {
            self.accent_hex = Field::with(hex(rgb));
        }
        self.hex_invalid = false;
        self.settings.accent = accent;
        self.save_settings();
    }

    /// The 輔色 segments. 自訂 keeps a custom color already in use, else takes the last one
    /// typed or picked, else starts from `windows` (0xRRGGBB).
    fn pick_accent_mode(&mut self, i: usize, windows: u32) {
        let accent = match (i, self.settings.accent) {
            (0, _) => Accent::System,
            (_, Accent::Custom(rgb)) => Accent::Custom(rgb),
            (_, Accent::System) => {
                Accent::Custom(parse_hex(&self.accent_hex.text).unwrap_or(windows))
            }
        };
        self.set_accent(accent);
    }

    /// Enter in the hex box, or leaving it: a #RRGGBB becomes the 輔色, anything else is
    /// kept and flagged.
    fn commit_hex(&mut self) {
        match parse_hex(&self.accent_hex.text) {
            Some(rgb) => self.set_accent(Accent::Custom(rgb)),
            None => self.hex_invalid = true,
        }
    }

    /// Writes the overrides file after a change and forgets cached chip widths.
    fn changed(&mut self, code: &str) {
        self.chips.remove(code);
        if !self.persist {
            return;
        }
        if let Err(e) = dictionary::write_overrides(self.model.file_text()) {
            com::error(&format!("cannot save order-overrides.txt: {e}"));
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
    /// Returns the row the character is on afterwards.
    fn finish_pos_edit(&mut self, apply: bool) -> Option<usize> {
        let (index, field) = self.pos_edit.take()?;
        if self.field_focus() == Some(FocusId::PosEdit) {
            self.focus = None;
        }
        let (Some(code), true) = (self.editing.clone(), apply) else {
            return Some(index);
        };
        let len = self.model.list(&code).len();
        match field.text.trim().parse::<usize>() {
            Ok(n) if n >= 1 && len > 0 => {
                self.model.move_char(&code, index, n - 1);
                self.changed(&code);
                Some((n - 1).min(len - 1))
            }
            _ => Some(index),
        }
    }

    /// The text field that has the keyboard.
    fn field_focus(&self) -> Option<FocusId> {
        match self.focus {
            Some(Target::Field(id)) => Some(id),
            _ => None,
        }
    }

    /// Moves the keyboard to `t`; leaving the position box or the hex box commits it.
    fn set_focus(&mut self, t: Option<Target>) {
        let current = self.field_focus();
        let leaving = |id| current == Some(id) && t != Some(Target::Field(id));
        if leaving(FocusId::PosEdit) {
            self.finish_pos_edit(true);
        }
        if leaving(FocusId::AccentHex) {
            self.commit_hex();
        }
        self.focus = t;
        self.caret_on = true;
    }

    /// What a click on `t` does. Returns text to put on the clipboard.
    fn activate(&mut self, t: Target) -> Option<String> {
        match t.clone() {
            Target::Nav(page) => {
                if self.page != page {
                    self.page = page;
                    self.scroll = 0.0;
                }
                if page == Page::List {
                    self.set_focus(Some(Target::Field(FocusId::Search)));
                }
            }
            Target::ColorMode(i) => {
                self.settings.color_mode =
                    [ColorMode::System, ColorMode::Light, ColorMode::Dark][i];
                self.save_settings();
            }
            Target::AccentMode(i) => self.pick_accent_mode(i, system_accent().to_rgb24()),
            Target::Preset(i) => self.set_accent(Accent::Custom(ACCENT_PRESETS[i])),
            Target::Size(i) => {
                self.settings.candidate_size = i;
                self.save_settings();
            }
            Target::ShiftToggle => {
                self.settings.shift_toggle = !self.settings.shift_toggle;
                self.save_settings();
            }
            Target::Keys(i) => {
                self.settings.selection_keys = SELECTION_KEYS[i].0;
                self.save_settings();
            }
            Target::Chip(code) => {
                self.search = Field::with(order::reading(&code));
                self.open(code);
            }
            Target::Back => {
                self.search.clear();
                self.browse();
                self.set_focus(Some(Target::Field(FocusId::Search)));
            }
            Target::Reset => {
                if let Some(code) = self.editing.clone() {
                    self.model.reset(&code);
                    self.changed(&code);
                }
            }
            Target::Add => self.add(),
            Target::Copy => {
                self.copied = Some(t);
                return Some(self.model.overrides_preview());
            }
            Target::CopyCredit(i) => {
                self.copied = Some(t);
                return Some(CREDITS[i].text.to_string());
            }
            Target::Pos(i) => {
                self.pos_edit = Some((i, Field::with((i + 1).to_string())));
                self.set_focus(Some(Target::Field(FocusId::PosEdit)));
            }
            Target::Up(i) | Target::Down(i) => {
                if let Some(code) = self.editing.clone() {
                    let to = if matches!(t, Target::Up(_)) {
                        i.saturating_sub(1)
                    } else {
                        i + 1
                    };
                    self.model.move_char(&code, i, to);
                    self.changed(&code);
                }
            }
            Target::Del(i) => {
                if let Some(code) = self.editing.clone() {
                    self.model.delete(&code, i);
                    self.changed(&code);
                }
            }
            Target::Export => self.request = Some(FileRequest::Export),
            Target::Import => self.request = Some(FileRequest::Import),
            Target::ImportConfirm => self.apply_import(),
            Target::ImportCancel => self.import_pending = None,
            Target::Handle(_) | Target::Field(_) | Target::ScrollBar | Target::Slider(_) => {}
        }
        None
    }

    // ------------------------------------------------------------ keyboard

    /// A keyboard step `f`, given the whole page as `layout` lays it out (nothing culled).
    /// Afterwards the focus settles on a control that takes it, scrolled into view.
    fn keyboard<R>(
        &mut self,
        layout: impl Fn(&Self) -> Scene,
        f: impl FnOnce(&mut Self, &Scene) -> R,
    ) -> R {
        let r = f(self, &layout(self));
        let scene = layout(self);
        self.settle(&scene);
        self.reveal(&scene);
        r
    }

    /// Tab, or Shift+Tab when `back`.
    fn tab(&mut self, scene: &Scene, back: bool) {
        let next = next_focus(&scene.tab_order(), self.focus.as_ref(), back);
        self.set_focus(next);
    }

    /// Enter or Space on control `t`: what a click does, then the keyboard stays where the
    /// next press makes sense. Returns text to put on the clipboard.
    fn press(&mut self, t: Target) -> Option<String> {
        let copy = self.activate(t.clone());
        if self.focus.as_ref() != Some(&t) {
            // the press moved the keyboard itself (to a text field)
            return copy;
        }
        let n = self
            .editing
            .as_deref()
            .map_or(0, |c| self.model.list(c).len());
        let next = match t {
            // ↑ and ↓ follow the character they moved, so pressing again moves it further
            Target::Up(i) if i > 1 => Target::Up(i - 1),
            Target::Up(_) => Target::Down(0),
            Target::Down(i) if i + 2 < n => Target::Down(i + 1),
            Target::Down(i) => Target::Up(i + 1),
            // × moves on to the next character's, or the last one's
            Target::Del(i) if i < n => Target::Del(i),
            Target::Del(_) if n > 0 => Target::Del(n - 1),
            // the last × and 還原預設 disable themselves; the add box comes next
            Target::Del(_) | Target::Reset => Target::Field(FocusId::AddChar),
            // a chip opens its reading, whose first control is 所有讀音
            Target::Chip(_) => Target::Back,
            t => t,
        };
        self.set_focus(Some(next));
        copy
    }

    /// An arrow key on a pick-one member: picks the neighbour `dx` columns and `dy` rows
    /// away, and the keyboard goes with it; nothing past the ends.
    fn arrow(&mut self, scene: &Scene, dx: isize, dy: isize) {
        let Some(t) = self.focus.clone() else {
            return;
        };
        let group: Vec<&(Rect, Target, bool)> =
            scene.hits.iter().filter(|h| same_group(&h.1, &t)).collect();
        let Some(i) = group.iter().position(|h| h.1 == t) else {
            return;
        };
        let per_row = group.iter().filter(|h| h.0.top == group[0].0.top).count();
        if let Some(j) = step(i, group.len(), per_row, dx, dy) {
            let next = group[j].1.clone();
            self.activate(next.clone());
            self.focus = Some(next);
        }
    }

    /// Keeps the keyboard on a control `scene` can Tab to: a pick-one member that is no
    /// longer the one picked hands it to the one that is; a control that is gone drops it.
    fn settle(&mut self, scene: &Scene) {
        let Some(t) = self.focus.clone() else {
            return;
        };
        let order = scene.tab_order();
        if !order.contains(&t) {
            self.focus = order
                .into_iter()
                .find(|o| t.pick_one() && same_group(o, &t));
        }
    }

    /// Scrolls the page so the focused control shows whole, PAGE_INSET inside its top and
    /// bottom edges. The nav does not scroll.
    fn reveal(&mut self, scene: &Scene) {
        let Some(t) = &self.focus else {
            return;
        };
        if matches!(t, Target::Nav(_)) {
            return;
        }
        let Some((r, ..)) = scene.hits.iter().find(|h| &h.1 == t) else {
            return;
        };
        let bottom = self.size.1 - PAGE_INSET;
        if r.top < PAGE_INSET {
            self.scroll -= PAGE_INSET - r.top;
        } else if r.bottom > bottom {
            self.scroll += r.bottom - bottom;
        }
    }
}

// ---------------------------------------------------------------- scene

#[derive(Clone, Copy, Debug, PartialEq)]
enum Icon {
    Gear,
    Grid,
    Info,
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
    /// What the mouse can land on, in the order Tab visits: (box, target, Tab stops here).
    hits: Vec<(Rect, Target, bool)>,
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
        self.hit_with(r, t, true);
    }

    /// A hit that Tab stops at only when `tab`.
    fn hit_with(&mut self, r: Rect, t: Target, tab: bool) {
        self.hits.push((r, t, tab));
    }

    fn at(&self, x: f32, y: f32) -> Option<Target> {
        self.hits
            .iter()
            .rev()
            .find(|(r, ..)| r.contains(x, y))
            .map(|(_, t, _)| t.clone())
    }

    fn tab_order(&self) -> Vec<Target> {
        self.hits
            .iter()
            .filter(|h| h.2)
            .map(|h| h.1.clone())
            .collect()
    }
}

/// Width of the strip along the right edge that holds the scroll bar.
const SCROLLBAR_STRIP: f32 = 12.0;
/// Space kept between the scroll bar's track and the window's edges.
const SCROLLBAR_MARGIN: f32 = 4.0;
const THUMB_MIN: f32 = 24.0;

/// The scroll bar's track and thumb (vertical extents; x is up to the caller) for a
/// `view`-tall window over `content`, or `None` when everything fits.
fn scrollbar(view: f32, content: f32, scroll: f32) -> Option<(Rect, Rect)> {
    if content <= view {
        return None;
    }
    let track = Rect::new(0.0, SCROLLBAR_MARGIN, 0.0, view - 2.0 * SCROLLBAR_MARGIN);
    let track_h = track.bottom - track.top;
    let thumb_h = (track_h * view / content).clamp(THUMB_MIN.min(track_h), track_h);
    let travel = track_h - thumb_h;
    let top = track.top + travel * (scroll / (content - view)).clamp(0.0, 1.0);
    Some((track, Rect::new(0.0, top, 0.0, thumb_h)))
}

/// The scroll that puts the thumb's top at `thumb_top` (the inverse of [`scrollbar`]).
fn scroll_for_thumb(view: f32, content: f32, thumb_top: f32) -> f32 {
    let Some((track, thumb)) = scrollbar(view, content, 0.0) else {
        return 0.0;
    };
    let travel = (track.bottom - track.top) - (thumb.bottom - thumb.top);
    if travel <= 0.0 {
        return 0.0;
    }
    ((thumb_top - track.top) / travel).clamp(0.0, 1.0) * (content - view)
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
    /// Leave out chips and rows outside the window (painting does; the keyboard needs the
    /// whole page to Tab through it).
    cull: bool,
    /// Chip widths measured while building, for the cache.
    measured: Vec<(String, ChipMetrics)>,
}

/// Lays out the window for `st`, everything or (`cull`) only what shows. Returns the scene
/// and the chip widths it measured.
fn layout(
    st: &State,
    gfx: &Graphics,
    p: WindowPalette,
    cull: bool,
) -> (Scene, Vec<(String, ChipMetrics)>) {
    let left = NAV_W + PAGE_INSET;
    Builder {
        st,
        gfx,
        p,
        sc: Scene::default(),
        left,
        width: (st.size.0 - left - PAGE_INSET).max(200.0),
        cull,
        measured: Vec::new(),
    }
    .build()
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
        !self.cull || overlap(rect(0.0, self.y(top), 1.0, h), (0.0, self.st.size.1))
    }

    fn build(mut self) -> (Scene, Vec<(String, ChipMetrics)>) {
        self.nav();
        let page = rect(NAV_W, 0.0, self.st.size.0 - NAV_W, self.st.size.1);
        self.sc.draws.push(Draw::Clip(page));
        let title = match self.st.page {
            Page::General => "一般",
            Page::List => "候選清單",
            Page::Credits => "版權聲明",
        };
        let y0 = self.y(10.0);
        self.sc.text(
            title,
            rect(self.left, y0, self.width, 36.0),
            Font::Title,
            self.p.text,
        );
        let bottom = match self.st.page {
            Page::General => self.general(64.0),
            Page::List => self.list(64.0),
            Page::Credits => self.credits(64.0),
        };
        self.sc.content = bottom + 28.0;
        self.sc.draws.push(Draw::Unclip);
        self.scroll_bar();
        let focused = self.st.focus.as_ref();
        let ring = (self.sc.hits.iter())
            .find(|h| Some(&h.1) == focused)
            .and_then(|(r, t, _)| focus_ring(t, *r));
        if let Some((r, radius)) = ring {
            self.sc
                .draws
                .push(Draw::Stroke(r, radius, 2.0, self.p.text));
        }
        (self.sc, self.measured)
    }

    /// Windows 11's overlay scroll bar: a 2px line that widens to a 6px thumb while the
    /// mouse is over its strip or drags it.
    fn scroll_bar(&mut self) {
        let (w, h) = self.st.size;
        let Some((_, thumb)) = scrollbar(h, self.sc.content, self.st.scroll) else {
            return;
        };
        let wide = self.st.thumb_grab.is_some() || self.st.hover == Some(Target::ScrollBar);
        let width = if wide { 6.0 } else { 2.0 };
        let r = rect(w - 3.0 - width, thumb.top, width, thumb.bottom - thumb.top);
        let color = if wide { self.p.text2 } else { self.p.text3 };
        self.sc.fill(r, width / 2.0, color);
        let strip = rect(w - SCROLLBAR_STRIP, 0.0, SCROLLBAR_STRIP, h);
        self.sc.hit_with(strip, Target::ScrollBar, false);
    }

    fn nav(&mut self) {
        let p = self.p;
        // 版權聲明 sits apart at the bottom, like Windows Settings' 關於.
        let bottom = (self.st.size.1 - 6.0 - 36.0).max(6.0 + 2.0 * 38.0 + 12.0);
        for (top, (page, label, icon)) in [
            (6.0, (Page::General, "一般", Icon::Gear)),
            (6.0 + 38.0, (Page::List, "候選清單", Icon::Grid)),
            (bottom, (Page::Credits, "版權聲明", Icon::Info)),
        ] {
            let r = rect(6.0, top, NAV_W - 12.0, 36.0);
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
        y = self.card(
            y,
            "色彩模式",
            "跟隨系統，或固定用淺色、深色",
            |b, r| {
                b.segments(r, &["跟隨系統", "淺色", "深色"], mode, Target::ColorMode);
            },
        );
        let custom = match s.accent {
            Accent::System => None,
            Accent::Custom(rgb) => Some(rgb),
        };
        let accent_mode = usize::from(custom.is_some());
        let desc = "候選清單、中/英提示和設定視窗都染上這個顏色";
        y = self.card(y, "輔色", desc, |b, r| {
            let seg = b.segments(r, &ACCENT_MODES, accent_mode, Target::AccentMode);
            let sw = rect(seg.left - 12.0 - 28.0, r.center_y() - 14.0, 28.0, 28.0);
            b.sc.fill(sw, 4.0, b.p.raw_accent);
        });
        if let Some(rgb) = custom {
            y = self.accent_panel(y, rgb);
        }
        y = self.card(
            y,
            "候選字大小",
            "候選清單裡字的大小",
            |b, r| {
                b.segments(r, &["小", "中", "大"], s.candidate_size, Target::Size);
            },
        );
        y = self.card(
            y,
            "候選清單不透明度",
            "候選清單和中/英提示；越低越透出後面的視窗",
            |b, r| b.slider(r, s.popup_opacity, Slider::Popup),
        );
        y = self.card(
            y,
            "設定視窗不透明度",
            "這個視窗和安裝視窗；越低越透出後面的視窗",
            |b, r| b.slider(r, s.window_opacity, Slider::Window),
        );
        y = self.card(
            y,
            "按 Shift 切換中/英",
            "單按 Shift 放開時切換；關閉後只能點工作列圖示切換",
            |b, r| b.toggle(r, s.shift_toggle),
        );
        let keys = SELECTION_KEYS
            .iter()
            .position(|(k, ..)| *k == s.selection_keys)
            .unwrap_or(0);
        let labels = SELECTION_KEYS.map(|(_, label, _)| label);
        y = self.card(y, "選字鍵", SELECTION_KEYS[keys].2, |b, r| {
            b.segments(r, &labels, keys, Target::Keys);
        });
        let (desc, desc_color) = match &self.st.backup_msg {
            Some((msg, true)) => (msg.as_str(), self.p.mark),
            Some((msg, false)) => (msg.as_str(), self.p.text2),
            None => ("設定和字序修正存成一個檔案，換電腦時匯入", self.p.text2),
        };
        y = self.card_with(y, "匯出／匯入設定", desc, desc_color, |b, r| {
            let import = b.button_width("匯入…");
            let export = b.button_width("匯出…");
            let top = r.center_y() - 16.0;
            let er = rect(r.right - export, top, export, 32.0);
            let ir = rect(er.left - 8.0 - import, top, import, 32.0);
            b.button_at(ir, "匯入…", Target::Import, false, true);
            b.button_at(er, "匯出…", Target::Export, false, true);
        });
        if let Some(pending) = &self.st.import_pending {
            y = self.import_panel(y, pending);
        }
        y
    }

    /// Under the 匯出／匯入 card after a file is picked: what importing replaces, 取代 and 取消.
    fn import_panel(&mut self, y: f32, pending: &PendingImport) -> f32 {
        let p = self.p;
        let h = 68.0;
        let r = rect(self.left, self.y(y), self.width, h);
        self.sc.fill(r, 6.0, p.card);
        self.sc.stroke(r, 6.0, p.stroke);
        let cancel = self.button_width("取消");
        let confirm = self.button_width("取代");
        let top = r.center_y() - 16.0;
        let cr = rect(r.right - CARD_INSET - cancel, top, cancel, 32.0);
        let ok = rect(cr.left - 8.0 - confirm, top, confirm, 32.0);
        let text_w = ok.left - 16.0 - (r.left + CARD_INSET);
        self.sc.text(
            format!("匯入「{}」？", pending.name),
            rect(r.left + CARD_INSET, r.top + 13.0, text_w, 22.0),
            Font::Body,
            p.text,
        );
        let detail = format!(
            "取代目前所有設定，字序修正換成檔案裡的 {} 個讀音；目前的先備份成 order-overrides.backup.txt",
            pending.readings
        );
        self.sc.text(
            &detail,
            rect(r.left + CARD_INSET, r.top + 35.0, text_w, 18.0),
            Font::Caption,
            p.text2,
        );
        self.button_at(ok, "取代", Target::ImportConfirm, true, true);
        self.button_at(cr, "取消", Target::ImportCancel, false, true);
        y + h + 4.0
    }

    fn button_width(&self, label: &str) -> f32 {
        (self.gfx.measure(label, Font::BodyCenter).ceil() + 32.0).max(80.0)
    }

    /// Under the 輔色 card while 自訂 is on: the Windows presets as swatches (the one in use
    /// ringed) and the hex box.
    fn accent_panel(&mut self, y: f32, rgb: u32) -> f32 {
        let p = self.p;
        let fits = ((self.width - 2.0 * CARD_INSET + SWATCH_GAP) / (SWATCH + SWATCH_GAP)).floor();
        let per_row = (fits.max(1.0) as usize).min(8);
        let rows = ACCENT_PRESETS.len().div_ceil(per_row);
        let grid_h = rows as f32 * (SWATCH + SWATCH_GAP) - SWATCH_GAP;
        let h = CARD_INSET + grid_h + CARD_INSET + 32.0 + CARD_INSET;
        let r = rect(self.left, self.y(y), self.width, h);
        self.sc.fill(r, 6.0, p.card);
        self.sc.stroke(r, 6.0, p.stroke);
        let left = r.left + CARD_INSET;
        let top = r.top + CARD_INSET;
        let step = SWATCH + SWATCH_GAP;
        // Tab stops at the swatch in use, or at the first when the color is none of them.
        let listed = ACCENT_PRESETS.contains(&rgb);
        for (i, &color) in ACCENT_PRESETS.iter().enumerate() {
            let (row, col) = ((i / per_row) as f32, (i % per_row) as f32);
            let sw = rect(left + col * step, top + row * step, SWATCH, SWATCH);
            let t = Target::Preset(i);
            self.sc.fill(sw, 4.0, Rgba::from_rgb24(color));
            // A ring 2px out from the swatch: 2px in the text color for the one in use,
            // 1px secondary text on hover.
            let ring = rect(sw.left - 4.0, sw.top - 4.0, SWATCH + 8.0, SWATCH + 8.0);
            if color == rgb {
                self.sc.draws.push(Draw::Stroke(ring, 8.0, 2.0, p.text));
            } else if self.hovered(&t) {
                self.sc.draws.push(Draw::Stroke(ring, 8.0, 1.0, p.text2));
            }
            self.sc.hit_with(sw, t, color == rgb || (!listed && i == 0));
        }
        let fy = top + grid_h + CARD_INSET;
        let lw = self.gfx.measure("色碼", Font::Body).ceil();
        self.sc
            .text("色碼", rect(left, fy, lw + 2.0, 32.0), Font::Body, p.text);
        let field = rect(left + lw + 8.0, fy, 120.0, 32.0);
        self.field(FocusId::AccentHex, field, Font::Body, "#RRGGBB");
        let (msg, color) = if self.st.hex_invalid {
            (HEX_ERROR, p.mark)
        } else if self.st.field_focus() == Some(FocusId::AccentHex) {
            (HEX_HINT, p.text2)
        } else {
            ("", p.text2)
        };
        let msg_left = field.right + 10.0;
        let msg_rect = rect(msg_left, fy, r.right - CARD_INSET - msg_left, 32.0);
        self.sc.text(msg, msg_rect, Font::Caption, color);
        y + h + 4.0
    }

    /// A `.scard`: title and description on the left, `control` drawn into the right part.
    fn card(
        &mut self,
        y: f32,
        title: &str,
        desc: &str,
        control: impl FnOnce(&mut Self, Rect),
    ) -> f32 {
        let color = self.p.text2;
        self.card_with(y, title, desc, color, control)
    }

    /// A card whose description is drawn in `desc_color` (an error shows there).
    fn card_with(
        &mut self,
        y: f32,
        title: &str,
        desc: &str,
        desc_color: Rgba,
        control: impl FnOnce(&mut Self, Rect),
    ) -> f32 {
        let r = rect(self.left, self.y(y), self.width, 68.0);
        self.sc.fill(r, 6.0, self.p.card);
        self.sc.stroke(r, 6.0, self.p.stroke);
        let inner_w = self.width - 2.0 * CARD_INSET;
        let inner = rect(r.left + CARD_INSET, r.top, inner_w, 68.0);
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
            desc_color,
        );
        control(self, inner);
        y + 68.0 + 4.0
    }

    /// A Windows 11 slider right-aligned in `r`, its value as a percent to its left.
    fn slider(&mut self, r: Rect, value: u8, which: Slider) {
        let p = self.p;
        let t = Target::Slider(which);
        let cy = r.center_y();
        let track = rect(r.right - THUMB_R - SLIDER_W, cy - 2.0, SLIDER_W, 4.0);
        let (lo, hi) = (*OPACITY_RANGE.start(), *OPACITY_RANGE.end());
        let frac = f32::from(value.clamp(lo, hi) - lo) / f32::from(hi - lo);
        let x = track.left + frac * SLIDER_W;
        self.sc.fill(track, 2.0, p.text3);
        self.sc.fill(
            rect(track.left, track.top, x - track.left, 4.0),
            2.0,
            p.accent,
        );
        let thumb = rect(x - THUMB_R, cy - THUMB_R, 2.0 * THUMB_R, 2.0 * THUMB_R);
        self.sc.draws.push(Draw::Dot(x, cy, 2.0 * THUMB_R, p.layer));
        self.sc.stroke(thumb, THUMB_R, p.stroke_strong);
        let inner = if self.st.slider_drag.map(|d| d.0) == Some(which) {
            10.0
        } else if self.hovered(&t) {
            14.0
        } else {
            12.0
        };
        self.sc.draws.push(Draw::Dot(x, cy, inner, p.accent));
        let label = format!("{value}%");
        let lw = self.gfx.measure("90%", Font::Body).ceil();
        let lr = rect(track.left - THUMB_R - 12.0 - lw, cy - 11.0, lw + 2.0, 22.0);
        self.sc.text(&label, lr, Font::Body, p.text);
        let hit = rect(
            track.left - THUMB_R,
            cy - 12.0,
            SLIDER_W + 2.0 * THUMB_R,
            24.0,
        );
        self.sc.hit(hit, t);
    }

    /// A `.seg` group right-aligned in `r`; `make` turns an index into its target. Tab stops
    /// at the selected segment only. Returns the group's rectangle.
    fn segments(
        &mut self,
        r: Rect,
        labels: &[&str],
        selected: usize,
        make: fn(usize) -> Target,
    ) -> Rect {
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
                let radius = if i == 0 || i == labels.len() - 1 {
                    6.0
                } else {
                    0.0
                };
                self.sc.fill(b, radius, self.p.accent);
                // square off the inner corners of the end buttons
                if i == 0 && labels.len() > 1 {
                    self.sc
                        .fill(rect(b.right - 6.0, b.top, 6.0, h), 0.0, self.p.accent);
                } else if i == labels.len() - 1 && labels.len() > 1 {
                    self.sc
                        .fill(rect(b.left, b.top, 6.0, h), 0.0, self.p.accent);
                }
            } else if self.hovered(&t) {
                self.sc.fill(b, 0.0, self.p.control_hover);
            }
            if i > 0 {
                self.sc
                    .fill(rect(b.left, b.top + 1.0, 1.0, h - 2.0), 0.0, self.p.stroke);
            }
            let color = if i == selected {
                self.p.on_accent
            } else {
                self.p.text
            };
            self.sc.text(*label, b, Font::Button13, color);
            self.sc.hit_with(b, t, i == selected);
            x += w;
        }
        self.sc.stroke(outer, 6.0, self.p.stroke_strong);
        outer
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
        // the label is part of the control; 4px to its left keeps the focus ring off it
        let hit = Rect {
            left: lr.left - 4.0,
            ..sw
        };
        self.sc.hit(hit, Target::ShiftToggle);
    }

    // ------------------------------------------------------------ fields and buttons

    fn field(&mut self, id: FocusId, r: Rect, font: Font, placeholder: &str) {
        let p = self.p;
        let focused = self.st.field_focus() == Some(id);
        let field = self.st.field(id).cloned().unwrap_or_default();
        let preedit = if focused {
            self.st.preedit.as_str()
        } else {
            ""
        };
        let mut text = field.text.clone();
        text.insert_str(field.caret.min(text.len()), preedit);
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
        let inner = rect(
            r.left + pad,
            r.top,
            r.right - r.left - 2.0 * pad,
            r.bottom - r.top,
        );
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
            let start = field.caret.min(field.text.len());
            let caret = start + preedit.len();
            if !preedit.is_empty() {
                let a = caret_x(self.gfx, &text, start, inner, font, centered);
                let b = caret_x(self.gfx, &text, caret, inner, font, centered);
                self.sc
                    .fill(rect(a, r.bottom - 8.0, b - a, 1.0), 0.0, p.text);
            }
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
    fn button(
        &mut self,
        x: f32,
        y: f32,
        label: &str,
        t: Target,
        primary: bool,
        enabled: bool,
    ) -> Rect {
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
            self.sc.fill(
                r,
                4.0,
                fade(if hovered { p.control_hover } else { p.control }),
            );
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
        self.sc.text(
            text,
            rect(self.left, wy, w + 4.0, 20.0),
            Font::BodyStrong,
            self.p.text,
        );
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

    // ------------------------------------------------------------ 版權聲明

    /// A card per [`CREDITS`] entry (name, copyright, license, what it is used for), and
    /// under it the full license text with a 複製 button.
    fn credits(&mut self, mut y: f32) -> f32 {
        let p = self.p;
        for (i, c) in CREDITS.iter().enumerate() {
            if i > 0 {
                y += 16.0;
            }
            let lines = [
                c.holder,
                &format!("授權：{}", c.license),
                &format!("用途：{}", c.purpose),
            ];
            let h = 16.0 + 22.0 + 18.0 * lines.len() as f32 + 12.0;
            let r = rect(self.left, self.y(y), self.width, h);
            self.sc.fill(r, 6.0, p.card);
            self.sc.stroke(r, 6.0, p.stroke);
            let inner = r.left + CARD_INSET;
            let inner_w = self.width - 2.0 * CARD_INSET;
            self.sc.text(
                c.name,
                rect(inner, r.top + 13.0, inner_w, 22.0),
                Font::BodyStrong,
                p.text,
            );
            for (k, line) in lines.iter().enumerate() {
                self.sc.text(
                    *line,
                    rect(inner, r.top + 37.0 + 18.0 * k as f32, inner_w, 18.0),
                    Font::Caption,
                    p.text2,
                );
            }
            y += h + 4.0;
            let text_w = self.width - 28.0;
            // a trailing newline would lay out as an empty last line
            let shown = c.text.trim_end();
            let text_h = self.gfx.text_height(shown, Font::License, text_w).ceil();
            let box_h = text_h + 24.0;
            if self.visible(y, box_h) {
                let b = rect(self.left, self.y(y), self.width, box_h);
                self.sc.fill(b, 6.0, p.layer);
                self.sc.stroke(b, 6.0, p.stroke);
                self.sc.text(
                    shown,
                    rect(b.left + 14.0, b.top + 12.0, text_w, text_h),
                    Font::License,
                    p.text,
                );
            }
            y += box_h + 8.0;
            let t = Target::CopyCredit(i);
            let label = if self.st.copied.as_ref() == Some(&t) {
                "已複製"
            } else {
                "複製條文"
            };
            let bw = self.gfx.measure(label, Font::BodyCenter).ceil() + 28.0;
            self.button(
                self.left + self.width - bw,
                self.y(y),
                label,
                t,
                false,
                true,
            );
            y += 32.0;
        }
        y
    }

    // ------------------------------------------------------------ 候選清單

    fn list(&mut self, mut y: f32) -> f32 {
        let fr = rect(self.left, self.y(y), 320.0_f32.min(self.width), 32.0);
        self.field(
            FocusId::Search,
            fr,
            Font::Body,
            "找字或注音，例如 台、ㄅㄢˋ、10",
        );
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
        self.sc.draws.push(Draw::Icon(
            Icon::Left,
            br.left + 6.0,
            br.center_y() - 6.0,
            p.text,
        ));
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
        self.sc.text(
            rd,
            rect(self.left, hy, rw + 4.0, 40.0),
            Font::Reading,
            p.text,
        );
        let ct = format!("{} 個字・大千鍵 {code}", list.len());
        let cw = self.gfx.measure(&ct, Font::Caption).ceil();
        let cx = self.left + rw + 14.0;
        self.sc.text(
            ct,
            rect(cx, hy + 6.0, cw + 4.0, 34.0),
            Font::Caption,
            p.text2,
        );
        if modified {
            let w = self.gfx.measure("已修正", Font::Caption).ceil() + 16.0;
            let b = rect(cx + cw + 14.0, hy + 14.0, w, 20.0);
            self.sc.fill(b, 10.0, p.accent_soft);
            self.sc.text(
                "已修正",
                rect(b.left + 8.0, b.top, w, 20.0),
                Font::Caption,
                p.text,
            );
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
        self.field(
            FocusId::AddChar,
            rect(self.left, ay, 84.0, 32.0),
            Font::FieldChar,
            "字",
        );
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
            rect(
                add.right + 10.0,
                ay,
                self.width - (add.right + 10.0 - self.left),
                32.0,
            ),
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
        let label = if self.st.copied == Some(Target::Copy) {
            "已複製"
        } else {
            "複製"
        };
        let cw = self.gfx.measure(label, Font::BodyCenter).ceil() + 28.0;
        self.button(
            self.left + self.width - cw,
            by,
            label,
            Target::Copy,
            false,
            true,
        );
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
                rect(
                    r.left - 1.0,
                    r.top + 2.0,
                    r.right - r.left + 2.0,
                    ROW_H + 2.0,
                ),
                5.0,
                Rgba::new(0, 0, 0, if p.dark { 0.35 } else { 0.12 }),
            );
            self.sc.fill(r, 4.0, p.background);
            self.sc.fill(r, 4.0, p.accent_soft);
        } else if self.st.drag.is_none()
            && self.st.hover.as_ref().is_some_and(|t| row_of(t) == Some(i))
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
            // Tab passes it: ↑ ↓ and the position box reorder from the keyboard
            self.sc.hit_with(h, Target::Handle(i), false);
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
                if self.hovered(&t) {
                    p.stroke_strong
                } else {
                    p.stroke
                },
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
        // up / down / delete, left to right for the Tab order
        let mut x = r.right - 6.0 - 26.0 - 2.0 * 28.0;
        for (icon, t, enabled) in [
            (Icon::Up, Target::Up(i), i > 0),
            (Icon::Down, Target::Down(i), i + 1 < n),
            (Icon::Close, Target::Del(i), true),
        ] {
            self.icon_button(rect(x, r.center_y() - 12.0, 26.0, 24.0), icon, t, enabled);
            x += 28.0;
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
fn caret_x(
    gfx: &Graphics,
    text: &str,
    caret: usize,
    inner: Rect,
    font: Font,
    centered: bool,
) -> f32 {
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
    /// The title bar colors last given to DWM: dark mode, caption, caption text.
    frame: Cell<Option<(bool, u32, u32)>>,
}

impl Window {
    fn new() -> windows::core::Result<Self> {
        Ok(Self {
            hwnd: Cell::new(HWND::default()),
            gfx: Graphics::new()?,
            st: RefCell::new(State::new()),
            tracking: Cell::new(false),
            frame: Cell::new(None),
        })
    }

    fn scale(&self) -> f32 {
        self.gfx.dpi() as f32 / 96.0
    }

    fn palette(&self) -> WindowPalette {
        WindowPalette::current()
    }

    /// What shows now.
    fn scene(&self) -> Scene {
        let (scene, measured) = layout(&self.st.borrow(), &self.gfx, self.palette(), true);
        if !measured.is_empty() {
            self.st.borrow_mut().chips.extend(measured);
        }
        scene
    }

    /// A keyboard step on the state (see [`State::keyboard`]), then a repaint.
    fn keyboard<R>(&self, f: impl FnOnce(&mut State, &Scene) -> R) -> R {
        let p = self.palette();
        let r = (self.st.borrow_mut()).keyboard(|st| layout(st, &self.gfx, p, false).0, f);
        self.invalidate();
        r
    }

    /// Puts text a press returned on the clipboard; 「已複製」 shows for 1600ms.
    fn copy(&self, text: Option<String>) {
        if let Some(text) = text {
            set_clipboard(self.hwnd.get(), &text);
            // SAFETY: our own window; WM_TIMER restores the label.
            unsafe { SetTimer(self.hwnd.get(), COPY_TIMER, 1600, None) };
        }
        self.file_request();
    }

    /// Runs the file dialog a press asked for. No borrow of the state is held while the
    /// dialog's own message loop runs (it repaints this window).
    fn file_request(&self) {
        let Some(request) = self.st.borrow_mut().request.take() else {
            return;
        };
        let Some(path) = pick_file(self.hwnd.get(), request == FileRequest::Export) else {
            return;
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut st = self.st.borrow_mut();
        match request {
            FileRequest::Export => {
                let text = backup::export(&st.settings, st.model.file_text());
                st.import_pending = None;
                st.backup_msg = Some(match std::fs::write(&path, text) {
                    Ok(()) => (format!("已匯出到「{name}」"), false),
                    Err(e) => (format!("無法寫入「{name}」：{e}"), true),
                });
            }
            FileRequest::Import => match std::fs::read(&path) {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(text) => st.stage_import(name, &text),
                    Err(_) => st.backup_msg = Some(("這不是注音輸入法的設定檔".into(), true)),
                },
                Err(e) => st.backup_msg = Some((format!("無法讀取「{name}」：{e}"), true)),
            },
        }
        drop(st);
        self.invalidate();
    }

    fn invalidate(&self) {
        // SAFETY: our own live window.
        unsafe {
            let _ = InvalidateRect(self.hwnd.get(), None, false);
        }
    }

    /// Gives the title bar `p`'s colors when they differ from the last ones given. Every
    /// paint calls it, so the frame follows 色彩模式, 輔色 and the system's own changes.
    fn apply_frame_colors(&self, p: &WindowPalette) {
        let frame = (p.dark, p.title.to_colorref(), p.text.to_colorref());
        if self.frame.replace(Some(frame)) == Some(frame) {
            return;
        }
        let hwnd = self.hwnd.get();
        let (dark, caption, text) = (BOOL::from(frame.0), frame.1, frame.2);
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
    }

    fn paint(&self) {
        let wp = self.palette();
        self.apply_frame_colors(&wp);
        let mut scene = self.scene();
        if self.clamp_scroll(scene.content) {
            scene = self.scene();
        }
        let mut palette = Palette::current();
        palette.background = wp.background;
        self.gfx.set_palette(palette);
        let opacity = self.st.borrow().settings.window_opacity;
        self.gfx
            .set_tint(crate::theme::TintOpacity::percent(opacity));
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
            self.place_composition(c);
        }
    }

    /// Tells input methods running through the IMM32 layer (this window is not a TSF text
    /// store) where the caret is; without it they anchor to the window's top-left corner.
    fn place_composition(&self, c: Rect) {
        let s = self.scale();
        let point = POINT {
            x: (c.left * s) as i32,
            y: (c.top * s) as i32,
        };
        let area = RECT {
            left: point.x,
            top: point.y,
            right: (c.right * s).ceil() as i32,
            bottom: (c.bottom * s).ceil() as i32,
        };
        // SAFETY: the input context of our own window, released below.
        unsafe {
            let himc = ImmGetContext(self.hwnd.get());
            if himc.is_invalid() {
                return;
            }
            let form = COMPOSITIONFORM {
                dwStyle: CFS_FORCE_POSITION,
                ptCurrentPos: point,
                rcArea: area,
            };
            let _ = ImmSetCompositionWindow(himc, &form);
            let candidate = CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_EXCLUDE,
                ptCurrentPos: point,
                rcArea: area,
            };
            let _ = ImmSetCandidateWindow(himc, &candidate);
            let _ = ImmReleaseContext(self.hwnd.get(), himc);
        }
    }

    /// `WM_IME_COMPOSITION`: keeps the composing text for drawing and types the result.
    fn on_composition(&self, flags: u32) {
        if flags & GCS_RESULTSTR.0 != 0 {
            let result = self.composition_string(GCS_RESULTSTR);
            self.st.borrow_mut().preedit.clear();
            for unit in result {
                self.on_char(unit);
            }
        }
        if flags & GCS_COMPSTR.0 != 0 {
            let text = String::from_utf16_lossy(&self.composition_string(GCS_COMPSTR));
            self.st.borrow_mut().preedit = text;
        }
        self.invalidate();
    }

    fn composition_string(&self, which: IME_COMPOSITION_STRING) -> Vec<u16> {
        // SAFETY: the input context of our own window; the buffer is sized by the first call.
        unsafe {
            let himc = ImmGetContext(self.hwnd.get());
            if himc.is_invalid() {
                return Vec::new();
            }
            let bytes = ImmGetCompositionStringW(himc, which, None, 0);
            let mut buf = vec![0u16; (bytes.max(0) as usize) / 2];
            if !buf.is_empty() {
                ImmGetCompositionStringW(
                    himc,
                    which,
                    Some(buf.as_mut_ptr().cast()),
                    (buf.len() * 2) as u32,
                );
            }
            let _ = ImmReleaseContext(self.hwnd.get(), himc);
            buf
        }
    }

    fn mouse(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        (x / self.scale(), y / self.scale())
    }

    fn on_move(&self, x: f32, y: f32) {
        let grab = self.st.borrow().thumb_grab;
        if let Some(grab) = grab {
            let content = self.scene().content;
            let mut st = self.st.borrow_mut();
            st.scroll = scroll_for_thumb(st.size.1, content, y - grab);
            drop(st);
            self.invalidate();
            return;
        }
        let slider = self.st.borrow().slider_drag;
        if let Some((which, hit)) = slider {
            self.st
                .borrow_mut()
                .set_opacity(which, i32::from(slider_value(hit, x)));
            self.invalidate();
            return;
        }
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
            Some(Target::ScrollBar) => {
                let view = st.size.1;
                if let Some((_, thumb)) = scrollbar(view, scene.content, st.scroll) {
                    if y < thumb.top {
                        st.scroll -= view - 2.0 * PAGE_INSET;
                    } else if y > thumb.bottom {
                        st.scroll += view - 2.0 * PAGE_INSET;
                    } else {
                        st.thumb_grab = Some(y - thumb.top);
                        // SAFETY: our own window.
                        unsafe {
                            SetCapture(hwnd);
                        }
                    }
                }
            }
            Some(Target::Slider(which)) => {
                let which = *which;
                st.set_focus(None);
                let hit = scene.hits.iter().find(|h| h.1 == Target::Slider(which));
                if let Some((hit, ..)) = hit {
                    st.set_opacity(which, i32::from(slider_value(*hit, x)));
                    st.slider_drag = Some((which, *hit));
                    // SAFETY: our own window.
                    unsafe {
                        SetCapture(hwnd);
                    }
                }
            }
            Some(Target::Field(id)) => {
                let id = *id;
                st.set_focus(Some(Target::Field(id)));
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
        if self.st.borrow_mut().slider_drag.take().is_some() {
            // SAFETY: we hold the capture from the slider drag's start.
            unsafe {
                let _ = ReleaseCapture();
            }
            self.on_move(x, y);
            return;
        }
        if self.st.borrow_mut().thumb_grab.take().is_some() {
            // SAFETY: we hold the capture from the thumb drag's start.
            unsafe {
                let _ = ReleaseCapture();
            }
            self.on_move(x, y);
            return;
        }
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
            let copy = self.st.borrow_mut().activate(t);
            self.copy(copy);
            self.invalidate();
        }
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
        if c == '\t' {
            drop(st);
            // SAFETY: plain Win32 call.
            let back = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
            self.keyboard(|st, scene| st.tab(scene, back));
            return;
        }
        let id = match st.focus.clone() {
            Some(Target::Field(id)) => id,
            Some(t) => {
                drop(st);
                match c {
                    '\r' | ' ' => {
                        let copy = self.keyboard(|st, _| st.press(t));
                        self.copy(copy);
                    }
                    '\u{1b}' => {
                        self.st.borrow_mut().set_focus(None);
                        self.invalidate();
                    }
                    _ => {}
                }
                return;
            }
            None => return,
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
                    drop(st);
                    // the keyboard stays on the row, now where the character went
                    self.keyboard(|st, _| st.focus = st.finish_pos_edit(true).map(Target::Pos));
                    return;
                }
                FocusId::AccentHex => {
                    st.commit_hex();
                    drop(st);
                    self.invalidate();
                    return;
                }
            },
            '\u{1b}' => {
                match id {
                    FocusId::PosEdit => {
                        drop(st);
                        self.keyboard(|st, _| {
                            st.focus = st.finish_pos_edit(false).map(Target::Pos)
                        });
                        return;
                    }
                    FocusId::AccentHex => {
                        // back to the color in use, then leave
                        let accent = st.settings.accent;
                        st.set_accent(accent);
                        st.set_focus(None);
                    }
                    _ => st.set_focus(None),
                }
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
                let allowed = match id {
                    FocusId::AddPos | FocusId::PosEdit => c.is_ascii_digit(),
                    FocusId::AccentHex => c == '#' || c.is_ascii_hexdigit(),
                    FocusId::Search | FocusId::AddChar => true,
                };
                if !allowed {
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
        if let Some(id) = st.field_focus() {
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
        if let Some(Target::Slider(which)) = st.focus.clone() {
            let v = i32::from(st.opacity(which));
            let to = match vk {
                k if k == VK_LEFT.0 || k == VK_DOWN.0 => v - 1,
                k if k == VK_RIGHT.0 || k == VK_UP.0 => v + 1,
                k if k == VK_PRIOR.0 => v + 10,
                k if k == VK_NEXT.0 => v - 10,
                k if k == VK_HOME.0 => i32::from(*OPACITY_RANGE.start()),
                k if k == VK_END.0 => i32::from(*OPACITY_RANGE.end()),
                _ => return false,
            };
            st.set_opacity(which, to);
            drop(st);
            self.invalidate();
            return true;
        }
        let arrow = match vk {
            v if v == VK_LEFT.0 => Some((-1, 0)),
            v if v == VK_RIGHT.0 => Some((1, 0)),
            v if v == VK_UP.0 => Some((0, -1)),
            v if v == VK_DOWN.0 => Some((0, 1)),
            _ => None,
        };
        // ← → pick within a group of segments or swatches, ↑ ↓ only among the swatches
        if let (Some((dx, dy)), Some(t)) = (arrow, &st.focus) {
            if t.pick_one() && (dy == 0 || matches!(t, Target::Preset(_))) {
                drop(st);
                self.keyboard(|st, scene| st.arrow(scene, dx, dy));
                return true;
            }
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
            for (a, b) in [
                (3.5, 3.0),
                (8.5, 3.0),
                (3.5, 8.0),
                (8.5, 8.0),
                (3.5, 13.0),
                (8.5, 13.0),
            ] {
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
        Icon::Info => {
            c.stroke_ellipse(x + 8.0, y + 8.0, 6.5, 1.0, color);
            c.polyline(&[p(8.0, 7.0), p(8.0, 11.5)], 1.2, color);
            c.fill_round(rect(x + 7.3, y + 4.0, 1.4, 1.4), 0.7, color);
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
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as _);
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
                w.st.borrow_mut().size =
                    ((r.right - r.left) as f32 / s, (r.bottom - r.top) as f32 / s);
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
                // give the title bar its colors again at the next paint
                w.frame.set(None);
                w.invalidate();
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
            // The window draws the composing text itself, so the system's composition
            // window never appears.
            WM_IME_STARTCOMPOSITION => LRESULT(0),
            WM_IME_COMPOSITION => {
                w.on_composition(lparam.0 as u32);
                LRESULT(0)
            }
            WM_IME_ENDCOMPOSITION => {
                w.st.borrow_mut().preedit.clear();
                w.invalidate();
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
                        if st.field_focus().is_some() {
                            st.caret_on = !st.caret_on;
                            drop(st);
                            w.invalidate();
                        }
                    }
                    COPY_TIMER => {
                        let _ = KillTimer(hwnd, COPY_TIMER);
                        w.st.borrow_mut().copied = None;
                        w.invalidate();
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                save_place(hwnd);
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
    fn import_asks_first_then_replaces_settings_and_order() {
        let mut st = state();
        let mine = Settings {
            popup_opacity: 60,
            ..Settings::default()
        };
        let file = backup::export(&mine, "ㄊㄞˊ 臺 台\n");
        st.stage_import("舊電腦.cdybopomofo".into(), &file);
        let pending = st.import_pending.clone().expect("asks before replacing");
        assert_eq!(pending.readings, 1);
        assert_eq!(st.settings, Settings::default(), "nothing changes yet");
        assert_eq!(st.model.list("w96"), ["台", "抬", "臺"]);

        st.activate(Target::ImportConfirm);
        assert_eq!(st.settings, mine);
        assert_eq!(st.model.list("w96")[..2], ["臺", "台"]);
        assert_eq!(st.model.file_text(), "ㄊㄞˊ 臺 台\n");
        assert!(st.import_pending.is_none());
        assert_eq!(
            st.backup_msg,
            Some(("已匯入「舊電腦.cdybopomofo」".into(), false))
        );
    }

    #[test]
    fn a_bad_import_file_says_why_and_changes_nothing() {
        let mut st = state();
        st.stage_import("x.txt".into(), "ㄊㄞˊ 臺 台\n");
        assert!(st.import_pending.is_none());
        assert_eq!(
            st.backup_msg,
            Some(("這不是注音輸入法的設定檔".into(), true))
        );
        let file = backup::export(&Settings::default(), "not-bopomofo 字\n");
        st.stage_import("y.cdybopomofo".into(), &file);
        assert!(st.import_pending.is_none());
        assert!(st.backup_msg.as_ref().is_some_and(|m| m.1));
    }

    #[test]
    fn canceling_an_import_keeps_everything() {
        let mut st = state();
        let file = backup::export(&Settings::default(), "ㄊㄞˊ 臺\n");
        st.stage_import("z.cdybopomofo".into(), &file);
        st.activate(Target::ImportCancel);
        assert!(st.import_pending.is_none());
        assert_eq!(st.model.list("w96"), ["台", "抬", "臺"]);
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
    fn hex_box_commits_only_a_color() {
        let mut st = state();
        st.pick_accent_mode(1, 0x0078D7);
        st.set_focus(Some(Target::Field(FocusId::AccentHex)));
        st.accent_hex = Field::with("c30052".into());
        st.set_focus(None);
        assert_eq!(st.settings.accent, Accent::Custom(0xC30052), "left");
        assert_eq!(st.accent_hex.text, "#C30052");
        assert!(!st.hex_invalid);

        st.set_focus(Some(Target::Field(FocusId::AccentHex)));
        st.accent_hex = Field::with("#12345".into());
        st.commit_hex();
        assert_eq!(st.settings.accent, Accent::Custom(0xC30052));
        assert!(st.hex_invalid);
        assert_eq!(st.accent_hex.text, "#12345", "the typing stays for fixing");

        st.accent_hex = Field::with("#00CC6A".into());
        st.commit_hex();
        assert_eq!(st.settings.accent, Accent::Custom(0x00CC6A));
        assert!(!st.hex_invalid);
    }

    #[test]
    fn custom_accent_starts_from_windows_and_comes_back() {
        let mut st = state();
        assert_eq!(st.settings.accent, Accent::System);
        st.pick_accent_mode(1, 0x0078D7);
        assert_eq!(st.settings.accent, Accent::Custom(0x0078D7));
        assert_eq!(st.accent_hex.text, "#0078D7");
        st.set_accent(Accent::Custom(ACCENT_PRESETS[11]));
        st.pick_accent_mode(1, 0x0078D7);
        assert_eq!(st.settings.accent, Accent::Custom(0xC30052), "kept");
        st.pick_accent_mode(0, 0x0078D7);
        assert_eq!(st.settings.accent, Accent::System);
        st.pick_accent_mode(1, 0x0078D7);
        assert_eq!(st.settings.accent, Accent::Custom(0xC30052), "remembered");
    }

    #[test]
    fn position_edit_moves_on_commit_only() {
        let mut st = state();
        st.open("w96".into());
        st.pos_edit = Some((0, Field::with("3".into())));
        st.focus = Some(Target::Field(FocusId::PosEdit));
        st.finish_pos_edit(false);
        assert_eq!(st.model.list("w96")[0], "台");
        st.pos_edit = Some((0, Field::with("3".into())));
        st.focus = Some(Target::Field(FocusId::PosEdit));
        st.set_focus(None);
        assert_eq!(st.model.list("w96")[2], "台", "leaving the box commits");
        assert!(st.pos_edit.is_none());
    }

    // ------------------------------------------------------------ keyboard

    fn full(st: &State, gfx: &Graphics) -> Scene {
        let p = WindowPalette::new(Rgba::rgb(0x00, 0x78, 0xD7), false);
        layout(st, gfx, p, false).0
    }

    /// A keyboard step as the window runs it.
    fn key<R>(st: &mut State, gfx: &Graphics, f: impl FnOnce(&mut State, &Scene) -> R) -> R {
        st.keyboard(|s| full(s, gfx), f)
    }

    fn tab(st: &mut State, gfx: &Graphics, back: bool) -> Option<Target> {
        key(st, gfx, |st, sc| st.tab(sc, back));
        st.focus.clone()
    }

    #[test]
    fn tab_wraps_and_shift_tab_goes_back() {
        use Target::*;
        let order = [Nav(Page::General), Back, Copy];
        assert_eq!(next_focus(&order, None, false), Some(Nav(Page::General)));
        assert_eq!(next_focus(&order, None, true), Some(Copy));
        assert_eq!(next_focus(&order, Some(&Back), false), Some(Copy));
        assert_eq!(
            next_focus(&order, Some(&Copy), false),
            Some(Nav(Page::General))
        );
        assert_eq!(
            next_focus(&order, Some(&Back), true),
            Some(Nav(Page::General))
        );
        assert_eq!(
            next_focus(&order, Some(&Nav(Page::General)), true),
            Some(Copy)
        );
        assert_eq!(next_focus(&[], None, false), None);
    }

    #[test]
    fn tab_visits_every_control_of_a_reading_left_to_right() {
        use Target::*;
        let gfx = Graphics::new().unwrap();
        let mut st = state();
        st.page = Page::List;
        st.open("w96".into());
        let expected = [
            Nav(Page::General),
            Nav(Page::List),
            Nav(Page::Credits),
            Field(FocusId::Search),
            Back,
            // 還原預設 is off: nothing is changed yet
            Field(FocusId::AddChar),
            Field(FocusId::AddPos),
            Add,
            // no drag handles; ↑ on the first row and ↓ on the last are off
            Pos(0),
            Down(0),
            Del(0),
            Pos(1),
            Up(1),
            Down(1),
            Del(1),
            Pos(2),
            Up(2),
            Del(2),
            Copy,
        ];
        let visited: Vec<_> = (0..expected.len())
            .filter_map(|_| tab(&mut st, &gfx, false))
            .collect();
        assert_eq!(visited, expected);
        assert_eq!(tab(&mut st, &gfx, false), Some(Nav(Page::General)), "wraps");
        assert_eq!(tab(&mut st, &gfx, true), Some(Copy), "Shift+Tab wraps back");
        assert_eq!(tab(&mut st, &gfx, true), Some(Del(2)));
    }

    #[test]
    fn credits_page_copies_each_full_license_text() {
        let gfx = Graphics::new().unwrap();
        let mut st = state();
        st.page = Page::Credits;
        let order = full(&st, &gfx).tab_order();
        let copies: Vec<_> = order
            .iter()
            .filter(|t| matches!(t, Target::CopyCredit(_)))
            .cloned()
            .collect();
        assert_eq!(copies.len(), CREDITS.len(), "one 複製條文 per license text");
        for t in copies {
            let Target::CopyCredit(i) = t else {
                unreachable!()
            };
            assert_eq!(st.activate(t.clone()).as_deref(), Some(CREDITS[i].text));
            assert_eq!(st.copied, Some(t));
        }
    }

    #[test]
    fn tab_stops_once_per_group_at_the_picked_one() {
        use Target::*;
        let gfx = Graphics::new().unwrap();
        let mut st = state();
        let order = full(&st, &gfx).tab_order();
        let defaults = [
            ColorMode(0),
            AccentMode(0),
            Size(1),
            Slider(super::Slider::Popup),
            Slider(super::Slider::Window),
            ShiftToggle,
            Keys(0),
            Import,
            Export,
        ];
        assert_eq!(order[3..], defaults);

        st.set_accent(Accent::Custom(ACCENT_PRESETS[11]));
        let order = full(&st, &gfx).tab_order();
        let custom = [
            AccentMode(1),
            Preset(11),
            Field(FocusId::AccentHex),
            Size(1),
        ];
        assert_eq!(order[4..8], custom);

        st.set_accent(Accent::Custom(0x123456));
        let order = full(&st, &gfx).tab_order();
        assert_eq!(order[5], Preset(0), "no swatch in use: the first takes Tab");
    }

    #[test]
    fn arrows_pick_the_next_segment_and_stop_at_the_ends() {
        let gfx = Graphics::new().unwrap();
        let mut st = state();
        st.focus = Some(Target::ColorMode(0));
        let right = |st: &mut State| key(st, &gfx, |st, sc| st.arrow(sc, 1, 0));
        right(&mut st);
        assert_eq!(st.settings.color_mode, ColorMode::Light);
        assert_eq!(st.focus, Some(Target::ColorMode(1)));
        right(&mut st);
        right(&mut st);
        assert_eq!(st.settings.color_mode, ColorMode::Dark, "stops at the end");
        assert_eq!(st.focus, Some(Target::ColorMode(2)));
        key(&mut st, &gfx, |st, sc| st.arrow(sc, -1, 0));
        assert_eq!(st.settings.color_mode, ColorMode::Light);
    }

    #[test]
    fn arrows_move_through_the_swatch_grid() {
        let gfx = Graphics::new().unwrap();
        let mut st = state();
        st.set_accent(Accent::Custom(ACCENT_PRESETS[9]));
        st.focus = Some(Target::Preset(9));
        let mut go = |dx, dy| {
            key(&mut st, &gfx, |st, sc| st.arrow(sc, dx, dy));
            (st.settings.accent, st.focus.clone())
        };
        let at = |i: usize| (Accent::Custom(ACCENT_PRESETS[i]), Some(Target::Preset(i)));
        assert_eq!(go(0, 1), at(17), "a row is 8 swatches");
        assert_eq!(go(0, -1), at(9));
        assert_eq!(go(0, -1), at(1));
        assert_eq!(go(0, -1), at(1), "top row");
        assert_eq!(go(-1, 0), at(0));
        assert_eq!(go(-1, 0), at(0), "left edge");
    }

    #[test]
    fn steps_stop_at_row_ends_and_short_last_rows() {
        assert_eq!(step(0, 3, 3, -1, 0), None);
        assert_eq!(step(1, 3, 3, 1, 0), Some(2));
        assert_eq!(step(2, 3, 3, 1, 0), None);
        assert_eq!(step(6, 10, 7, 0, 1), None, "below is past the last swatch");
        assert_eq!(step(2, 10, 7, 0, 1), Some(9));
        assert_eq!(step(6, 10, 7, 1, 0), None, "no wrap to the next row");
    }

    #[test]
    fn slider_maps_its_track_to_50_through_90() {
        let hit = rect(100.0, 0.0, SLIDER_W + 2.0 * THUMB_R, 24.0);
        assert_eq!(slider_value(hit, 100.0 + THUMB_R), 50);
        assert_eq!(slider_value(hit, 100.0 + THUMB_R + SLIDER_W), 90);
        assert_eq!(slider_value(hit, 100.0 + THUMB_R + SLIDER_W / 2.0), 70);
        assert_eq!(slider_value(hit, 100.0 + THUMB_R + 5.0), 51, "1% steps");
        assert_eq!(slider_value(hit, 0.0), 50, "left of the track");
        assert_eq!(slider_value(hit, 999.0), 90, "right of the track");
    }

    #[test]
    fn opacity_stays_in_range_and_each_slider_keeps_its_own() {
        let mut st = state();
        st.set_opacity(Slider::Popup, 95);
        assert_eq!(st.opacity(Slider::Popup), 90);
        st.set_opacity(Slider::Window, 12);
        assert_eq!(st.opacity(Slider::Window), 50);
        assert_eq!(st.settings.popup_opacity, 90);
    }

    #[test]
    fn tab_reaches_both_sliders_after_the_size() {
        let gfx = Graphics::new().unwrap();
        let mut st = state();
        st.focus = Some(Target::Size(1));
        assert_eq!(
            tab(&mut st, &gfx, false),
            Some(Target::Slider(Slider::Popup))
        );
        assert_eq!(
            tab(&mut st, &gfx, false),
            Some(Target::Slider(Slider::Window))
        );
    }

    #[test]
    fn tab_out_of_the_hex_box_commits_it() {
        let gfx = Graphics::new().unwrap();
        let mut st = state();
        st.pick_accent_mode(1, 0x0078D7);
        st.set_focus(Some(Target::Field(FocusId::AccentHex)));
        st.accent_hex = Field::with("c30052".into());
        assert_eq!(tab(&mut st, &gfx, false), Some(Target::Size(1)));
        assert_eq!(st.settings.accent, Accent::Custom(0xC30052));

        st.set_focus(Some(Target::Field(FocusId::AccentHex)));
        st.accent_hex = Field::with("#00CC6A".into());
        let swatch = ACCENT_PRESETS.iter().position(|&c| c == 0x00CC6A);
        assert_eq!(
            tab(&mut st, &gfx, true),
            swatch.map(Target::Preset),
            "to the swatch now in use"
        );
    }

    #[test]
    fn pressing_up_keeps_moving_the_same_character() {
        let gfx = Graphics::new().unwrap();
        let mut st = state();
        st.page = Page::List;
        st.open("w96".into());
        st.focus = Some(Target::Up(2));
        let press = |st: &mut State| key(st, &gfx, |st, _| st.press(st.focus.clone().unwrap()));
        press(&mut st);
        assert_eq!(st.model.list("w96"), ["台", "臺", "抬"]);
        press(&mut st);
        assert_eq!(st.model.list("w96"), ["臺", "台", "抬"]);
        assert_eq!(st.focus, Some(Target::Down(0)), "↑ is off on the first row");
    }

    #[test]
    fn tab_scrolls_a_chip_below_the_window_into_view() {
        let gfx = Graphics::new().unwrap();
        let mut st = state();
        st.page = Page::List;
        st.size = (START_SIZE.0, 120.0);
        let chip = Target::Chip("w96".into());
        let shown = |st: &State| {
            let p = WindowPalette::new(Rgba::rgb(0x00, 0x78, 0xD7), false);
            let scene = layout(st, &gfx, p, true).0;
            scene.hits.into_iter().find(|h| h.1 == chip).map(|h| h.0)
        };
        assert_eq!(shown(&st), None, "below the window");
        st.set_focus(Some(Target::Field(FocusId::Search)));
        assert_eq!(tab(&mut st, &gfx, false), Some(chip.clone()));
        let r = shown(&st).expect("scrolled to");
        assert!(
            r.top >= PAGE_INSET && r.bottom <= st.size.1 - PAGE_INSET,
            "{r:?}"
        );
    }

    #[test]
    fn scroll_bar_shows_only_when_the_page_overflows() {
        assert!(scrollbar(700.0, 700.0, 0.0).is_none());
        let (track, thumb) = scrollbar(700.0, 1400.0, 0.0).unwrap();
        assert_eq!(thumb.top, track.top);
        assert!((thumb.bottom - thumb.top - (track.bottom - track.top) / 2.0).abs() < 0.01);
        let (track, thumb) = scrollbar(700.0, 1400.0, 700.0).unwrap();
        assert!((thumb.bottom - track.bottom).abs() < 0.01);
    }

    #[test]
    fn a_long_page_keeps_a_grabbable_thumb() {
        let (_, thumb) = scrollbar(700.0, 1_000_000.0, 0.0).unwrap();
        assert_eq!(thumb.bottom - thumb.top, THUMB_MIN);
    }

    #[test]
    fn dragging_the_thumb_inverts_its_position() {
        for scroll in [0.0, 123.0, 700.0] {
            let (_, thumb) = scrollbar(700.0, 1400.0, scroll).unwrap();
            assert!((scroll_for_thumb(700.0, 1400.0, thumb.top) - scroll).abs() < 0.01);
        }
        assert_eq!(scroll_for_thumb(700.0, 1400.0, -50.0), 0.0);
        assert_eq!(scroll_for_thumb(700.0, 1400.0, 5000.0), 700.0);
    }
}
