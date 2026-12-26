use super::*;
use crate::pet::{Area, Point};
use windows::Win32::Foundation::RECT;
use windows::Win32::{
    Foundation::BOOL,
    Graphics::Gdi::{EnumDisplayMonitors, HMONITOR},
    UI::{
        Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_NOREPEAT},
        WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE},
    },
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Phase {
    Work,
    Out,
    Settling,
    Sleep,
    Wake,
    Stretch,
    Back,
    Demo,
}

/// 3 Global Hotkeys:
/// 0: Pause / Resume duty (`Ctrl+Alt+S`, id=1)
/// 1: Follow / Desktop Pet (`Ctrl+Alt+D`, id=2)
/// 2: Lazy / Sensitive follow (`Ctrl+Alt+L`, id=3)
pub(super) const DEFAULT_KEYS: [u32; 3] = [0x353, 0x344, 0x34C];

pub(super) struct Duty {
    pub off: bool,
    pub phase: Phase,
    pub remember: bool,
    pub animate: bool,
    pub exclude: bool,
    pub screen: u8,
    pub slot: u8,
    pub gap: i32,
    pub keys: [u32; 3],
    pub key_on: [bool; 3],
    pub bound: [bool; 3],
    pub capture_ok: bool,
    pub note: String,
    pub anchor: (f32, f32),
    pub destination: (f32, f32),
    pub elapsed: f32,
    pub demo_time: f32,
}

impl Duty {
    pub fn load() -> Self {
        let mut d = Self {
            off: false,
            phase: Phase::Work,
            remember: false,
            animate: true,
            exclude: true,
            screen: 0,
            slot: 8,
            gap: 16,
            keys: DEFAULT_KEYS,
            key_on: [true; 3],
            bound: [false; 3],
            capture_ok: true,
            note: String::new(),
            anchor: query_cursor_pos(),
            destination: (0., 0.),
            elapsed: 0.,
            demo_time: 0.,
        };
        if let Some(body) = AppConfig::config_path()
            .and_then(|p| std::fs::read_to_string(p.with_file_name("duty.ini")).ok())
        {
            for line in body.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    let Ok(n) = v.parse::<u32>() else {
                        continue;
                    };
                    match k {
                        "remember" => d.remember = n != 0,
                        "off" => d.off = n != 0,
                        "animate" => d.animate = n != 0,
                        "exclude" => d.exclude = n != 0,
                        "screen" => d.screen = n.min(2) as u8,
                        "slot" => d.slot = n.min(8) as u8,
                        "gap" => d.gap = n.min(100) as i32,
                        "rest_key" => d.keys[0] = n & 4095,
                        "mode_key" => d.keys[1] = n & 4095,
                        "style_key" => d.keys[2] = n & 4095,
                        "rest_hotkey_on" => d.key_on[0] = n != 0,
                        "mode_hotkey_on" => d.key_on[1] = n != 0,
                        "style_hotkey_on" => d.key_on[2] = n != 0,
                        _ => {}
                    }
                }
            }
        }
        for i in 0..3 {
            if d.keys[i] == 0 {
                d.key_on[i] = false;
            }
        }
        d.off &= d.remember;
        d
    }

    pub fn save(&self) {
        if let Some(p) = AppConfig::config_path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let data = format!(
                concat!(
                    "remember={}\noff={}\nanimate={}\nexclude={}\n",
                    "screen={}\nslot={}\ngap={}\n",
                    "rest_key={}\nmode_key={}\nstyle_key={}\n",
                    "rest_hotkey_on={}\nmode_hotkey_on={}\nstyle_hotkey_on={}\n"
                ),
                self.remember as u8,
                (self.off && self.remember) as u8,
                self.animate as u8,
                self.exclude as u8,
                self.screen,
                self.slot,
                self.gap,
                self.keys[0],
                self.keys[1],
                self.keys[2],
                self.key_on[0] as u8,
                self.key_on[1] as u8,
                self.key_on[2] as u8,
            );
            let _ = std::fs::write(p.with_file_name("duty.ini"), data);
        }
    }

    pub fn label(&self) -> &'static str {
        match self.phase {
            Phase::Work => "营业中",
            Phase::Out => "正在去休息",
            Phase::Settling => "正在趴下",
            Phase::Sleep => "休息中",
            Phase::Wake | Phase::Stretch => "正在起床",
            Phase::Back => "正在返回",
            Phase::Demo => "动作演示",
        }
    }

    pub fn phase(&mut self, p: Phase) {
        self.phase = p;
        self.elapsed = 0.;
        panel::redraw();
    }

    pub fn active(&self) -> bool {
        self.phase != Phase::Work
    }
}

