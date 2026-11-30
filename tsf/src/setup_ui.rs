// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The installer's own window: the MSI's embedded UI (`InitializeEmbeddedUI`,
//! `EmbeddedUIHandler`, `ShutdownEmbeddedUI`), drawn like the settings window so installing
//! looks like the rest of the input method. Windows Installer loads this DLL from the MSI
//! when the package runs with a full UI (a double-click, or 解除安裝 in Windows Settings);
//! silent installs (`/qn`, winget) never load it.
//!
//! The window runs on its own thread. The installer's thread waits in
//! `InitializeEmbeddedUI` for 安裝 or 取消, feeds progress through `EmbeddedUIHandler`, and
//! in `ShutdownEmbeddedUI` shows the result and waits for the window to close.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::ApplicationInstallationAndServicing::{
    MsiEnumRelatedProductsW, MsiFormatRecordW, MsiGetProductInfoW, MsiGetPropertyW,
    MsiQueryProductStateW, MsiRecordGetInteger, MsiSetPropertyW, INSTALLMESSAGE_ACTIONDATA,
    INSTALLMESSAGE_ERROR, INSTALLMESSAGE_FATALEXIT, INSTALLMESSAGE_FILESINUSE,
    INSTALLMESSAGE_PROGRESS, INSTALLSTATE_DEFAULT, INSTALLUILEVEL_FULL, INSTALLUILEVEL_NONE,
    INSTALLUILEVEL_SOURCERESONLY, MSIHANDLE,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, GetWindowRect, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SendMessageW, SetForegroundWindow, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, CW_USEDEFAULT, ICON_BIG, ICON_SMALL, IDC_ARROW, MSG, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOZORDER, SW_SHOW, WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETICON, WNDCLASSEXW, WS_CAPTION,
    WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

use crate::com;
use crate::layout::Rect;
use crate::popup::{Canvas, DpiScope, Font, Graphics};
use crate::theme::{Palette, Rgba, WindowPalette};

const CLASS: PCWSTR = w!("CDY_BOPOMOFO_Setup");
/// Client size in DIPs.
const SIZE: (f32, f32) = (560.0, 340.0);
const INSET: f32 = 24.0;
/// Repaint request posted from the installer's thread.
const WM_REFRESH: u32 = WM_APP + 1;

const ERROR_SUCCESS: u32 = 0;
const ERROR_INSTALL_USEREXIT: u32 = 1602;
const IDOK: i32 = 1;
const IDCANCEL: i32 = 2;
const IDIGNORE: i32 = 5;
/// `MsiRecordGetInteger` for an empty field.
const MSI_NULL_INTEGER: i32 = i32::MIN;

// ---------------------------------------------------------------- what the window shows

/// What this run of the package does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Mode {
    Install,
    /// Another version is installed (its version, when known); the package replaces it.
    Upgrade(Option<String>),
    /// This very version is installed already: the window offers to remove it.
    Installed,
    Remove,
}

