use super::*;
thread_local! {
 pub(super) static PAGE:Cell<usize>=const{Cell::new(0)};
 static KEY:Cell<i32>=const{Cell::new(-1)};
 static HOVER:Cell<i32>=const{Cell::new(-1)};
}
pub(super) fn select(i: usize) {
    PAGE.set(i);
    KEY.set(-1);
    HOVER.set(-1);
    redraw();
}
pub(super) fn cancel() {
    KEY.set(-1);
    HOVER.set(-1);
}
const ACTIONS: [&str; 13] = [
    "散步", "疾跑", "左爪", "右爪", "双爪", "伸展", "翻滚", "喵叫", "转圈", "晕倒", "加载", "打盹",
    "醒来",
];
fn key_text(n: u32) -> String {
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
fn icon(pm: &mut Pixmap, id: usize, x: f32, y: f32, z: f32) {
    let mut p = PathBuilder::new();
    let mut line = |pts: &[(i8, i8)]| {
        for (i, &(a, b)) in pts.iter().enumerate() {
            let (a, b) = (x + a as f32 * z, y + b as f32 * z);
            if i == 0 {
                p.move_to(a, b)
            } else {
                p.line_to(a, b)
            }
        }
    };
    match id {
        0 | 1 => {
            line(&[(-6, -6), (0, 0), (-6, 6)]);
            if id == 1 {
                line(&[(1, -6), (7, 0), (1, 6)]);
            }
        }
        2..=4 => {
            for offset in if id == 4 { &[-5, 5][..] } else { &[0][..] } {
                let f = if id == 4 { 0.64 } else { 1. };
                let xx = x + *offset as f32 * z;
                let v = z * f;
                for (a, b) in [(-5., -2.), (-2., -6.), (2., -6.), (5., -2.)] {
                    shape(
                        pm,
                        xx + (a - 1.5) * v,
                        y + (b - 1.7) * v,
                        3. * v,
                        3.6 * v,
                        1.5 * v,
                        240,
                    );
                }
                shape(pm, xx - 5. * v, y + v, 10. * v, 6.5 * v, 3. * v, 240);
            }
            return;
        }
        5 => {
            line(&[(-7, 7), (7, -7)]);
            line(&[(-7, 1), (-7, 7), (-1, 7)]);
            line(&[(1, -7), (7, -7), (7, -1)]);
        }
        6 | 8 => {
            line(&[
                (7, -1),
                (5, -5),
                (1, -7),
                (-4, -6),
                (-7, -2),
                (-7, 3),
                (-3, 7),
                (2, 7),
                (6, 4),
            ]);
            line(&[(2, -2), (7, -1), (8, -6)]);
            if id == 6 {
                line(&[(1, 3), (-2, 2), (-2, -1), (1, -2)]);
            }
        }
        7 => {
            line(&[(-7, -2), (-7, 2)]);
            line(&[(-3, -5), (-3, 5)]);
            line(&[(1, -8), (1, 8)]);
            line(&[(5, -4), (5, 4)]);
        }
        9 => {
            line(&[(-7, -5), (-2, 0)]);
            line(&[(-7, 0), (-2, -5)]);
            line(&[(2, -5), (7, 0)]);
            line(&[(2, 0), (7, -5)]);
            line(&[(-3, 6), (0, 4), (3, 6)]);
        }
        10 => {
            for i in 0..8 {
                let t = i as f32 * std::f32::consts::FRAC_PI_4;
                shape(
                    pm,
                    x + (6. * t.cos() - 1.4) * z,
                    y + (6. * t.sin() - 1.4) * z,
                    2.8 * z,
                    2.8 * z,
                    1.4 * z,
                    70 + i * 24,
                );
            }
            return;
        }
        11 => {
            line(&[(-8, -1), (-2, -1), (-8, 6), (-2, 6)]);
            line(&[(0, -8), (7, -8), (0, 0), (7, 0)]);
        }
        _ => {
            line(&[(-8, 5), (8, 5)]);
            line(&[(-5, 4), (-4, 1), (0, -1), (4, 1), (5, 4)]);
            line(&[(0, -8), (0, -5)]);
            line(&[(-7, -5), (-5, -3)]);
            line(&[(7, -5), (5, -3)]);
        }
    }
    let mut ink = Paint::default();
    ink.set_color_rgba8(240, 240, 240, 255);
    if let Some(path) = p.finish() {
        pm.stroke_path(
            &path,
            &ink,
            &tiny_skia::Stroke {
                width: 1.8 * z,
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }
}
fn action(x: i32, y: i32) -> i32 {
    if !(16..344).contains(&x) || !(205..495).contains(&y) {
        return -1;
    }
    let i = (y - 205) / 58 * 3 + (x - 16) / 110;
    if i >= 12 {
        12
    } else {
        i
    }
}
pub(super) fn draw(
    pm: &mut Pixmap,
    a: &WinApp,
    sx: f32,
    sy: f32,
    mut text: impl FnMut(i32, i32, &str, u8, i32, i32),
) {
    let z = sx.min(sy);
    let d = &a.duty;
    macro_rules! boxy {
        ($x:expr,$y:expr,$w:expr,$h:expr,$c:expr) => {
            shape(
                pm,
                ($x) as f32 * sx,
                ($y) as f32 * sy,
                ($w) as f32 * sx,
                ($h) as f32 * sy,
                8. * z,
                $c,
            )
        };
    }
    if PAGE.get() == 0 {
        boxy!(12, 54, 336, 107, 29);
        text(
            26,
            78,
            if a.paused { "已隐藏" } else { d.label() },
            246,
            16,
            600,
        );
        let is_pet = a.config.work_mode == WorkMode::Pet;
        boxy!(116, 64, 92, 28, if is_pet { 244 } else { 48 });
        text(
            132,
            78,
            if is_pet { "自由桌宠" } else { "鼠标跟随" },
            if is_pet { 15 } else { 242 },
            13,
            600,
        );
        text(
            218,
            78,
            if d.off {
                "休息中静音"
            } else if is_pet {
                if a.config.pet_lively {
                    "活泼桌宠"
                } else {
                    "慵懒桌宠"
                }
            } else if a.config.lazy {
                "慵懒跟随"
            } else {
                "灵敏跟随"
            },
            173,
            13,
            400,
        );
        boxy!(23, 101, 153, 45, 248);
        boxy!(183, 101, 153, 45, 53);
        text(
            68,
            123,
            if d.off {
                "恢复营业"
            } else {
                "暂停营业"
            },
            15,
            16,
            600,
        );
        text(
            228,
            123,
            if a.paused {
                "显示小猫"
            } else {
                "隐藏小猫"
            },
            250,
            16,
            600,
        );
        text(21, 184, "动作演示", 213, 15, 600);
        for (i, name) in ACTIONS.iter().enumerate() {
            let row = i as i32 / 3;
            let col = i as i32 % 3;
            let x = 16 + 110 * col;
            let y = 206 + 58 * row;
            boxy!(
                x,
                y,
                if i == 12 { 326 } else { 106 },
                53,
                if HOVER.get() == i as i32 { 56 } else { 30 }
            );
            let xx = if i == 12 { 150 } else { x + 28 };
            icon(pm, i, xx as f32 * sx, (y + 26) as f32 * sy, z);
            text(xx + 20, y + 26, name, 241, 15, 500);
        }
        text(24, 531, "退出程序", 204, 14, 400);
    } else if PAGE.get() == 3 {
        boxy!(12, 54, 336, 172, 29);
        text(25, 80, "显示器", 191, 14, 400);
        for (i, l) in ["当前", "主屏", "副屏"].iter().enumerate() {
            let x = 102 + i as i32 * 78;
            if d.screen == i as u8 {
                boxy!(x, 65, 68, 30, 238);
            }
            text(
                x + 20,
                80,
                l,
                if d.screen == i as u8 { 14 } else { 209 },
                14,
                500,
            );
        }
        text(25, 119, "休息位置", 206, 14, 500);
        for i in 0..9 {
            let x = 24 + (i % 3) * 31;
            let y = 137 + (i / 3) * 27;
            boxy!(x, y, 27, 23, if i == d.slot as i32 { 245 } else { 55 });
            shape(
                pm,
                (x as f32 + 13.5) * sx - 3. * z,
                (y as f32 + 11.5) * sy - 3. * z,
                6. * z,
                6. * z,
                3. * z,
                if i == d.slot as i32 { 18 } else { 152 },
            );
        }
        text(148, 137, "边距", 223, 14, 500);
        text(268, 137, &format!("{} px", d.gap), 237, 14, 500);
        boxy!(150, 169, 172, 4, 84);
        if d.gap > 0 {
            boxy!(150, 169, 172 * d.gap / 100, 4, 238);
        }
        shape(
            pm,
            (150. + 1.72 * d.gap as f32) * sx - 8. * z,
            171. * sy - 8. * z,
            16. * z,
            16. * z,
            8. * z,
            250,
        );
        text(148, 202, "自动避开任务栏", 149, 13, 400);
        boxy!(12, 234, 336, 121, 29);
        for (i, (l, on)) in [
            ("睡眠动画", d.animate),
            ("记住营业状态", d.remember),
            ("截图与录屏隐藏猫咪", d.exclude),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 255 + 39 * i as i32;
            text(26, y, l, 239, 15, 400);
            shape(
                pm,
                312. * sx - 20. * z,
                y as f32 * sy - 10. * z,
                40. * z,
                20. * z,
                10. * z,
                if on { 245 } else { 80 },
            );
            shape(
                pm,
                312. * sx + if on { 2. } else { -17. } * z,
                y as f32 * sy - 7.5 * z,
                15. * z,
                15. * z,
                7.5 * z,
                if on { 12 } else { 240 },
            );
        }
        boxy!(12, 373, 336, 50, 243);
        text(
            147,
            398,
            if d.off {
                "恢复营业"
            } else {
                "暂停营业"
            },
            16,
            16,
            600,
        );
        if !d.capture_ok {
            text(25, 455, "系统未能设置截图排除", 193, 14, 400);
        }
    } else {
        boxy!(12, 54, 336, 151, 29);
        text(26, 82, "互动音效", 240, 16, 500);
        let on = a.config.sound_enabled;
        boxy!(273, 67, 55, 29, if on { 240 } else { 55 });
        text(
            293,
            82,
            if on { "开" } else { "关" },
            if on { 12 } else { 218 },
            14,
            500,
        );
        text(26, 124, "音量", 210, 14, 500);
        text(271, 124, &format!("{}%", a.config.volume), 248, 14, 600);
        let width = 3 * a.config.volume as i32;
        boxy!(30, 151, 300, 4, 72);
        if width > 0 {
            boxy!(30, 151, width, 4, 246);
        }
        shape(
            pm,
            (30 + width) as f32 * sx - 8. * z,
            153. * sy - 8. * z,
            16. * z,
            16. * z,
            8. * z,
            250,
        );
        let available = on && !d.off && a.config.volume > 0;
        text(
            26,
            183,
            if d.off {
                "休息期间静音"
            } else if available {
                "试听猫叫"
            } else {
                "当前静音"
            },
            if available { 240 } else { 155 },
            13,
            500,
        );
        boxy!(12, 212, 336, 250, 29);
        text(25, 232, "全局快捷键", 240, 15, 600);
        for i in 0..duty::DEFAULT.len() {
            let y = 266 + i as i32 * 36;
            text(
                25,
                y,
                ["隐藏 / 显示", "暂停 / 营业", "灵敏 / 性格", "设置面板", "跟随 / 桌宠"][i],
                204,
                14,
                400,
            );
            boxy!(
                121,
                y - 14,
                150,
                28,
                if KEY.get() == i as i32 { 237 } else { 46 }
            );
            let val = if KEY.get() == i as i32 {
                "按下组合键…".to_string()
            } else if !d.bound[i] && d.keys[i] != 0 {
                "冲突 · 点击重设".into()
            } else {
                key_text(d.keys[i])
            };
            text(
                132,
                y,
                &val,
                if KEY.get() == i as i32 { 16 } else { 246 },
                13,
                500,
            );
            text(293, y, "清除", 185, 13, 400);
        }
        text(
            25,
            444,
            if !d.capture_ok {
                "系统未能设置截图排除"
            } else if d.note.is_empty() {
                "点击键位录入，Esc 取消"
            } else {
                &d.note
            },
            187,
            13,
            400,
        );
        text(
            25,
            486,
            concat!("PawStep  ·  ", env!("CARGO_PKG_VERSION")),
            166,
            13,
            500,
        );
        text(23, 531, "恢复默认键位", 205, 14, 400);
    }
    boxy!(251, 514, 96, 33, 248);
    text(282, 530, "完成", 12, 16, 600);
}
pub(super) fn registered(m: &MSG, a: &mut WinApp) -> bool {
    let recording = KEY.get();
    if recording < 0 {
        return false;
    }
    if m.wParam.0 == recording as usize + 1 {
        KEY.set(-1);
        a.duty.note = "已保存".into();
    } else {
        a.duty.note = "快捷键冲突，请换一个组合".into();
    }
    redraw();
    true
}
pub(super) unsafe fn key(m: &MSG, a: &mut WinApp) -> bool {
    let id = KEY.get();
    if id < 0 || !matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
        return false;
    }
    let v = m.wParam.0 as u32;
    if v == 27 {
        KEY.set(-1);
        a.duty.note.clear();
        redraw();
        return true;
    }
    if matches!(v,16..=18|91|92|160..=165) {
        return true;
    }
    let mut mods = 0;
    for (vk, flag) in [(17, 2), (18, 1), (16, 4), (91, 8), (92, 8)] {
        if windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(vk) < 0 {
            mods |= flag;
        }
    }
    if !matches!(v,32|48..=57|65..=90|112..=135) || mods == 0 && v < 112 {
        a.duty.note = "请用组合键或 F1–F24".into();
    } else if a.bind(id as usize, mods * 256 + v) {
        KEY.set(-1);
        a.duty.note = "已保存".into();
        a.duty.save();
    }
    redraw();
    true
}
pub(super) unsafe fn input(h: HWND, m: &MSG, a: &mut WinApp, x: i32, y: i32) -> bool {
    let down = matches!(m.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK);
    if m.message == WM_KEYDOWN && m.wParam.0 == 27 {
        let _ = DestroyWindow(h);
        return true;
    }
    if down && ((y < 50 && x > 305) || (y >= 510 && x >= 245)) {
        let _ = DestroyWindow(h);
        return true;
    }
    if PAGE.get() == 0 {
        let hit = action(x, y);
        if m.message == WM_MOUSEMOVE {
            if HOVER.replace(hit) != hit {
                redraw();
            }
            return false;
        }
        if !down {
            return false;
        }
        match (x, y) {
            (114..=210, 57..=97) => a.toggle_work_mode(),
            (212..=338, 57..=97) if !a.duty.off => toggle_follow(a),
            (23..=176, 101..=146) => a.toggle_duty(),
            (183..=336, 101..=146) => a.handle_menu_command(CMD_TOGGLE_PAUSE),
            (15..=110, 512..=550) => a.handle_menu_command(CMD_QUIT),
            _ if hit >= 0 => {
                drain_pending_raw_input(a.hwnd);
                a.demo(501 + hit as u32);
            }
            _ => {}
        }
    } else {
        if PAGE.get() == 4 {
            if down {
                KEY.set(-1);
                a.duty.note.clear();
            }
            if DRAG.get() == 501 || (down && (136..=169).contains(&y)) {
                if down {
                    DRAG.set(501);
                    let _ = SetCapture(h);
                }
                a.config.volume = ((x - 30 + 1) / 3).clamp(0, 100) as u8;
                a.audio.set_volume(a.config.volume);
                if m.message == WM_LBUTTONUP {
                    DRAG.set(0);
                    let _ = ReleaseCapture();
                    a.config.save();
                }
            } else if m.message == WM_MOUSEWHEEL && (108..=169).contains(&y) {
                let step = if m.wParam.0 & 4 != 0 { 5 } else { 1 };
                let delta = (m.wParam.0 >> 16) as i16 as i32;
                let (last, rem) = WHEEL.get();
                let sum = delta + if last == 501 { rem } else { 0 };
                WHEEL.set((501, sum % 120));
                if sum / 120 != 0 {
                    a.config.volume =
                        (a.config.volume as i32 + sum / 120 * step).clamp(0, 100) as u8;
                    a.audio.set_volume(a.config.volume);
                    a.config.save();
                }
            } else if down {
                match (x, y) {
                    (20..=334, 59..=103) => a.handle_menu_command(CMD_TOGGLE_SOUND),
                    (20..=140, 170..=202) if !a.duty.off && a.config.sound_enabled => {
                        a.audio.play_meow(1., 1.)
                    }
                    (120..=340, 248..=428) => {
                        let i = (((y - 248) / 36) as usize).min(duty::DEFAULT.len() - 1);
                        if x <= 272 {
                            KEY.set(i as i32);
                        } else if x >= 284 {
                            a.bind(i, 0);
                            a.duty.save();
                        }
                    }
                    (12..=157, 510..=551) => {
                        for i in 0..duty::DEFAULT.len() {
                            a.bind(i, 0);
                        }
                        for (i, v) in duty::DEFAULT.iter().enumerate() {
                            a.bind(i, *v);
                        }
                        a.duty.save();
                    }
                    _ => {}
                }
            } else {
                return false;
            }
            redraw();
            return true;
        }
        let dragging = DRAG.get() == 500;
        if !down && !dragging {
            return false;
        }
        if !matches!(
            m.message,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MOUSEMOVE | WM_LBUTTONUP
        ) {
            return false;
        }
        KEY.set(-1);
        a.duty.note.clear();
        let mut move_cat = false;
        if dragging || (down && x >= 136 && (152..=190).contains(&y)) {
            if down {
                DRAG.set(500);
                let _ = SetCapture(h);
            }
            a.duty.gap = ((x - 150) * 100 + 86).div_euclid(172).clamp(0, 100);
            if m.message != WM_LBUTTONUP {
                redraw();
                return true;
            }
            DRAG.set(0);
            let _ = ReleaseCapture();
            move_cat = true;
        } else if down {
            match (x, y) {
                (98..=337, 60..=100) => {
                    a.duty.screen = ((x - 98) / 78).min(2) as u8;
                    move_cat = true;
                }
                (22..=116, 135..=218) => {
                    a.duty.slot = (((y - 135) / 27).min(2) * 3 + ((x - 22) / 31).min(2)) as u8;
                    move_cat = true;
                }
                (_, 235..=273) => {
                    a.duty.animate = !a.duty.animate;
                    a.render_due = 0.;
                }
                (_, 274..=312) => a.duty.remember = !a.duty.remember,
                (_, 313..=353) => {
                    a.duty.exclude = !a.duty.exclude;
                    a.set_capture();
                }
                (12..=348, 373..=423) => a.toggle_duty(),
                _ => {}
            }
        }
        if move_cat {
            a.duty.anchor = query_cursor_pos();
            a.relocate();
        }
        a.duty.save();
    }
    redraw();
    true
}

#[test]
fn keys_match_control_actions() {
    assert_eq!(
        duty::DEFAULT.map(key_text),
        [
            "Ctrl+Alt+P",
            "Ctrl+Alt+S",
            "Ctrl+Alt+L",
            "Ctrl+Alt+M",
            "Ctrl+Alt+D"
        ]
    );
    assert_eq!(key_text(0), "未设置");
    assert_eq!(key_text(135), "F24");
}
