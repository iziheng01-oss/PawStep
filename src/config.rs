use std::fs;
use std::path::PathBuf;

use crate::contracts::{Character, Tuning};
use crate::rig::CoatKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkMode {
    /// Original cursor-following companion (sensitive or lazy).
    Follow,
    /// Autonomous desktop pet with attention interaction, tap animations and pose overlays.
    Pet,
}

impl WorkMode {
    pub fn id(self) -> &'static str {
        match self {
            WorkMode::Follow => "follow",
            WorkMode::Pet => "pet",
        }
    }

    pub fn from_id(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "pet" | "desktop_pet" => WorkMode::Pet,
            _ => WorkMode::Follow,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorMode {
    /// Swap arrow/hand to a tiny precision dot (default: clean cooperation with cat).
    ReplaceDot,
    /// Hide arrow/hand completely so only the cat is visible (like the web playground).
    HideCursor,
    /// Keep the full standard Windows cursor visible and have the cat chase beside it.
    Follow,
}

impl CursorMode {
    pub fn id(self) -> &'static str {
        match self {
            CursorMode::ReplaceDot => "replace_dot",
            CursorMode::HideCursor => "hide_cursor",
            CursorMode::Follow => "follow",
        }
    }

    pub fn from_id(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "hide_cursor" | "hide" | "hidden" => CursorMode::HideCursor,
            "follow" | "keep" => CursorMode::Follow,
            _ => CursorMode::ReplaceDot,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub work_mode: WorkMode,
    pub scale: f32,
    pub pet_scale: f32,
    pub lazy: bool,
    pub patience: i32,
    pub speed: i32,
    pub radius: i32,
    pub playful: bool,
    pub economy: bool,
    pub pet_lively: bool,
    pub pet_activity: u8,
    pub pet_curiosity: u8,
    pub pet_sleepy: u8,
    /// Attention mechanism: nearby cursor lingering/moving attracts the cat to interact.
    pub pet_attention: bool,
    /// When true, cat body passes clicks through (view-only); when false, left/right/wheel work on cat.
    pub pet_click_through: bool,
    /// 0 = all monitors, 1 = primary monitor, 2 = current monitor (default).
    pub pet_screens: u8,
    pub dot_scale: f32,
    pub dot_style: u8,
    pub coat: CoatKind,
    pub cursor_mode: CursorMode,
    pub click_ripple: bool,
    pub sound_enabled: bool,
    pub volume: u8,
    pub system_volume_meow: bool,
    pub vol_meow: u8,
    pub mute_meow: bool,
    pub vol_action: u8,
    pub mute_action: bool,
    pub vol_purr: u8,
    pub mute_purr: bool,
    pub vol_sleep: u8,
    pub mute_sleep: bool,
    pub pause_in_fullscreen: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            work_mode: WorkMode::Follow,
            scale: 1.0,
            pet_scale: 1.0,
            lazy: true,
            patience: 60,
            speed: 100,
            radius: 100,
            playful: true,
            economy: true,
            pet_lively: true,
            pet_activity: 70,
            pet_curiosity: 50,
            pet_sleepy: 30,
            pet_attention: true,
            pet_click_through: false,
            pet_screens: 2,
            dot_scale: 1.0,
            dot_style: 0,
            coat: CoatKind::Black,
            cursor_mode: CursorMode::ReplaceDot,
            click_ripple: true,
            sound_enabled: true,
            volume: 100,
            system_volume_meow: true,
            vol_meow: 100,
            mute_meow: false,
            vol_action: 100,
            mute_action: false,
            vol_purr: 100,
            mute_purr: false,
            vol_sleep: 35,
            mute_sleep: true,
            pause_in_fullscreen: true,
        }
    }
}

impl AppConfig {
    pub fn active_scale(&self) -> f32 {
        match self.work_mode {
            WorkMode::Follow => self.scale,
            WorkMode::Pet => self.pet_scale,
        }
    }