impl Mode {
    fn removing(&self) -> bool {
        matches!(self, Mode::Remove)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Welcome,
    Working,
    Done,
    /// Ended without doing it: canceled (`None`) or failed with the installer's message.
    Stopped(Option<String>),
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// 安裝 / 更新 / 移除 on the welcome page.
    Start,
    /// 移除 offered when this version is installed already.
    RemoveInstead,
    Cancel,
    OpenLanguageSettings,
    Close,
}

#[derive(Clone, Debug, PartialEq)]
struct Button {
    action: Action,
    label: &'static str,
    primary: bool,
    enabled: bool,
}

/// One page of the window, computed from the state alone.
#[derive(Clone, Debug, PartialEq)]
struct View {
    heading: String,
    lines: Vec<String>,
    /// The progress bar's fill (0–1) while working.
    progress: Option<f32>,
    buttons: Vec<Button>,
}

fn button(action: Action, label: &'static str, primary: bool) -> Button {
    Button {
        action,
        label,
        primary,
        enabled: true,
    }
}

const KEYBOARD_STEPS: &str =
    "設定 > 時間與語言 > 語言與地區 > 中文(台灣) > 語言選項 > 鍵盤 > 新增鍵盤";

fn view(mode: &Mode, stage: &Stage, version: &str, progress: f32, canceling: bool) -> View {
    let lines = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match stage {
        Stage::Welcome => match mode {
            Mode::Install => View {
                heading: "安裝到這台電腦".into(),
                lines: lines(&[
                    "裝在 C:\\Program Files\\CDY_BOPOMOFO，這台電腦的每個使用者都能用。",
                    "安裝需要系統管理員權限，按「安裝」後 Windows 會詢問。",
                ]),
                progress: None,
                buttons: vec![
                    button(Action::Start, "安裝", true),
                    button(Action::Cancel, "取消", false),
                ],
            },
            Mode::Upgrade(old) => View {
                heading: match old {
                    Some(old) => format!("從 {old} 更新到 {version}"),
                    None => format!("更新到 {version}"),
                },
                lines: lines(&[
                    "你的字序修正與設定都會保留。",
                    "已經開著的程式要重開，才會換成新版。",
                ]),
                progress: None,
                buttons: vec![
                    button(Action::Start, "更新", true),
                    button(Action::Cancel, "取消", false),
                ],
            },
            Mode::Installed => View {
                heading: "已經安裝了這個版本".into(),
                lines: lines(&["不需要再裝一次。要移除的話，按「移除」。"]),
                progress: None,
                buttons: vec![
                    button(Action::RemoveInstead, "移除", false),
                    button(Action::Close, "關閉", true),
                ],
            },
            Mode::Remove => View {
                heading: "從這台電腦移除".into(),
                lines: lines(&[
                    "你的字序修正與設定會保留在 %APPDATA%\\CDY_BOPOMOFO。",
                    "已經開著的程式關掉後，輸入法才會完全卸下。",
                ]),
                progress: None,
                buttons: vec![
                    button(Action::Start, "移除", true),
                    button(Action::Cancel, "取消", false),
                ],
            },
        },
        Stage::Working => View {
            heading: match (canceling, mode.removing()) {
                (true, _) => "正在取消…".into(),
                (false, true) => "正在移除…".into(),
                (false, false) => "正在安裝…".into(),
            },
            lines: lines(&["可能會花幾秒鐘。"]),
            progress: Some(progress),
            buttons: vec![Button {
                enabled: !canceling,
                ..button(Action::Cancel, "取消", false)
            }],
        },
        Stage::Done if mode.removing() => View {
            heading: "已移除".into(),
            lines: lines(&["已經開著的程式關掉後，輸入法才會完全卸下。"]),
            progress: None,
            buttons: vec![button(Action::Close, "完成", true)],
        },
        Stage::Done => View {
            heading: "安裝完成".into(),
            lines: vec![
                "接著把它加進鍵盤清單：".into(),
                KEYBOARD_STEPS.into(),
                "選「注音輸入法 (CDY_BOPOMOFO)」，之後按 Win+Space 切換。".into(),
            ],
            progress: None,
            buttons: vec![
                button(Action::OpenLanguageSettings, "開啟語言設定", true),
                button(Action::Close, "完成", false),
            ],
        },
        Stage::Stopped(None) => View {
            heading: "已取消".into(),
            lines: lines(&["沒有做任何變更。"]),
            progress: None,
            buttons: vec![button(Action::Close, "關閉", true)],
        },
        Stage::Stopped(Some(message)) => View {
            heading: if mode.removing() {
                "移除沒有完成".into()
            } else {
                "安裝沒有完成".into()
            },
            lines: vec![message.clone()],
            progress: None,
            buttons: vec![button(Action::Close, "關閉", true)],
        },
    }
}

// ---------------------------------------------------------------- progress

/// Windows Installer's progress messages folded into one fraction, the way its own
/// progress dialog does (MSDN "Parsing Windows Installer Messages").
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Progress {
    total: i64,
    done: i64,
    forward: bool,
    /// Ticks each ACTIONDATA message moves, when the current action reports that way.
    step: Option<i64>,
}

impl Progress {
    /// A `INSTALLMESSAGE_PROGRESS` record's first four fields.
    fn on_progress(&mut self, f: [i32; 4]) {
        let n = |v: i32| {
            if v == MSI_NULL_INTEGER {
                0
            } else {
                i64::from(v)
            }
        };
        match f[0] {
            0 => {
                self.total = n(f[1]);
                self.forward = n(f[2]) == 0;
                self.done = if self.forward { 0 } else { self.total };
                self.step = None;
            }
            1 => self.step = (n(f[2]) == 1).then(|| n(f[1])),
            2 => self.advance(n(f[1])),
            3 => self.total += n(f[1]),
            _ => {}
        }
    }

    fn on_action_data(&mut self) {
        if let Some(step) = self.step {
            self.advance(step);
        }
    }

    fn advance(&mut self, ticks: i64) {
        if self.total > 0 {
            self.done += if self.forward { ticks } else { -ticks };
            self.done = self.done.clamp(0, self.total);
        }
    }

