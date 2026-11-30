// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The 中/英 input-mode button. Registered as `GUID_LBI_INPUTMODE`, which Windows 8+ shows
//! as the input indicator in the taskbar; clicking it switches 中/英. The icon is drawn
//! at runtime (there is no resource compiler in this toolchain).

use std::cell::{Cell, RefCell};
use std::rc::Weak;

use windows::core::{implement, w, Interface, Result, BSTR, GUID};
use windows::Win32::Foundation::{BOOL, COLORREF, E_INVALIDARG, POINT, RECT, TRUE};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    DrawTextW, GdiFlush, SelectObject, SetBkMode, SetTextColor, ANTIALIASED_QUALITY, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
    DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_NORMAL, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::Ole::{
    CONNECT_E_ADVISELIMIT, CONNECT_E_CANNOTCONNECT, CONNECT_E_NOCONNECTION,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::TextServices::{
    ITfLangBarItemButton, ITfLangBarItemButton_Impl, ITfLangBarItemSink, ITfLangBarItem_Impl,
    ITfMenu, ITfSource, ITfSource_Impl, TfLBIClick, GUID_LBI_INPUTMODE, TF_LANGBARITEMINFO,
    TF_LBI_CLK_LEFT, TF_LBI_CLK_RIGHT, TF_LBI_ICON, TF_LBI_STYLE_BTN_BUTTON,
    TF_LBI_STYLE_SHOWNINTRAY, TF_LBI_TEXT,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

use crate::com::{guard_com, log, ObjectCount};
use crate::popup::DpiScope;
use crate::service::Service;
use crate::theme;
use crate::CLSID_TEXT_SERVICE;

const SINK_COOKIE: u32 = 0x4344_5901;
const TOOLTIP: &str = "中英文切換 (Shift)";

#[implement(ITfLangBarItemButton, ITfSource)]
pub struct LangBarButton {
    service: Weak<Service>,
    sink: RefCell<Option<ITfLangBarItemSink>>,
    chinese: Cell<bool>,
    _count: ObjectCount,
}

impl LangBarButton {
    pub fn new(service: Weak<Service>, chinese: bool) -> Self {
        Self {
            service,
            sink: RefCell::new(None),
            chinese: Cell::new(chinese),
            _count: ObjectCount::new(),
        }
    }

    /// Shows the current mode; asks the taskbar to refresh when it changed.
    pub fn set_chinese(&self, chinese: bool) {
        if self.chinese.replace(chinese) == chinese {
            return;
        }
        let sink = self.sink.borrow().clone();
        if let Some(sink) = sink {
            // SAFETY: plain COM call on a sink TSF gave us.
            let _ = unsafe { sink.OnUpdate(TF_LBI_ICON | TF_LBI_TEXT) };
        }
    }

    fn label(&self) -> &'static str {
        if self.chinese.get() {
            "中"
        } else {
            "英"
        }
    }
}

impl ITfLangBarItem_Impl for LangBarButton_Impl {
    fn GetInfo(&self, pinfo: *mut TF_LANGBARITEMINFO) -> Result<()> {
        guard_com("LangBar::GetInfo", || {
            if pinfo.is_null() {
                return Err(E_INVALIDARG.into());
            }
            let mut description = [0u16; 32];
            for (d, s) in description.iter_mut().zip(TOOLTIP.encode_utf16()) {
                *d = s;
            }
            // SAFETY: checked non-null; TSF passes a writable struct.
            unsafe {
                *pinfo = TF_LANGBARITEMINFO {
                    clsidService: CLSID_TEXT_SERVICE,
                    guidItem: GUID_LBI_INPUTMODE,
                    dwStyle: TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY,
                    ulSort: 0,
                    szDescription: description,
                };
            }
            Ok(())
        })
    }

    fn GetStatus(&self) -> Result<u32> {
        Ok(0)
    }

    fn Show(&self, _show: BOOL) -> Result<()> {
        Ok(())
    }

    fn GetTooltipString(&self) -> Result<BSTR> {
        Ok(BSTR::from(TOOLTIP))
    }
}

impl ITfLangBarItemButton_Impl for LangBarButton_Impl {
    fn OnClick(&self, click: TfLBIClick, pt: &POINT, _area: *const RECT) -> Result<()> {
        guard_com("LangBar::OnClick", || {
            log(&format!(
                "langbar click {} at ({}, {})",
                click.0, pt.x, pt.y
            ));
            if let Some(service) = self.service.upgrade() {
                if click == TF_LBI_CLK_LEFT {
                    service.toggle_language(None);
                } else if click == TF_LBI_CLK_RIGHT {
                    service.context_menu(*pt);
                }
            }
            Ok(())
        })
    }

    fn InitMenu(&self, _menu: Option<&ITfMenu>) -> Result<()> {
        Ok(())
    }

    fn OnMenuSelect(&self, _id: u32) -> Result<()> {
        Ok(())
    }

    fn GetIcon(&self) -> Result<HICON> {
        guard_com("LangBar::GetIcon", || mode_icon(self.label()))
    }

    fn GetText(&self) -> Result<BSTR> {
        Ok(BSTR::from(self.label()))
    }
}

impl ITfSource_Impl for LangBarButton_Impl {
    fn AdviseSink(&self, riid: *const GUID, punk: Option<&windows::core::IUnknown>) -> Result<u32> {
        guard_com("LangBar::AdviseSink", || {
            // SAFETY: TSF passes a valid IID pointer; checked for null.
            if riid.is_null() || unsafe { *riid } != ITfLangBarItemSink::IID {
                return Err(CONNECT_E_CANNOTCONNECT.into());
            }
            let sink: ITfLangBarItemSink = punk.ok_or(E_INVALIDARG)?.cast()?;
            let mut slot = self.sink.borrow_mut();
            if slot.is_some() {
                return Err(CONNECT_E_ADVISELIMIT.into());
            }
            *slot = Some(sink);
            Ok(SINK_COOKIE)
        })
    }

    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        guard_com("LangBar::UnadviseSink", || {
            let mut slot = self.sink.borrow_mut();
            if cookie != SINK_COOKIE || slot.is_none() {
                return Err(CONNECT_E_NOCONNECTION.into());
            }
            *slot = None;
            Ok(())
        })
    }
}

