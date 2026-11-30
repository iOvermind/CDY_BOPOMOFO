// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! Popup windows that float next to the caret and never take focus, drawn with
//! Direct2D + DirectWrite in DIPs. [`Popup`] owns the window and its render target;
//! what it shows comes from a [`Content`] (the candidate list or the toast).
//!
//! The windows are per-monitor DPI aware even inside DPI-unaware applications: they are
//! created, sized and moved inside a [`DpiScope`].

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows::core::{s, w, Result, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, BOOL, ERROR_CLASS_ALREADY_EXISTS, ERROR_CLASS_DOES_NOT_EXIST, HINSTANCE, HWND,
    LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_LINE_SPACING_METHOD_UNIFORM,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND, DWMWINDOWATTRIBUTE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromRect, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowRect, IsWindowVisible, KillTimer, LoadCursorW, RegisterClassExW, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, UnregisterClassW, CREATESTRUCTW, CS_DROPSHADOW,
    GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY,
    WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::candidate_window::Candidates;
use crate::com;
use crate::layout::{self, Rect, ScreenRect};
use crate::theme::{Palette, Rgba, TintOpacity};
use crate::toast::ToastContent;

/// What a popup draws and how it reacts to the mouse. Methods take `&self`: state that
/// changes lives in `Cell`/`RefCell` fields, and no borrow may be held while calling out.
pub trait Content: 'static {
    const CLASS: PCWSTR;
    fn paint(&self, canvas: &Canvas);
    /// The mouse moved to (x, y) DIPs, or left the window (`None`). Returns whether to repaint.
    fn hover(&self, _at: Option<(f32, f32)>) -> bool {
        false
    }
    fn click(&self, _x: f32, _y: f32) {}
}

const HIDE_TIMER: usize = 1;

/// Unregisters the popup window classes; `false` while a window of them still exists.
pub fn unregister_classes() -> bool {
    let instance = HINSTANCE(com::module().0);
    [
        Candidates::CLASS,
        ToastContent::CLASS,
        crate::settings_window::CLASS,
    ]
    .iter()
    .all(|class| {
        // SAFETY: plain Win32 call with a static class name.
        unsafe { UnregisterClassW(*class, instance) }.is_ok()
            || unsafe { GetLastError() } == ERROR_CLASS_DOES_NOT_EXIST
    })
}

/// Switches the calling thread to per-monitor-v2 DPI awareness until dropped.
pub struct DpiScope(DPI_AWARENESS_CONTEXT);