    fn fraction(&self) -> f32 {
        if self.total <= 0 {
            0.0
        } else {
            self.done as f32 / self.total as f32
        }
    }
}

// ---------------------------------------------------------------- shared state

struct State {
    mode: Mode,
    version: String,
    stage: Stage,
    progress: Progress,
    /// The user's answer on the welcome page: `Some(true)` to go ahead.
    choice: Option<bool>,
    canceling: bool,
    /// The last error the installer reported, shown if the install fails.
    error: Option<String>,
    closed: bool,
    hwnd: isize,
}

type Shared = Arc<(Mutex<State>, Condvar)>;

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn refresh(state: &State) {
    if state.hwnd != 0 {
        // SAFETY: posting to a window is safe from any thread; a dead window ignores it.
        unsafe {
            let _ = PostMessageW(HWND(state.hwnd as _), WM_REFRESH, WPARAM(0), LPARAM(0));
        }
    }
}

struct Session {
    shared: Shared,
    thread: Option<JoinHandle<()>>,
    product: String,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

// ---------------------------------------------------------------- MSI entry points

/// # Safety
/// Called by Windows Installer with a live session handle and a writable UI level.
#[no_mangle]
pub unsafe extern "system" fn InitializeEmbeddedUI(
    install: MSIHANDLE,
    _resource_path: PCWSTR,
    ui_level: *mut u32,
) -> u32 {
    com::guard(
        "InitializeEmbeddedUI",
        || ERROR_INSTALL_USEREXIT,
        || {
            // The level asked for: full (a double-click) shows the welcome page; basic
            // (`msiexec /x`, 解除安裝 in Windows Settings, which already asked "are you
            // sure") starts at once.
            let mut requested = INSTALLUILEVEL_FULL.0 as u32;
            if !ui_level.is_null() {
                // SAFETY: checked non-null; Windows Installer's in/out parameter.
                unsafe {
                    requested = *ui_level;
                    *ui_level = (INSTALLUILEVEL_NONE.0 | INSTALLUILEVEL_SOURCERESONLY.0) as u32;
                }
            }
            let basic = (requested & 0x7) < INSTALLUILEVEL_FULL.0 as u32;
            let version = property(install, "ProductVersion");
            let product = property(install, "ProductCode");
            let mode = if property(install, "REMOVE").eq_ignore_ascii_case("ALL") {
                Mode::Remove
            } else if !property(install, "Installed").is_empty() {
                Mode::Installed
            } else {
                match related_version(&property(install, "UpgradeCode"), &product) {
                    Some(old) => Mode::Upgrade(old),
                    None => Mode::Install,
                }
            };
            // Basic UI never offers 移除 for an installed version: it goes ahead as asked.
            let mode = if basic && mode == Mode::Installed {
                Mode::Install
            } else {
                mode
            };
            com::info(&format!("setup: {mode:?} {version} (basic UI: {basic})"));
            let shared: Shared = Arc::new((
                Mutex::new(State {
                    mode,
                    version,
                    stage: if basic {
                        Stage::Working
                    } else {
                        Stage::Welcome
                    },
                    progress: Progress::default(),
                    choice: basic.then_some(true),
                    canceling: false,
                    error: None,
                    closed: false,
                    hwnd: 0,
                }),
                Condvar::new(),
            ));
            let thread = {
                let shared = shared.clone();
                std::thread::spawn(move || {
                    com::guard("setup window", || (), || run_window(shared.clone()));
                    let mut st = lock(&shared);
                    st.closed = true;
                    st.choice.get_or_insert(false);
                    shared.1.notify_all();
                })
            };
            let go = {
                let mut st = lock(&shared);
                while st.choice.is_none() {
                    st = shared.1.wait(st).unwrap_or_else(|e| e.into_inner());
                }
                let go = st.choice == Some(true);
                if go {
                    if st.mode == Mode::Installed {
                        // 移除 chosen for the installed version: turn this run into a removal.
                        // SAFETY: the session handle Windows Installer passed in.
                        unsafe {
                            let _ = MsiSetPropertyW(install, w!("REMOVE"), w!("ALL"));
                        }
                        st.mode = Mode::Remove;
                    }
                    st.stage = Stage::Working;
                    refresh(&st);
                }
                go
            };
            *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(Session {
                shared: shared.clone(),
                thread: Some(thread),
                product,
            });
            if go {
                ERROR_SUCCESS
            } else {
                close_window(&shared);
                ERROR_INSTALL_USEREXIT
            }
        },
    )
}

/// # Safety
/// Called by Windows Installer with a live record handle.
#[no_mangle]
pub unsafe extern "system" fn EmbeddedUIHandler(message: u32, record: MSIHANDLE) -> i32 {
    com::guard(
        "EmbeddedUIHandler",
        || 0,
        || {
            let Some(shared) = SESSION
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .map(|s| s.shared.clone())
            else {
                return 0;
            };
            let kind = (message & 0xFF00_0000) as i32;
            let mut st = lock(&shared);
            let answer = match kind {
                k if k == INSTALLMESSAGE_PROGRESS.0 => {
                    // SAFETY: the record handle Windows Installer passed in.
                    let f = |i| unsafe { MsiRecordGetInteger(record, i) };
                    st.progress.on_progress([f(1), f(2), f(3), f(4)]);
                    refresh(&st);
                    IDOK
                }
                k if k == INSTALLMESSAGE_ACTIONDATA.0 => {
                    st.progress.on_action_data();
                    refresh(&st);
                    IDOK
                }
                k if k == INSTALLMESSAGE_ERROR.0 || k == INSTALLMESSAGE_FATALEXIT.0 => {
                    let text = format_record(record);
                    com::warn(&format!("setup: installer error {text}"));
                    if !text.is_empty() {
                        st.error = Some(text);
                    }
                    0
                }
                // Files in use go at the next restart; never ask.
                k if k == INSTALLMESSAGE_FILESINUSE.0 => IDIGNORE,
                _ => 0,
            };
            if st.canceling && answer != 0 {
                IDCANCEL
            } else {
                answer
            }
        },
    )
}

#[no_mangle]
pub extern "system" fn ShutdownEmbeddedUI() -> u32 {
    com::guard(
        "ShutdownEmbeddedUI",
        || 0,
        || {
            let Some(mut session) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).take() else {
                return 0;
            };
            let shared = session.shared.clone();
            {
                let mut st = lock(&shared);
                if st.stage == Stage::Working {
                    let installed = is_installed(&session.product);
                    let succeeded = installed != st.mode.removing();
                    st.stage = if succeeded {
                        Stage::Done
                    } else if st.canceling {
                        Stage::Stopped(None)
                    } else {
                        Stage::Stopped(Some(st.error.clone().unwrap_or_else(|| {
                            "Windows Installer 沒有說明原因，請再試一次。".into()
                        })))
                    };
                    com::info(&format!("setup: finished, {:?}", st.stage));
                    refresh(&st);
                }
                while !st.closed {
                    st = shared.1.wait(st).unwrap_or_else(|e| e.into_inner());
                }
            }
            if let Some(thread) = session.thread.take() {
                let _ = thread.join();
            }
            0
        },
    )
}

fn close_window(shared: &Shared) {
    let hwnd = lock(shared).hwnd;
    if hwnd != 0 {
        // SAFETY: posting to a window is safe from any thread.
        unsafe {
            let _ = PostMessageW(HWND(hwnd as _), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    if let Some(mut session) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).take() {
        if let Some(thread) = session.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A session property ("" when unset).
fn property(install: MSIHANDLE, name: &str) -> String {
    let name = com::wide(name);
    let mut buf = vec![0u16; 256];
    loop {
        let mut len = buf.len() as u32;
        // SAFETY: the buffer is writable for `len` characters.
        let r = unsafe {
            MsiGetPropertyW(
                install,
                PCWSTR(name.as_ptr()),
                PWSTR(buf.as_mut_ptr()),
                Some(&mut len),
            )
        };
        const ERROR_MORE_DATA: u32 = 234;
        if r == ERROR_MORE_DATA {
            buf.resize(len as usize + 1, 0);
            continue;
        }
        return if r == 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
    }
}

/// Another installed version under the same upgrade code: `Some(its version)`.
fn related_version(upgrade_code: &str, this_product: &str) -> Option<Option<String>> {
    let code = com::wide(upgrade_code);
    for i in 0.. {
        let mut product = [0u16; 39];
        // SAFETY: `product` holds a GUID string (38 characters and NUL).
        let r = unsafe {
            MsiEnumRelatedProductsW(PCWSTR(code.as_ptr()), 0, i, PWSTR(product.as_mut_ptr()))
        };
        if r != 0 {
            return None;
        }
        let other = String::from_utf16_lossy(&product[..38]);
        if !other.eq_ignore_ascii_case(this_product) {
            let mut buf = [0u16; 64];
            let mut len = buf.len() as u32;
            // SAFETY: the buffer is writable for `len` characters.
            let ok = unsafe {
                MsiGetProductInfoW(
                    PCWSTR(product.as_ptr()),
                    w!("VersionString"),
                    PWSTR(buf.as_mut_ptr()),
                    Some(&mut len),
                )
            } == 0;
            return Some(ok.then(|| String::from_utf16_lossy(&buf[..len as usize])));
        }
    }
    None
}

fn is_installed(product: &str) -> bool {
    let product = com::wide(product);
    // SAFETY: NUL-terminated product code.
    unsafe { MsiQueryProductStateW(PCWSTR(product.as_ptr())) == INSTALLSTATE_DEFAULT }
}

/// An error record as the installer would show it.
fn format_record(record: MSIHANDLE) -> String {
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: the buffer is writable for `len` characters.
    let r = unsafe {
        MsiFormatRecordW(
            MSIHANDLE(0),
            record,
            PWSTR(buf.as_mut_ptr()),
            Some(&mut len),
        )
    };
    if r == 0 {
        String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())])
            .trim()
            .to_string()
    } else {
        String::new()
    }
}

// ---------------------------------------------------------------- the window

thread_local! {
    static WINDOW: std::cell::RefCell<Option<Window>> = const { std::cell::RefCell::new(None) };
}

struct Window {
    shared: Shared,
    gfx: Graphics,
    hwnd: HWND,
    hover: Option<Action>,
    pressed: Option<Action>,
    tracking: bool,
}

fn run_window(shared: Shared) {
    let _dpi = DpiScope::per_monitor();
    let gfx = match Graphics::new() {
        Ok(g) => g,
        Err(e) => {
            com::error(&format!("setup: graphics: {e}"));
            return;
        }
    };
    let instance = HINSTANCE(com::module().0);
    let title = if lock(&shared).mode.removing() {
        "移除 注音輸入法 (CDY_BOPOMOFO)"
    } else {
        "安裝 注音輸入法 (CDY_BOPOMOFO)"
    };
    // SAFETY: class and window creation with valid arguments, on this thread.
    let hwnd = unsafe {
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
            com::error("setup: cannot register the window class");
            return;
        }
        let title = com::wide(title);
        match CreateWindowExW(
            WS_EX_APPWINDOW,
            CLASS,
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            HWND::default(),
            None,
            instance,
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                com::error(&format!("setup: cannot create the window: {e}"));
                return;
            }
        }
    };
    // SAFETY: our own new window.
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    gfx.set_dpi(dpi);
    if crate::popup::enable_backdrop(hwnd, crate::popup::Backdrop::Acrylic) {
        let opacity = crate::settings::Settings::load().window_opacity;
        gfx.set_backdrop(Some(crate::theme::TintOpacity::percent(opacity)));
    }
    let palette = WindowPalette::current();
    crate::popup::set_dark_frame(hwnd, palette.dark);
    size_and_center(hwnd, dpi);
    set_icons(hwnd, dpi);
    lock(&shared).hwnd = hwnd.0 as isize;
    WINDOW.with(|w| {
        *w.borrow_mut() = Some(Window {
            shared: shared.clone(),
            gfx,
            hwnd,
            hover: None,
            pressed: None,
            tracking: false,
        })
    });
    // SAFETY: plain message loop on the thread that owns the window.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    WINDOW.with(|w| w.borrow_mut().take());
    lock(&shared).hwnd = 0;
}

