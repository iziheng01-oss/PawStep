use super::*;
use crate::sound::AudioCategory;

thread_local! {
    pub(super) static PAGE: Cell<usize> = const { Cell::new(0) };
    pub(super) static RECORDING_KEY: Cell<i32> = const { Cell::new(-1) };
    pub(super) static HOVER_ACT: Cell<i32> = const { Cell::new(-1) };
    pub(super) static HOVER_NAV: Cell<i32> = const { Cell::new(-1) };
}

pub(super) const NAV_ITEMS: [&str; 6] = ["总览控制", "行为", "外观", "声音", "休息", "系统"];

const ACTIONS: [&str; 13] = [
    "散步", "疾跑", "左爪", "右爪", "双爪", "伸展", "翻滚", "喵叫", "转圈", "晕倒", "加载", "打盹",
    "醒来",
];

const HOTKEY_LABELS: [&str; 3] = ["暂停 / 营业", "跟随 / 桌宠", "慵懒 / 灵敏"];

pub(super) fn select(i: usize) {
    PAGE.set(i.min(NAV_ITEMS.len() - 1));
    RECORDING_KEY.set(-1);
    HOVER_ACT.set(-1);
    redraw();
}

pub(super) fn cancel() {
    RECORDING_KEY.set(-1);
    HOVER_ACT.set(-1);
    HOVER_NAV.set(-1);
}

pub(super) fn key_text(n: u32) -> String {
    if n == 0 {
        return "未设置".into();
    }
    let mut s = String::new();
    for (bit, name) in [(2, "Ctrl+"), (1, "Alt+"), (4, "Shift+"), (8, "Win+")] {
        if (n >> 8) & bit != 0 {
            s.push_str(name);
        }
    }
    match n & 255 {
        v @ 112..=135 => s += &format!("F{}", v - 111),
        32 => s += "Space",
        v => s.push(v as u8 as char),
    }
    s
}

/// Snaps a slider coordinate cleanly to `step`-unit increments (e.g. 5%).
pub(super) fn slider_snap(x: i32, x0: i32, w: i32, lo: i32, hi: i32, step: i32) -> i32 {
    let raw = lo + ((x - x0).clamp(0, w) * (hi - lo) + w / 2) / w;
    let snapped = ((raw - lo + step / 2) / step) * step + lo;
    snapped.clamp(lo, hi)
}

fn action_hit(x: i32, y: i32) -> i32 {
    if !(162..=528).contains(&x) || !(220..=398).contains(&y) {
        return -1;
    }
    let row = (y - 220) / 46;
    if !(0..=3).contains(&row) || (y - 220) % 46 > 40 {
        return -1;
    }
    if row == 3 {
        return 12;
    }
    let col = (x - 162) / 93;
    if !(0..=3).contains(&col) || (x - 162) % 93 > 87 {
        return -1;
    }
    row * 4 + col
}

fn draw_toggle(pm: &mut Pixmap, cx: f32, cy: f32, sx: f32, sy: f32, z: f32, on: bool) {
    let px_x = cx * sx;
    let px_y = cy * sy;
    shape(
        pm,
        px_x - 19. * z,
        px_y - 10. * z,
        38. * z,
        20. * z,
        10. * z,
        if on { 245 } else { 72 },
    );
    shape(
        pm,
        px_x + if on { 1.5 } else { -16.5 } * z,
        px_y - 7.5 * z,
        15. * z,
        15. * z,
        7.5 * z,
        if on { 16 } else { 240 },
    );
}

fn draw_slider(
    pm: &mut Pixmap,
    x0: i32,
    w: i32,
    cy_log: i32,
    t: f32,
    sx: f32,
    sy: f32,
    z: f32,
    active: bool,
) {
    let t = t.clamp(0.0, 1.0);
    let cy = cy_log as f32 * sy;
    shape(
        pm,
        x0 as f32 * sx,
        cy - 2. * z,
        w as f32 * sx,
        4. * z,
        2. * z,
        68,
    );
    if t > 0.0 {
        shape(
            pm,
            x0 as f32 * sx,
            cy - 2. * z,
            w as f32 * sx * t,
            4. * z,
            2. * z,
            if active { 245 } else { 130 },
        );
    }
    shape(
        pm,
        (x0 as f32 + w as f32 * t) * sx - 7.5 * z,
        cy - 7.5 * z,
        15. * z,
        15. * z,
        7.5 * z,
        if active { 250 } else { 150 },
    );
}

