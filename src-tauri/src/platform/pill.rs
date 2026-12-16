//! The edge pill, drawn directly by Windows (no web page), so it costs almost
//! no memory. Slim bar at rest; hover opens it; drag it to any screen edge.

use super::{PillAction, PillState};
use crate::geom::{nearest_edge, pill_geometry};
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GdiFlush, GetDC,
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, DT_CALCRECT, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetClientRect, GetCursorPos, GetMessageW,
    GetWindowRect, KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, SetWindowPos,
    TranslateMessage, UpdateLayeredWindow, HWND_TOPMOST, IDC_ARROW, MSG, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, ULW_ALPHA, WM_APP, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_REFRESH: u32 = WM_APP + 1;
const WM_OPEN_DASHBOARD: u32 = WM_APP + 2;
const WM_MOUSELEAVE: u32 = 0x02A3;
const CLOSE_TIMER: usize = 1;

static STATE: OnceLock<Mutex<PillState>> = OnceLock::new();
static ON_ACTION: OnceLock<Box<dyn Fn(PillAction) + Send + Sync>> = OnceLock::new();
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static OPEN: AtomicBool = AtomicBool::new(false);
static TRACKING: AtomicBool = AtomicBool::new(false);
static DRAGGING: AtomicBool = AtomicBool::new(false);
/// Scale (1000 = 100%) of the screen the pill was last drawn for.
static SCALE: AtomicU32 = AtomicU32::new(1000);
static GRAB_X: AtomicI32 = AtomicI32::new(0);
static GRAB_Y: AtomicI32 = AtomicI32::new(0);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
type Rgb = (u8, u8, u8);
fn state() -> PillState {
    STATE.get().unwrap().lock().unwrap().clone()
}
fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Starts the pill on its own thread. `on_action` is called when the user
/// clicks a button or drops the pill somewhere new.
pub fn pill_start(initial: PillState, on_action: Box<dyn Fn(PillAction) + Send + Sync>) {
    let _ = STATE.set(Mutex::new(initial));
    let _ = ON_ACTION.set(on_action);
    std::thread::spawn(|| unsafe {
        let class = wide("typetrace-pill");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = GetModuleHandleW(null());
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let title = wide("typetrace meter");
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            8,
            60,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        WINDOW.store(hwnd as isize, SeqCst);
        layout(hwnd);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

/// Asks the typetrace that is already running to open its dashboard.
pub fn wake_existing() {
    unsafe {
        let class = wide("typetrace-pill");
        let hwnd = FindWindowW(class.as_ptr(), null());
        if !hwnd.is_null() {
            PostMessageW(hwnd, WM_OPEN_DASHBOARD, 0, 0);
        }
    }
}

/// Changes what the pill shows (or where it sits) and redraws it.
pub fn pill_update(change: impl FnOnce(&mut PillState)) {
    if let Some(m) = STATE.get() {
        change(&mut m.lock().unwrap());
        let hwnd = WINDOW.load(SeqCst);
        if hwnd != 0 {
            unsafe { PostMessageW(hwnd as HWND, WM_REFRESH, 0, 0) };
        }
    }
}

unsafe fn scale(hwnd: HWND) -> f64 {
    let dpi = GetDpiForWindow(hwnd);
    if dpi == 0 {
        1.0
    } else {
        dpi as f64 / 96.0
    }
}

/// Scale of one screen (1.0 is 100%, 1.25 is 125%), as that screen reports it.
unsafe fn monitor_scale(mon: HMONITOR, hwnd: HWND) -> f64 {
    let (mut dx, mut dy) = (0u32, 0u32);
    if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx > 0 {
        dx as f64 / 96.0
    } else {
        scale(hwnd)
    }
}

unsafe fn monitor_info(mon: HMONITOR) -> MONITORINFO {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut mi);
    mi
}

/// The screen the pill belongs on: the one it was last dropped on, or the
/// main screen when no choice was made (or that screen is gone).
unsafe fn target_monitor(hwnd: HWND, st: &PillState) -> HMONITOR {
    match st.screen {
        Some((x, y)) => MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTOPRIMARY),
        None => MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY),
    }
}

