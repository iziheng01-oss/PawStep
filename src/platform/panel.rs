use super::*;
use std::cell::Cell;
use tiny_skia::{FillRule, Paint, PathBuilder};
use windows::Win32::{
    Foundation::RECT,
    Graphics::Gdi::*,
    UI::{
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
        WindowsAndMessaging::*,
    },
};

#[path = "pages.rs"]
mod pages;

pub(super) const PANEL_W: i32 = 560;
pub(super) const PANEL_H: i32 = 480;
pub(super) const FOLLOW_RANGES: [(i32, i32); 3] = [(0, 100), (20, 200), (20, 300)];

const QUIT_W: i32 = 112;
const QUIT_H: i32 = 42;

pub(super) fn redraw() {
    let h = PANEL.get();
    if !h.is_invalid() {
        unsafe {
            let _ = InvalidateRect(h, None, false);
        }
    }
}

/// Tray left-click: if settings window is already open, close/hide it; otherwise open it.
pub(super) fn toggle(a: &WinApp) {
    close_quit_popup();
    let h = PANEL.get();
    if !h.is_invalid() {
        unsafe {
            let _ = DestroyWindow(h);
        }
    } else {
        open(a);
    }
}

fn close_quit_popup() {
    let q = QUIT_POPUP.get();
    if !q.is_invalid() {
        unsafe {
            let _ = DestroyWindow(q);
        }
    }
}

thread_local! {
    static PARK: Cell<Option<bool>> = const { Cell::new(None) };
    static PANEL: Cell<HWND> = Cell::new(HWND::default());
    static QUIT_POPUP: Cell<HWND> = Cell::new(HWND::default());
    static QUIT_HOVER: Cell<bool> = const { Cell::new(false) };
    static DRAG: Cell<i32> = const { Cell::new(0) };
    static SAVE: Cell<bool> = const { Cell::new(false) };
    static MOVE: Cell<Option<(i32, POINT, RECT)>> = const { Cell::new(None) };
}

fn file() -> Option<std::path::PathBuf> {
    AppConfig::config_path().map(|p| p.with_file_name("panel.ini"))
}

unsafe fn bounds(h: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = GetWindowRect(h, &mut r);
    r
}

fn zoom(r: RECT) -> f32 {
    query_dpi_scale_at((r.left + r.right) / 2, (r.top + r.bottom) / 2)
}

fn px(n: i32, z: f32) -> i32 {
    (n as f32 * z).round() as i32
}

unsafe fn remember(h: HWND) {
    let r = bounds(h);
    let z = zoom(r);
    if let Some(path) = file() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(
            path,
            format!(
                "{} {} {} {}",
                r.left,
                r.top,
                px(r.right - r.left, 1. / z),
                px(r.bottom - r.top, 1. / z)
            ),
        );
    }
}

unsafe fn fit(x: i32, y: i32, w: i32, ht: i32) -> RECT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let z = query_dpi_scale_at(x, y);
    let _ = GetMonitorInfoW(
        MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
        &mut info,
    );
    let r = info.rcWork;
    let width = px(w.clamp(480, 740), z).min((r.right - r.left - 8).max(1));
    let height = px(ht.clamp(420, 660), z).min((r.bottom - r.top - 8).max(1));
    let left = x.min(r.right - width - 4).max(r.left + 4);
    let top = y.min(r.bottom - height - 4).max(r.top + 4);
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

unsafe fn position(h: HWND, r: RECT) {
    let _ = SetWindowPos(
        h,
        HWND::default(),
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        SWP_NOACTIVATE | SWP_NOZORDER,
    );
}