pub(super) fn draw_content(
    pm: &mut Pixmap,
    a: &WinApp,
    sx: f32,
    sy: f32,
    mut text: impl FnMut(i32, i32, &str, u8, i32, i32),
) {
    let z = sx.min(sy);
    let c = &a.config;
    let d = &a.duty;
    let is_pet = c.work_mode == WorkMode::Pet;
    let page = PAGE.get();

    macro_rules! card {
        ($x:expr, $y:expr, $w:expr, $h:expr, $r:expr, $shade:expr) => {
            shape(
                pm,
                ($x) as f32 * sx,
                ($y) as f32 * sy,
                ($w) as f32 * sx,
                ($h) as f32 * sy,
                ($r) as f32 * z,
                $shade,
            )
        };
    }

    match page {
        // 0: 总览控制
        0 => {
            card!(148, 58, 396, 114, 10., 28);
            card!(162, 70, 368, 36, 8., 20);
            if !is_pet {
                card!(164, 72, 180, 32, 7., 245);
            } else {
                card!(348, 72, 180, 32, 7., 245);
            }
            text(222, 88, "鼠标跟随", if !is_pet { 16 } else { 205 }, 14, 600);
            text(406, 88, "自由桌宠", if is_pet { 16 } else { 205 }, 14, 600);

            // Two balanced quick buttons
            card!(162, 118, 178, 40, 8., if d.off { 245 } else { 44 });
            text(
                220,
                138,
                if d.off { "恢复营业" } else { "暂停营业" },
                if d.off { 16 } else { 245 },
                14,
                600,
            );
            card!(350, 118, 180, 40, 8., if a.paused { 245 } else { 44 });
            text(
                410,
                138,
                if a.paused { "显示小猫" } else { "隐藏小猫" },
                if a.paused { 16 } else { 245 },
                14,
                600,
            );

            card!(148, 182, 396, 234, 10., 28);
            text(164, 202, "动作演示", 230, 14, 600);
            text(236, 202, "点击即可预览小猫动作", 140, 12, 400);
            for (i, name) in ACTIONS.iter().enumerate() {
                let (x, y, w) = if i == 12 {
                    (162, 358, 366)
                } else {
                    let row = i as i32 / 4;
                    let col = i as i32 % 4;
                    (162 + col * 93, 220 + row * 46, 87)
                };
                let shade = if HOVER_ACT.get() == i as i32 { 58 } else { 40 };
                card!(x, y, w, 40, 7., shade);
                let tx = if i == 12 { 330 } else { x + 28 };
                text(tx, y + 20, name, 242, 14, 500);
            }
        }

        // 1: 行为
        1 => {
            if is_pet {
                card!(148, 58, 396, 174, 10., 28);
                text(164, 90, "自然打盹（活动 1–2 分钟后自动小睡）", 240, 14, 500);
                draw_toggle(pm, 512., 90., sx, sy, z, c.pet_nap);

                text(164, 138, "点击穿透（纯观看，不拦截猫身点击）", 240, 14, 500);
                draw_toggle(pm, 512., 138., sx, sy, z, c.pet_click_through);

                text(164, 192, "活动范围", 170, 14, 400);
                for (idx, (mode, label)) in [(2u8, "当前屏"), (1, "主屏"), (0, "所有屏")]
                    .into_iter()
                    .enumerate()
                {
                    let bx = 248 + idx as i32 * 90;
                    let on = c.pet_screens == mode;
                    card!(bx, 178, 80, 28, 7., if on { 245 } else { 42 });
                    let pad = if mode == 1 { 26 } else { 19 };
                    text(bx + pad, 192, label, if on { 16 } else { 220 }, 13, 500);
                }

                card!(148, 244, 396, 172, 10., 28);
                text(164, 274, "自由桌宠说明", 240, 15, 600);
                text(164, 306, "· 小猫会在选定屏幕内自由散步、奔跑与随机做动作。", 165, 13, 400);
                text(164, 334, "· 左键单击：随机喵叫、加载或转圈。", 165, 13, 400);
                text(164, 362, "· 左键按住拖动：纯移动小猫位置，松手即停。", 165, 13, 400);
                text(164, 390, "· 开启点击穿透后，鼠标将完全穿透小猫。", 150, 12, 400);
            } else {
                card!(148, 58, 396, 206, 10., 28);
                text(164, 82, "跟随策略", 170, 14, 400);
                for (bx, label, on) in [(248, "灵敏", !c.lazy), (344, "慵懒", c.lazy)] {
                    card!(bx, 68, 86, 28, 7., if on { 245 } else { 42 });
                    text(bx + 28, 82, label, if on { 16 } else { 220 }, 14, 600);
                }
                if c.lazy {
                    for (i, (label, val, (lo, hi))) in [
                        ("慵懒程度", c.patience, FOLLOW_RANGES[0]),
                        ("追赶速度", c.speed, FOLLOW_RANGES[1]),
                        ("活动半径", c.radius, FOLLOW_RANGES[2]),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let y = 126 + i as i32 * 46;
                        let t = (val - lo) as f32 / (hi - lo) as f32;
                        text(164, y, label, 240, 14, 500);
                        draw_slider(pm, 248, 212, y, t, sx, sy, z, true);
                        text(476, y, &format!("{val}%"), 220, 13, 600);
                    }
                } else {
                    text(164, 136, "灵敏跟随已启用", 245, 16, 600);
                    text(164, 168, "小猫紧跟系统指针，保留原生快速折返停顿手感。", 165, 13, 400);
                    text(164, 198, "切换到「慵懒」后可按 5% 步进调节反应、速度与半径。", 150, 13, 400);
                }

                card!(148, 274, 396, 142, 10., 28);
                text(164, 310, "自主小动作", 240, 14, 500);
                text(164, 332, "慵懒静止时偶尔张望、伸展", 145, 12, 400);
                draw_toggle(pm, 512., 318., sx, sy, z, c.playful);

                text(164, 372, "动态节能", 240, 14, 500);
                text(164, 394, "放慢静止动画帧率，保持小球灵敏", 145, 12, 400);
                draw_toggle(pm, 512., 380., sx, sy, z, c.economy);
            }
        }

        // 2: 外观
        2 => {
            card!(148, 58, 396, 124, 10., 28);
            text(164, 86, "猫咪毛色", 170, 14, 400);
            for (bx, label, on) in [
                (248, "黑猫", c.coat == CoatKind::Black),
                (344, "橘猫", c.coat == CoatKind::Orange),
            ] {
                card!(bx, 72, 86, 28, 7., if on { 245 } else { 42 });
                text(bx + 28, 86, label, if on { 16 } else { 220 }, 14, 600);
            }
            let pct = (c.scale * 100.0).round() as i32;
            text(164, 138, "猫咪大小", 240, 14, 500);
            draw_slider(pm, 248, 220, 138, (pct - 50) as f32 / 150.0, sx, sy, z, true);
            text(484, 138, &format!("{pct}%"), 245, 13, 600);

            card!(148, 192, 396, 132, 10., 28);
            if is_pet {
                text(164, 224, "鼠标指针", 240, 15, 600);
                text(164, 256, "自由桌宠模式始终保留系统默认主指针，", 165, 13, 400);
                text(164, 280, "不替换为小球，也不隐藏光标。", 165, 13, 400);
            } else {
                text(164, 218, "指针模式", 170, 14, 400);
                for (i, (m, label)) in [
                    (CursorMode::ReplaceDot, "小球"),
                    (CursorMode::HideCursor, "纯小猫"),
                    (CursorMode::Follow, "保留原指针"),
                ]
                .into_iter()
                .enumerate()
                {
                    let bx = 240 + i as i32 * 96;
                    let on = c.cursor_mode == m;
                    card!(bx, 204, 88, 28, 7., if on { 245 } else { 42 });
                    text(bx + 12, 218, label, if on { 16 } else { 220 }, 13, 500);
                }
                let dpct = (c.dot_scale * 30.0).round() as i32;
                text(164, 258, "小球大小", 240, 14, 500);
                draw_slider(pm, 240, 228, 258, (dpct - 10) as f32 / 170.0, sx, sy, z, true);
                text(480, 258, &format!("{dpct}%"), 230, 13, 600);

                text(164, 298, "小球样式", 170, 14, 400);
                for (i, label) in ["黑底白边", "白底黑边", "纯黑", "纯白"].iter().enumerate() {
                    let bx = 240 + i as i32 * 73;
                    let on = c.dot_style == i as u8;
                    card!(bx, 284, 67, 28, 7., if on { 245 } else { 42 });
                    text(bx + 8, 298, label, if on { 16 } else { 220 }, 12, 500);
                }
            }

            card!(148, 334, 396, 82, 10., 28);
            text(164, 358, "点击波纹效果", 240, 14, 500);
            draw_toggle(pm, 512., 358., sx, sy, z, c.click_ripple);
            text(164, 394, "显示 3D 骨架调试线", 240, 14, 500);
            draw_toggle(pm, 512., 394., sx, sy, z, a.show_bones);
        }

        // 3: 声音（总音量 + 4 组独立分类音量/静音/试听，全部 5% 吸附）
        3 => {
            card!(148, 58, 396, 108, 10., 28);
            text(164, 84, "互动音效总开关", 245, 14, 600);
            draw_toggle(pm, 512., 84., sx, sy, z, c.sound_enabled);

            text(164, 134, "总音量", 220, 14, 500);
            draw_slider(
                pm,
                230,
                238,
                134,
                c.volume as f32 / 100.0,
                sx,
                sy,
                z,
                c.sound_enabled,
            );
            text(482, 134, &format!("{}%", c.volume), 245, 13, 600);

            card!(148, 178, 396, 238, 10., 28);
            text(164, 200, "分类型音量（按 5% 吸附调节）", 170, 13, 500);
            for (i, label) in ["喵叫声", "拍爪与动作", "呼噜与翻滚", "睡眠呼吸"]
                .iter()
                .enumerate()
            {
                let y = 238 + i as i32 * 46;
                let (vol, muted) = c.category_audio(i);
                let active = c.sound_enabled && !muted;
                text(162, y, label, if active { 242 } else { 145 }, 13, 500);

                card!(248, y - 13, 46, 26, 6., if muted { 42 } else { 238 });
                text(
                    258,
                    y,
                    if muted { "静音" } else { "开启" },
                    if muted { 185 } else { 16 },
                    12,
                    600,
                );

                draw_slider(pm, 306, 114, y, vol as f32 / 100.0, sx, sy, z, active);
                text(436, y, &format!("{vol}%"), if active { 235 } else { 130 }, 12, 500);

                let can_try = active && !d.off && c.volume > 0 && vol > 0;
                card!(482, y - 13, 48, 26, 6., if can_try { 48 } else { 32 });
                text(494, y, "试听", if can_try { 240 } else { 120 }, 12, 500);
            }
        }

        // 4: 休息
        4 => {
            card!(148, 58, 396, 186, 10., 28);
            text(164, 82, "休息屏幕", 170, 14, 400);
            for (i, label) in ["当前屏", "主屏", "副屏"].iter().enumerate() {
                let bx = 244 + i as i32 * 82;
                let on = d.screen == i as u8;
                card!(bx, 68, 74, 28, 7., if on { 245 } else { 42 });
                let pad = if i == 0 { 16 } else { 23 };
                text(bx + pad, 82, label, if on { 16 } else { 220 }, 13, 500);
            }
            text(164, 118, "九宫格休息位", 210, 13, 500);
            for i in 0..9 {
                let gx = 164 + (i % 3) * 34;
                let gy = 136 + (i / 3) * 30;
                let on = i == d.slot as i32;
                card!(gx, gy, 28, 24, 5., if on { 245 } else { 48 });
                shape(
                    pm,
                    (gx as f32 + 14.) * sx - 3. * z,
                    (gy as f32 + 12.) * sy - 3. * z,
                    6. * z,
                    6. * z,
                    3. * z,
                    if on { 16 } else { 155 },
                );
            }

            text(294, 142, "边距", 220, 14, 500);
            text(476, 142, &format!("{} px", d.gap), 245, 13, 600);
            draw_slider(pm, 294, 224, 174, d.gap as f32 / 100.0, sx, sy, z, true);
            text(294, 206, "自动避开任务栏区域", 145, 12, 400);

            card!(148, 254, 396, 94, 10., 28);
            text(164, 280, "休息时播放轻呼吸动画", 240, 14, 500);
            draw_toggle(pm, 512., 280., sx, sy, z, d.animate);
            text(164, 322, "下次启动记住营业 / 休息状态", 240, 14, 500);
            draw_toggle(pm, 512., 322., sx, sy, z, d.remember);

            card!(148, 360, 396, 48, 10., 245);
            text(
                298,
                384,
                if d.off { "立即恢复营业" } else { "立即暂停营业" },
                16,
                15,
                600,
            );
        }

        // 5: 系统（3 组全局快捷键 + 系统开关）
        _ => {
            card!(148, 58, 396, 172, 10., 28);
            text(164, 80, "全局快捷键", 242, 14, 600);
            let note = if !d.note.is_empty() {
                d.note.as_str()
            } else {
                "点击键位录入，Esc 取消"
            };
            text(252, 80, note, 150, 12, 400);

            for (i, label) in HOTKEY_LABELS.iter().enumerate() {
                let y = 118 + i as i32 * 40;
                let rec = RECORDING_KEY.get() == i as i32;
                let on = d.key_on[i];
                text(164, y, label, if on { 240 } else { 150 }, 13, 500);

                // Enable/disable toggle
                draw_toggle(pm, 272., y as f32, sx, sy, z, on);

                // Key capture box
                card!(304, y - 14, 166, 28, 6., if rec { 245 } else { 44 });
                let ktxt = if rec {
                    "按下组合键…".to_string()
                } else if on && !d.bound[i] && d.keys[i] != 0 {
                    "冲突 · 点击重设".into()
                } else {
                    key_text(d.keys[i])
                };
                text(316, y, &ktxt, if rec { 16 } else if on { 242 } else { 150 }, 12, 500);

                // Clear button
                card!(478, y - 14, 52, 28, 6., 40);
                text(492, y, "清除", 190, 12, 500);
            }

            card!(148, 240, 396, 126, 10., 28);
            text(164, 264, "开机自启动", 240, 14, 500);
            draw_toggle(pm, 512., 264., sx, sy, z, is_autostart_enabled());

            text(164, 304, "全屏应用时自动隐藏", 240, 14, 500);
            draw_toggle(pm, 512., 304., sx, sy, z, c.pause_in_fullscreen);

            text(164, 344, "截图与录屏时隐藏猫咪", 240, 14, 500);
            draw_toggle(pm, 512., 344., sx, sy, z, d.exclude);

            card!(148, 374, 396, 42, 10., 28);
            text(
                164,
                395,
                concat!("PawStep · ", env!("CARGO_PKG_VERSION")),
                225,
                13,
                600,
            );
            text(
                312,
                395,
                if !d.capture_ok {
                    "系统未能启用截图排除"
                } else {
                    "独立本地配置"
                },
                145,
                12,
                400,
            );
        }
    }
}

