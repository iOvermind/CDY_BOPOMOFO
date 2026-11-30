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
    DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FONT_WEIGHT, FW_BOLD, FW_NORMAL, HBITMAP,
    OUT_DEFAULT_PRECIS, TRANSPARENT,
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

use crate::com::{debug, guard_com, ObjectCount};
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
            debug(&format!(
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
    text_icon(label, size, color, None, MODE_GLYPH)
}

/// The settings window's icon: `label` in white on an accent-colored rounded square.
pub fn tile_icon(label: &str, size: i32) -> Result<HICON> {
    let size = size.max(16);
    icon_from_pixels(size, &tile_pixels(label, size, theme::accent())?)
}

/// The 注 tile as an .ico file (default accent), for the uninstall list and Windows
/// Settings' keyboard list; written beside the DLL by `rundll32 cdy_bopomofo.dll,WriteIcon`.
pub const ICON_FILE: &str = "cdy_bopomofo.ico";
const ICON_SIZES: [i32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

fn tile_pixels(label: &str, size: i32, accent: theme::Rgba) -> Result<Vec<u8>> {
    let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    text_pixels(
        label,
        size,
        [255, 255, 255],
        Some([q(accent.r), q(accent.g), q(accent.b)]),
        TILE_GLYPH,
    )
}

/// Builds an .ico file from top-down BGRA images (straight alpha), one per size.
fn ico_file(images: &[(i32, Vec<u8>)]) -> Vec<u8> {
    let header = 6 + 16 * images.len();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut bodies = Vec::new();
    for (size, pixels) in images {
        let size = *size;
        let mask_row = ((size + 31) / 32 * 4) as usize;
        let mut body = Vec::new();
        for v in [40u32, size as u32, 2 * size as u32] {
            body.extend_from_slice(&v.to_le_bytes());
        }
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&32u16.to_le_bytes());
        body.extend_from_slice(&[0; 24]);
        for row in pixels.chunks_exact(size as usize * 4).rev() {
            body.extend_from_slice(row);
        }
        body.resize(body.len() + mask_row * size as usize, 0);
        let side = if size >= 256 { 0 } else { size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&((header + bodies.len()) as u32).to_le_bytes());
        bodies.extend_from_slice(&body);
    }
    out.extend_from_slice(&bodies);
    out
}

/// `rundll32 cdy_bopomofo.dll,WriteIcon <folder>`: writes [`ICON_FILE`] into `folder`
/// (install\build.ps1 stages it this way).
///
/// # Safety
/// Called by rundll32 with a NUL-terminated wide argument string (or null).
#[no_mangle]
pub unsafe extern "system" fn WriteIconW(
    _hwnd: windows::Win32::Foundation::HWND,
    _inst: windows::Win32::Foundation::HINSTANCE,
    cmd: windows::core::PCWSTR,
    _show: i32,
) {
    crate::com::guard(
        "WriteIcon",
        || (),
        || {
            // SAFETY: rundll32 passes a NUL-terminated string (or null).
            let folder = if cmd.is_null() {
                String::new()
            } else {
                unsafe { cmd.to_string() }.unwrap_or_default()
            };
            let path = std::path::Path::new(folder.trim().trim_matches('"')).join(ICON_FILE);
            let images: Result<Vec<_>> = ICON_SIZES
                .iter()
                .map(|&size| tile_pixels("注", size, theme::DEFAULT_ACCENT).map(|px| (size, px)))
                .collect();
            match images.map(|images| std::fs::write(&path, ico_file(&images))) {
                Ok(Ok(())) => {}
                Ok(Err(e)) => crate::com::error(&format!("cannot write {}: {e}", path.display())),
                Err(e) => crate::com::error(&format!("cannot draw the icon: {e}")),
            }
        },
    )
}

/// An icon label's font height, in sixteenths of the icon size, and weight.
#[derive(Clone, Copy)]
struct Glyph {
    sixteenths: i32,
    weight: FONT_WEIGHT,
}

const MODE_GLYPH: Glyph = Glyph {
    sixteenths: 14,
    weight: FW_NORMAL,
};
/// The 注 tile: bold at 5.5/8 of the tile, so it still reads at the taskbar's 16px.
const TILE_GLYPH: Glyph = Glyph {
    sixteenths: 11,
    weight: FW_BOLD,
};

/// Draws `label` in `glyph` and `color`, on a `tile` color square when given. The caller
/// owns the icon.
fn text_icon(
    label: &str,
    size: i32,
    color: [u8; 3],
    tile: Option<[u8; 3]>,
    glyph: Glyph,
) -> Result<HICON> {
    icon_from_pixels(size, &text_pixels(label, size, color, tile, glyph)?)
}

fn bgra_bitmap(size: i32) -> Result<(HBITMAP, *mut std::ffi::c_void)> {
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
    let mut bits = std::ptr::null_mut();
    // SAFETY: `info` and `bits` outlive the call; the caller deletes the bitmap.
    let bitmap = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
    Ok((bitmap, bits))
}

/// Top-down BGRA pixels of `label` drawn as [`text_icon`] describes.
fn text_pixels(
    label: &str,
    size: i32,
    color: [u8; 3],
    tile: Option<[u8; 3]>,
    glyph: Glyph,
) -> Result<Vec<u8>> {
    let (bitmap, bits) = bgra_bitmap(size)?;
    // SAFETY: GDI calls on objects created here and released before returning; `bits`
    // holds size*size*4 bytes while `bitmap` lives.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let old_bitmap = SelectObject(dc, bitmap);
        let font = CreateFontW(
            -(size * glyph.sixteenths / 16),
            0,
            0,
            0,
            glyph.weight.0 as i32,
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
        let mut pixels =
            std::slice::from_raw_parts(bits as *const u8, (size * size * 4) as usize).to_vec();
        match tile {
            None => coverage_to_premultiplied(&mut pixels, color),
            Some(bg) => coverage_on_tile(&mut pixels, size as usize, color, bg),
        }
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(dc);
        Ok(pixels)
    }
}

/// An icon from top-down premultiplied BGRA `pixels`. The caller owns the icon.
fn icon_from_pixels(size: i32, pixels: &[u8]) -> Result<HICON> {
    let (bitmap, bits) = bgra_bitmap(size)?;
    // SAFETY: `bits` holds size*size*4 bytes while `bitmap` lives; GDI objects created
    // here are released before returning.
    unsafe {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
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
    fn ico_file_holds_each_size_bottom_up() {
        let red = [0, 0, 255, 255];
        let mut px = vec![0u8; 16 * 16 * 4];
        px[..4].copy_from_slice(&red); // top-left pixel
        let big = vec![7u8; 256 * 256 * 4];
        let ico = ico_file(&[(16, px), (256, big)]);
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 2, 0]);
        let entry = |i: usize| &ico[6 + 16 * i..6 + 16 * (i + 1)];
        let u32_at =
            |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        assert_eq!(entry(0)[0], 16);
        assert_eq!(entry(1)[0], 0, "256 is written as 0");
        let (len, at) = (u32_at(entry(0), 8), u32_at(entry(0), 12));
        assert_eq!(len, 40 + 16 * 16 * 4 + 4 * 16);
        assert_eq!(at, 6 + 32);
        assert_eq!(u32_at(&ico, at + 8), 32, "height counts the mask");
        // bottom-up: the top-left pixel is the first pixel of the last row
        let last_row = at + 40 + 15 * 16 * 4;
        assert_eq!(&ico[last_row..last_row + 4], &red);
        assert_eq!(u32_at(entry(1), 12), at + len);
        assert_eq!(ico.len(), at + len + u32_at(entry(1), 8));
    }

    #[test]
    fn the_tile_is_opaque_inside_and_clear_in_its_corners() {
        let px = tile_pixels("注", 32, theme::DEFAULT_ACCENT).expect("pixels");
        assert_eq!(px[3], 0, "corner");
        let centre_left = (16 * 32 + 2) * 4;
        assert_eq!(&px[centre_left..centre_left + 4], &[0xd4, 0x78, 0x00, 255]);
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