/// Gives the window a client area of [`SIZE`] and centers it on the primary screen.
fn size_and_center(hwnd: HWND, dpi: u32) {
    let s = dpi as f32 / 96.0;
    let mut outer = RECT::default();
    let mut client = RECT::default();
    // SAFETY: our own window; plain metrics queries.
    unsafe {
        let _ = GetWindowRect(hwnd, &mut outer);
        let _ = GetClientRect(hwnd, &mut client);
        let w = (SIZE.0 * s) as i32 + (outer.right - outer.left) - (client.right - client.left);
        let h = (SIZE.1 * s) as i32 + (outer.bottom - outer.top) - (client.bottom - client.top);
        let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            x.max(0),
            y.max(0),
            w,
            h,
            SWP_NOZORDER,
        );
    }
}

fn set_icons(hwnd: HWND, dpi: u32) {
    let s = dpi as f32 / 96.0;
    for (kind, size) in [(ICON_BIG, 32.0), (ICON_SMALL, 16.0)] {
        if let Ok(icon) = crate::langbar::tile_icon("注", (size * s) as i32) {
            // SAFETY: our own window; the icon lives as long as the process.
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    WPARAM(kind as usize),
                    LPARAM(icon.0 as isize),
                );
            }
        }
    }
}

/// Where each button of `v` sits: right-aligned at the bottom, the primary one first.
fn button_rects(gfx: &Graphics, v: &View) -> Vec<(Rect, Button)> {
    let mut right = SIZE.0 - INSET;
    let top = SIZE.1 - INSET - 32.0;
    let mut out = Vec::new();
    for b in v.buttons.iter().rev() {
        let w = (gfx.measure(b.label, Font::BodyCenter).ceil() + 40.0).max(96.0);
        out.push((Rect::new(right - w, top, w, 32.0), b.clone()));
        right -= w + 8.0;
    }
    out.reverse();
    out
}