pub(super) fn registered(m: &MSG, a: &mut WinApp) -> bool {
    let rec = RECORDING_KEY.get();
    if rec < 0 {
        return false;
    }
    if m.wParam.0 == (rec as usize + 1) {
        RECORDING_KEY.set(-1);
        a.duty.note = "已保存".into();
    } else {
        a.duty.note = "快捷键冲突，请换一个组合".into();
    }
    redraw();
    true
}

pub(super) unsafe fn key(m: &MSG, a: &mut WinApp) -> bool {
    let id = RECORDING_KEY.get();
    if id < 0 || !matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
        return false;
    }
    let v = m.wParam.0 as u32;
    if v == 27 {
        RECORDING_KEY.set(-1);
        a.duty.note.clear();
        redraw();
        return true;
    }
    if matches!(v, 16..=18 | 91 | 92 | 160..=165) {
        return true;
    }
    let mut mods = 0;
    for (vk, flag) in [(17, 2), (18, 1), (16, 4), (91, 8), (92, 8)] {
        if windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(vk) < 0 {
            mods |= flag;
        }
    }
    if !matches!(v, 32 | 48..=57 | 65..=90 | 112..=135) || (mods == 0 && v < 112) {
        a.duty.note = "请用组合键或 F1–F24".into();
    } else if a.bind_hotkey(id as usize, mods * 256 + v, true) {
        RECORDING_KEY.set(-1);
        a.duty.save();
    }
    redraw();
    true
}

