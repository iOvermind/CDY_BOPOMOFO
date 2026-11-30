// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! Visual check, not run by default: opens the real popups on screen, captures them, and
//! writes BMP files to `%CDY_PREVIEW_DIR%`.
//!
//! ```text
//! set CDY_PREVIEW_DIR=C:\some\folder
//! cargo test -p cdy-bopomofo-tsf preview -- --ignored
//! ```

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetWindowRect, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

use crate::candidate_window::CandidateWindow;
use crate::layout::{CandidateView, ScreenRect};
use crate::popup::DpiScope;
use crate::theme::{self, Palette};
use crate::toast::{Notice, Toast};

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    let mut msg = MSG::default();
    while Instant::now() < end {
        // SAFETY: standard message loop on this thread.
        unsafe {
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Captures the screen around `hwnd` (with a margin for the shadow) into a BMP file.
fn capture(hwnd: HWND, path: &Path) {
    let _dpi = DpiScope::per_monitor();
    let margin = 16;
    let mut r = RECT::default();
    // SAFETY: GDI capture into a DIB we own; every object is released.
    unsafe {
        GetWindowRect(hwnd, &mut r).unwrap();
        let (x, y) = (r.left - margin, r.top - margin);
        let (w, h) = (r.right - r.left + 2 * margin, r.bottom - r.top + 2 * margin);
        let screen = GetDC(HWND::default());
        let dc = CreateCompatibleDC(screen);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let old = SelectObject(dc, bitmap);
        BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT).unwrap();
        let pixels = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
        write_bmp(path, w, h, pixels);
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(dc);
        ReleaseDC(HWND::default(), screen);
    }
}

fn write_bmp(path: &Path, w: i32, h: i32, bottom_up_bgra: &[u8]) {
    let mut out = Vec::new();
    let size = 54 + bottom_up_bgra.len() as u32;
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    out.extend_from_slice(bottom_up_bgra);
    std::fs::write(path, out).unwrap();
}

#[test]
#[ignore = "opens windows on screen; set CDY_PREVIEW_DIR and run with --ignored"]
fn preview() {
    let dir = PathBuf::from(std::env::var_os("CDY_PREVIEW_DIR").expect("CDY_PREVIEW_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let anchor = ScreenRect {
        left: 400,
        top: 300,
        right: 460,
        bottom: 324,
    };
    let view = CandidateView {
        items: "台 抬 檯 臺 苔 颱 跆 邰 駘"
            .split(' ')
            .map(String::from)
            .collect(),
        cursor: 2,
        page: 0,
        page_count: 2,
    };
    let short = CandidateView {
        items: vec!["中".into(), "鐘".into(), "ㄓㄨㄥ".into()],
        cursor: 0,
        page: 0,
        page_count: 1,
    };
    let list = CandidateWindow::new(|_| {}).unwrap();
    let toast = Toast::new().unwrap();
    for dark in [false, true] {
        let palette = Palette::new(theme::accent(), dark);
        let mode = if dark { "dark" } else { "light" };
        for (name, v) in [("paged", &view), ("short", &short)] {
            list.show(v.clone(), anchor, palette, crate::layout::CHAR_SIZE);
            pump(400);
            capture(
                list.popup().hwnd(),
                &dir.join(format!("cand-{name}-{mode}.bmp")),
            );
        }
        list.hide();
        for (name, notice) in [
            ("mode", Notice::Mode("中")),
            ("message", Notice::Message("全形".into())),
        ] {
            toast.show(notice, anchor, palette);
            pump(300);
            capture(
                toast.popup().hwnd(),
                &dir.join(format!("toast-{name}-{mode}.bmp")),
            );
        }
        toast.hide();
    }
}