impl DpiScope {
    pub fn per_monitor() -> Self {
        // SAFETY: plain Win32 call; the previous context is restored on drop.
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for DpiScope {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            // SAFETY: restores the context returned by the matching set call.
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

/// The fonts the popups and the settings window use (sizes from the demo CSS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    /// `.cand-row .c`: the candidate text, 20px by default (see [`Graphics::set_candidate_size`]).
    Candidate,
    /// `.cand-row .n` and `.cand-foot`: 12px numbers.
    Small,
    /// `.toast`: 20px medium, centered.
    Toast,
    /// `.toast.small`: 14px medium, centered.
    ToastSmall,
    /// Settings `.page h2`: 28px semibold.
    Title,
    /// Settings body text, 14px.
    Body,
    /// Settings `h3`, 14px semibold.
    BodyStrong,
    /// Settings button labels, 14px centered.
    BodyCenter,
    /// Settings descriptions, 12px.
    Caption,
    /// Segmented buttons and position buttons, 13px centered.
    Button13,
    /// Settings `.group h4`, 13px semibold.
    GroupHead,
    /// `.orow .ch`: one character, 22px.
    RowChar,
    /// `.reading-head .rd`: 30px medium.
    Reading,
    /// `.overrides pre`: 13px monospace, top-aligned, several lines.
    Mono,
    /// Field text, 18px centered (the add-character field).
    FieldChar,
    /// The 注 on the installer's 44px tile: bold, 5.5/8 of the tile like the icon.
    Tile,
    /// A license text on the 版權聲明 page: 12px monospace, top-aligned, wrapped.
    License,
}

const FONT_COUNT: usize = 17;

pub struct Graphics {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    round: ID2D1StrokeStyle,
    formats: RefCell<Vec<IDWriteTextFormat>>,
    candidate_size: Cell<f32>,
    target: RefCell<Option<ID2D1HwndRenderTarget>>,
    dpi: Cell<u32>,
    palette: Cell<Palette>,
    /// Background opacity over a backdrop, or `None` when opaque.
    backdrop: Cell<Option<TintOpacity>>,
}

/// family, size, weight, alignment, top-aligned (multi-line) for each [`Font`].
fn font_spec(font: Font) -> (PCWSTR, f32, DWRITE_FONT_WEIGHT, DWRITE_TEXT_ALIGNMENT, bool) {
    let cjk = w!("Microsoft JhengHei UI");
    let ui = w!("Segoe UI");
    let lead = DWRITE_TEXT_ALIGNMENT_LEADING;
    let center = DWRITE_TEXT_ALIGNMENT_CENTER;
    let normal = DWRITE_FONT_WEIGHT_NORMAL;
    let semibold = DWRITE_FONT_WEIGHT_SEMI_BOLD;
    match font {
        Font::Candidate => (cjk, layout::CHAR_SIZE, normal, lead, false),
        Font::Small => (ui, 12.0, normal, lead, false),
        Font::Toast => (cjk, 20.0, DWRITE_FONT_WEIGHT_MEDIUM, center, false),
        Font::ToastSmall => (cjk, 14.0, DWRITE_FONT_WEIGHT_MEDIUM, center, false),
        Font::Title => (ui, 28.0, semibold, lead, false),
        Font::Body => (ui, 14.0, normal, lead, false),
        Font::BodyStrong => (ui, 14.0, semibold, lead, false),
        Font::BodyCenter => (ui, 14.0, normal, center, false),
        Font::Caption => (ui, 12.0, normal, lead, false),
        Font::Button13 => (ui, 13.0, normal, center, false),
        Font::GroupHead => (ui, 13.0, semibold, lead, false),
        Font::RowChar => (cjk, 22.0, normal, lead, false),
        Font::Reading => (cjk, 30.0, DWRITE_FONT_WEIGHT_MEDIUM, lead, false),
        Font::Mono => (w!("Cascadia Mono"), 13.0, normal, lead, true),
        Font::FieldChar => (cjk, 18.0, normal, center, false),
        Font::Tile => (cjk, 30.0, DWRITE_FONT_WEIGHT_BOLD, center, false),
        Font::License => (w!("Cascadia Mono"), 12.0, normal, lead, true),
    }
}

const ALL_FONTS: [Font; FONT_COUNT] = [
    Font::Candidate,
    Font::Small,
    Font::Toast,
    Font::ToastSmall,
    Font::Title,
    Font::Body,
    Font::BodyStrong,
    Font::BodyCenter,
    Font::Caption,
    Font::Button13,
    Font::GroupHead,
    Font::RowChar,
    Font::Reading,
    Font::Mono,
    Font::FieldChar,
    Font::Tile,
    Font::License,
];

fn create_format(
    dwrite: &IDWriteFactory,
    font: Font,
    size: Option<f32>,
) -> Result<IDWriteTextFormat> {
    let (family, default_size, weight, align, top) = font_spec(font);
    // SAFETY: plain DirectWrite calls with valid arguments.
    unsafe {
        let f = dwrite.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size.unwrap_or(default_size),
            w!("zh-tw"),
        )?;
        f.SetTextAlignment(align)?;
        f.SetParagraphAlignment(if top {
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR
        } else {
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER
        })?;
        let license = matches!(font, Font::License);
        f.SetWordWrapping(if license {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        })?;
        if top {
            let (line, baseline) = if license { (18.0, 14.0) } else { (21.0, 16.0) };
            f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, baseline)?;
        }
        Ok(f)
    }
}