pub(super) fn reset_current_page(a: &mut WinApp) {
    match PAGE.get() {
        1 => {
            if a.config.work_mode == WorkMode::Pet {
                a.config.reset_pet_defaults();
                a.refresh_pet_areas();
            } else {
                a.config.reset_follow_defaults();
                a.chase.reset(a.controller.aim());
            }
            a.config.save();
        }
        2 => {
            a.config.scale = 1.0;
            a.config.dot_scale = 1.0;
            a.config.dot_style = 0;
            a.config.coat = CoatKind::Black;
            a.config.cursor_mode = CursorMode::ReplaceDot;
            a.config.click_ripple = true;
            a.show_bones = false;
            a.ensure_buffer_size();
            a.sync_cursor_replacement();
            a.config.save();
        }
        3 => {
            a.config.reset_audio_defaults();
            a.sync_audio_mix();
            a.config.save();
        }
        4 => {
            a.duty.screen = 0;
            a.duty.slot = 8;
            a.duty.gap = 16;
            a.duty.animate = true;
            a.duty.remember = false;
            a.duty.save();
            a.relocate();
        }
        5 => {
            for i in 0..duty::DEFAULT_KEYS.len() {
                a.bind_hotkey(i, 0, false);
            }
            for (i, &k) in duty::DEFAULT_KEYS.iter().enumerate() {
                a.bind_hotkey(i, k, true);
            }
            a.duty.exclude = true;
            a.set_capture();
            a.duty.save();
            a.config.pause_in_fullscreen = true;
            a.config.save();
        }
        _ => {}
    }
}

