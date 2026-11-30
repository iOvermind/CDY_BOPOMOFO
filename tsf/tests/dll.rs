// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! Loads the built `cdy_bopomofo.dll` the way COM and TSF do, without installing it:
//! exports, class factory, the text service's interfaces, and activation on a real TSF
//! thread manager. Set `CDY_DLL` to check a specific file (e.g. a staged release).

use std::ffi::c_void;
use std::path::PathBuf;

use windows::core::{Interface, GUID, HRESULT, HSTRING, PCSTR, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, CLASS_E_CLASSNOTAVAILABLE, HMODULE, S_OK};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IClassFactory, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    RegCloseKey, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, CLSID_TF_ThreadMgr, ITfFnConfigure, ITfFunctionProvider,
    ITfInputProcessorProfileMgr, ITfKeyEventSink, ITfTextInputProcessorEx, ITfThreadMgr,
    ITfThreadMgrEventSink, GUID_TFCAT_TIP_KEYBOARD, TF_INPUTPROCESSORPROFILE,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPP_FLAG_ENABLED, TF_PROFILETYPE_INPUTPROCESSOR,
};

/// Must match `CLSID_TEXT_SERVICE` in src/lib.rs.
const CLSID: GUID = GUID::from_u128(0x60948eee_3fb4_40bd_9bbc_519ec0aafde3);
/// Must match `GUID_PROFILE` in src/lib.rs.
const PROFILE: GUID = GUID::from_u128(0xa7fbf93a_1ecb_458b_8648_a7a7e08127e1);

type GetClassObject =
    unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
type CanUnloadNow = unsafe extern "system" fn() -> HRESULT;

fn dll_path() -> PathBuf {
    if let Some(path) = std::env::var_os("CDY_DLL") {
        return path.into();
    }
    // This exe lives in target/<profile>/build/cdy-bopomofo-tsf/<hash>/out. The DLL built
    // with the rlib it links sits in a sibling <hash>/out (cargo test does not copy it up to
    // target/<profile>), so take the newest candidate.
    let exe = std::env::current_exe().unwrap();
    let package_dir = exe.parent().unwrap().parent().unwrap().parent().unwrap();
    let profile_dir = package_dir.parent().unwrap().parent().unwrap();
    let siblings = std::fs::read_dir(package_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path().join("out").join("cdy_bopomofo.dll"));
    let path = siblings
        .chain(Some(profile_dir.join("cdy_bopomofo.dll")))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .max()
        .map(|(_, p)| p)
        .expect("cdy_bopomofo.dll under the target directory");
    eprintln!("testing {}", path.display());
    path
}

struct Dll(HMODULE);

impl Dll {
    fn load() -> Self {
        let path = dll_path();
        let wide: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: loading our own DLL by path.
        let module = unsafe { LoadLibraryW(PCWSTR(wide.as_ptr())) }
            .unwrap_or_else(|e| panic!("LoadLibrary {}: {e}", path.display()));
        Self(module)
    }

    fn export(&self, name: &str) -> Option<unsafe extern "system" fn() -> isize> {
        let name = std::ffi::CString::new(name).unwrap();
        // SAFETY: plain lookup in a loaded module.
        unsafe { GetProcAddress(self.0, PCSTR(name.as_ptr() as *const u8)) }
    }

    fn class_object(&self, clsid: &GUID) -> (HRESULT, Option<IClassFactory>) {
        let f = self.export("DllGetClassObject").expect("DllGetClassObject");
        // SAFETY: the export has the DllGetClassObject signature.
        unsafe {
            let f = std::mem::transmute::<unsafe extern "system" fn() -> isize, GetClassObject>(f);
            let mut ppv = std::ptr::null_mut();
            let hr = f(clsid, &IClassFactory::IID, &mut ppv);
            let factory = (!ppv.is_null()).then(|| IClassFactory::from_raw(ppv));
            (hr, factory)
        }
    }

    fn can_unload(&self) -> HRESULT {
        let f = self.export("DllCanUnloadNow").expect("DllCanUnloadNow");
        // SAFETY: the export has the DllCanUnloadNow signature.
        unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, CanUnloadNow>(f)() }
    }
}

impl Drop for Dll {
    fn drop(&mut self) {
        // SAFETY: balances LoadLibraryW.
        unsafe {
            let _ = FreeLibrary(self.0);
        }
    }
}

#[test]
fn exports_the_four_com_entry_points() {
    let dll = Dll::load();
    for name in [
        "DllGetClassObject",
        "DllCanUnloadNow",
        "DllRegisterServer",
        "DllUnregisterServer",
    ] {
        assert!(dll.export(name).is_some(), "{name} missing");
    }
}

