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
pub(super) fn redraw() {
    let h = PANEL.get();
    if !h.is_invalid() {
        unsafe {
            let _ = InvalidateRect(h, None, false);
        }
    }
}
pub(super) fn control(a: &WinApp) {
    pages::select(0);
    open(a);
}
thread_local! {
 static PARK:Cell<Option<bool>>=const{Cell::new(None)};
 static PANEL:Cell<HWND>=Cell::new(HWND::default());
 static DRAG:Cell<i32>=const{Cell::new(0)};
 static SAVE:Cell<bool>=const{Cell::new(false)};
 static MOVE:Cell<Option<(i32,POINT,RECT)>>=const{Cell::new(None)};
 static WHEEL:Cell<(i32,i32)>=const{Cell::new((0,0))};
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
    let width = px(w.clamp(260, 480), z).min((r.right - r.left - 8).max(1));
    let height = px(ht.clamp(400, 740), z).min((r.bottom - r.top - 8).max(1));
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
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_KILLFOCUS => {
            pages::cancel();
            redraw();
            DefWindowProcW(h,m,w,l)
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
            [x, y, w, t] => fit(*x, *y, *w, *t),
            _ => fit(p.x - px(280, z), p.y - px(466, z), 300, 460),
        };
        if let Ok(h) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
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
    let r = r.min(w / 2.).min(h / 2.);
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
    if let Ok(buf) = draw_page(width,height,a) {
        let _ = BitBlt(screen, 0, 0, width, height, buf.hdc, 0, 0, SRCCOPY);
    }
    let _ = EndPaint(h, &ps);
}