impl Graphics {
    pub fn new() -> Result<Self> {
        // SAFETY: factory creation with valid arguments.
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_FLAT,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            let formats = ALL_FONTS
                .iter()
                .map(|f| create_format(&dwrite, *f, None))
                .collect::<Result<Vec<_>>>()?;
            Ok(Self {
                d2d,
                dwrite,
                round,
                formats: RefCell::new(formats),
                candidate_size: Cell::new(layout::CHAR_SIZE),
                target: RefCell::new(None),
                dpi: Cell::new(96),
                palette: Cell::new(Palette::current()),
                backdrop: Cell::new(None),
            })
        }
    }

    fn format(&self, font: Font) -> IDWriteTextFormat {
        self.formats.borrow()[font as usize].clone()
    }

    /// Switches [`Font::Candidate`] to `size` DIPs (the 候選字大小 setting).
    pub fn set_candidate_size(&self, size: f32) {
        if self.candidate_size.get() == size {
            return;
        }
        match create_format(&self.dwrite, Font::Candidate, Some(size)) {
            Ok(f) => {
                self.formats.borrow_mut()[Font::Candidate as usize] = f;
                self.candidate_size.set(size);
            }
            Err(e) => com::warn(&format!("candidate font: {e}")),
        }
    }

    pub fn set_dpi(&self, dpi: u32) {
        self.dpi.set(dpi.max(96));
    }

    pub fn dpi(&self) -> u32 {
        self.dpi.get()
    }

    /// The palette whose `background` the next paint clears to.
    pub fn set_palette(&self, palette: Palette) {
        self.palette.set(palette);
    }

    /// Paints the background at `opacity` over a DWM system backdrop ([`enable_backdrop`]),
    /// or opaque when `None`.
    pub fn set_backdrop(&self, opacity: Option<TintOpacity>) {
        if self.backdrop.replace(opacity).is_some() != opacity.is_some() {
            self.reset_target();
        }
    }

    /// A new opacity for the backdrop tint; no effect while painting opaque.
    pub fn set_tint(&self, opacity: TintOpacity) {
        if self.backdrop.get().is_some() {
            self.backdrop.set(Some(opacity));
        }
    }

    /// Drops the render target (after a resize or device loss it is recreated).
    pub fn reset_target(&self) {
        *self.target.borrow_mut() = None;
    }

    /// Width of `text` in DIPs.
    pub fn measure(&self, text: &str, font: Font) -> f32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: the layout reads `text` during the call only.
        let ok = unsafe {
            self.dwrite
                .CreateTextLayout(&text, &self.format(font), 4096.0, 4096.0)
                .and_then(|layout| layout.GetMetrics(&mut metrics))
        };
        ok.map_or(0.0, |()| metrics.widthIncludingTrailingWhitespace)
    }

    /// The height of `text` laid out `width` wide (a wrapping font wraps to it).
    pub fn text_height(&self, text: &str, font: Font, width: f32) -> f32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: the layout reads `text` during the call only.
        let ok = unsafe {
            self.dwrite
                .CreateTextLayout(&text, &self.format(font), width.max(1.0), 1.0e6)
                .and_then(|layout| layout.GetMetrics(&mut metrics))
        };
        ok.map_or(0.0, |()| metrics.height)
    }

    pub fn render(&self, hwnd: HWND, content: &dyn Fn(&Canvas)) {
        let mut client = RECT::default();
        // SAFETY: `hwnd` is the live window being painted.
        if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
            return;
        }
        let size = D2D_SIZE_U {
            width: (client.right - client.left).max(1) as u32,
            height: (client.bottom - client.top).max(1) as u32,
        };
        let mut slot = self.target.borrow_mut();
        if slot.is_none() {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    // Over a backdrop DWM reads the alpha channel; elsewhere it is ignored.
                    alphaMode: if self.backdrop.get().is_some() {
                        D2D1_ALPHA_MODE_PREMULTIPLIED
                    } else {
                        D2D1_ALPHA_MODE_IGNORE
                    },
                },
                dpiX: 0.0,
                dpiY: 0.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: size,
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            // SAFETY: valid property structs for a live window.
            match unsafe { self.d2d.CreateHwndRenderTarget(&props, &hwnd_props) } {
                Ok(t) => *slot = Some(t),
                Err(e) => {
                    com::error(&format!("CreateHwndRenderTarget: {e}"));
                    return;
                }
            }
        }
        let Some(target) = slot.as_ref() else {
            return;
        };
        // SAFETY: drawing calls on a live render target between BeginDraw and EndDraw.
        let result = unsafe {
            if target.GetPixelSize() != size {
                let _ = target.Resize(&size);
            }
            let dpi = self.dpi.get() as f32;
            target.SetDpi(dpi, dpi);
            target.BeginDraw();
            let palette = self.palette.get();
            let background = match self.backdrop.get() {
                Some(opacity) => {
                    // ClearType needs an opaque surface.
                    target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                    palette.background.with_alpha(opacity.0)
                }
                None => palette.background,
            };
            target.Clear(Some(&color(background)));
            if let Ok(brush) = target.CreateSolidColorBrush(&color(palette.text), None) {
                content(&Canvas {
                    target,
                    brush,
                    gfx: self,
                    palette,
                });
            }
            target.EndDraw(None, None)
        };
        if result.is_err() {
            // D2DERR_RECREATE_TARGET and friends: start over with a new target next paint.
            *slot = None;
        }
    }
}

fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn d2d_rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// Drawing helpers handed to [`Content::paint`]; coordinates are DIPs.
pub struct Canvas<'a> {
    target: &'a ID2D1HwndRenderTarget,
    brush: ID2D1SolidColorBrush,
    gfx: &'a Graphics,
    pub palette: Palette,
}

impl Canvas<'_> {
    fn paint_with(&self, c: Rgba) -> &ID2D1SolidColorBrush {
        // SAFETY: the brush belongs to the target being drawn.
        unsafe { self.brush.SetColor(&color(c)) };
        &self.brush
    }

    pub fn fill_round(&self, r: Rect, radius: f32, c: Rgba) {
        let rr = D2D1_ROUNDED_RECT {
            rect: d2d_rect(r),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: drawing inside BeginDraw/EndDraw.
        unsafe { self.target.FillRoundedRectangle(&rr, self.paint_with(c)) };
    }

    /// A `width`-wide outline whose outer edge is `r`.
    pub fn stroke_round(&self, r: Rect, radius: f32, width: f32, c: Rgba) {
        let h = width / 2.0;
        let rr = D2D1_ROUNDED_RECT {
            rect: d2d_rect(Rect {
                left: r.left + h,
                top: r.top + h,
                right: r.right - h,
                bottom: r.bottom - h,
            }),
            radiusX: radius - h,
            radiusY: radius - h,
        };
        // SAFETY: drawing inside BeginDraw/EndDraw.
        unsafe {
            self.target
                .DrawRoundedRectangle(&rr, self.paint_with(c), width, None)
        };
    }

    pub fn fill_rect(&self, r: Rect, c: Rgba) {
        // SAFETY: drawing inside BeginDraw/EndDraw.
        unsafe { self.target.FillRectangle(&d2d_rect(r), self.paint_with(c)) };
    }

    /// A polyline with round caps and joins (the footer chevrons).
    pub fn polyline(&self, points: &[(f32, f32)], width: f32, c: Rgba) {
        let brush = self.paint_with(c);
        for pair in points.windows(2) {
            let p = |(x, y): (f32, f32)| D2D_POINT_2F { x, y };
            // SAFETY: drawing inside BeginDraw/EndDraw.
            unsafe {
                self.target
                    .DrawLine(p(pair[0]), p(pair[1]), brush, width, &self.gfx.round)
            };
        }
    }

    pub fn fill_ellipse(&self, cx: f32, cy: f32, radius: f32, c: Rgba) {
        let e = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: drawing inside BeginDraw/EndDraw.
        unsafe { self.target.FillEllipse(&e, self.paint_with(c)) };
    }

    pub fn stroke_ellipse(&self, cx: f32, cy: f32, radius: f32, width: f32, c: Rgba) {
        let e = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: drawing inside BeginDraw/EndDraw.
        unsafe { self.target.DrawEllipse(&e, self.paint_with(c), width, None) };
    }

    /// Clips everything drawn until the matching [`Canvas::pop_clip`] to `r`.
    pub fn push_clip(&self, r: Rect) {
        // SAFETY: drawing inside BeginDraw/EndDraw; popped by the caller.
        unsafe {
            self.target
                .PushAxisAlignedClip(&d2d_rect(r), D2D1_ANTIALIAS_MODE_ALIASED)
        };
    }

    pub fn pop_clip(&self) {
        // SAFETY: matches a push_clip.
        unsafe { self.target.PopAxisAlignedClip() };
    }

    /// Draws `text` vertically centered in `r` (left-aligned or centered per `font`).
    pub fn text(&self, text: &str, r: Rect, font: Font, c: Rgba) {
        let text: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: drawing inside BeginDraw/EndDraw.
        unsafe {
            self.target.DrawText(
                &text,
                &self.gfx.format(font),
                &d2d_rect(r),
                self.paint_with(c),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        };
    }
}

struct Shared<C> {
    content: C,
    gfx: Graphics,
    tracking: Cell<bool>,
}

impl<C> Shared<C> {
    fn scale(&self) -> f32 {
        self.gfx.dpi.get() as f32 / 96.0
    }

    fn dips(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        (x / self.scale(), y / self.scale())
    }
}

/// A top-level popup: `WS_POPUP`, tool window, topmost, never activated.
/// The 候選清單不透明度 setting as a tint.
fn popup_tint() -> TintOpacity {
    TintOpacity::percent(crate::settings::Settings::load().popup_opacity)
}

/// DWM system backdrops (`DWMWA_SYSTEMBACKDROP_TYPE` values).
#[derive(Clone, Copy, Debug)]
pub enum Backdrop {
    /// `DWMSBT_TRANSIENTWINDOW`: for the settings window, which is active while in use, so
    /// DWM draws it (it falls back to a flat color when the window is in the background).
    Acrylic = 3,
}

/// Puts an acrylic blur of whatever is behind `hwnd` under its client area. Returns false
/// when the system does not offer it; the window then stays opaque.
///
/// The popups never take focus, and DWM draws the documented system backdrops
/// ([`enable_backdrop`]) only on the active window, showing a flat fallback color on every
/// other one. So this uses user32's undocumented `SetWindowCompositionAttribute` (accent
/// policy 4, available since Windows 10 1803), looked up at run time so that its absence
/// can never stop the DLL from loading.
pub fn enable_acrylic_blur(hwnd: HWND) -> bool {
    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        gradient: u32,
        animation: u32,
    }
    #[repr(C)]
    struct CompositionData {
        attribute: u32,
        data: *mut std::ffi::c_void,
        size: usize,
    }
    type SetWindowCompositionAttribute =
        unsafe extern "system" fn(HWND, *mut CompositionData) -> BOOL;
    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
    // SAFETY: user32 is loaded in every GUI process; the function pointer has the
    // documented-by-convention signature and the structs live across the call.
    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
            return false;
        };
        let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
            return false;
        };
        let set: SetWindowCompositionAttribute = std::mem::transmute(proc);
        let mut policy = AccentPolicy {
            state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
            flags: 0,
            // AABBGGRR: almost transparent; our own paint lays the tint on top. A zero
            // alpha is known to misdraw on some builds.
            gradient: 0x0100_0000,
            animation: 0,
        };
        let mut data = CompositionData {
            attribute: WCA_ACCENT_POLICY,
            data: &mut policy as *mut _ as *mut _,
            size: std::mem::size_of::<AccentPolicy>(),
        };
        set(hwnd, &mut data).as_bool()
    }
}