/// Usable area (without the taskbar) of a screen, in that screen's points.
unsafe fn work_area(mon: HMONITOR, s: f64) -> (f64, f64, f64, f64) {
    let r = monitor_info(mon).rcWork;
    (
        r.left as f64 / s,
        r.top as f64 / s,
        (r.right - r.left) as f64 / s,
        (r.bottom - r.top) as f64 / s,
    )
}

unsafe fn cursor_inside(hwnd: HWND) -> bool {
    let (mut p, mut r): (POINT, RECT) = (zeroed(), zeroed());
    GetCursorPos(&mut p);
    GetWindowRect(hwnd, &mut r);
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

/// Centres of the two round buttons and their radius, in window pixels.
fn buttons(w: i32, s: f64) -> ([(i32, i32); 2], i32) {
    let x = w - (34.0 * s) as i32;
    ([(x, (30.0 * s) as i32), (x, (74.0 * s) as i32)], (16.0 * s) as i32)
}

/// A picture with see-through pixels. Every shape is drawn with smoothed
/// edges: each pixel on a boundary gets the share of colour it is covered by.
struct Canvas {
    w: i32,
    h: i32,
    /// One value per pixel: alpha, red, green, blue, with colour already multiplied by alpha.
    px: Vec<u32>,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Canvas {
        Canvas {
            w,
            h,
            px: vec![0; (w.max(0) * h.max(0)) as usize],
        }
    }

    /// Lays `color` over one pixel at strength `a` (0 to 1).
    fn blend(&mut self, x: i32, y: i32, color: Rgb, a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let a = a.min(1.0);
        let i = (y * self.w + x) as usize;
        let d = self.px[i];
        let ch = |shift: u32, src: u8| -> u32 {
            let dst = ((d >> shift) & 0xFF) as f32;
            ((src as f32 * a + dst * (1.0 - a)).round() as u32).min(255)
        };
        let alpha = ((255.0 * a + ((d >> 24) & 0xFF) as f32 * (1.0 - a)).round() as u32).min(255);
        self.px[i] = alpha << 24 | ch(16, color.0) << 16 | ch(8, color.1) << 8 | ch(0, color.2);
    }

    /// A rectangle with rounded corners of radius `r`; a circle when `r` is half its size.
    #[allow(clippy::too_many_arguments)]
    fn rrect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, color: Rgb, opacity: f32) {
        let (hx, hy) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
        let r = r.min(hx).min(hy).max(0.0);
        let (cx, cy) = (x0 + hx, y0 + hy);
        for y in (y0.floor() as i32)..(y1.ceil() as i32) {
            for x in (x0.floor() as i32)..(x1.ceil() as i32) {
                let (qx, qy) = (
                    (x as f32 + 0.5 - cx).abs() - (hx - r),
                    (y as f32 + 0.5 - cy).abs() - (hy - r),
                );
                let dist = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                self.blend(x, y, color, (0.5 - dist).clamp(0.0, 1.0) * opacity);
            }
        }
    }

    /// A filled shape with a thin outline: the outline colour first, the body inset by `line` on top.
    fn outlined(&mut self, b: (f32, f32, f32, f32), r: f32, line: f32, edge: (Rgb, f32), body: (Rgb, f32)) {
        self.rrect(b.0, b.1, b.2, b.3, r, edge.0, edge.1);
        self.rrect(b.0 + line, b.1 + line, b.2 - line, b.3 - line, r - line, body.0, body.1);
    }

    fn triangle(&mut self, p: [(f32, f32); 3], color: Rgb) {
        let (min_x, max_x) = (
            p.iter().map(|v| v.0).fold(f32::MAX, f32::min),
            p.iter().map(|v| v.0).fold(f32::MIN, f32::max),
        );
        let (min_y, max_y) = (
            p.iter().map(|v| v.1).fold(f32::MAX, f32::min),
            p.iter().map(|v| v.1).fold(f32::MIN, f32::max),
        );
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
        let sign = if area < 0.0 { -1.0 } else { 1.0 };
        for y in (min_y.floor() as i32)..(max_y.ceil() as i32) {
            for x in (min_x.floor() as i32)..(max_x.ceil() as i32) {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let mut cover = 1.0f32;
                for k in 0..3 {
                    let (a, b) = (p[k], p[(k + 1) % 3]);
                    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                    let inside = sign * (ex * (fy - a.1) - ey * (fx - a.0)) / (ex * ex + ey * ey).sqrt();
                    cover = cover.min((inside + 0.5).clamp(0.0, 1.0));
                }
                self.blend(x, y, color, cover);
            }
        }
    }
}

