// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! `regsvr32` registration: the COM class under HKLM, the 中文(台灣) keyboard profile and
//! its TSF categories. Both directions converge: running either one twice is harmless.
//!
//! The 32-bit DLL (for 32-bit programs) registers only its COM class, which Windows keeps in
//! the 32-bit view of the registry. The profile and categories are one copy for both DLLs and
//! belong to the 64-bit one, so unregistering the 32-bit DLL never takes the input method out
//! of the keyboard list.

use windows::core::{Interface, Result, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_MORE_DATA, E_FAIL, TRUE};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW, HKEY,
    HKEY_LOCAL_MACHINE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfileMgr, ITfInputProcessorProfiles, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, GUID_TFCAT_TIP_KEYBOARD,
};

use crate::{com, CLSID_TEXT_SERVICE, GUID_PROFILE};

const DESCRIPTION: &str = crate::DISPLAY_NAME;
/// 中文(台灣)
const LANGID_ZH_TW: u16 = 0x0404;
const CATEGORIES: [GUID; 3] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
];

/// The 32-bit DLL leaves the keyboard profile and categories to the 64-bit one.
const SHARES_PROFILE: bool = cfg!(target_pointer_width = "32");

fn clsid_key() -> String {
    format!("Software\\Classes\\CLSID\\{{{:?}}}", CLSID_TEXT_SERVICE)
}

pub fn register() -> Result<()> {
    let dll = com::module_path().ok_or_else(|| windows::core::Error::from(E_FAIL))?;
    let dll = dll.to_string_lossy();
    set_string(&clsid_key(), None, DESCRIPTION)?;
    let server = format!("{}\\InprocServer32", clsid_key());
    set_string(&server, None, &dll)?;
    set_string(&server, Some("ThreadingModel"), "Apartment")?;
    if SHARES_PROFILE {
        return Ok(());
    }

    // SAFETY: plain COM calls with valid arguments; strings outlive the calls.
    unsafe {
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        let description: Vec<u16> = DESCRIPTION.encode_utf16().collect();
        // The 注 icon beside the DLL (staged by installuild.ps1); Windows Settings shows it
        // in the keyboard list. Without the file Windows draws its default.
        let icon = std::path::Path::new(&*dll).with_file_name(crate::langbar::ICON_FILE);
        let icon: Vec<u16> = if icon.exists() {
            icon.to_string_lossy().encode_utf16().collect()
        } else {
            Vec::new()
        };
        profiles.RegisterProfile(
            &CLSID_TEXT_SERVICE,
            LANGID_ZH_TW,
            &GUID_PROFILE,
            &description,
            &icon,
            0,
            HKL::default(),
            0,
            TRUE,
            0,
        )?;
        // The older profile API as well (as other TIPs whose options Windows Settings shows
        // do): registers the TIP itself and enables the profile.
        if let Ok(old) = profiles.cast::<ITfInputProcessorProfiles>() {
            if let Err(e) = old.Register(&CLSID_TEXT_SERVICE) {
                com::error(&format!("ITfInputProcessorProfiles::Register: {e}"));
            }
            let _ =
                old.EnableLanguageProfile(&CLSID_TEXT_SERVICE, LANGID_ZH_TW, &GUID_PROFILE, TRUE);
        }
        let categories: ITfCategoryMgr =
            CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        for category in &CATEGORIES {
            categories.RegisterCategory(&CLSID_TEXT_SERVICE, category, &CLSID_TEXT_SERVICE)?;
        }
    }
    Ok(())
}

/// Removes everything [`register`] added; parts that are already gone are skipped.
pub fn unregister() -> Result<()> {
    // SAFETY: plain COM and registry calls with valid arguments.
    unsafe {
        if SHARES_PROFILE {
            let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(clsid_key()));
            return Ok(());
        }
        if let Ok(categories) =
            CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
        {
            for category in &CATEGORIES {
                let _ = categories.UnregisterCategory(
                    &CLSID_TEXT_SERVICE,
                    category,
                    &CLSID_TEXT_SERVICE,
                );
            }
        }
        if let Ok(profiles) = CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        ) {
            let _ = profiles.UnregisterProfile(&CLSID_TEXT_SERVICE, LANGID_ZH_TW, &GUID_PROFILE, 0);
            if let Ok(old) = profiles.cast::<ITfInputProcessorProfiles>() {
                let _ = old.Unregister(&CLSID_TEXT_SERVICE);
            }
        }
        let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(clsid_key()));
    }
    Ok(())
}

/// The DLL registered now, which after an upgrade is the new version's: a process that loaded
/// the old version before the upgrade still runs it from a folder the upgrade removed. A
/// 32-bit DLL reads the 32-bit view of the registry, so it gets the 32-bit DLL.
pub fn registered_dll() -> Option<std::path::PathBuf> {
    let key = HSTRING::from(format!("{}\\InprocServer32", clsid_key()));
    let mut buf = vec![0u16; 1024];
    loop {
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: the buffer is writable for `size` bytes; RRF_RT_REG_SZ NUL-terminates it.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                &key,
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if status == ERROR_MORE_DATA {
            buf.resize((size as usize).div_ceil(2), 0);
            continue;
        }
        status.ok().ok()?;
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        return Some(String::from_utf16_lossy(&buf[..len]).into());
    }
}

fn set_string(key: &str, name: Option<&str>, value: &str) -> Result<()> {
    let mut hkey = HKEY::default();
    // SAFETY: every pointer refers to a live local; the key is closed below.
    unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(key),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .ok()?;
        let data: Vec<u8> = com::wide(value)
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect();
        let name = name.map(HSTRING::from);
        let result = RegSetValueExW(
            hkey,
            name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())),
            0,
            REG_SZ,
            Some(&data),
        )
        .ok();
        let _ = RegCloseKey(hkey);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clsid_key_uses_braced_guid() {
        let key = clsid_key();
        assert!(key.starts_with("Software\\Classes\\CLSID\\{"));
        assert!(key.ends_with('}'));
        assert_eq!(key.len(), "Software\\Classes\\CLSID\\".len() + 38);
    }
}