unsafe extern "system" fn quit_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_DESTROY => {
            QUIT_POPUP.set(HWND::default());
            QUIT_HOVER.set(false);
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            let _ = DestroyWindow(h);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (w.0 & 0xFFFF) == WA_INACTIVE as usize {
                let _ = DestroyWindow(h);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if w.0 == 27 {
                let _ = DestroyWindow(h);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !QUIT_HOVER.replace(true) {
                let _ = InvalidateRect(h, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            SHOULD_QUIT.store(true, Ordering::SeqCst);
            let _ = DestroyWindow(h);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            let width = l.0 as u16 as i32;
            let ht = (l.0 >> 16) as u16 as i32;
            if width > 0 && ht > 0 {
                let d = px(12, zoom(bounds(h)));
                let _ = SetWindowRgn(h, CreateRoundRectRgn(0, 0, width + 1, ht + 1, d, d), true);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let screen = BeginPaint(h, &mut ps);
            let r = bounds(h);
            let width = (r.right - r.left).max(1);
            let height = (r.bottom - r.top).max(1);
            let z = zoom(r);
            if let Ok(mut buf) = LayeredBuffer::new(width as u32, height as u32) {
                buf.pixmap.fill(Color::from_rgba8(24, 24, 24, 255));
                let bg = if QUIT_HOVER.get() { 48 } else { 32 };
                shape(
                    &mut buf.pixmap,
                    4. * z,
                    4. * z,
                    width as f32 - 8. * z,
                    height as f32 - 8. * z,
                    6. * z,
                    bg,
                );
                buf.blit_pixmap_to_dib();
                SetBkMode(buf.hdc, TRANSPARENT);
                let font = CreateFontW(
                    -px(14, z),
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    4,
                    0,
                    windows::core::w!("Microsoft YaHei UI"),
                );
                let old = SelectObject(buf.hdc, font);
                SetTextColor(buf.hdc, COLORREF(0xF2F2F2));
                let mut pos = RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                };
                DrawTextW(
                    buf.hdc,
                    &mut "退出程序".encode_utf16().collect::<Vec<_>>(),
                    &mut pos,
                    DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
                );
                SelectObject(buf.hdc, old);
                let _ = DeleteObject(font);
                let _ = BitBlt(screen, 0, 0, width, height, buf.hdc, 0, 0, SRCCOPY);
            }
            let _ = EndPaint(h, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

/// Tray right-click: opens a minimal dark rounded popup with only `退出程序`.
pub(super) fn open_quit_popup() {
    unsafe {
        close_quit_popup();
        let class = windows::core::w!("PawStepTrayQuitPopup");
        let instance = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpszClassName: class,
            lpfnWndProc: Some(quit_proc),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let z = query_dpi_scale_at(p.x, p.y);
        let w = px(QUIT_W, z);
        let ht = px(QUIT_H, z);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut info);
        let rc = info.rcWork;
        let left = (p.x - w / 2).clamp(rc.left + 4, (rc.right - w - 4).max(rc.left + 4));
        let top = (p.y - ht - px(8, z)).clamp(rc.top + 4, (rc.bottom - ht - 4).max(rc.top + 4));
        if let Ok(h) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class,
            windows::core::w!("PawStep"),
            WS_POPUP,
            left,
            top,
            w,
            ht,
            None,
            None,
            instance,
            None,
        ) {
            QUIT_POPUP.set(h);
            QUIT_HOVER.set(false);
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_KILLFOCUS => {
            pages::cancel();
            redraw();
            DefWindowProcW(h, m, w, l)
        }
        WM_DESTROY => {
            pages::cancel();
            remember(h);
            PANEL.set(HWND::default());
            MOVE.set(None);
            DRAG.set(0);
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if DRAG.replace(0) != 0 {
                SAVE.set(true);
            }
            if MOVE.take().is_some() {
                remember(h);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            let width = l.0 as u16 as i32;
            let ht = (l.0 >> 16) as u16 as i32;
            if width > 0 && ht > 0 {
                let d = px(18, zoom(bounds(h)));
                let _ = SetWindowRgn(h, CreateRoundRectRgn(0, 0, width + 1, ht + 1, d, d), true);
                let _ = InvalidateRect(h, None, false);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if l.0 != 0 {
                let r = *(l.0 as *const RECT);
                position(h, r);
                if let Some((edge, _, _)) = MOVE.get() {
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    MOVE.set(Some((edge, p, r)));
                }
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            let r = bounds(h);
            let z = zoom(r);
            position(
                h,
                fit(
                    r.left,
                    r.top,
                    px(r.right - r.left, 1. / z),
                    px(r.bottom - r.top, 1. / z),
                ),
            );
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

pub(super) fn parking(x: f32, y: f32, scale: f32) -> Option<(f32, f32)> {
    let h = PANEL.get();
    if h.is_invalid() {
        return None;
    }
    let r = unsafe { bounds(h) };
    if MOVE.get().is_none()
        && DRAG.get() == 0
        && (x < r.left as f32 || x >= r.right as f32 || y < r.top as f32 || y >= r.bottom as f32)
    {
        PARK.set(None);
        return None;
    }
    let cy = (r.top + r.bottom) as f32 / 2.;
    let (l, _, right, _) = query_monitor_rect_at((r.left + r.right) / 2, cy as i32);
    let left = PARK
        .get()
        .unwrap_or(r.left as f32 - l > right - r.right as f32);
    PARK.set(Some(left));
    let margin = 100. * scale;
    Some((
        if left {
            r.left as f32 - margin
        } else {
            r.right as f32 + margin
        },
        cy,
    ))
}

pub(super) fn open(app: &WinApp) {
    unsafe {
        let old = PANEL.get();
        if !old.is_invalid() {
            let _ = SetForegroundWindow(old);
            return;
        }
        let class = windows::core::w!("CatCursorPreferences");
        let instance = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        RegisterClassW(&WNDCLASSW {
            style: CS_DBLCLKS,
            hInstance: instance,
            hIcon: app.tray_icon,
            lpszClassName: class,
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let saved = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .unwrap_or_default();
        let v: Vec<i32> = saved
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        let z = query_dpi_scale_at(p.x, p.y);
        let r = match v.as_slice() {
            [x, y, w, t] if *w >= 460 && *t >= 400 => fit(*x, *y, *w, *t),
            _ => fit(p.x - px(PANEL_W / 2, z), p.y - px(PANEL_H, z), PANEL_W, PANEL_H),
        };
        if let Ok(h) = CreateWindowExW(
            WS_EX_TOPMOST,
            class,
            windows::core::w!("PawStep 设置"),
            WS_POPUP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            instance,
            None,
        ) {
            // Sync taskbar & window icon with the original black-cat icon.
            let _ = SendMessageW(h, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(app.tray_icon.0 as isize));
            let _ = SendMessageW(h, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(app.tray_icon.0 as isize));
            PANEL.set(h);
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
            let _ = SetWindowPos(
                app.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }
}

fn shape(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, shade: u8) {
    let mut pen = Paint::default();
    pen.anti_alias = true;
    pen.set_color_rgba8(shade, shade, shade, 255);
    let r = r.min(w / 2.).min(h / 2.).max(0.);
    let b = y + h;
    let e = x + w;
    let k = r * 0.5522848;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(e - r, y);
    p.cubic_to(e - r + k, y, e, y + r - k, e, y + r);
    p.line_to(e, b - r);
    p.cubic_to(e, b - r + k, e - r + k, b, e - r, b);
    p.line_to(x + r, b);
    p.cubic_to(x + r - k, b, x, b - r + k, x, b - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    p.close();
    if let Some(path) = p.finish() {
        pm.fill_path(&path, &pen, FillRule::Winding, Transform::identity(), None);
    }
}

unsafe fn paint(h: HWND, a: &WinApp) {
    let mut ps = PAINTSTRUCT::default();
    let screen = BeginPaint(h, &mut ps);
    let r = bounds(h);
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    if let Ok(buf) = draw_page(width, height, a) {
        let _ = BitBlt(screen, 0, 0, width, height, buf.hdc, 0, 0, SRCCOPY);
    }
    let _ = EndPaint(h, &ps);
}

unsafe fn draw_page(width: i32, height: i32, a: &WinApp) -> Result<LayeredBuffer, String> {
    let mut buf = LayeredBuffer::new(width as u32, height as u32)?;
    let dc = buf.hdc;
    let sx = width as f32 / PANEL_W as f32;
    let sy = height as f32 / PANEL_H as f32;
    let z = sx.min(sy);

    buf.pixmap.fill(Color::from_rgba8(16, 16, 16, 255));
    shape(&mut buf.pixmap, 0., 0., 132. * sx, height as f32, 0., 21);
    shape(&mut buf.pixmap, 132. * sx, 0., (1. * sx).max(1.), height as f32, 0., 38);

    let mut labels = Vec::new();
    let mut text = |x: i32, y: i32, s: &str, c: u8, size: i32, weight: i32| {
        labels.push((x, y, s.to_owned(), c, size, weight))
    };

    // Original black-cat brand icon in sidebar header
    let mark = render_tray_icon(px(28, z).max(1) as u32);
    buf.pixmap.draw_pixmap(
        px(16, sx),
        px(16, sy),
        mark.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    text(52, 30, "PawStep", 245, 15, 600);

    let active_page = pages::PAGE.get();
    for (i, name) in pages::NAV_ITEMS.iter().enumerate() {
        let y = 72 + i as i32 * 44;
        if i == active_page {
            shape(&mut buf.pixmap, 12. * sx, y as f32 * sy, 108. * sx, 36. * sy, 8. * z, 245);
        } else if pages::HOVER_NAV.get() == i as i32 {
            shape(&mut buf.pixmap, 12. * sx, y as f32 * sy, 108. * sx, 36. * sy, 8. * z, 36);
        }
        text(
            26,
            y + 18,
            name,
            if i == active_page { 16 } else { 205 },
            14,
            if i == active_page { 600 } else { 500 },
        );
    }

    shape(&mut buf.pixmap, 12. * sx, 430. * sy, 108. * sx, 34. * sy, 8. * z, 34);
    text(36, 447, "退出程序", 205, 13, 500);

    text(152, 28, pages::NAV_ITEMS[active_page], 245, 17, 600);
    let status_txt = if a.paused {
        "已隐藏"
    } else if a.duty.off {
        a.duty.label()
    } else if a.config.work_mode == WorkMode::Pet {
        "自由桌宠"
    } else if a.config.lazy {
        "慵懒跟随"
    } else {
        "灵敏跟随"
    };
    text(244, 28, status_txt, 148, 13, 400);

    let mut close_path = PathBuilder::new();
    for sign in [-1., 1.] {
        close_path.move_to(532. * sx - 5.5 * z, 28. * sy - 5.5 * z * sign);
        close_path.line_to(532. * sx + 5.5 * z, 28. * sy + 5.5 * z * sign);
    }
    let mut close_paint = Paint::default();
    close_paint.set_color_rgba8(220, 220, 220, 255);
    buf.pixmap.stroke_path(
        &close_path.finish().unwrap(),
        &close_paint,
        &tiny_skia::Stroke {
            width: 1.7 * z,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );

    pages::draw_content(&mut buf.pixmap, a, sx, sy, &mut text);

    if active_page > 0 {
        shape(&mut buf.pixmap, 148. * sx, 430. * sy, 124. * sx, 34. * sy, 8. * z, 34);
        text(168, 447, "恢复本页默认", 200, 13, 500);
    } else {
        text(152, 447, "左键单击小猫互动 · 按住可纯移动位置", 132, 12, 400);
    }
    shape(&mut buf.pixmap, 456. * sx, 430. * sy, 88. * sx, 34. * sy, 8. * z, 245);
    text(485, 447, "关闭", 16, 14, 600);

    buf.blit_pixmap_to_dib();
    SetBkMode(dc, TRANSPARENT);
    for (x, y, s, c, size, weight) in labels {
        let font = CreateFontW(
            -px(size, z),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            4,
            0,
            windows::core::w!("Microsoft YaHei UI"),
        );
        let old = SelectObject(dc, font);
        SetTextColor(dc, COLORREF(c as u32 * 0x010101));
        let mut pos = RECT {
            left: px(x, sx),
            right: width,
            top: px(y - 14, sy),
            bottom: px(y + 14, sy),
        };
        DrawTextW(
            dc,
            &mut s.encode_utf16().collect::<Vec<_>>(),
            &mut pos,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(font);
    }
    Ok(buf)
}

fn resize(mut r: RECT, edges: i32, dx: i32, dy: i32, z: f32) -> RECT {
    if edges == 0 {
        r.left += dx;
        r.right += dx;
        r.top += dy;
        r.bottom += dy;
        return r;
    }
    if edges & 1 != 0 {
        r.left = (r.left + dx).clamp(r.right - px(740, z), r.right - px(480, z));
    }
    if edges & 2 != 0 {
        r.right = (r.right + dx).clamp(r.left + px(480, z), r.left + px(740, z));
    }
    if edges & 4 != 0 {
        r.top = (r.top + dy).clamp(r.bottom - px(660, z), r.bottom - px(420, z));
    }
    if edges & 8 != 0 {
        r.bottom = (r.bottom + dy).clamp(r.top + px(420, z), r.top + px(660, z));
    }
    r
}

pub(super) fn message(m: &MSG, a: &mut WinApp) -> bool {
    unsafe {
        if SAVE.replace(false) {
            a.config.save();
        }
        let h = PANEL.get();
        if !h.is_invalid() && m.message == WM_HOTKEY && m.hwnd == a.hwnd && pages::registered(m, a) {
            return true;
        }
        if h.is_invalid() || m.hwnd != h {
            return false;
        }
        if pages::key(m, a) {
            return true;
        }
        if m.message == WM_PAINT {
            paint(h, a);
            return true;
        }
        if !matches!(
            m.message,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_MOUSEMOVE | WM_KEYDOWN
        ) {
            return false;
        }
        if m.message == WM_KEYDOWN && m.wParam.0 == 27 {
            let _ = DestroyWindow(h);
            return true;
        }
        let r = bounds(h);
        let w = (r.right - r.left).max(1);
        let ht = (r.bottom - r.top).max(1);
        let mx = m.lParam.0 as i16 as i32;
        let my = (m.lParam.0 >> 16) as i16 as i32;
        let x = px(mx, PANEL_W as f32 / w as f32);
        let y = px(my, PANEL_H as f32 / ht as f32);
        let p = POINT {
            x: r.left + mx,
            y: r.top + my,
        };

        if let Some((edge, origin, start)) = MOVE.get() {
            if matches!(m.message, WM_MOUSEMOVE | WM_LBUTTONUP) {
                let next = resize(start, edge, p.x - origin.x, p.y - origin.y, zoom(start));
                if m.message == WM_LBUTTONUP {
                    MOVE.set(None);
                    let _ = ReleaseCapture();
                    let z = zoom(next);
                    position(
                        h,
                        fit(
                            next.left,
                            next.top,
                            px(next.right - next.left, 1. / z),
                            px(next.bottom - next.top, 1. / z),
                        ),
                    );
                    remember(h);
                } else {
                    position(h, next);
                }
                return true;
            }
        }

        let edge = (if mx < 6 {
            1
        } else if mx >= w - 6 {
            2
        } else {
            0
        }) | (if my < 6 {
            4
        } else if my >= ht - 6 {
            8
        } else {
            0
        });
        if m.message == WM_MOUSEMOVE && DRAG.get() == 0 && edge != 0 {
            let id = match edge {
                1 | 2 => IDC_SIZEWE,
                4 | 8 => IDC_SIZENS,
                5 | 10 => IDC_SIZENWSE,
                _ => IDC_SIZENESW,
            };
            let _ = SetCursor(LoadCursorW(None, id).unwrap_or_default());
            return true;
        }

        if m.message == WM_MOUSEMOVE && DRAG.get() == 0 {
            let nav_hit = if (12..=120).contains(&x) && (72..=332).contains(&y) {
                let idx = (y - 72) / 44;
                if (y - 72) % 44 <= 36 && idx < pages::NAV_ITEMS.len() as i32 {
                    idx
                } else {
                    -1
                }
            } else {
                -1
            };
            if pages::HOVER_NAV.replace(nav_hit) != nav_hit {
                redraw();
            }
        }

        let down = matches!(m.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK);

        if down && (((512..=552).contains(&x) && y <= 50) || ((454..=546).contains(&x) && (428..=466).contains(&y))) {
            let _ = DestroyWindow(h);
            return true;
        }

        if down && pages::PAGE.get() > 0 && (146..=274).contains(&x) && (428..=466).contains(&y) {
            pages::reset_current_page(a);
            redraw();
            return true;
        }

        if down && (12..=120).contains(&x) && (428..=466).contains(&y) {
            a.handle_menu_command(CMD_QUIT);
            return true;
        }

        if down && (12..=120).contains(&x) && (72..=332).contains(&y) {
            let idx = (y - 72) / 44;
            if (y - 72) % 44 <= 36 && idx < pages::NAV_ITEMS.len() as i32 {
                pages::select(idx as usize);
                return true;
            }
        }

        if m.message == WM_LBUTTONDBLCLK && y < 54 && x < 512 {
            position(h, fit(r.left, r.top, PANEL_W, PANEL_H));
            remember(h);
            return true;
        }

        if m.message == WM_LBUTTONDOWN && (edge != 0 || (y < 54 && x < 512)) {
            MOVE.set(Some((edge, p, r)));
            let _ = SetCapture(h);
            return true;
        }

        pages::input(h, m, a, x, y)
    }
}

#[test]
fn limits() {
    let r = RECT {
        left: 10,
        top: 10,
        right: 570,
        bottom: 490,
    };
    assert_eq!(resize(r, 10, 999, 999, 1.).bottom, 670);
    assert_eq!(resize(r, 10, 999, 999, 1.).right, 750);
    assert_eq!(resize(r, 0, 20, -20, 1.).top, -10);
}

#[test]
fn render_panel_pages_without_desktop_hooks() {
    unsafe {
        let mut app = WinApp::new(HWND::default(), HWND::default(), AppConfig::default()).unwrap();
        app.duty.keys = duty::DEFAULT_KEYS;
        app.duty.key_on = [true; 3];
        app.duty.bound = [true; 3];
        app.duty.off = false;
        app.config.volume = 75;
        for mode in [WorkMode::Follow, WorkMode::Pet] {
            app.config.work_mode = mode;
            for page in 0..pages::NAV_ITEMS.len() {
                pages::PAGE.set(page);
                let mut buf = draw_page(PANEL_W, PANEL_H, &app).unwrap();
                let _ = GdiFlush();
                let raw = std::slice::from_raw_parts(buf.bits, (PANEL_W * PANEL_H * 4) as usize);
                for (dest, src) in buf
                    .pixmap
                    .data_mut()
                    .chunks_exact_mut(4)
                    .zip(raw.chunks_exact(4))
                {
                    dest.copy_from_slice(&[src[2], src[1], src[0], 255]);
                }
                assert!(
                    buf.pixmap.pixels().iter().filter(|p| p.red() > 180).count() > 1500,
                    "panel page {page} in mode {mode:?} rendered too few bright pixels"
                );
                if mode == WorkMode::Pet {
                    if let Some(out) = std::env::var_os("PAWSTEP_PREVIEW_DIR") {
                        buf.pixmap
                            .save_png(std::path::PathBuf::from(out).join(format!("panel-{page}.png")))
                            .unwrap();
                    }
                }
            }
        }
    }
}