struct Label {
    text: String,
    x: i32,
    y: i32,
    size: i32,
    bold: bool,
    color: Rgb,
}

const WHITE: Rgb = (241, 243, 242);
const GREY: Rgb = (165, 172, 169);
const PANEL: Rgb = (27, 30, 29);

/// Draws the shapes and returns the text to put on top.
fn draw(c: &mut Canvas, st: &PillState, open: bool, s: f64) -> Vec<Label> {
    let (w, h) = (c.w as f32, c.h as f32);
    let k = s as f32;
    if !open {
        // Slim bar: a soft light outline around a dark body; the body takes the accent colour while typing.
        let body = if st.live.typing && !st.live.paused {
            (st.accent, 1.0)
        } else {
            ((38, 42, 40), 0.82)
        };
        c.outlined((0.0, 0.0, w, h), w.min(h) / 2.0, 1.0, ((225, 230, 228), 0.55), body);
        return Vec::new();
    }
    c.outlined((0.0, 0.0, w, h), 18.0 * k, 1.0, ((255, 255, 255), 0.22), (PANEL, 0.97));

    // Progress towards today's goal.
    let (bl, br, bt) = (18.0 * k, w - 64.0 * k, 82.0 * k);
    c.rrect(bl, bt, br, bt + 4.0 * k, 2.0 * k, (255, 255, 255), 0.14);
    if st.live.goal > 0 && st.live.today_words > 0 {
        let share = (st.live.today_words as f32 / st.live.goal as f32).min(1.0);
        c.rrect(
            bl,
            bt,
            bl + ((br - bl) * share).max(4.0 * k),
            bt + 4.0 * k,
            2.0 * k,
            st.accent,
            1.0,
        );
    }

    // Two round buttons: pause or resume, and open the dashboard.
    let (centres, rad) = buttons(c.w, s);
    for (cx, cy) in centres {
        let (cx, cy, r) = (cx as f32, cy as f32, rad as f32);
        c.rrect(cx - r, cy - r, cx + r, cy + r, r, (255, 255, 255), 0.26);
        c.rrect(
            cx - r + 1.0,
            cy - r + 1.0,
            cx + r - 1.0,
            cy + r - 1.0,
            r - 1.0,
            (52, 57, 55),
            1.0,
        );
    }
    let (cx, cy) = (centres[0].0 as f32, centres[0].1 as f32);
    if st.live.paused {
        c.triangle(
            [
                (cx - 4.0 * k, cy - 6.5 * k),
                (cx + 6.5 * k, cy),
                (cx - 4.0 * k, cy + 6.5 * k),
            ],
            WHITE,
        );
    } else {
        c.rrect(
            cx - 5.5 * k,
            cy - 6.0 * k,
            cx - 2.0 * k,
            cy + 6.0 * k,
            1.5 * k,
            WHITE,
            1.0,
        );
        c.rrect(
            cx + 2.0 * k,
            cy - 6.0 * k,
            cx + 5.5 * k,
            cy + 6.0 * k,
            1.5 * k,
            WHITE,
            1.0,
        );
    }
    let (cx, cy) = (centres[1].0 as f32, centres[1].1 as f32);
    for (i, top) in [1.0f32, -6.5, -2.0].iter().enumerate() {
        let x = cx - 7.5 * k + 5.5 * k * i as f32;
        c.rrect(x, cy + top * k, x + 3.5 * k, cy + 6.5 * k, 1.5 * k, WHITE, 1.0);
    }

    let px = |v: f64| (v * s).round() as i32;
    if !st.hint.is_empty() {
        // A slip was just typed: show the likely right word, nothing else.
        let size = match st.hint.chars().count() {
            0..=9 => 28.0,
            10..=13 => 21.0,
            _ => 15.0,
        };
        return vec![
            Label {
                text: st.hint.clone(),
                x: px(18.0),
                y: px(12.0 + (28.0 - size) * 0.6),
                size: px(size),
                bold: true,
                color: WHITE,
            },
            Label {
                text: String::new(),
                x: 0,
                y: px(29.0),
                size: px(13.0),
                bold: false,
                color: GREY,
            },
            Label {
                text: "Did you mean this?".into(),
                x: px(18.0),
                y: px(55.0),
                size: px(13.0),
                bold: false,
                color: GREY,
            },
        ];
    }
    // While typing: the speed right now. Otherwise: the all-time average.
    let now = st.live.typing && st.live.wpm > 0;
    let number = if st.live.paused {
        "\u{2013}".to_string()
    } else if now {
        st.live.wpm.to_string()
    } else {
        st.live.avg.to_string()
    };
    let unit = if now || st.live.paused { "wpm" } else { "wpm avg" };
    let line = if st.live.paused {
        "Paused".to_string()
    } else {
        format!("{} words today", thousands(st.live.today_words))
    };
    vec![
        Label {
            text: number,
            x: px(18.0),
            y: px(10.0),
            size: px(32.0),
            bold: true,
            color: WHITE,
        },
        // Placed after the number once its width is known (x is an offset here).
        Label {
            text: unit.into(),
            x: px(6.0),
            y: px(29.0),
            size: px(13.0),
            bold: false,
            color: GREY,
        },
        Label {
            text: line,
            x: px(18.0),
            y: px(55.0),
            size: px(13.0),
            bold: false,
            color: GREY,
        },
    ]
}