/// Breaks `text` into lines no wider than `width` (character by character, which suits
/// Chinese; long English error messages break mid-word).
fn wrap(gfx: &Graphics, text: &str, font: Font, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for c in paragraph.chars() {
            line.push(c);
            if gfx.measure(&line, font) > width && line.chars().count() > 1 {
                line.pop();
                lines.push(std::mem::take(&mut line).trim_end().to_string());
                line.push(c);
            }
        }
        lines.push(line);
    }
    lines
}

impl Window {
    fn current_view(&self) -> View {
        let st = lock(&self.shared);
        view(
            &st.mode,
            &st.stage,
            &st.version,
            st.progress.fraction(),
            st.canceling,
        )
    }

    fn scale(&self) -> f32 {
        self.gfx.dpi() as f32 / 96.0
    }

    fn paint(&self) {
        let p = WindowPalette::current();
        let mut palette = Palette::current();
        palette.background = p.background;
        self.gfx.set_palette(palette);
        let v = self.current_view();
        let version = lock(&self.shared).version.clone();
        let buttons = button_rects(&self.gfx, &v);
        self.gfx.render(self.hwnd, &|c: &Canvas| {
            // header: the 注 tile, the name and the version
            let tile = Rect::new(INSET, INSET, 44.0, 44.0);
            c.fill_round(tile, 8.0, p.accent);
            c.text("注", tile, Font::Tile, p.on_accent);
            c.text(
                "注音輸入法",
                Rect::new(INSET + 60.0, INSET - 4.0, 400.0, 34.0),
                Font::Title,
                p.text,
            );
            c.text(
                &format!("CDY_BOPOMOFO · 版本 {version}"),
                Rect::new(INSET + 60.0, INSET + 30.0, 400.0, 18.0),
                Font::Caption,
                p.text2,
            );
            // the card with this page's text
            let card = Rect::new(
                INSET,
                92.0,
                SIZE.0 - 2.0 * INSET,
                SIZE.1 - 92.0 - INSET - 32.0 - 16.0,
            );
            c.fill_round(card, 6.0, p.card);
            c.stroke_round(card, 6.0, 1.0, p.stroke);
            let inner = card.right - card.left - 32.0;
            let mut y = card.top + 16.0;
            c.text(
                &v.heading,
                Rect::new(card.left + 16.0, y, inner, 22.0),
                Font::BodyStrong,
                p.text,
            );
            y += 30.0;
            for line in &v.lines {
                for part in wrap(&self.gfx, line, Font::Body, inner) {
                    c.text(
                        &part,
                        Rect::new(card.left + 16.0, y, inner, 20.0),
                        Font::Body,
                        p.text2,
                    );
                    y += 22.0;
                }
            }
            if let Some(f) = v.progress {
                let bar = Rect::new(card.left + 16.0, y + 14.0, inner, 3.0);
                c.fill_round(Rect::new(bar.left, bar.top + 1.0, inner, 1.0), 0.5, p.text3);
                c.fill_round(
                    Rect::new(bar.left, bar.top, (inner * f).max(3.0), 3.0),
                    1.5,
                    p.accent,
                );
                c.text(
                    &format!("{}%", (f * 100.0).round() as i32),
                    Rect::new(card.left + 16.0, y + 24.0, inner, 18.0),
                    Font::Caption,
                    p.text3,
                );
            }
            // buttons
            for (r, b) in &buttons {
                let fade = |c: Rgba| {
                    if b.enabled {
                        c
                    } else {
                        c.with_alpha(c.a * 0.45)
                    }
                };
                let hovered = b.enabled && self.hover == Some(b.action);
                if b.primary {
                    let fill = if hovered {
                        crate::theme::mix(p.accent, 0.9, p.text)
                    } else {
                        p.accent
                    };
                    c.fill_round(*r, 4.0, fade(fill));
                    c.text(b.label, *r, Font::BodyCenter, fade(p.on_accent));
                } else {
                    c.fill_round(
                        *r,
                        4.0,
                        fade(if hovered { p.control_hover } else { p.control }),
                    );
                    c.stroke_round(*r, 4.0, 1.0, fade(p.stroke_strong));
                    c.text(b.label, *r, Font::BodyCenter, fade(p.text));
                }
            }
        });
    }