    pub fn active_scale_mut(&mut self) -> &mut f32 {
        match self.work_mode {
            WorkMode::Follow => &mut self.scale,
            WorkMode::Pet => &mut self.pet_scale,
        }
    }

    pub fn pet_character(&self) -> Character {
        Character {
            lively: self.pet_lively,
            activity: self.pet_activity.min(100),
            curiosity: self.pet_curiosity.min(100),
            sleepy: self.pet_sleepy.min(100),
            social: self.pet_attention,
            // Attention mechanism replaces old flee/avoid logic in desktop pet mode.
            avoid: false,
        }
    }

    #[allow(dead_code)]
    pub fn pet_tuning(&self) -> Tuning {
        Tuning::default()
    }

    pub fn reset_pet_defaults(&mut self) {
        self.pet_lively = true;
        self.pet_activity = 70;
        self.pet_curiosity = 50;
        self.pet_sleepy = 30;
        self.pet_attention = true;
        self.pet_click_through = false;
        self.pet_screens = 2;
    }

    pub fn reset_follow_defaults(&mut self) {
        self.lazy = true;
        self.patience = 60;
        self.speed = 100;
        self.radius = 100;
        self.playful = true;
        self.economy = true;
    }

    pub fn reset_audio_defaults(&mut self) {
        self.sound_enabled = true;
        self.volume = 100;
        self.system_volume_meow = true;
        self.vol_meow = 100;
        self.mute_meow = false;
        self.vol_action = 100;
        self.mute_action = false;
        self.vol_purr = 100;
        self.mute_purr = false;
        self.vol_sleep = 35;
        self.mute_sleep = true;
    }

    pub fn category_audio(&self, idx: usize) -> (u8, bool) {
        match idx {
            0 => (self.vol_meow, self.mute_meow),
            1 => (self.vol_action, self.mute_action),
            2 => (self.vol_purr, self.mute_purr),
            _ => (self.vol_sleep, self.mute_sleep),
        }
    }

    pub fn set_category_volume(&mut self, idx: usize, val: u8) {
        let v = val.min(100);
        match idx {
            0 => self.vol_meow = v,
            1 => self.vol_action = v,
            2 => self.vol_purr = v,
            _ => self.vol_sleep = v,
        }
    }

    pub fn toggle_category_mute(&mut self, idx: usize) {
        match idx {
            0 => self.mute_meow = !self.mute_meow,
            1 => self.mute_action = !self.mute_action,
            2 => self.mute_purr = !self.mute_purr,
            _ => self.mute_sleep = !self.mute_sleep,
        }
    }