#[test]
fn class_factory_only_for_our_clsid() {
    let dll = Dll::load();
    let (hr, factory) = dll.class_object(&GUID::from_u128(0x1234));
    assert_eq!(hr, CLASS_E_CLASSNOTAVAILABLE);
    assert!(factory.is_none());
    let (hr, factory) = dll.class_object(&CLSID);
    assert_eq!(hr, S_OK);
    assert!(factory.is_some());
}

/// Whether `regsvr32` has registered the keyboard profile on this PC (install.ps1 does).
fn profile_registered() -> bool {
    let key = HSTRING::from(format!("SOFTWARE\\Microsoft\\CTF\\TIP\\{{{CLSID:?}}}"));
    let mut hkey = HKEY::default();
    // SAFETY: opens and closes a registry key we only read.
    unsafe {
        let opened = RegOpenKeyExW(HKEY_LOCAL_MACHINE, &key, 0, KEY_READ, &mut hkey).is_ok();
        if opened {
            let _ = RegCloseKey(hkey);
        }
        opened
    }
}

/// The text service object: its interfaces, and that releasing it lets the DLL unload.
/// Only TSF itself can activate it (it hands out the client id), see the next test.
#[test]
fn text_service_object_and_unload() {
    let dll = Dll::load();
    // SAFETY: COM calls on this test thread, which we make an STA.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        {
            let factory = dll.class_object(&CLSID).1.expect("factory");
            let tip: ITfTextInputProcessorEx = factory.CreateInstance(None).expect("instance");
            tip.cast::<ITfKeyEventSink>().expect("ITfKeyEventSink");
            tip.cast::<ITfThreadMgrEventSink>()
                .expect("ITfThreadMgrEventSink");
            // Windows Settings asks for the configure function (the keyboard's options).
            let functions = tip
                .cast::<ITfFunctionProvider>()
                .expect("ITfFunctionProvider");
            functions
                .GetFunction(&GUID::zeroed(), &ITfFnConfigure::IID)
                .expect("configure function")
                .cast::<ITfFnConfigure>()
                .expect("ITfFnConfigure");
            assert_eq!(dll.can_unload().0, 1, "S_FALSE while objects are alive");
        }
        assert_eq!(dll.can_unload(), S_OK, "every object released");
    }
}

/// With the install (install.ps1), ask TSF to switch this thread to our keyboard: TSF
/// loads the installed DLL and activates the text service itself, the real path.
/// The DLL our CLSID is registered to (the MSI's version folder, or a developer install).
fn registered_dll() -> String {
    let key = HSTRING::from(format!(
        "SOFTWARE\\Classes\\CLSID\\{{{CLSID:?}}}\\InprocServer32"
    ));
    let mut buf = [0u16; 512];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: the buffer and its size outlive the call.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &key,
            PCWSTR::null(),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .expect("InprocServer32");
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[test]
fn installed_profile_activates_through_tsf() {
    if !profile_registered() {
        eprintln!("skipped: CDY_BOPOMOFO is not installed on this PC");
        return;
    }
    // SAFETY: COM calls on this test thread, which we make an STA.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let tm: ITfThreadMgr =
            CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).expect("TSF");
        tm.Activate().expect("thread manager");
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
                .expect("profile manager");
        // Windows activates only a keyboard the user has in their list (removing it in
        // Settings disables it for that user).
        let mut ours = TF_INPUTPROCESSORPROFILE::default();
        let listed = profiles
            .GetProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                0x0404,
                &CLSID,
                &PROFILE,
                HKL::default(),
                &mut ours,
            )
            .is_ok()
            && ours.dwFlags & TF_IPP_FLAG_ENABLED != 0;
        if !listed {
            eprintln!("skipped: CDY_BOPOMOFO is not in this user's keyboard list");
            tm.Deactivate().expect("thread manager deactivate");
            return;
        }
        for _ in 0..2 {
            profiles
                .ActivateProfile(
                    TF_PROFILETYPE_INPUTPROCESSOR,
                    0x0404,
                    &CLSID,
                    &PROFILE,
                    HKL::default(),
                    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
                )
                .expect("ActivateProfile");
            let mut active = TF_INPUTPROCESSORPROFILE::default();
            profiles
                .GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)
                .expect("GetActiveProfile");
            assert_eq!(active.clsid, CLSID, "our keyboard is active");
            assert_eq!(active.guidProfile, PROFILE);
            let installed = registered_dll();
            let loaded = GetModuleHandleW(&HSTRING::from(installed.as_str()));
            assert!(loaded.is_ok(), "TSF loaded the installed DLL ({installed})");
            tm.Deactivate().expect("thread manager deactivate");
            tm.Activate().expect("thread manager re-activate");
        }
        tm.Deactivate().expect("thread manager deactivate");
    }
}