    fn hit(&self, x: f32, y: f32) -> Option<Action> {
        let v = self.current_view();
        button_rects(&self.gfx, &v)
            .into_iter()
            .find(|(r, b)| b.enabled && r.contains(x, y))
            .map(|(_, b)| b.action)
    }

    /// What 取消 / the close box / a button does now.
    fn act(&self, action: Action) {
        let mut st = lock(&self.shared);
        match action {
            Action::Start | Action::RemoveInstead => {
                st.choice = Some(true);
                self.shared.1.notify_all();
            }
            Action::Cancel if st.stage == Stage::Welcome => {
                st.choice = Some(false);
                self.shared.1.notify_all();
                drop(st);
                // SAFETY: our own window, on its thread.
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
                return;
            }
            Action::Cancel => st.canceling = true,
            Action::OpenLanguageSettings => {
                let _ = std::process::Command::new("explorer.exe")
                    .arg("ms-settings:regionlanguage")
                    .spawn();
                drop(st);
                // SAFETY: our own window, on its thread.
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
                return;
            }
            Action::Close => {
                drop(st);
                // SAFETY: our own window, on its thread.
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
                return;
            }
        }
        drop(st);
        self.invalidate();
    }

    /// The close box: cancels before and during the work, closes after it.
    fn on_close(&self) {
        let stage = lock(&self.shared).stage.clone();
        match stage {
            Stage::Welcome | Stage::Working => self.act(Action::Cancel),
            Stage::Done | Stage::Stopped(_) => self.act(Action::Close),
        }
    }