unsafe extern "system" fn workareas(h: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> BOOL {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(h, &mut m).as_bool() {
        (*(p.0 as *mut Vec<MONITORINFO>)).push(m);
    }
    BOOL(1)
}

fn point(d: &Duty, scale: f32) -> (f32, f32) {
    let mut v: Vec<MONITORINFO> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(workareas),
            LPARAM(&mut v as *mut _ as isize),
        );
    }
    let Some(m) = v
        .iter()
        .find(|m| match d.screen {
            1 => m.dwFlags & 1 != 0,
            2 => m.dwFlags & 1 == 0,
            _ => {
                let r = m.rcMonitor;
                d.anchor.0 >= r.left as f32
                    && d.anchor.0 < r.right as f32
                    && d.anchor.1 >= r.top as f32
                    && d.anchor.1 < r.bottom as f32
            }
        })
        .or_else(|| v.iter().find(|m| m.dwFlags & 1 != 0))
        .or(v.first())
    else {
        return d.anchor;
    };
    let r = m.rcWork;
    let z = query_dpi_scale_at(r.left, r.top);
    let s = (scale * z * BASE_RENDER_SCALE).clamp(0.55, 4.5);
    let axis = |lo: i32, hi: i32, i: u8, margin: f32| {
        let mid = (lo + hi) as f32 / 2.;
        let a = (margin * s + d.gap as f32).min((hi - lo) as f32 / 2.);
        match i {
            0 => lo as f32 + a,
            1 => mid,
            _ => hi as f32 - a,
        }
    };
    (
        axis(r.left, r.right, d.slot % 3, 72.),
        axis(r.top, r.bottom, d.slot / 3, 48.),
    )
}

pub(super) fn work_areas(mode: u8, anchor: (f32, f32)) -> Vec<Area> {
    let mut v: Vec<MONITORINFO> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(workareas),
            LPARAM(&mut v as *mut _ as isize),
        );
    }
    let to_area = |m: &MONITORINFO| Area {
        min: Point {
            x: m.rcWork.left as f32,
            y: m.rcWork.top as f32,
        },
        max: Point {
            x: m.rcWork.right as f32,
            y: m.rcWork.bottom as f32,
        },
    };
    match mode {
        1 => v
            .iter()
            .find(|m| m.dwFlags & 1 != 0)
            .or_else(|| v.first())
            .map(|m| vec![to_area(m)])
            .unwrap_or_default(),
        2 => v
            .iter()
            .find(|m| {
                let r = m.rcMonitor;
                anchor.0 >= r.left as f32
                    && anchor.0 < r.right as f32
                    && anchor.1 >= r.top as f32
                    && anchor.1 < r.bottom as f32
            })
            .or_else(|| v.iter().find(|m| m.dwFlags & 1 != 0))
            .or_else(|| v.first())
            .map(|m| vec![to_area(m)])
            .unwrap_or_default(),
        _ => v.iter().map(to_area).collect(),
    }
}

