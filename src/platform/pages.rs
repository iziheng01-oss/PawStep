use super::*;
use crate::sound::AudioCategory;

thread_local! {
    pub(super) static PAGE: Cell<usize> = const { Cell::new(0) };
    pub(super) static RECORDING_KEY: Cell<bool> = const { Cell::new(false) };
    pub(super) static HOVER_ACT: Cell<i32> = const { Cell::new(-1) };
    pub(super) static HOVER_NAV: Cell<i32> = const { Cell::new(-1) };
}

pub(super) const NAV_ITEMS: [&str; 6] = ["总览控制", "行为", "外观", "声音", "休息", "系统"];

const ACTIONS: [&str; 13] = [
    "散步", "疾跑", "左爪", "右爪", "双爪", "伸展", "翻滚", "喵叫", "转圈", "晕倒", "加载", "打盹",
    "醒来",
];

pub(super) fn select(i: usize) {
    PAGE.set(i.min(NAV_ITEMS.len() - 1));
    RECORDING_KEY.set(false);
    HOVER_ACT.set(-1);
    redraw();
}

pub(super) fn cancel() {
    RECORDING_KEY.set(false);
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

fn action_hit(x: i32, y: i32) -> i32 {
    if !(162..=528).contains(&x) || !(220..=398).contains(&y) {
        return -1;
    }
    let row = (y - 220) / 46;
    if row < 0 || row > 3 {
        return -1;
    }
    if (y - 220) % 46 > 40 {
        return -1;
    }
    if row == 3 {
        return 12;
    }
    let col = (x - 162) / 93;
    if col < 0 || col > 3 || (x - 162) % 93 > 87 {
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

fn draw_slider(pm: &mut Pixmap, x0: i32, w: i32, cy_log: i32, t: f32, sx: f32, sy: f32, z: f32, active: bool) {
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

fn slider_value_from_x(x: i32, x0: i32, w: i32, lo: i32, hi: i32) -> i32 {
    lo + ((x - x0).clamp(0, w) * (hi - lo) + w / 2) / w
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
            // Large segmented work mode toggle
            card!(162, 70, 368, 36, 8., 20);
            if !is_pet {
                card!(164, 72, 180, 32, 7., 245);
            } else {
                card!(348, 72, 180, 32, 7., 245);
            }
            text(222, 88, "鼠标跟随", if !is_pet { 16 } else { 205 }, 14, 600);
            text(406, 88, "自由桌宠", if is_pet { 16 } else { 205 }, 14, 600);

            // Quick action buttons row
            card!(162, 118, 118, 40, 8., if d.off { 245 } else { 44 });
            text(
                188,
                138,
                if d.off { "恢复营业" } else { "暂停营业" },
                if d.off { 16 } else { 245 },
                14,
                600,
            );
            card!(287, 118, 118, 40, 8., if a.paused { 245 } else { 44 });
            text(
                313,
                138,
                if a.paused { "显示小猫" } else { "隐藏小猫" },
                if a.paused { 16 } else { 245 },
                14,
                600,
            );
            card!(412, 118, 118, 40, 8., 44);
            text(431, 138, "移到当前屏", 240, 14, 500);

            // Demo actions card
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
                card!(148, 58, 396, 198, 10., 28);
                text(164, 82, "性格预设", 170, 14, 400);
                for (bx, label, on) in [(248, "活泼", c.pet_lively), (344, "慵懒", !c.pet_lively)] {
                    card!(bx, 68, 86, 28, 7., if on { 245 } else { 42 });
                    text(bx + 28, 82, label, if on { 16 } else { 220 }, 14, 600);
                }
                for (i, (label, val)) in [
                    ("活跃度", c.pet_activity),
                    ("好奇心", c.pet_curiosity),
                    ("贪睡度", c.pet_sleepy),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 122 + i as i32 * 46;
                    text(164, y, label, 240, 14, 500);
                    draw_slider(pm, 240, 192, y, val as f32 / 100.0, sx, sy, z, true);
                    let val_str = if i == 2 && val == 0 {
                        "0% 永不睡".to_string()
                    } else {
                        format!("{val}%")
                    };
                    text(444, y, &val_str, if i == 2 && val == 0 { 245 } else { 195 }, 13, 600);
                }

                card!(148, 266, 396, 150, 10., 28);
                text(164, 294, "注意机制（鼠标在旁转悠时主动互动）", 240, 14, 500);
                draw_toggle(pm, 512., 294., sx, sy, z, c.pet_attention);

                text(164, 336, "点击穿透（纯观看，不拦截猫身点击）", 240, 14, 500);
                draw_toggle(pm, 512., 336., sx, sy, z, c.pet_click_through);

                text(164, 382, "活动范围", 170, 14, 400);
                for (idx, (mode, label)) in [(2u8, "当前屏"), (1, "主屏"), (0, "所有屏")]
                    .into_iter()
                    .enumerate()
                {
                    let bx = 240 + idx as i32 * 76;
                    let on = c.pet_screens == mode;
                    card!(bx, 368, 68, 28, 7., if on { 245 } else { 42 });
                    let pad = if mode == 1 { 20 } else { 13 };
                    text(bx + pad, 382, label, if on { 16 } else { 220 }, 13, 500);
                }
                card!(472, 368, 58, 28, 7., 44);
                text(486, 382, "召回", 240, 13, 500);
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
                    text(164, 198, "切换到「慵懒」后可单独调节反应、速度与半径。", 150, 13, 400);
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
            let pct = (c.active_scale() * 100.0).round() as i32;
            text(
                164,
                138,
                if is_pet { "猫咪大小（桌宠）" } else { "猫咪大小" },
                240,
                14,
                500,
            );
            draw_slider(pm, 288, 184, 138, (pct - 50) as f32 / 150.0, sx, sy, z, true);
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

        // 3: 声音（总音量 + 4 组独立分类音量/静音/试听 + 系统音量变化喵叫）
        3 => {
            card!(148, 58, 396, 100, 10., 28);
            text(164, 82, "互动音效总开关", 245, 14, 600);
            draw_toggle(pm, 512., 82., sx, sy, z, c.sound_enabled);

            text(164, 128, "总音量", 220, 14, 500);
            draw_slider(
                pm,
                230,
                238,
                128,
                c.volume as f32 / 100.0,
                sx,
                sy,
                z,
                c.sound_enabled,
            );
            text(482, 128, &format!("{}%", c.volume), 245, 13, 600);

            card!(148, 168, 396, 194, 10., 28);
            for (i, label) in ["喵叫声", "拍爪与动作", "呼噜与翻滚", "睡眠呼吸"]
                .iter()
                .enumerate()
            {
                let y = 196 + i as i32 * 45;
                let (vol, muted) = c.category_audio(i);
                let active = c.sound_enabled && !muted;
                text(162, y, label, if active { 242 } else { 145 }, 13, 500);

                // Mute button
                card!(248, y - 13, 46, 26, 6., if muted { 42 } else { 238 });
                text(
                    258,
                    y,
                    if muted { "静音" } else { "开启" },
                    if muted { 185 } else { 16 },
                    12,
                    600,
                );

                // Category volume slider (leave generous gap before percentage label at 100%)
                draw_slider(pm, 306, 114, y, vol as f32 / 100.0, sx, sy, z, active);
                text(436, y, &format!("{vol}%"), if active { 235 } else { 130 }, 12, 500);

                // Audition button
                let can_try = active && !d.off && c.volume > 0 && vol > 0;
                card!(482, y - 13, 48, 26, 6., if can_try { 48 } else { 32 });
                text(494, y, "试听", if can_try { 240 } else { 120 }, 12, 500);
            }

            card!(148, 370, 396, 46, 10., 28);
            text(164, 393, "系统音量变化时猫叫", 240, 14, 500);
            draw_toggle(pm, 512., 393., sx, sy, z, c.system_volume_meow);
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

        // 5: 系统（唯一暂停/营业全局快捷键 + 系统开关）
        _ => {
            card!(148, 58, 396, 138, 10., 28);
            text(164, 84, "启用「暂停 / 营业」全局快捷键", 242, 14, 600);
            draw_toggle(pm, 512., 84., sx, sy, z, d.rest_hotkey_on);

            text(164, 128, "快捷键", 170, 14, 400);
            let rec = RECORDING_KEY.get();
            card!(228, 112, 162, 32, 7., if rec { 245 } else { 44 });
            let ktxt = if rec {
                "按下组合键…".to_string()
            } else if d.rest_hotkey_on && !d.rest_bound && d.rest_key != 0 {
                "冲突 · 点击重设".into()
            } else {
                key_text(d.rest_key)
            };
            text(242, 128, &ktxt, if rec { 16 } else { 242 }, 13, 500);

            card!(400, 112, 68, 32, 7., 42);
            text(414, 128, "设默认", 220, 12, 500);
            card!(476, 112, 54, 32, 7., 42);
            text(491, 128, "清除", 195, 12, 500);

            let note = if !d.note.is_empty() {
                d.note.as_str()
            } else {
                "仅保留此一项全局热键，点击键位框录入，Esc 取消"
            };
            text(164, 170, note, 155, 12, 400);

            card!(148, 206, 396, 144, 10., 28);
            text(164, 234, "开机自启动", 240, 14, 500);
            draw_toggle(pm, 512., 234., sx, sy, z, is_autostart_enabled());

            text(164, 278, "全屏应用时自动隐藏", 240, 14, 500);
            draw_toggle(pm, 512., 278., sx, sy, z, c.pause_in_fullscreen);

            text(164, 322, "截图与录屏时隐藏猫咪", 240, 14, 500);
            draw_toggle(pm, 512., 322., sx, sy, z, d.exclude);

            card!(148, 360, 396, 56, 10., 28);
            text(
                164,
                380,
                concat!("PawStep · ", env!("CARGO_PKG_VERSION")),
                235,
                14,
                600,
            );
            text(
                164,
                400,
                if !d.capture_ok {
                    "提示：当前系统未能启用截图排除"
                } else {
                    "独立本地配置 · 不影响旧版设置"
                },
                145,
                12,
                400,
            );
        }
    }
}

pub(super) fn registered(m: &MSG, a: &mut WinApp) -> bool {
    if !RECORDING_KEY.get() {
        return false;
    }
    if m.wParam.0 == duty::HOTKEY_REST_ID as usize {
        RECORDING_KEY.set(false);
        a.duty.note = "已保存".into();
        redraw();
        return true;
    }
    false
}

pub(super) unsafe fn key(m: &MSG, a: &mut WinApp) -> bool {
    if !RECORDING_KEY.get() || !matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
        return false;
    }
    let v = m.wParam.0 as u32;
    if v == 27 {
        RECORDING_KEY.set(false);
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
        a.duty.note = "请使用组合键（如 Ctrl+Alt+S）或 F1–F24".into();
    } else if a.bind_rest_hotkey(mods * 256 + v, true) {
        RECORDING_KEY.set(false);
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
            if a.config.work_mode == WorkMode::Pet {
                a.config.pet_scale = 1.0;
            } else {
                a.config.scale = 1.0;
                a.config.dot_scale = 1.0;
                a.config.dot_style = 0;
                a.config.cursor_mode = CursorMode::ReplaceDot;
            }
            a.config.coat = CoatKind::Black;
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
            a.bind_rest_hotkey(duty::DEFAULT_REST_KEY, true);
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

    // Active drag handling across all slider IDs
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

    // Mouse wheel support on sliders
    if m.message == WM_MOUSEWHEEL {
        let delta = (m.wParam.0 >> 16) as i16 as i32;
        let shift = (m.wParam.0 & 4) != 0;
        let (prev_k, rem) = WHEEL.get();
        let key = (page as i32) * 100 + (y / 36);
        let sum = delta + if prev_k == key { rem } else { 0 };
        WHEEL.set((key, sum % 120));
        let steps = sum / 120;
        if steps == 0 {
            return true;
        }
        if handle_wheel(a, page, y, steps, shift) {
            redraw();
            return true;
        }
        return false;
    }

    if !down {
        return false;
    }

    RECORDING_KEY.set(false);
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
                    162..=280 => a.toggle_duty(),
                    287..=405 => a.handle_menu_command(CMD_TOGGLE_PAUSE),
                    412..=530 => a.move_pet_to_cursor_screen(),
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
                    66..=100 if (246..=338).contains(&x) => {
                        a.config.pet_lively = true;
                        a.config.pet_activity = 70;
                        a.config.pet_curiosity = 50;
                        a.config.pet_sleepy = 30;
                        a.config.save();
                    }
                    66..=100 if (342..=434).contains(&x) => {
                        a.config.pet_lively = false;
                        a.config.pet_activity = 25;
                        a.config.pet_curiosity = 30;
                        a.config.pet_sleepy = 75;
                        a.config.save();
                    }
                    104..=236 if (230..=442).contains(&x) => {
                        let i = ((y - 104) / 46).clamp(0, 2);
                        DRAG.set(101 + i);
                        let _ = SetCapture(h);
                        apply_slider_drag(a, 101 + i, x);
                    }
                    276..=312 => {
                        a.config.pet_attention = !a.config.pet_attention;
                        a.config.save();
                    }
                    318..=354 => {
                        a.config.pet_click_through = !a.config.pet_click_through;
                        if a.config.pet_click_through {
                            a.cancel_pet_interaction();
                        }
                        a.config.save();
                    }
                    364..=400 => match x {
                        238..=310 => {
                            a.config.pet_screens = 2;
                            a.refresh_pet_areas();
                            a.config.save();
                        }
                        314..=386 => {
                            a.config.pet_screens = 1;
                            a.refresh_pet_areas();
                            a.config.save();
                        }
                        390..=466 => {
                            a.config.pet_screens = 0;
                            a.refresh_pet_areas();
                            a.config.save();
                        }
                        470..=534 => a.move_pet_to_cursor_screen(),
                        _ => {}
                    },
                    _ => {}
                }
            } else {
                match y {
                    66..=100 if (246..=338).contains(&x) && a.config.lazy => toggle_follow(a),
                    66..=100 if (342..=434).contains(&x) && !a.config.lazy => toggle_follow(a),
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
                122..=156 if (278..=482).contains(&x) => {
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
            66..=100 => {
                a.config.sound_enabled = !a.config.sound_enabled;
                a.sync_audio_mix();
                a.config.save();
            }
            110..=148 if (220..=478).contains(&x) => {
                DRAG.set(300);
                let _ = SetCapture(h);
                apply_slider_drag(a, 300, x);
            }
            176..=358 => {
                let i = (((y - 176) / 45) as usize).min(3);
                if (246..=296).contains(&x) {
                    a.config.toggle_category_mute(i);
                    a.sync_audio_mix();
                    a.config.save();
                } else if (298..=442).contains(&x) {
                    DRAG.set(301 + i as i32);
                    let _ = SetCapture(h);
                    apply_slider_drag(a, 301 + i as i32, x);
                } else if (480..=534).contains(&x) && !a.duty.off && a.config.sound_enabled {
                    let rate = a.config.coat.palette().voice_rate;
                    a.audio.preview_category(AudioCategory::from_index(i), rate);
                }
            }
            372..=416 => {
                a.config.system_volume_meow = !a.config.system_volume_meow;
                a.config.save();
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
            66..=104 => {
                let next = !a.duty.rest_hotkey_on;
                let key = if a.duty.rest_key == 0 {
                    duty::DEFAULT_REST_KEY
                } else {
                    a.duty.rest_key
                };
                a.bind_rest_hotkey(key, next);
                a.duty.save();
            }
            110..=148 => match x {
                226..=392 => RECORDING_KEY.set(true),
                398..=470 => {
                    a.bind_rest_hotkey(duty::DEFAULT_REST_KEY, true);
                    a.duty.save();
                }
                474..=534 => {
                    a.bind_rest_hotkey(0, false);
                    a.duty.save();
                }
                _ => {}
            },
            214..=256 => a.handle_menu_command(CMD_TOGGLE_AUTOSTART),
            258..=300 => a.handle_menu_command(CMD_TOGGLE_FULLSCREEN),
            302..=346 => {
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
        101 => a.config.pet_activity = slider_value_from_x(x, 240, 192, 0, 100) as u8,
        102 => a.config.pet_curiosity = slider_value_from_x(x, 240, 192, 0, 100) as u8,
        103 => a.config.pet_sleepy = slider_value_from_x(x, 240, 192, 0, 100) as u8,
        111 => a.config.patience = slider_value_from_x(x, 248, 212, 0, 100),
        112 => a.config.speed = slider_value_from_x(x, 248, 212, 20, 200),
        113 => a.config.radius = slider_value_from_x(x, 248, 212, 20, 300),
        201 => {
            let pct = (slider_value_from_x(x, 288, 184, 50, 200) / 5) * 5;
            *a.config.active_scale_mut() = pct as f32 / 100.0;
            a.ensure_buffer_size();
        }
        202 => {
            let dpct = slider_value_from_x(x, 240, 228, 10, 180);
            a.config.dot_scale = dpct as f32 / 30.0;
        }
        300 => {
            a.config.volume = slider_value_from_x(x, 230, 238, 0, 100) as u8;
            a.sync_audio_mix();
        }
        301..=304 => {
            let idx = (id - 301) as usize;
            let v = slider_value_from_x(x, 306, 114, 0, 100) as u8;
            a.config.set_category_volume(idx, v);
            a.sync_audio_mix();
        }
        401 => {
            a.duty.gap = slider_value_from_x(x, 294, 224, 0, 100);
        }
        _ => {}
    }
}

fn handle_wheel(a: &mut WinApp, page: usize, y: i32, steps: i32, shift: bool) -> bool {
    let mult = if shift { 5 } else { 1 };
    let d = steps * mult;
    match page {
        1 if a.config.work_mode == WorkMode::Pet && (104..=236).contains(&y) => {
            match ((y - 104) / 46).clamp(0, 2) {
                0 => a.config.pet_activity = (a.config.pet_activity as i32 + d).clamp(0, 100) as u8,
                1 => a.config.pet_curiosity = (a.config.pet_curiosity as i32 + d).clamp(0, 100) as u8,
                _ => a.config.pet_sleepy = (a.config.pet_sleepy as i32 + d).clamp(0, 100) as u8,
            }
            a.config.save();
            true
        }
        1 if a.config.work_mode == WorkMode::Follow && a.config.lazy && (108..=244).contains(&y) => {
            match ((y - 108) / 46).clamp(0, 2) {
                0 => a.config.patience = (a.config.patience + d).clamp(0, 100),
                1 => a.config.speed = (a.config.speed + d).clamp(20, 200),
                _ => a.config.radius = (a.config.radius + d).clamp(20, 300),
            }
            a.config.save();
            true
        }
        2 if (122..=156).contains(&y) => {
            let s = a.config.active_scale_mut();
            *s = ((*s * 100.).round() as i32 + steps * 5).clamp(50, 200) as f32 / 100.;
            a.ensure_buffer_size();
            a.config.save();
            true
        }
        2 if a.config.work_mode == WorkMode::Follow && (242..=276).contains(&y) => {
            a.config.dot_scale =
                ((a.config.dot_scale * 30.).round() as i32 + d).clamp(10, 180) as f32 / 30.;
            a.config.save();
            true
        }
        3 if (110..=148).contains(&y) => {
            a.config.volume = (a.config.volume as i32 + d).clamp(0, 100) as u8;
            a.sync_audio_mix();
            a.config.save();
            true
        }
        3 if (176..=358).contains(&y) => {
            let idx = (((y - 176) / 45) as usize).min(3);
            let (cur, _) = a.config.category_audio(idx);
            a.config.set_category_volume(idx, (cur as i32 + d).clamp(0, 100) as u8);
            a.sync_audio_mix();
            a.config.save();
            true
        }
        4 if (156..=194).contains(&y) => {
            a.duty.gap = (a.duty.gap + d).clamp(0, 100);
            a.duty.anchor = query_cursor_pos();
            a.relocate();
            a.duty.save();
            true
        }
        _ => false,
    }
}

#[test]
fn rest_hotkey_format_matches_default() {
    assert_eq!(key_text(duty::DEFAULT_REST_KEY), "Ctrl+Alt+S");
    assert_eq!(key_text(0), "未设置");
    assert_eq!(key_text(135), "F24");
}