unsafe fn draw_page(width:i32,height:i32,a:&WinApp)->Result<LayeredBuffer,String> {
        let mut buf=LayeredBuffer::new(width as u32, height as u32)?;
        let dc = buf.hdc;
        let sx = width as f32 / 360.;
        let sy = height as f32 / 558.;
        let z = sx.min(sy);
        let (bg, card, fg, muted, line, accent) = (15u8, 29u8, 247u8, 181u8, 87u8, 255u8);
        buf.pixmap.fill(Color::from_rgba8(bg, bg, bg, 255));
        let mut rect = |x: i32, y: i32, w: i32, ht: i32, d: i32, c: u8| {
            shape(
                &mut buf.pixmap,
                x as f32 * sx,
                y as f32 * sy,
                w as f32 * sx,
                ht as f32 * sy,
                d as f32 * z / 2.,
                c,
            );
        };
        let mut labels = Vec::new();
        let mut text = |x: i32, y: i32, s: &str, c: u8, size: i32, weight: i32| {
            labels.push((x, y, s.to_owned(), c, size, weight))
        };
        let page = pages::PAGE.get();
        for (i, name) in ["控制", "外观", "行为", "休息", "设置"].iter().enumerate() {
            let x = 46 + 52 * i as i32;
            if i == page {
                rect(x, 10, 50, 34, 16, 48);
            }
            text(
                x + 10,
                27,
                name,
                if i == page { fg } else { muted },
                15,
                600,
            );
        }
        if page == 0 || page >= 3 {
            pages::draw(&mut buf.pixmap, a, sx, sy, &mut text);
        } else {
            rect(12, 54, 336, 256, 18, card);
            rect(12, 320, 336, 184, 18, card);
            let behavior = page == 2;
            let c = &a.config;
            let is_pet = c.work_mode == WorkMode::Pet;
            rect(251, 514, 96, 33, 14, accent);
            text(
                24,
                531,
                if behavior {
                    if is_pet {
                        "恢复桌宠默认值"
                    } else {
                        "恢复跟随默认值"
                    }
                } else {
                    "恢复外观默认值"
                },
                muted,
                14,
                400,
            );
            text(282, 530, "完成", bg, 16, 600);
            if behavior && is_pet {
                text(26, 84, "性格", muted, 14, 400);
                for (x, l, on) in [(108, "活泼", c.pet_lively), (222, "慵懒", !c.pet_lively)] {
                    shape(
                        &mut buf.pixmap,
                        x as f32 * sx - 8. * z,
                        84. * sy - 8. * z,
                        16. * z,
                        16. * z,
                        8. * z,
                        if on { accent } else { muted },
                    );
                    let d = if on { 3.5 } else { 6.5 } * z;
                    shape(
                        &mut buf.pixmap,
                        x as f32 * sx - d,
                        84. * sy - d,
                        2. * d,
                        2. * d,
                        d,
                        card,
                    );
                    text(x + 16, 84, l, fg, 15, 500);
                }
                for (i, (name, val)) in [
                    ("活跃度", c.pet_activity as i32),
                    ("好奇心", c.pet_curiosity as i32),
                    ("贪睡度", c.pet_sleepy as i32),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 124 + i as i32 * 63;
                    let t = val.clamp(0, 100) as f32 / 100.;
                    text(26, y, name, fg, 15, 500);
                    text(285, y, &format!("{val}%"), fg, 14, 600);
                    let cy = (y + 26) as f32 * sy;
                    shape(
                        &mut buf.pixmap,
                        32. * sx,
                        cy - 2. * z,
                        296. * sx,
                        4. * z,
                        2. * z,
                        line,
                    );
                    if t > 0. {
                        shape(
                            &mut buf.pixmap,
                            32. * sx,
                            cy - 2. * z,
                            296. * sx * t,
                            4. * z,
                            2. * z,
                            fg,
                        );
                    }
                    shape(
                        &mut buf.pixmap,
                        (32. + 296. * t) * sx - 8. * z,
                        cy - 8. * z,
                        16. * z,
                        16. * z,
                        8. * z,
                        accent,
                    );
                }
                for (y, l, on) in [
                    (350, "主动互动（观察与轻拍）", c.pet_social),
                    (404, "智能避让工作区", c.pet_avoid),
                ] {
                    text(26, y, l, fg, 15, 500);
                    let cy = y as f32 * sy;
                    shape(
                        &mut buf.pixmap,
                        313. * sx - 19.5 * z,
                        cy - 10.5 * z,
                        39. * z,
                        21. * z,
                        10.5 * z,
                        if on { accent } else { line },
                    );
                    shape(
                        &mut buf.pixmap,
                        313. * sx + if on { 1.5 } else { -16.5 } * z,
                        cy - 7.5 * z,
                        15. * z,
                        15. * z,
                        7.5 * z,
                        if on { bg } else { fg },
                    );
                }
                text(26, 464, "交互等级", muted, 14, 400);
                for (idx, (level, label)) in [(2u8, "完整"), (1, "轻度"), (0, "穿透")].into_iter().enumerate() {
                    let bx = 112 + idx as i32 * 76;
                    let on = c.pet_interact == level;
                    if on {
                        shape(
                            &mut buf.pixmap,
                            bx as f32 * sx,
                            450. * sy,
                            66. * sx,
                            28. * sy,
                            7. * z,
                            240,
                        );
                    }
                    text(bx + 18, 464, label, if on { bg } else { fg }, 14, 500);
                }
            } else if behavior {
                text(26, 84, "模式", muted, 14, 400);
                for (x, l, on) in [(108, "灵敏", !c.lazy), (222, "慵懒", c.lazy)] {
                    shape(
                        &mut buf.pixmap,
                        x as f32 * sx - 8. * z,
                        84. * sy - 8. * z,
                        16. * z,
                        16. * z,
                        8. * z,
                        if on { accent } else { muted },
                    );
                    let d = if on { 3.5 } else { 6.5 } * z;
                    shape(
                        &mut buf.pixmap,
                        x as f32 * sx - d,
                        84. * sy - d,
                        2. * d,
                        2. * d,
                        d,
                        card,
                    );
                    text(x + 16, 84, l, fg, 15, 500);
                }
                if c.lazy {
                    for (i, (name, val)) in [
                        ("慵懒程度", c.patience),
                        ("追赶速度", c.speed),
                        ("活动半径", c.radius),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let y = 124 + i as i32 * 63;
                        let (lo, hi) = RANGES[i];
                        let t = (val - lo) as f32 / (hi - lo) as f32;
                        text(26, y, name, fg, 15, 500);
                        text(285, y, &format!("{val}%"), fg, 14, 600);
                        let cy = (y + 26) as f32 * sy;
                        shape(
                            &mut buf.pixmap,
                            32. * sx,
                            cy - 2. * z,
                            296. * sx,
                            4. * z,
                            2. * z,
                            line,
                        );
                        if t > 0. {
                            shape(
                                &mut buf.pixmap,
                                32. * sx,
                                cy - 2. * z,
                                296. * sx * t,
                                4. * z,
                                2. * z,
                                fg,
                            );
                        }
                        shape(
                            &mut buf.pixmap,
                            (32. + 296. * t) * sx - 8. * z,
                            cy - 8. * z,
                            16. * z,
                            16. * z,
                            8. * z,
                            accent,
                        );
                    }
                    for (y, l, desc, on) in [
                        (354, "自主小动作", "休息时偶尔张望、伸展", c.playful),
                        (440, "动态节能", "放慢休息动画，保持小球灵敏", c.economy),
                    ] {
                        text(26, y, l, fg, 16, 500);
                        text(26, y + 29, desc, muted, 13, 400);
                        let cy = (y + 10) as f32 * sy;
                        shape(
                            &mut buf.pixmap,
                            313. * sx - 19.5 * z,
                            cy - 10.5 * z,
                            39. * z,
                            21. * z,
                            10.5 * z,
                            if on { accent } else { line },
                        );
                        shape(
                            &mut buf.pixmap,
                            313. * sx + if on { 1.5 } else { -16.5 } * z,
                            cy - 7.5 * z,
                            15. * z,
                            15. * z,
                            7.5 * z,
                            if on { bg } else { fg },
                        );
                    }
                } else {
                    text(26, 153, "灵敏跟随", fg, 20, 600);
                    text(26, 199, "小猫紧跟指针，快速响应每次移动。", muted, 14, 400);
                    text(26, 368, "切换到慵懒模式后，可单独调节", fg, 15, 400);
                    text(26, 404, "反应时间、追赶速度和活动半径。", fg, 15, 400);
                }
            } else {
                for (i, l) in [
                    "点击波纹",
                    "互动音效",
                    "全屏自动隐藏",
                    "显示骨架",
                    "开机自启动",
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 340 + i as i32 * 36;
                    text(26, y, l, fg, 15, 400);
                }
                rect(251, 514, 96, 33, 14, accent);
                let mut pill = |x: f32, y: f32, w: f32, ht: f32, c: u8| {
                    shape(
                        &mut buf.pixmap,
                        x - w * z / 2.,
                        y - ht * z / 2.,
                        w * z,
                        ht * z,
                        ht * z / 2.,
                        c,
                    );
                };
                for (i, on) in [
                    c.click_ripple,
                    c.sound_enabled,
                    c.pause_in_fullscreen,
                    a.show_bones,
                    is_autostart_enabled(),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = (340 + i * 36) as f32 * sy;
                    let x = 313. * sx;
                    pill(x, y, 39., 21., if on { accent } else { line });
                    pill(
                        x + if on { 9. } else { -9. } * z,
                        y,
                        15.,
                        15.,
                        if on { bg } else { fg },
                    );
                }
                let mut radio = |x: i32, y: i32, label: &str, on: bool| {
                    pill(
                        (x + 8) as f32 * sx,
                        y as f32 * sy,
                        16.,
                        16.,
                        if on { accent } else { muted },
                    );
                    let d = if on { 7. } else { 13. };
                    pill((x + 8) as f32 * sx, y as f32 * sy, d, d, card);
                    text(x + 22, y, label, fg, 14, 400);
                };
                radio(100, 77, "黑猫", c.coat == CoatKind::Black);
                radio(212, 77, "橘猫", c.coat == CoatKind::Orange);
                if is_pet {
                    drop(radio);
                    text(26, 77, "毛色", muted, 14, 400);
                    text(26, 118, "指针", muted, 14, 400);
                    text(100, 118, "自由桌宠保留系统鼠标", muted, 14, 400);
                    let pct = (c.pet_scale * 100.).round() as i32;
                    text(26, 168, "猫咪大小（桌宠）", fg, 15, 500);
                    text(285, 168, &format!("{pct}%"), accent, 14, 600);
                    let t = (pct - 50).clamp(0, 150) as f32 / 150.;
                    let cy = 192. * sy;
                    pill(180. * sx, cy, 296. * sx / z, 4., line);
                    if t > 0. {
                        pill((32. + 148. * t) * sx, cy, 296. * t * sx / z, 4., accent);
                    }
                    pill((32. + 296. * t) * sx, cy, 16., 16., accent);
                } else {
                    for (i, (m, l)) in [
                        (CursorMode::ReplaceDot, "小球"),
                        (CursorMode::HideCursor, "纯小猫"),
                        (CursorMode::Follow, "跟随"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        radio(100 + i as i32 * 80, 111, l, c.cursor_mode == m);
                    }
                    for (i, l) in ["黑色白边", "白色黑边", "纯黑色", "纯白色"]
                        .iter()
                        .enumerate()
                    {
                        radio(
                            100 + (i % 2) as i32 * 112,
                            256 + (i / 2) as i32 * 30,
                            l,
                            c.dot_style == i as u8,
                        );
                    }
                    drop(radio);
                    for (y, l) in [(77, "毛色"), (111, "指针"), (256, "样式")] {
                        text(26, y, l, muted, 14, 400);
                    }
                    for (y, l, pct, min, max) in [
                        (143, "猫咪大小", (c.scale * 100.).round() as i32, 50, 200),
                        (198, "小球大小", (c.dot_scale * 30.).round() as i32, 10, 180),
                    ] {
                        text(26, y, l, fg, 15, 500);
                        text(285, y, &format!("{pct}%"), accent, 14, 600);
                        let t = (pct - min).clamp(0, max - min) as f32 / (max - min) as f32;
                        let cy = (y + 24) as f32 * sy;
                        pill(180. * sx, cy, 296. * sx / z, 4., line);
                        if t > 0. {
                            pill((32. + 148. * t) * sx, cy, 296. * t * sx / z, 4., accent);
                        }
                        pill((32. + 296. * t) * sx, cy, 16., 16., accent);
                    }
                }
            }
        }
        let mark = render_tray_icon(px(32,z).max(1) as u32);
        buf.pixmap.draw_pixmap(px(10,sx),px(11,sy),mark.as_ref(), &tiny_skia::PixmapPaint::default(),Transform::identity(),None);
        let mut path = PathBuilder::new();
        for sign in [-1., 1.] {
            path.move_to(328. * sx - 6. * z, 27. * sy - 6. * z * sign);
            path.line_to(328. * sx + 6. * z, 27. * sy + 6. * z * sign);
        }
        let mut paint = Paint::default();
        paint.set_color_rgba8(230, 230, 230, 255);
        buf.pixmap.stroke_path(
            &path.finish().unwrap(),
            &paint,
            &tiny_skia::Stroke {
                width: 1.7 * z,
                line_cap: tiny_skia::LineCap::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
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
        r.left = (r.left + dx).clamp(r.right - px(480, z), r.right - px(260, z));
    }
    if edges & 2 != 0 {
        r.right = (r.right + dx).clamp(r.left + px(260, z), r.left + px(480, z));
    }
    if edges & 4 != 0 {
        r.top = (r.top + dy).clamp(r.bottom - px(740, z), r.bottom - px(400, z));
    }
    if edges & 8 != 0 {
        r.bottom = (r.bottom + dy).clamp(r.top + px(400, z), r.top + px(740, z));
    }
    r
}
fn slider(min: i32, x: i32) -> i32 {
    let (count, step) = if min == 50 { (30, 5) } else { (170, 1) };
    min + step * (((x - 32).clamp(0, 296) * count + 148) / 296)
}
#[test]
fn limits() {
    let r = RECT {
        left: 10,
        top: 10,
        right: 310,
        bottom: 470,
    };
    assert_eq!(resize(r, 10, 999, 999, 1.).bottom, 750);
    assert_eq!(resize(r, 5, 999, 999, 1.).left, 50);
    assert_eq!(resize(r, 0, 20, -20, 1.).top, -10);
    assert_eq!((slider(10, 32), slider(10, 328)), (10, 180));
    assert_eq!((slider(50, 32), slider(50, 328)), (50, 200));
    for i in 10..=180 {
        assert!((32..=328).any(|x| slider(10, x) == i));
    }
}
const RANGES: [(i32, i32); 3] = [(0, 100), (20, 200), (20, 300)];
fn adjust(c: &mut AppConfig, i: usize, x: i32, delta: Option<i32>) {
    let (lo, hi) = RANGES[i];
    let v = match i {
        0 => &mut c.patience,
        1 => &mut c.speed,
        _ => &mut c.radius,
    };
    *v = if let Some(n) = delta {
        (*v + n).clamp(lo, hi)
    } else {
        lo + ((x - 32).clamp(0, 296) * (hi - lo) + 148) / 296
    };
}
fn adjust_pet(c: &mut AppConfig, i: usize, x: i32, delta: Option<i32>) {
    let v = match i {
        0 => &mut c.pet_activity,
        1 => &mut c.pet_curiosity,
        _ => &mut c.pet_sleepy,
    };
    *v = if let Some(n) = delta {
        (*v as i32 + n).clamp(0, 100) as u8
    } else {
        (((x - 32).clamp(0, 296) * 100 + 148) / 296).clamp(0, 100) as u8
    };
}
fn toggle_follow(a: &mut WinApp) {
    a.cancel_drag();
    if a.config.work_mode == WorkMode::Pet {
        a.config.pet_lively = !a.config.pet_lively;
        if a.config.pet_lively {
            a.config.pet_activity = 70;
            a.config.pet_curiosity = 50;
            a.config.pet_sleepy = 30;
        } else {
            a.config.pet_activity = 25;
            a.config.pet_curiosity = 30;
            a.config.pet_sleepy = 75;
        }
        a.config.save();
        redraw();
        return;
    }
    a.config.lazy = !a.config.lazy;
    a.controller.reset_gestures();
    if !a.duty.active() { a.chase.reset(a.controller.aim()); }
    a.config.save();
    redraw();
}

pub(super) fn message(m: &MSG, a: &mut WinApp) -> bool {
    unsafe {
        if SAVE.replace(false) {
            a.config.save();
        }
        let h = PANEL.get();
        if !h.is_invalid() && m.message == WM_HOTKEY && m.hwnd == a.hwnd && pages::registered(m,a) {
            return true;
        }
        if m.message == WM_HOTKEY && m.hwnd == a.hwnd {
            match m.wParam.0 {
                3 => { toggle_follow(a); return true; }
                4 => {
                    if h.is_invalid() { open(a); } else { let _ = DestroyWindow(h); }
                    return true;
                }
                _ => {}
            }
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
            WM_LBUTTONDOWN
                | WM_LBUTTONDBLCLK
                | WM_LBUTTONUP
                | WM_MOUSEMOVE
                | WM_MOUSEWHEEL
                | WM_KEYDOWN
        ) {
            return false;
        }
        let r = bounds(h);
        let w = (r.right - r.left).max(1);
        let ht = (r.bottom - r.top).max(1);
        let mut mx = m.lParam.0 as i16 as i32;
        let mut my = (m.lParam.0 >> 16) as i16 as i32;
        if m.message == WM_MOUSEWHEEL {
            mx -= r.left;
            my -= r.top;
        }
        let x = px(mx, 360. / w as f32);
        let y = px(my, 558. / ht as f32);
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
        if matches!(m.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK)
            && (46..=305).contains(&x)
            && (7..=46).contains(&y)
        {
            pages::select(((x - 46) / 52) as usize);
            WHEEL.set((0, 0));
            let _ = InvalidateRect(h, None, false);
            return true;
        }
        if m.message == WM_LBUTTONDBLCLK && y < 50 && x <= 305 {
            position(h, fit(r.left, r.top, 300, 460));
            remember(h);
            return true;
        }
        if m.message == WM_LBUTTONDOWN && (edge != 0 || (y < 50 && x <= 305)) {
            MOVE.set(Some((edge, p, r)));
            let _ = SetCapture(h);
            return true;
        }
        if matches!(pages::PAGE.get(), 0 | 3 | 4) {
            return pages::input(h, m, a, x, y);
        }
        if pages::PAGE.get() == 2 && m.message != WM_KEYDOWN {
            let is_pet = a.config.work_mode == WorkMode::Pet;
            let i = ((y - 105).clamp(0, 188) / 63) as usize;
            if m.message == WM_MOUSEWHEEL {
                if (is_pet || a.config.lazy) && (105..=295).contains(&y) {
                    let (prev, rem) = WHEEL.get();
                    let key = i as i32 + 10;
                    let n =
                        (if key == prev { rem } else { 0 }) + ((m.wParam.0 >> 16) as i16 as i32);
                    WHEEL.set((key, n % 120));
                    if n / 120 != 0 {
                        if is_pet {
                            adjust_pet(&mut a.config, i, x, Some(n / 120));
                        } else {
                            adjust(&mut a.config, i, x, Some(n / 120));
                        }
                        a.config.save();
                    }
                }
            } else if matches!(m.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
                match y {
                    0..=49 if x > 305 => {
                        let _ = DestroyWindow(h);
                        return true;
                    }
                    510..=552 if x >= 245 => {
                        let _ = DestroyWindow(h);
                        return true;
                    }
                    510..=552 if x < 145 => {
                        if is_pet {
                            a.config.reset_pet_defaults();
                        } else {
                            let c = &mut a.config;
                            c.lazy = true;
                            c.patience = 60;
                            c.speed = 100;
                            c.radius = 100;
                            c.playful = true;
                            c.economy = true;
                        }
                    }
                    60..=103 if x > 85 => {
                        if is_pet {
                            let want_lively = x < 200;
                            if a.config.pet_lively != want_lively {
                                toggle_follow(a);
                                return true;
                            }
                        } else if a.config.lazy != (x >= 200) {
                            toggle_follow(a);
                        }
                    }
                    105..=295 if is_pet || a.config.lazy => {
                        DRAG.set(101 + i as i32);
                        let _ = SetCapture(h);
                        if is_pet {
                            adjust_pet(&mut a.config, i, x, None);
                        } else {
                            adjust(&mut a.config, i, x, None);
                        }
                    }
                    322..=378 if is_pet => a.config.pet_social = !a.config.pet_social,
                    379..=434 if is_pet => a.config.pet_avoid = !a.config.pet_avoid,
                    435..=495 if is_pet && x >= 108 => {
                        let idx = ((x - 108) / 76).clamp(0, 2);
                        a.config.pet_interact = [2, 1, 0][idx as usize];
                        if a.config.pet_interact < 2 {
                            a.cancel_pet_interaction();
                        }
                    }
                    322..=407 if !is_pet && a.config.lazy => a.config.playful = !a.config.playful,
                    408..=502 if !is_pet && a.config.lazy => a.config.economy = !a.config.economy,
                    _ => return true,
                }
                if DRAG.get() == 0 {
                    a.config.save();
                }
            } else if DRAG.get() >= 101 && matches!(m.message, WM_MOUSEMOVE | WM_LBUTTONUP) {
                if is_pet {
                    adjust_pet(&mut a.config, (DRAG.get() - 101) as usize, x, None);
                } else {
                    adjust(&mut a.config, (DRAG.get() - 101) as usize, x, None);
                }
                if m.message == WM_LBUTTONUP {
                    DRAG.set(0);
                    let _ = ReleaseCapture();
                    a.config.save();
                }
            } else {
                return false;
            }
            let _ = InvalidateRect(h, None, false);
            return true;
        }
        if m.message == WM_MOUSEWHEEL {
            let is_pet = a.config.work_mode == WorkMode::Pet;
            if x < 0 || x > 360 || !(129..=237).contains(&y) {
                return false;
            }
            let cat = is_pet || y < 184;
            let (prev, rem) = WHEEL.get();
            let key = if cat { 1 } else { 2 };
            let val = if key == prev { rem } else { 0 } + ((m.wParam.0 >> 16) as i16 as i32);
            WHEEL.set((key, val % 120));
            let step = val / 120;
            if step == 0 {
                return true;
            }
            if cat {
                let s = a.config.active_scale_mut();
                *s = ((*s * 100.).round() as i32 + step * 5).clamp(50, 200) as f32 / 100.;
                a.ensure_buffer_size();
            } else {
                a.config.dot_scale =
                    ((a.config.dot_scale * 30.).round() as i32 + step).clamp(10, 180) as f32 / 30.;
            }
            a.config.save();
            let _ = InvalidateRect(h, None, false);
            return true;
        }
        match m.message {
            WM_KEYDOWN if m.wParam.0 == 27 => {
                let _ = DestroyWindow(h);
                return true;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let is_pet = a.config.work_mode == WorkMode::Pet;
                let cmd = match y {
                    0..=49 if x > 305 => {
                        let _ = DestroyWindow(h);
                        return true;
                    }
                    62..=93 if x >= 90 => {
                        if x < 196 {
                            CMD_COAT_BLACK
                        } else {
                            CMD_COAT_ORANGE
                        }
                    }
                    95..=127 if !is_pet && x >= 90 => [CMD_MODE_DOT, CMD_MODE_HIDE, CMD_MODE_FOLLOW]
                        [((x - 90) / 80).min(2) as usize],
                    153..=210 if is_pet => {
                        DRAG.set(50);
                        let _ = SetCapture(h);
                        0
                    }
                    153..=182 | 208..=237 if !is_pet => {
                        DRAG.set(if y < 190 { 50 } else { 10 });
                        let _ = SetCapture(h);
                        0
                    }
                    241..=302 if !is_pet && x >= 90 => {
                        a.config.dot_style = u8::from(x >= 202) + 2 * u8::from(y >= 272);
                        a.config.save();
                        0
                    }
                    322..=501 => [
                        CMD_TOGGLE_RIPPLE,
                        CMD_TOGGLE_SOUND,
                        CMD_TOGGLE_FULLSCREEN,
                        CMD_TOGGLE_BONES,
                        CMD_TOGGLE_AUTOSTART,
                    ][((y - 322) / 36) as usize],
                    510..=552 if x >= 245 => {
                        let _ = DestroyWindow(h);
                        return true;
                    }
                    510..=552 if x < 140 => {
                        if is_pet {
                            a.config.pet_scale = 1.;
                        } else {
                            a.config.scale = 1.;
                            a.config.dot_scale = 1.;
                            a.config.dot_style = 0;
                            a.config.cursor_mode = CursorMode::ReplaceDot;
                        }
                        a.config.coat = CoatKind::Black;
                        a.ensure_buffer_size();
                        a.config.save();
                        0
                    }
                    _ => return true,
                };
                if cmd != 0 {
                    a.handle_menu_command(cmd);
                }
                a.sync_cursor_replacement();
            }
            WM_MOUSEMOVE | WM_LBUTTONUP if DRAG.get() != 0 => {}
            _ => return false,
        }
        let min = DRAG.get();
        if min != 0 {
            let val = slider(min, x) as f32 / if min == 50 { 100. } else { 30. };
            let value = if min == 50 {
                a.config.active_scale_mut()
            } else {
                &mut a.config.dot_scale
            };
            let change = *value != val;
            *value = val;
            if m.message == WM_LBUTTONUP {
                DRAG.set(0);
                let _ = ReleaseCapture();
                a.config.save();
            }
            if !change {
                return true;
            }
            if min == 50 {
                a.ensure_buffer_size();
            }
        }
        let _ = InvalidateRect(h, None, false);
        true
    }
}

#[test]
fn render_panel_pages_without_desktop_hooks() {
    unsafe {
        let mut app=WinApp::new(HWND::default(),HWND::default(),AppConfig::default()).unwrap();
        app.duty.keys=duty::DEFAULT;
        app.duty.bound.fill(true);
        app.duty.off=false;
        app.config.volume=72;
        for mode in [WorkMode::Follow, WorkMode::Pet] {
            app.config.work_mode = mode;
            for page in 0..5 {
                pages::PAGE.set(page);
                let mut buf = draw_page(360, 558, &app).unwrap();
                let _ = GdiFlush();
                let raw = std::slice::from_raw_parts(buf.bits, 360 * 558 * 4);
                for (dest, src) in buf
                    .pixmap
                    .data_mut()
                    .chunks_exact_mut(4)
                    .zip(raw.chunks_exact(4))
                {
                    dest.copy_from_slice(&[src[2], src[1], src[0], 255]);
                }
                assert!(
                    buf.pixmap.pixels().iter().filter(|p| p.red() > 180).count() > 1200,
                    "panel page {page} in mode {mode:?} rendered too few bright pixels"
                );
                if mode == WorkMode::Follow {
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