impl WinApp {
    pub(super) fn set_capture(&mut self) {
        let mode = if self.duty.exclude {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        self.duty.capture_ok = unsafe {
            SetWindowDisplayAffinity(self.hwnd, mode).is_ok()
                & SetWindowDisplayAffinity(self.away_hwnd, mode).is_ok()
        };
    }

    pub(super) fn bind_hotkey(&mut self, i: usize, key: u32, enabled: bool) -> bool {
        if i >= DEFAULT_KEYS.len() {
            return false;
        }
        let id = i as i32 + 1;
        let old_key = self.duty.keys[i];
        let was_bound = self.duty.bound[i];
        if self.hwnd.is_invalid() {
            self.duty.keys[i] = key;
            self.duty.key_on[i] = enabled && key != 0;
            self.duty.bound[i] = enabled && key != 0;
            return true;
        }
        unsafe {
            if was_bound {
                let _ = UnregisterHotKey(self.hwnd, id);
            }
            let register = |n: u32| {
                RegisterHotKey(
                    self.hwnd,
                    id,
                    HOT_KEY_MODIFIERS(n >> 8) | MOD_NOREPEAT,
                    n & 255,
                )
                .is_ok()
            };
            if !enabled || key == 0 {
                self.duty.bound[i] = false;
                self.duty.key_on[i] = false;
                if key != 0 {
                    self.duty.keys[i] = key;
                }
                self.duty.note.clear();
                return true;
            }
            let dup = self
                .duty
                .keys
                .iter()
                .enumerate()
                .any(|(j, &v)| j != i && self.duty.key_on[j] && v == key);
            if dup || !register(key) {
                self.duty.bound[i] = was_bound && old_key != 0 && register(old_key);
                self.duty.note = "快捷键冲突，请换一个组合".into();
                return false;
            }
            self.duty.keys[i] = key;
            self.duty.key_on[i] = true;
            self.duty.bound[i] = true;
            self.duty.note = "已保存".into();
            true
        }
    }

    pub(super) fn check_destination(&mut self) {
        if self.duty.destination != point(&self.duty, self.config.scale) {
            self.begin_trip(true);
        }
    }

    pub(super) fn relocate(&mut self) {
        self.duty.destination = point(&self.duty, self.config.scale);
        if self.duty.off {
            self.begin_trip(true);
        }
    }

    pub(super) fn begin_trip(&mut self, off: bool) {
        self.cancel_drag();
        self.cancel_pet_interaction();
        self.controller.reset_for_trip();
        self.controller.alert();
        self.controller
            .clear_modal_frozen_action(if off { ClipId::Idle } else { ClipId::Wake });
        self.chase.reset(self.controller.aim());
        self.ripples.clear();
        self.render_due = 0.;
        self.duty.off = off;
        if off {
            self.duty.destination = point(&self.duty, self.config.scale);
            self.duty.phase(Phase::Out);
        } else {
            self.controller.trigger(ClipId::Wake);
            self.duty.phase(Phase::Wake);
        }
        self.duty.save();
        self.set_away_visibility(false);
        self.sync_cursor_replacement();
        self.audio.set_enabled(false);
    }

    pub(super) fn toggle_duty(&mut self) {
        if !self.duty.off {
            self.duty.anchor = query_cursor_pos();
        }
        self.begin_trip(!self.duty.off);
    }

    pub(super) fn demo(&mut self, cmd: u32) {
        let Some(clip) = menu_cmd_to_demo_clip(cmd) else {
            return;
        };
        self.cancel_drag();
        self.cancel_pet_interaction();
        self.ripples.clear();
        self.controller.reset_for_trip();
        self.controller.clear_modal_frozen_action(clip);
        let (x, y) = self.controller.aim();
        self.controller.sync_cursor_silent(x, y, self.now_ms());
        self.controller.trigger(clip);
        self.duty.demo_time = match clip {
            ClipId::Run | ClipId::Walk => 3.1,
            ClipId::Loading => 4.2,
            ClipId::Stretch => 2.6,
            ClipId::LieDown => 3.4,
            _ => clip.duration().max(1.35) + 0.45,
        };
        self.duty.phase(Phase::Demo);
        self.set_away_visibility(false);
        self.sync_cursor_replacement();
        self.paused = false;
        self.set_visibility(!self.hidden_by_fullscreen);
        self.audio
            .set_enabled(self.config.sound_enabled && !self.duty.off);
        self.render_due = 0.;
    }

    pub(super) fn advance_duty(&mut self, dt: f32, now: f64, p: (f32, f32)) {
        let scale = self.total_scale();
        self.duty.elapsed += dt;
        let t = self.duty.elapsed;
        match self.duty.phase {
            Phase::Out => {
                if self
                    .chase
                    .trip(&mut self.controller, self.duty.destination, scale, dt, now)
                {
                    self.controller.nap();
                    self.duty.phase(Phase::Settling);
                }
            }
            Phase::Settling if self.controller.sleep_settled() => {
                self.duty.phase(Phase::Sleep);
                self.render_due = 0.;
            }
            Phase::Sleep => {
                if self.duty.animate {
                    self.controller.flourish = if t % 9. < 1.5 { (t % 9.) / 1.5 } else { 0. };
                }
            }
            Phase::Demo if t >= self.duty.demo_time => {
                if self.duty.off {
                    self.begin_trip(true);
                } else if self.config.work_mode == WorkMode::Pet {
                    self.controller.reset_for_trip();
                    self.controller.clear_modal_frozen_action(ClipId::Idle);
                    let cur = self.controller.root_screen();
                    self.pet.sync_position(Point { x: cur.0, y: cur.1 });
                    self.duty.phase(Phase::Work);
                    self.sync_cursor_replacement();
                    self.audio.set_enabled(self.config.sound_enabled);
                } else {
                    self.controller.reset_for_trip();
                    self.controller.clear_modal_frozen_action(ClipId::Idle);
                    self.chase.reset(self.controller.aim());
                    self.duty.phase(Phase::Back);
                }
            }
            Phase::Wake if t > 0.76 => {
                self.controller.trigger(ClipId::Stretch);
                self.duty.phase(Phase::Stretch);
            }
            Phase::Stretch if t > 1.1 => {
                self.controller.drop_grab();
                if self.config.work_mode == WorkMode::Pet {
                    let cur = self.controller.root_screen();
                    self.pet.sync_position(Point { x: cur.0, y: cur.1 });
                    self.duty.phase(Phase::Work);
                    self.sync_cursor_replacement();
                    self.audio.set_enabled(self.config.sound_enabled);
                } else {
                    self.duty.phase(Phase::Back);
                }
            }
            Phase::Back => {
                let target = panel::parking(p.0, p.1, scale).unwrap_or(p);
                if self
                    .chase
                    .trip(&mut self.controller, target, scale, dt, now)
                    || (t > 5. && self.config.lazy)
                {
                    self.chase.reset(self.controller.aim());
                    self.controller.reset_gestures();
                    self.controller.rest_schedule = None;
                    self.duty.phase(Phase::Work);
                    self.sync_cursor_replacement();
                    self.audio.set_enabled(self.config.sound_enabled);
                }
            }
            _ => {}
        }
    }
}