pub(super) unsafe fn input(h: HWND, m: &MSG, a: &mut WinApp, x: i32, y: i32) -> bool {
    let down = matches!(m.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK);
    let page = PAGE.get();

    // Active drag handling across all 5%-snapped sliders
    let drag = DRAG.get();
    if drag != 0 && matches!(m.message, WM_MOUSEMOVE | WM_LBUTTONUP) {
        apply_slider_drag(a, drag, x);
        if m.message == WM_LBUTTONUP {
            DRAG.set(0);
            let _ = ReleaseCapture();
            if drag == 401 {
                a.duty.save();
                a.duty.anchor = query_cursor_pos();
                a.relocate();
            } else {
                a.config.save();
            }
        }
        redraw();
        return true;
    }

    // Hover feedback for action grid on Page 0
    if page == 0 && m.message == WM_MOUSEMOVE {
        let hit = action_hit(x, y);
        if HOVER_ACT.replace(hit) != hit {
            redraw();
        }
        return false;
    }

    if !down {
        return false;
    }

    RECORDING_KEY.set(-1);
    a.duty.note.clear();

    match page {
        0 => {
            if (70..=106).contains(&y) {
                if (162..=345).contains(&x) && a.config.work_mode != WorkMode::Follow {
                    a.toggle_work_mode();
                } else if (346..=530).contains(&x) && a.config.work_mode != WorkMode::Pet {
                    a.toggle_work_mode();
                }
            } else if (118..=158).contains(&y) {
                match x {
                    162..=340 => a.toggle_duty(),
                    350..=530 => a.handle_menu_command(CMD_TOGGLE_PAUSE),
                    _ => {}
                }
            } else {
                let hit = action_hit(x, y);
                if hit >= 0 {
                    drain_pending_raw_input(a.hwnd);
                    a.demo(501 + hit as u32);
                }
            }
        }
        1 => {
            if a.config.work_mode == WorkMode::Pet {
                match y {
                    70..=110 => {
                        a.config.pet_nap = !a.config.pet_nap;
                        a.config.save();
                    }
                    118..=158 => {
                        a.config.pet_click_through = !a.config.pet_click_through;
                        if a.config.pet_click_through {
                            a.cancel_pet_interaction();
                        }
                        a.config.save();
                    }
                    172..=212 if x >= 244 => {
                        let idx = ((x - 244) / 90).clamp(0, 2) as usize;
                        a.config.pet_screens = [2, 1, 0][idx];
                        a.refresh_pet_areas();
                        a.config.save();
                    }
                    _ => {}
                }
            } else {
                match y {
                    66..=100 if (246..=338).contains(&x) && a.config.lazy => a.toggle_follow_style(),
                    66..=100 if (342..=434).contains(&x) && !a.config.lazy => a.toggle_follow_style(),
                    108..=244 if a.config.lazy && (238..=470).contains(&x) => {
                        let i = ((y - 108) / 46).clamp(0, 2);
                        DRAG.set(111 + i);
                        let _ = SetCapture(h);
                        apply_slider_drag(a, 111 + i, x);
                    }
                    286..=348 => {
                        a.config.playful = !a.config.playful;
                        a.config.save();
                    }
                    352..=412 => {
                        a.config.economy = !a.config.economy;
                        a.config.save();
                    }
                    _ => {}
                }
            }
        }
        2 => {
            let is_pet = a.config.work_mode == WorkMode::Pet;
            match y {
                70..=104 if (246..=338).contains(&x) => a.handle_menu_command(CMD_COAT_BLACK),
                70..=104 if (342..=434).contains(&x) => a.handle_menu_command(CMD_COAT_ORANGE),
                122..=156 if (238..=478).contains(&x) => {
                    DRAG.set(201);
                    let _ = SetCapture(h);
                    apply_slider_drag(a, 201, x);
                }
                202..=236 if !is_pet && (238..=528).contains(&x) => {
                    let cmd = match (x - 238) / 96 {
                        0 => CMD_MODE_DOT,
                        1 => CMD_MODE_HIDE,
                        _ => CMD_MODE_FOLLOW,
                    };
                    a.handle_menu_command(cmd);
                    a.sync_cursor_replacement();
                }
                242..=276 if !is_pet && (230..=478).contains(&x) => {
                    DRAG.set(202);
                    let _ = SetCapture(h);
                    apply_slider_drag(a, 202, x);
                }
                282..=316 if !is_pet && (238..=532).contains(&x) => {
                    a.config.dot_style = (((x - 238) / 73).clamp(0, 3)) as u8;
                    a.config.save();
                }
                340..=374 => a.handle_menu_command(CMD_TOGGLE_RIPPLE),
                376..=412 => a.handle_menu_command(CMD_TOGGLE_BONES),
                _ => {}
            }
        }
        3 => match y {
            66..=104 => {
                a.config.sound_enabled = !a.config.sound_enabled;
                a.sync_audio_mix();
                a.config.save();
            }
            116..=154 if (220..=478).contains(&x) => {
                DRAG.set(300);
                let _ = SetCapture(h);
                apply_slider_drag(a, 300, x);
            }
            218..=402 => {
                let i = (((y - 218) / 46) as usize).min(3);
                if (246..=296).contains(&x) {
                    a.config.toggle_category_mute(i);
                    a.sync_audio_mix();
                    a.config.save();
                } else if (298..=430).contains(&x) {
                    DRAG.set(301 + i as i32);
                    let _ = SetCapture(h);
                    apply_slider_drag(a, 301 + i as i32, x);
                } else if (480..=534).contains(&x) && !a.duty.off && a.config.sound_enabled {
                    let rate = a.config.coat.palette().voice_rate;
                    a.audio.preview_category(AudioCategory::from_index(i), rate);
                }
            }
            _ => {}
        },
        4 => match y {
            66..=100 if (242..=486).contains(&x) => {
                a.duty.screen = (((x - 242) / 82).clamp(0, 2)) as u8;
                a.duty.anchor = query_cursor_pos();
                a.relocate();
                a.duty.save();
            }
            134..=226 if (162..=266).contains(&x) => {
                let col = ((x - 162) / 34).clamp(0, 2);
                let row = ((y - 134) / 30).clamp(0, 2);
                a.duty.slot = (row * 3 + col) as u8;
                a.duty.anchor = query_cursor_pos();
                a.relocate();
                a.duty.save();
            }
            156..=194 if (284..=526).contains(&x) => {
                DRAG.set(401);
                let _ = SetCapture(h);
                apply_slider_drag(a, 401, x);
            }
            260..=300 => {
                a.duty.animate = !a.duty.animate;
                a.render_due = 0.;
                a.duty.save();
            }
            302..=344 => {
                a.duty.remember = !a.duty.remember;
                a.duty.save();
            }
            358..=410 => a.toggle_duty(),
            _ => {}
        },
        _ => match y {
            98..=218 => {
                let i = (((y - 98) / 40) as usize).min(2);
                if (248..=296).contains(&x) {
                    let next = !a.duty.key_on[i];
                    let k = if a.duty.keys[i] == 0 {
                        duty::DEFAULT_KEYS[i]
                    } else {
                        a.duty.keys[i]
                    };
                    a.bind_hotkey(i, k, next);
                    a.duty.save();
                } else if (302..=472).contains(&x) {
                    RECORDING_KEY.set(i as i32);
                } else if (476..=534).contains(&x) {
                    a.bind_hotkey(i, 0, false);
                    a.duty.save();
                }
            }
            246..=284 => a.handle_menu_command(CMD_TOGGLE_AUTOSTART),
            286..=324 => a.handle_menu_command(CMD_TOGGLE_FULLSCREEN),
            326..=364 => {
                a.duty.exclude = !a.duty.exclude;
                a.set_capture();
                a.duty.save();
            }
            _ => {}
        },
    }

    redraw();
    true
}