/// Asks DWM to draw `kind` behind the whole client area. Returns false before Windows 11
/// 22H2, where the window stays opaque.
pub fn enable_backdrop(hwnd: HWND, kind: Backdrop) -> bool {
    let value = kind as i32;
    let margins = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    // SAFETY: DWM calls on a live window with values that outlive the calls.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(38),
            &value as *const _ as *const _,
            4,
        )
        .is_ok()
            && DwmExtendFrameIntoClientArea(hwnd, &margins).is_ok()
    }
}

/// Tells DWM whether `hwnd` follows the dark theme (attribute 20), which picks the
/// backdrop's dark or light material.
pub fn set_dark_frame(hwnd: HWND, dark: bool) {
    let dark = BOOL::from(dark);
    // SAFETY: a DWM attribute whose value outlives the call; ignored before Windows 11.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(20),
            &dark as *const _ as *const _,
            4,
        );
    }
}

pub struct Popup<C: Content> {
    hwnd: HWND,
    shared: Rc<Shared<C>>,
    /// Whether the dark/light frame attribute has been set once.
    shown: Cell<bool>,
}

impl<C: Content> Popup<C> {
    pub fn new(content: C) -> Result<Self> {
        let shared = Rc::new(Shared {
            content,
            gfx: Graphics::new()?,
            tracking: Cell::new(false),
        });
        let instance = HINSTANCE(com::module().0);
        let _dpi = DpiScope::per_monitor();
        // SAFETY: class and window creation with valid arguments. The window keeps one Rc
        // (passed as lpParam, stored at WM_NCCREATE, released at WM_NCDESTROY).
        unsafe {
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_DROPSHADOW,
                lpfnWndProc: Some(wndproc::<C>),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: C::CLASS,
                ..Default::default()
            };
            if RegisterClassExW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(windows::core::Error::from_win32());
            }
            let raw = Rc::into_raw(shared.clone());
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                C::CLASS,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                HWND::default(),
                None,
                instance,
                Some(raw as *const _),
            );
            let hwnd = match hwnd {
                Ok(h) => h,
                Err(e) => {
                    // WM_NCDESTROY already released the window's Rc if creation got that far.
                    if Rc::strong_count(&shared) > 1 {
                        drop(Rc::from_raw(raw));
                    }
                    return Err(e);
                }
            };
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &round as *const _ as *const _,
                std::mem::size_of_val(&round) as u32,
            );
            if enable_acrylic_blur(hwnd) {
                shared.gfx.set_backdrop(Some(popup_tint()));
            }
            Ok(Self {
                hwnd,
                shared,
                shown: Cell::new(false),
            })
        }
    }

    pub fn content(&self) -> &C {
        &self.shared.content
    }

    pub fn graphics(&self) -> &Graphics {
        &self.shared.gfx
    }

    /// Shows the popup at `size` DIPs next to `anchor` (see [`layout::place`]) and repaints it.
    /// `room` is the height (DIPs) that decides whether it goes below or above.
    pub fn show(
        &self,
        size: (f32, f32),
        room: f32,
        anchor: ScreenRect,
        gap: f32,
        palette: Palette,
    ) {
        let _dpi = DpiScope::per_monitor();
        self.shared.gfx.set_tint(popup_tint());
        let anchor_rect = RECT {
            left: anchor.left,
            top: anchor.top,
            right: anchor.right,
            bottom: anchor.bottom,
        };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut dpi_x, mut dpi_y) = (96, 96);
        // SAFETY: plain Win32 queries into locals.
        let work = unsafe {
            let monitor = MonitorFromRect(&anchor_rect, MONITOR_DEFAULTTONEAREST);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                info.rcWork
            } else {
                anchor_rect
            }
        };
        let work = ScreenRect {
            left: work.left,
            top: work.top,
            right: work.right,
            bottom: work.bottom,
        };
        let gfx = &self.shared.gfx;
        gfx.dpi.set(dpi_x.max(96));
        if gfx.palette.replace(palette).dark != palette.dark || !self.shown.replace(true) {
            set_dark_frame(self.hwnd, palette.dark);
        }
        let scale = self.shared.scale();
        let width = (size.0 * scale).ceil() as i32;
        let height = (size.1 * scale).ceil() as i32;
        let room = (room * scale).ceil() as i32;
        let (x, y) = layout::place(
            anchor,
            width,
            height,
            room,
            (gap * scale).round() as i32,
            work,
        );
        // SAFETY: our own live window.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    pub fn hide(&self) {
        // SAFETY: our own live window.
        unsafe {
            let _ = KillTimer(self.hwnd, HIDE_TIMER);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    /// Hides the popup `ms` milliseconds from now.
    pub fn hide_after(&self, ms: u32) {
        // SAFETY: our own live window; WM_TIMER hides it.
        unsafe { SetTimer(self.hwnd, HIDE_TIMER, ms, None) };
    }

    /// The window's screen rectangle while it is visible.
    pub fn rect(&self) -> Option<ScreenRect> {
        let _dpi = DpiScope::per_monitor();
        let mut r = RECT::default();
        // SAFETY: our own live window.
        unsafe {
            if !IsWindowVisible(self.hwnd).as_bool() || GetWindowRect(self.hwnd, &mut r).is_err() {
                return None;
            }
        }
        Some(ScreenRect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        })
    }

    #[cfg(test)]
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl<C: Content> Drop for Popup<C> {
    fn drop(&mut self) {
        // SAFETY: destroying our own window on the thread that created it.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn wndproc<C: Content>(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY (whole body): standard window procedure; GWLP_USERDATA holds the Rc<Shared<C>>
    // installed at WM_NCCREATE and released at WM_NCDESTROY.
    let default = || unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    com::guard("popup window", default, || unsafe {
        if msg == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            return default();
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Shared<C>;
        if ptr.is_null() {
            return default();
        }
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            return default();
        }
        let shared = &*ptr;
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                shared
                    .gfx
                    .render(hwnd, &|canvas| shared.content.paint(canvas));
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                if !shared.tracking.replace(true) {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut track);
                }
                if shared.content.hover(Some(shared.dips(lparam))) {
                    let _ = InvalidateRect(hwnd, None, false);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                shared.tracking.set(false);
                if shared.content.hover(None) {
                    let _ = InvalidateRect(hwnd, None, false);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = shared.dips(lparam);
                shared.content.click(x, y);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == HIDE_TIMER => {
                let _ = KillTimer(hwnd, HIDE_TIMER);
                let _ = ShowWindow(hwnd, SW_HIDE);
                LRESULT(0)
            }
            _ => default(),
        }
    })
}

/// Converts a rectangle the application reported (in its own, possibly DPI-virtualized,
/// coordinates for window `hwnd`) to physical screen pixels.
pub fn to_physical(hwnd: HWND, r: RECT) -> ScreenRect {
    let mut a = POINT {
        x: r.left,
        y: r.top,
    };
    let mut b = POINT {
        x: r.right,
        y: r.bottom,
    };
    if !hwnd.is_invalid() {
        // SAFETY: converts points in place; a no-op for per-monitor aware windows.
        unsafe {
            let _ = windows::Win32::UI::HiDpi::LogicalToPhysicalPointForPerMonitorDPI(hwnd, &mut a);
            let _ = windows::Win32::UI::HiDpi::LogicalToPhysicalPointForPerMonitorDPI(hwnd, &mut b);
        }
    }
    ScreenRect {
        left: a.x,
        top: a.y,
        right: b.x,
        bottom: b.y,
    }
}