    pub fn config_path() -> Option<PathBuf> {
        #[cfg(windows)]
        {
            std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .map(|p| p.join("PawStep").join("config.ini"))
        }
        #[cfg(not(windows))]
        {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join(".config").join("PawStep").join("config.ini"))
        }
    }

    pub fn parse_str(content: &str) -> Self {
        let mut cfg = Self::default();
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim();
                let v = v.trim();
                match k {
                    "work_mode" => cfg.work_mode = WorkMode::from_id(v),
                    "lazy" => cfg.lazy = parse_bool(v, true),
                    "patience" => cfg.patience = v.parse::<i32>().unwrap_or(60).clamp(0, 100),
                    "speed" => cfg.speed = v.parse::<i32>().unwrap_or(100).clamp(20, 200),
                    "radius" => cfg.radius = v.parse::<i32>().unwrap_or(100).clamp(20, 300),
                    "playful" => cfg.playful = parse_bool(v, true),
                    "economy" => cfg.economy = parse_bool(v, true),
                    "pet_lively" => cfg.pet_lively = parse_bool(v, true),
                    "pet_activity" => cfg.pet_activity = v.parse::<u32>().unwrap_or(70).min(100) as u8,
                    "pet_curiosity" => cfg.pet_curiosity = v.parse::<u32>().unwrap_or(50).min(100) as u8,
                    "pet_sleepy" => cfg.pet_sleepy = v.parse::<u32>().unwrap_or(30).min(100) as u8,
                    "pet_attention" | "pet_social" => cfg.pet_attention = parse_bool(v, true),
                    "pet_click_through" => cfg.pet_click_through = parse_bool(v, false),
                    "pet_interact" => {
                        if let Ok(n) = v.parse::<u8>() {
                            cfg.pet_click_through = n == 0;
                        }
                    }
                    "pet_screens" => cfg.pet_screens = v.parse::<u8>().unwrap_or(2).min(2),
                    "scale" => {
                        if let Ok(s) = v.parse::<f32>() {
                            if s.is_finite() {
                                cfg.scale = s.clamp(0.5, 2.5);
                            }
                        }
                    }
                    "pet_scale" => {
                        if let Ok(s) = v.parse::<f32>() {
                            if s.is_finite() {
                                cfg.pet_scale = s.clamp(0.5, 2.5);
                            }
                        }
                    }
                    "dot_scale" => {
                        cfg.dot_scale = v
                            .parse::<f32>()
                            .ok()
                            .filter(|n| n.is_finite())
                            .unwrap_or(1.0)
                            .clamp(0.3, 6.0)
                    }
                    "dot_style" => cfg.dot_style = v.parse::<u8>().unwrap_or(0).min(3),
                    "coat" => cfg.coat = CoatKind::from_id(v),
                    "cursor_mode" => cfg.cursor_mode = CursorMode::from_id(v),
                    "click_ripple" => cfg.click_ripple = parse_bool(v, true),
                    "volume" => cfg.volume = v.parse::<u32>().unwrap_or(100).min(100) as u8,
                    "sound_enabled" => cfg.sound_enabled = parse_bool(v, true),
                    "system_volume_meow" => cfg.system_volume_meow = parse_bool(v, true),
                    "vol_meow" => cfg.vol_meow = v.parse::<u32>().unwrap_or(100).min(100) as u8,
                    "mute_meow" => cfg.mute_meow = parse_bool(v, false),
                    "vol_action" => cfg.vol_action = v.parse::<u32>().unwrap_or(100).min(100) as u8,
                    "mute_action" => cfg.mute_action = parse_bool(v, false),
                    "vol_purr" => cfg.vol_purr = v.parse::<u32>().unwrap_or(100).min(100) as u8,
                    "mute_purr" => cfg.mute_purr = parse_bool(v, false),
                    "vol_sleep" => cfg.vol_sleep = v.parse::<u32>().unwrap_or(35).min(100) as u8,
                    "mute_sleep" => cfg.mute_sleep = parse_bool(v, true),
                    "pause_in_fullscreen" => cfg.pause_in_fullscreen = parse_bool(v, true),
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn serialize(&self) -> String {
        let body = format!(
            concat!(
                "# PawStep v0.5 configuration\n",
                "work_mode={}\nscale={:.2}\npet_scale={:.2}\ndot_scale={:.5}\ndot_style={}\n",
                "coat={}\ncursor_mode={}\nclick_ripple={}\npause_in_fullscreen={}\n"
            ),
            self.work_mode.id(),
            self.scale,
            self.pet_scale,
            self.dot_scale,
            self.dot_style,
            self.coat.id(),
            self.cursor_mode.id(),
            self.click_ripple,
            self.pause_in_fullscreen,
        );
        let audio = format!(
            concat!(
                "sound_enabled={}\nvolume={}\nsystem_volume_meow={}\n",
                "vol_meow={}\nmute_meow={}\nvol_action={}\nmute_action={}\n",
                "vol_purr={}\nmute_purr={}\nvol_sleep={}\nmute_sleep={}\n"
            ),
            self.sound_enabled,
            self.volume,
            self.system_volume_meow,
            self.vol_meow,
            self.mute_meow,
            self.vol_action,
            self.mute_action,
            self.vol_purr,
            self.mute_purr,
            self.vol_sleep,
            self.mute_sleep,
        );
        let behavior = format!(
            "lazy={}\npatience={}\nspeed={}\nradius={}\nplayful={}\neconomy={}\n",
            self.lazy, self.patience, self.speed, self.radius, self.playful, self.economy
        );
        let pet = format!(
            concat!(
                "pet_lively={}\npet_activity={}\npet_curiosity={}\npet_sleepy={}\n",
                "pet_attention={}\npet_click_through={}\npet_screens={}\n"
            ),
            self.pet_lively,
            self.pet_activity,
            self.pet_curiosity,
            self.pet_sleepy,
            self.pet_attention,
            self.pet_click_through,
            self.pet_screens,
        );
        body + &audio + &behavior + &pet
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        if let Some(dir) = path.parent() {
            if let Some(base) = dir.parent() {
                migrate_config(&base.join("cat-cursor"), dir);
            }
        }
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::parse_str(&content)
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, self.serialize());
    }
}

