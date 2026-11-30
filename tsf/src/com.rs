// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! COM server plumbing: the four `Dll*` exports, the class factory, live-object
//! counting, and the panic guard every entry point runs under.
//!
//! This DLL is loaded into every application that takes text input, so a panic must
//! never unwind into the host: each COM method and window procedure body runs inside
//! [`guard`], which turns a panic into an error result.

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::core::{implement, IUnknown, Interface, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{
    BOOL, CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, E_UNEXPECTED, HMODULE,
    S_FALSE, S_OK,
};
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, IClassFactory, IClassFactory_Impl, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};

use crate::{popup, register, service::TextService, CLSID_TEXT_SERVICE};

static OBJECTS: AtomicUsize = AtomicUsize::new(0);
static LOCKS: AtomicUsize = AtomicUsize::new(0);

/// Held by every COM object this DLL hands out, so `DllCanUnloadNow` knows when none are left.
pub struct ObjectCount(());

impl ObjectCount {
    pub fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for ObjectCount {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Runs `f`, turning a panic into `fallback()` so it never crosses into the host application.
pub fn guard<T>(what: &str, fallback: impl FnOnce() -> T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        error(&format!("panic in {what}"));
        fallback()
    })
}

/// [`guard`] for COM methods: a panic becomes `E_UNEXPECTED`.
pub fn guard_com<T>(
    what: &str,
    f: impl FnOnce() -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    guard(what, || Err(E_UNEXPECTED.into()), f)
}

/// How serious a [`debug.log`](append_log_file) line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Details for tracing a problem (COM calls, clicks).
    Debug,
    /// Normal events worth a line (activated, reloaded, launched).
    Info,
    /// Something was skipped but the input method still works (a bad overrides line).
    Warn,
    /// Something failed (a window, a file, a registration).
    Error,
}

impl Level {
    fn tag(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

pub fn debug(message: &str) {
    log(Level::Debug, message);
}

pub fn info(message: &str) {
    log(Level::Info, message);
}

pub fn warn(message: &str) {
    log(Level::Warn, message);
}

pub fn error(message: &str) {
    log(Level::Error, message);
}

/// Writes a line to the debugger output (visible with DebugView); never fails.
fn log(level: Level, message: &str) {
    let line = format!("{} {message}", level.tag());
    let text = wide(&format!("CDY_BOPOMOFO: {line}\n"));
    // SAFETY: `text` is NUL-terminated and outlives the call.
    unsafe { OutputDebugStringW(PCWSTR(text.as_ptr())) };
    append_log_file(&line);
}

/// Also keeps the messages in `%LOCALAPPDATA%\CDY_BOPOMOFO\debug.log` (started over past
/// 1 MB), so a problem on the user's PC can be read back without a debugger. Sandboxed
/// apps cannot write there; that is fine.
fn append_log_file(message: &str) {
    use std::io::Write;
    let Some(dir) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let path = PathBuf::from(dir).join("CDY_BOPOMOFO").join("debug.log");
    let too_big = std::fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!too_big)
        .truncate(too_big)
        .open(&path);
    if let Ok(mut file) = file {
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let _ = writeln!(file, "{secs} [{exe} {}] {message}", std::process::id());
    }
}

/// A NUL-terminated UTF-16 copy of `s`.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// This DLL's module handle (also its `HINSTANCE` for window classes).
pub fn module() -> HMODULE {
    let mut handle = HMODULE::default();
    // SAFETY: the address passed is a function inside this DLL; the handle is not ref-counted.
    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(module as *const () as *const u16),
            &mut handle,
        )
    };
    if found.is_err() {
        error("GetModuleHandleExW failed");
    }
    handle
}

pub fn module_path() -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    loop {
        // SAFETY: the buffer is writable for its whole length.
        let len = unsafe { GetModuleFileNameW(module(), &mut buf) } as usize;
        if len == 0 {
            return None;
        }
        if len < buf.len() {
            return Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
        }
        buf.resize(buf.len() * 2, 0);
    }
}

pub fn module_dir() -> Option<PathBuf> {
    module_path().and_then(|p| p.parent().map(PathBuf::from))
}

#[implement(IClassFactory)]
struct ClassFactory {
    _count: ObjectCount,
}

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Option<&IUnknown>,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        guard_com("CreateInstance", || {
            if ppv.is_null() || riid.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: checked non-null above; COM out-parameter contract.
            unsafe { *ppv = std::ptr::null_mut() };
            if outer.is_some() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let service: IUnknown = TextService::new().into();
            // SAFETY: `riid`/`ppv` are valid per the checks above.
            unsafe { service.query(riid, ppv).ok() }
        })
    }

    fn LockServer(&self, lock: BOOL) -> windows::core::Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            let _ = LOCKS.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
        }
        Ok(())
    }
}

/// # Safety
/// Called by COM with valid pointers per the `DllGetClassObject` contract.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    guard(
        "DllGetClassObject",
        || E_UNEXPECTED,
        || {
            if ppv.is_null() || rclsid.is_null() || riid.is_null() {
                return E_POINTER;
            }
            // SAFETY: checked non-null above.
            unsafe {
                *ppv = std::ptr::null_mut();
                if *rclsid != CLSID_TEXT_SERVICE {
                    return CLASS_E_CLASSNOTAVAILABLE;
                }
                if *riid != IClassFactory::IID {
                    debug(&format!("DllGetClassObject {:?}", *riid));
                }
                let factory: IClassFactory = ClassFactory {
                    _count: ObjectCount::new(),
                }
                .into();
                factory.query(riid, ppv)
            }
        },
    )
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    guard(
        "DllCanUnloadNow",
        || S_FALSE,
        || {
            let idle = OBJECTS.load(Ordering::SeqCst) == 0 && LOCKS.load(Ordering::SeqCst) == 0;
            if idle && popup::unregister_classes() {
                S_OK
            } else {
                S_FALSE
            }
        },
    )
}

#[no_mangle]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    with_com("DllRegisterServer", register::register)
}

#[no_mangle]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    with_com("DllUnregisterServer", register::unregister)
}

/// Runs a registration step with COM initialized on this thread (regsvr32 already does,
/// but other callers might not).
fn with_com(what: &str, f: fn() -> windows::core::Result<()>) -> HRESULT {
    guard(
        what,
        || E_UNEXPECTED,
        || {
            // SAFETY: balanced with CoUninitialize below when it succeeded.
            let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let result = f();
            if init.is_ok() {
                // SAFETY: matches the successful CoInitializeEx above.
                unsafe { CoUninitialize() };
            }
            match result {
                Ok(()) => S_OK,
                Err(e) => {
                    warn(&format!("{what} failed: {e}"));
                    e.code()
                }
            }
        },
    )
}