/// A bitmap Windows can draw into and show with per-pixel transparency.
unsafe fn dib(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    w: i32,
    h: i32,
) -> (windows_sys::Win32::Graphics::Gdi::HBITMAP, *mut u32) {
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h; // top row first
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut bits: *mut core::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    (bmp, bits as *mut u32)
}

/// The whole pill, shapes and text, as a picture of `w` by `h` pixels.
unsafe fn render(st: &PillState, open: bool, s: f64, w: i32, h: i32) -> Canvas {
    let mut canvas = Canvas::new(w, h);
    let labels = draw(&mut canvas, st, open, s);
    if labels.is_empty() {
        return canvas;
    }
    // Text: Windows draws it white on black at four times the size, where
    // letter shapes and spacing come out true; each pixel of the pill then
    // takes the average of its 16 samples as the share of the label's colour.
    const SS: i32 = 4;
    let (bw, bh) = (w * SS, h * SS);
    let mem = CreateCompatibleDC(null_mut());
    let (bmp, bits) = dib(mem, bw, bh);
    if !bmp.is_null() && !bits.is_null() {
        let old = SelectObject(mem, bmp);
        let pixels = std::slice::from_raw_parts_mut(bits, (bw * bh) as usize);
        pixels.fill(0);
        SetBkMode(mem, TRANSPARENT as _);
        SetTextColor(mem, 0x00FF_FFFF);
        let mut placed: Vec<(RECT, Rgb)> = Vec::new();
        let mut number_right = 0;
        for (i, l) in labels.iter().enumerate() {
            let face = wide(if l.bold { "Segoe UI Semibold" } else { "Segoe UI" });
            let font = CreateFontW(
                -l.size * SS,
                0,
                0,
                0,
                if l.bold { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                face.as_ptr(),
            );
            let old_font = SelectObject(mem, font);
            let x = if i == 1 { number_right + l.x * SS } else { l.x * SS };
            let mut r = RECT {
                left: x,
                top: l.y * SS,
                right: x,
                bottom: l.y * SS,
            };
            let t = wide(&l.text);
            let flags = DT_LEFT | DT_SINGLELINE | DT_NOPREFIX;
            DrawTextW(mem, t.as_ptr(), -1, &mut r, flags | DT_CALCRECT);
            DrawTextW(mem, t.as_ptr(), -1, &mut r, flags);
            if i == 0 {
                number_right = r.right;
            }
            placed.push((r, l.color));
            SelectObject(mem, old_font);
            DeleteObject(font);
        }
        GdiFlush();
        for (r, color) in placed {
            for y in (r.top / SS).max(0)..((r.bottom + SS - 1) / SS).min(h) {
                for x in (r.left / SS).max(0)..((r.right + SS - 1) / SS).min(w) {
                    let mut sum = 0u32;
                    for sy in 0..SS {
                        let row = ((y * SS + sy) * bw + x * SS) as usize;
                        sum += pixels[row..row + SS as usize].iter().map(|p| p & 0xFF).sum::<u32>();
                    }
                    // Light text on dark looks thin at its true share, so lift it slightly.
                    let cover = (sum as f32 / (255 * SS * SS) as f32).powf(0.8);
                    canvas.blend(x, y, color, cover);
                }
            }
        }
        SelectObject(mem, old);
        DeleteObject(bmp);
    }
    DeleteDC(mem);
    canvas
}

/// Moves, sizes and redraws the pill for its current state.
unsafe fn layout(hwnd: HWND) {
    let st = state();
    let open = OPEN.load(SeqCst) || !st.hint.is_empty();
    let mon = target_monitor(hwnd, &st);
    let s = monitor_scale(mon, hwnd);
    SCALE.store((s * 1000.0).round() as u32, SeqCst);
    let (x, y, w, h) = pill_geometry(&st.edge, st.pos, open, work_area(mon, s));
    let (x, y, w, h) = (
        (x * s).round() as i32,
        (y * s).round() as i32,
        (w * s).round() as i32,
        (h * s).round() as i32,
    );
    let canvas = render(&st, open, s, w, h);

    let screen = GetDC(null_mut());
    let mem = CreateCompatibleDC(screen);
    let (bmp, bits) = dib(mem, w, h);
    if !bmp.is_null() && !bits.is_null() {
        let old = SelectObject(mem, bmp);
        std::slice::from_raw_parts_mut(bits, (w * h) as usize).copy_from_slice(&canvas.px);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let (pos, size, origin) = (POINT { x, y }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        UpdateLayeredWindow(hwnd, screen, &pos, &size, mem, &origin, 0, &blend, ULW_ALPHA);
        SelectObject(mem, old);
        DeleteObject(bmp);
    }
    DeleteDC(mem);
    ReleaseDC(null_mut(), screen);

    let show = if st.visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | show,
    );
}

/// The drag ended: dock to the nearest edge and report the new spot.
unsafe fn drop_pill(hwnd: HWND) {
    let mut r: RECT = zeroed();
    GetWindowRect(hwnd, &mut r);
    // The screen the pill was dropped on, and that screen's own scale.
    let centre = POINT {
        x: (r.left + r.right) / 2,
        y: (r.top + r.bottom) / 2,
    };
    let mon = MonitorFromPoint(centre, MONITOR_DEFAULTTONEAREST);
    let s = monitor_scale(mon, hwnd);
    let (cx, cy) = (centre.x as f64 / s, centre.y as f64 / s);
    let (edge, pos) = nearest_edge(cx, cy, work_area(mon, s));
    let rc = monitor_info(mon).rcMonitor;
    let screen = Some((rc.left, rc.top));
    {
        let mut st = STATE.get().unwrap().lock().unwrap();
        st.edge = edge.to_string();
        st.pos = pos;
        st.screen = screen;
    }
    OPEN.store(false, SeqCst);
    TRACKING.store(false, SeqCst);
    layout(hwnd);
    if let Some(f) = ON_ACTION.get() {
        f(PillAction::Moved(edge.to_string(), pos, screen));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => 3, // never take keyboard focus
        WM_OPEN_DASHBOARD => {
            if let Some(f) = ON_ACTION.get() {
                f(PillAction::OpenDashboard);
            }
            0
        }
        // The screen changed (resolution, scale, a screen added or removed, the taskbar moved).
        WM_REFRESH | WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            if !DRAGGING.load(SeqCst) {
                layout(hwnd);
            }
            0
        }
        WM_MOUSEMOVE => {
            if DRAGGING.load(SeqCst) {
                let mut p: POINT = zeroed();
                GetCursorPos(&mut p);
                let (x, y) = (p.x - GRAB_X.load(SeqCst), p.y - GRAB_Y.load(SeqCst));
                SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                return 0;
            }
            KillTimer(hwnd, CLOSE_TIMER);
            if !TRACKING.swap(true, SeqCst) {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
            }
            if !OPEN.swap(true, SeqCst) {
                layout(hwnd);
            }
            0
        }
        WM_MOUSELEAVE => {
            TRACKING.store(false, SeqCst);
            // Wait a moment so a brief slip off the edge does not close it.
            SetTimer(hwnd, CLOSE_TIMER, 350, None);
            0
        }
        WM_TIMER => {
            KillTimer(hwnd, CLOSE_TIMER);
            if !DRAGGING.load(SeqCst) && !cursor_inside(hwnd) {
                OPEN.store(false, SeqCst);
                layout(hwnd);
            }
            0
        }
        WM_LBUTTONDOWN => {
            if !OPEN.load(SeqCst) {
                return 0;
            }
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut rc: RECT = zeroed();
            GetClientRect(hwnd, &mut rc);
            let (centres, rad) = buttons(rc.right, SCALE.load(SeqCst) as f64 / 1000.0);
            let hit = centres
                .iter()
                .position(|(cx, cy)| (x - cx).pow(2) + (y - cy).pow(2) <= (rad + 3).pow(2));
            match (hit, ON_ACTION.get()) {
                (Some(0), Some(f)) => f(PillAction::TogglePause),
                (Some(_), Some(f)) => f(PillAction::OpenDashboard),
                _ => {
                    // Anywhere else: pick the pill up.
                    GRAB_X.store(x, SeqCst);
                    GRAB_Y.store(y, SeqCst);
                    DRAGGING.store(true, SeqCst);
                    SetCapture(hwnd);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if DRAGGING.swap(false, SeqCst) {
                ReleaseCapture();
                drop_pill(hwnd);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracker::Live;

    /// Writes each pill state as a transparent picture (raw RGBA, straight alpha), for looking at.
    /// Run with: TYPETRACE_PILL_DUMP=<folder> [TYPETRACE_PILL_SCALE=2] cargo test --lib dump_pill -- --ignored
    #[test]
    #[ignore]
    fn dump_pill() {
        let Ok(dir) = std::env::var("TYPETRACE_PILL_DUMP") else {
            return;
        };
        let s: f64 = std::env::var("TYPETRACE_PILL_SCALE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.25);
        let px = |v: f64| (v * s).round() as i32;
        for (name, open, paused, w, h) in [
            ("rest", false, false, px(8.0), px(60.0)),
            ("open", true, false, px(220.0), px(104.0)),
            ("paused", true, true, px(220.0), px(104.0)),
            ("idle", true, false, px(220.0), px(104.0)),
            ("hint", true, false, px(220.0), px(104.0)),
            ("hintlong", true, false, px(220.0), px(104.0)),
        ] {
            let st = PillState {
                live: Live {
                    wpm: 66,
                    avg: 58,
                    today_words: 1240,
                    typing: name != "idle",
                    paused,
                    goal: 2000,
                },
                accent: (31, 158, 143),
                edge: "left".into(),
                pos: 0.5,
                visible: true,
                screen: None,
                hint: match name {
                    "hint" => "because".into(),
                    "hintlong" => "internationally".into(),
                    _ => String::new(),
                },
            };
            let c = unsafe { render(&st, open, s, w, h) };
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for p in &c.px {
                let a = (p >> 24) & 0xFF;
                for shift in [16, 8, 0] {
                    let v = (p >> shift) & 0xFF;
                    out.push(if a == 0 {
                        0
                    } else {
                        ((v * 255 + a / 2) / a).min(255) as u8
                    });
                }
                out.push(a as u8);
            }
            std::fs::write(format!("{dir}/{name}-{w}x{h}.rgba"), out).unwrap();
        }
    }
}