fn parse_bool(v: &str, default: bool) -> bool {
    match v.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => default,
    }
}

fn migrate_config(old: &std::path::Path, new: &std::path::Path) {
    if new.exists() || !old.is_dir() {
        return;
    }
    let tmp = new.with_file_name(format!("PawStep.migrate-{}", std::process::id()));
    if fs::create_dir(&tmp).is_err() {
        return;
    }
    for file in ["config.ini", "duty.ini", "panel.ini"] {
        let source = old.join(file);
        if source.is_file() && fs::copy(source, tmp.join(file)).is_err() {
            return;
        }
    }
    let _ = fs::rename(tmp, new);
}

#[test]
fn migration_preserves_original_and_existing_profiles() {
    let base = std::env::temp_dir().join(format!("pawstep-test-{}", std::process::id()));
    let src = base.join("old");
    let dst = base.join("PawStep");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir(&base).unwrap();
    fs::create_dir(&src).unwrap();
    fs::write(src.join("config.ini"), "scale=0.7").unwrap();
    migrate_config(&src, &dst);
    assert_eq!(
        fs::read_to_string(dst.join("config.ini")).unwrap(),
        "scale=0.7"
    );
    fs::write(dst.join("config.ini"), "scale=1").unwrap();
    migrate_config(&src, &dst);
    assert_eq!(
        fs::read_to_string(dst.join("config.ini")).unwrap(),
        "scale=1"
    );
    assert_eq!(
        fs::read_to_string(src.join("config.ini")).unwrap(),
        "scale=0.7"
    );
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn pet_and_audio_channel_settings_round_trip() {
    let mut cfg = AppConfig::default();
    assert_eq!(cfg.pet_screens, 2, "pet mode must default to current screen");
    assert!(cfg.mute_sleep, "sleep breathing channel defaults to muted");
    cfg.work_mode = WorkMode::Pet;
    cfg.scale = 1.25;
    cfg.pet_scale = 0.85;
    cfg.pet_lively = false;
    cfg.pet_activity = 35;
    cfg.pet_curiosity = 60;
    cfg.pet_sleepy = 0;
    cfg.pet_attention = false;
    cfg.pet_click_through = true;
    cfg.pet_screens = 1;
    cfg.system_volume_meow = false;
    cfg.vol_meow = 80;
    cfg.mute_meow = true;
    cfg.vol_action = 65;
    cfg.vol_purr = 40;
    cfg.vol_sleep = 20;
    cfg.mute_sleep = false;

    let parsed = AppConfig::parse_str(&cfg.serialize());
    assert_eq!(parsed.work_mode, WorkMode::Pet);
    assert!((parsed.scale - 1.25).abs() < 0.01);
    assert!((parsed.pet_scale - 0.85).abs() < 0.01);
    assert_eq!(parsed.pet_sleepy, 0);
    assert!(!parsed.pet_attention);
    assert!(parsed.pet_click_through);
    assert_eq!(parsed.pet_screens, 1);
    assert!(!parsed.system_volume_meow);
    assert_eq!(parsed.vol_meow, 80);
    assert!(parsed.mute_meow);
    assert_eq!(parsed.vol_action, 65);
    assert_eq!(parsed.vol_purr, 40);
    assert_eq!(parsed.vol_sleep, 20);
    assert!(!parsed.mute_sleep);
}