/// Turns white-on-black GDI text (BGRA, alpha unused) into premultiplied BGRA in `rgb`,
/// using the gray level as coverage.
fn coverage_to_premultiplied(pixels: &mut [u8], [r, g, b]: [u8; 3]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[0].max(px[1]).max(px[2]);
        let scale = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
        *px = [scale(b), scale(g), scale(r), a];
    }
}

/// Text coverage blended from `bg` to `fg` inside a rounded square (opaque), transparent
/// outside its corners.
fn coverage_on_tile(pixels: &mut [u8], size: usize, fg: [u8; 3], bg: [u8; 3]) {
    let radius = size as f32 / 5.0;
    for (i, px) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % size) as f32 + 0.5, (i / size) as f32 + 0.5);
        let cx = x.clamp(radius, size as f32 - radius);
        let cy = y.clamp(radius, size as f32 - radius);
        if (x - cx).hypot(y - cy) > radius {
            *px = [0, 0, 0, 0];
            continue;
        }
        let a = u16::from(px[0].max(px[1]).max(px[2]));
        let mix = |f: u8, b: u8| ((u16::from(f) * a + u16::from(b) * (255 - a) + 127) / 255) as u8;
        *px = [mix(fg[2], bg[2]), mix(fg[1], bg[1]), mix(fg[0], bg[0]), 255];
    }
}

/// Draws the 中 / 英 indicator icon at the system DPI, black on a light taskbar and white
/// on a dark one. The caller owns the icon.
fn mode_icon(label: &str) -> Result<HICON> {
    let _dpi = DpiScope::per_monitor();
    // SAFETY: plain Win32 query.
    let size = unsafe { (16 * GetDpiForSystem() / 96).max(16) as i32 };
    let color = if theme::system_uses_light_theme() {
        [0, 0, 0]
    } else {
        [255, 255, 255]
    };
    text_icon(label, size, color, None, 7)
}

/// The settings window's icon: `label` in white on an accent-colored rounded square.
pub fn tile_icon(label: &str, size: i32) -> Result<HICON> {
    let a = theme::accent();
    let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    text_icon(label, size.max(16), [255, 255, 255], Some([q(a.r), q(a.g), q(a.b)]), 5)
}

/// Draws `label` (font height `eighths`/8 of `size`) in `color`, on a `tile` color square
/// when given. The caller owns the icon.
fn text_icon(label: &str, size: i32, color: [u8; 3], tile: Option<[u8; 3]>, eighths: i32) -> Result<HICON> {
    // SAFETY: GDI calls on objects created here and released before returning.
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let old_bitmap = SelectObject(dc, bitmap);
        let font = CreateFontW(
            -(size * eighths / 8),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            ANTIALIASED_QUALITY.0 as u32,
            DEFAULT_PITCH.0 as u32,
            w!("Microsoft JhengHei UI"),
        );
        let old_font = SelectObject(dc, font);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        SetBkMode(dc, TRANSPARENT);
        let mut text: Vec<u16> = label.encode_utf16().collect();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: size,
            bottom: size,
        };
        DrawTextW(
            dc,
            &mut text,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let _ = GdiFlush();
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
        match tile {
            None => coverage_to_premultiplied(pixels, color),
            Some(bg) => coverage_on_tile(pixels, size as usize, color, bg),
        }
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font);
        let mask_bits = vec![0u8; ((size + 15) / 16 * 2 * size) as usize];
        let mask = CreateBitmap(size, size, 1, 1, Some(mask_bits.as_ptr() as *const _));
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: TRUE,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: bitmap,
        });
        let _ = DeleteObject(mask);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(dc);
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_becomes_premultiplied_alpha() {
        let mut px = [0, 0, 0, 0, 255, 255, 255, 0, 128, 128, 128, 0];
        coverage_to_premultiplied(&mut px, [255, 255, 255]);
        assert_eq!(px, [0, 0, 0, 0, 255, 255, 255, 255, 128, 128, 128, 128]);
        let mut px = [255, 255, 255, 0, 128, 128, 128, 0];
        coverage_to_premultiplied(&mut px, [0, 0, 0]);
        assert_eq!(px, [0, 0, 0, 255, 0, 0, 0, 128]);
    }

    #[test]
    fn icon_draws_for_both_modes() {
        for label in ["中", "英"] {
            let icon = mode_icon(label).expect("icon");
            assert!(!icon.is_invalid());
            // SAFETY: icon created above.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(icon);
            }
        }
    }
}