fn apply_slider_drag(a: &mut WinApp, id: i32, x: i32) {
    match id {
        111 => a.config.patience = slider_snap(x, 248, 212, 0, 100, 5),
        112 => a.config.speed = slider_snap(x, 248, 212, 20, 200, 5),
        113 => a.config.radius = slider_snap(x, 248, 212, 20, 300, 5),
        201 => {
            let pct = slider_snap(x, 248, 220, 50, 200, 5);
            a.config.scale = pct as f32 / 100.0;
            a.ensure_buffer_size();
        }
        202 => {
            let dpct = slider_snap(x, 240, 228, 10, 180, 5);
            a.config.dot_scale = dpct as f32 / 30.0;
        }
        300 => {
            a.config.volume = slider_snap(x, 230, 238, 0, 100, 5) as u8;
            a.sync_audio_mix();
        }
        301..=304 => {
            let idx = (id - 301) as usize;
            let v = slider_snap(x, 306, 114, 0, 100, 5) as u8;
            a.config.set_category_volume(idx, v);
            a.sync_audio_mix();
        }
        401 => {
            a.duty.gap = slider_snap(x, 294, 224, 0, 100, 5);
        }
        _ => {}
    }
}

#[test]
fn hotkeys_and_five_percent_slider_snapping_work() {
    assert_eq!(
        duty::DEFAULT_KEYS.map(key_text),
        ["Ctrl+Alt+S", "Ctrl+Alt+D", "Ctrl+Alt+L"]
    );
    assert_eq!(key_text(0), "未设置");
    assert_eq!(key_text(135), "F24");

    // Every position along a 0..100 slider snaps cleanly to multiples of 5.
    for x in 100..=300 {
        let v = slider_snap(x, 100, 200, 0, 100, 5);
        assert_eq!(v % 5, 0);
        assert!((0..=100).contains(&v));
    }
    assert_eq!(slider_snap(100, 100, 200, 0, 100, 5), 0);
    assert_eq!(slider_snap(300, 100, 200, 0, 100, 5), 100);
}