    fn invalidate(&self) {
        // SAFETY: our own live window.
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    fn mouse(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        (x / self.scale(), y / self.scale())
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    com::guard(
        "setup wndproc",
        || LRESULT(0),
        || {
            if msg == WM_DESTROY {
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            let handled = WINDOW.with(|cell| {
                // Busy while a handler below runs: DestroyWindow and the like send messages
                // back synchronously, and those get the default handling.
                let mut slot = cell.try_borrow_mut().ok()?;
                let w = slot.as_mut()?;
                Some(match msg {
                    WM_PAINT => {
                        let mut ps = PAINTSTRUCT::default();
                        // SAFETY: matching BeginPaint/EndPaint on our window.
                        unsafe { BeginPaint(hwnd, &mut ps) };
                        w.paint();
                        // SAFETY: as above.
                        let _ = unsafe { EndPaint(hwnd, &ps) };
                        LRESULT(0)
                    }
                    WM_ERASEBKGND => LRESULT(1),
                    WM_REFRESH => {
                        w.invalidate();
                        LRESULT(0)
                    }
                    WM_MOUSEMOVE => {
                        if !w.tracking {
                            w.tracking = true;
                            let mut track = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            // SAFETY: valid struct for our window.
                            let _ = unsafe { TrackMouseEvent(&mut track) };
                        }
                        let (x, y) = w.mouse(lparam);
                        let hover = w.hit(x, y);
                        if hover != w.hover {
                            w.hover = hover;
                            w.invalidate();
                        }
                        LRESULT(0)
                    }
                    WM_MOUSELEAVE => {
                        w.tracking = false;
                        if w.hover.take().is_some() {
                            w.invalidate();
                        }
                        LRESULT(0)
                    }
                    WM_LBUTTONDOWN => {
                        let (x, y) = w.mouse(lparam);
                        w.pressed = w.hit(x, y);
                        LRESULT(0)
                    }
                    WM_LBUTTONUP => {
                        let (x, y) = w.mouse(lparam);
                        let hit = w.hit(x, y);
                        let pressed = w.pressed.take();
                        if hit.is_some() && hit == pressed {
                            let action = hit.unwrap_or(Action::Close);
                            drop(slot);
                            WINDOW.with(|cell| {
                                if let Some(w) = cell.borrow().as_ref() {
                                    w.act(action);
                                }
                            });
                            return Some(LRESULT(0));
                        }
                        LRESULT(0)
                    }
                    WM_CLOSE => {
                        drop(slot);
                        WINDOW.with(|cell| {
                            if let Some(w) = cell.borrow().as_ref() {
                                w.on_close();
                            }
                        });
                        return Some(LRESULT(0));
                    }
                    WM_DPICHANGED => {
                        w.gfx.set_dpi(u32::from((wparam.0 & 0xFFFF) as u16));
                        w.gfx.reset_target();
                        // SAFETY: lparam is the suggested RECT for WM_DPICHANGED.
                        unsafe {
                            let r = &*(lparam.0 as *const RECT);
                            let _ = SetWindowPos(
                                hwnd,
                                HWND::default(),
                                r.left,
                                r.top,
                                r.right - r.left,
                                r.bottom - r.top,
                                SWP_NOZORDER,
                            );
                        }
                        LRESULT(0)
                    }
                    _ => return None,
                })
            });
            // SAFETY: default handling for our own window.
            handled.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
        },
    )
}

/// `rundll32 cdy_bopomofo.dll,PreviewSetup <stage>`: shows the installer window without an
/// installer, for checking its look (`welcome`, `upgrade`, `working`, `done`, `failed`,
/// `remove`).
///
/// # Safety
/// Called by rundll32; `cmd` is its NUL-terminated argument string.
#[no_mangle]
pub unsafe extern "system" fn PreviewSetup(
    _hwnd: HWND,
    _inst: HINSTANCE,
    cmd: windows::core::PCSTR,
    _show: i32,
) {
    com::guard(
        "PreviewSetup",
        || (),
        || {
            // SAFETY: rundll32 passes a NUL-terminated string (or null).
            let arg = if cmd.is_null() {
                String::new()
            } else {
                unsafe { cmd.to_string() }.unwrap_or_default()
            };
            let (mode, stage) = match arg.trim() {
            "upgrade" => (Mode::Upgrade(Some("0.0.9".into())), Stage::Welcome),
            "installed" => (Mode::Installed, Stage::Welcome),
            "working" => (Mode::Install, Stage::Working),
            "done" => (Mode::Install, Stage::Done),
            "failed" => (
                Mode::Install,
                Stage::Stopped(Some("錯誤 1925。您沒有足夠的權限為本電腦的所有使用者完成這項安裝。請以系統管理員的身分登入，然後再重試這項安裝。".into())),
            ),
            "remove" => (Mode::Remove, Stage::Welcome),
            _ => (Mode::Install, Stage::Welcome),
        };
            let mut progress = Progress::default();
            progress.on_progress([0, 100, 0, 0]);
            progress.on_progress([2, 42, 0, 0]);
            let shared: Shared = Arc::new((
                Mutex::new(State {
                    mode,
                    version: env!("CARGO_PKG_VERSION").into(),
                    stage,
                    progress,
                    choice: None,
                    canceling: false,
                    error: None,
                    closed: false,
                    hwnd: 0,
                }),
                Condvar::new(),
            ));
            run_window(shared);
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_follows_the_installer_messages() {
        let mut p = Progress::default();
        p.on_progress([0, 1000, 0, 0]);
        assert_eq!(p.fraction(), 0.0);
        p.on_progress([2, 250, 0, 0]);
        assert_eq!(p.fraction(), 0.25);
        p.on_progress([1, 100, 1, 0]);
        p.on_action_data();
        assert_eq!(p.fraction(), 0.35);
        p.on_progress([3, 1000, 0, 0]);
        assert_eq!(p.fraction(), 350.0 / 2000.0);
        p.on_progress([2, 99_999, 0, 0]);
        assert_eq!(p.fraction(), 1.0);
    }

    #[test]
    fn backward_progress_counts_down() {
        let mut p = Progress::default();
        p.on_progress([0, 100, 1, 0]);
        assert_eq!(p.fraction(), 1.0);
        p.on_progress([2, 40, 0, 0]);
        assert_eq!(p.fraction(), 0.6);
    }

    #[test]
    fn welcome_offers_the_mode_s_action() {
        let labels = |m: Mode| {
            view(&m, &Stage::Welcome, "0.2.0", 0.0, false)
                .buttons
                .iter()
                .map(|b| b.label)
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(Mode::Install), ["安裝", "取消"]);
        assert_eq!(labels(Mode::Upgrade(None)), ["更新", "取消"]);
        assert_eq!(labels(Mode::Remove), ["移除", "取消"]);
        assert_eq!(labels(Mode::Installed), ["移除", "關閉"]);
        let v = view(
            &Mode::Upgrade(Some("0.1.0".into())),
            &Stage::Welcome,
            "0.2.0",
            0.0,
            false,
        );
        assert_eq!(v.heading, "從 0.1.0 更新到 0.2.0");
    }

    #[test]
    fn working_shows_progress_and_cancel_turns_off_once_pressed() {
        let v = view(&Mode::Install, &Stage::Working, "0.1.0", 0.5, false);
        assert_eq!(v.progress, Some(0.5));
        assert!(v.buttons[0].enabled);
        let v = view(&Mode::Install, &Stage::Working, "0.1.0", 0.5, true);
        assert_eq!(v.heading, "正在取消…");
        assert!(!v.buttons[0].enabled);
    }

    #[test]
    fn finished_pages_tell_done_canceled_and_failed_apart() {
        let done = view(&Mode::Install, &Stage::Done, "0.1.0", 1.0, false);
        assert_eq!(done.buttons[0].action, Action::OpenLanguageSettings);
        let removed = view(&Mode::Remove, &Stage::Done, "0.1.0", 1.0, false);
        assert_eq!(removed.heading, "已移除");
        let canceled = view(&Mode::Install, &Stage::Stopped(None), "0.1.0", 0.0, true);
        assert_eq!(canceled.heading, "已取消");
        let failed = view(
            &Mode::Install,
            &Stage::Stopped(Some("錯誤".into())),
            "0.1.0",
            0.0,
            false,
        );
        assert_eq!(failed.lines, ["錯誤"]);
    }
}
