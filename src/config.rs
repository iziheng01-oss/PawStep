use std::fs;
use std::path::PathBuf;

use crate::contracts::{Character, Tuning};
use crate::rig::CoatKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkMode {
    /// Original cursor-following companion (sensitive or lazy).
    Follow,
    /// Autonomous desktop pet with direct interaction, grab/toss physics and pose overlays.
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
    pub pet_social: bool,
    pub pet_avoid: bool,
    /// 0 = pass-through, 1 = light watch/approach, 2 = full direct interaction (default).
    pub pet_interact: u8,
    pub pet_power: u8,
    pub pet_sway: u8,
    pub pet_bounce: u8,
    /// 0 = all monitors (default), 1 = primary monitor, 2 = current monitor.
    pub pet_screens: u8,
    pub dot_scale: f32,
    pub dot_style: u8,
    pub coat: CoatKind,
    pub cursor_mode: CursorMode,
    pub click_ripple: bool,
    pub sound_enabled: bool,
    pub volume: u8,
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
            pet_social: true,
            pet_avoid: true,
            pet_interact: 2,
            pet_power: 100,
            pet_sway: 100,
            pet_bounce: 30,
            pet_screens: 0,
            dot_scale: 1.0,
            dot_style: 0,
            coat: CoatKind::Black,
            cursor_mode: CursorMode::ReplaceDot,
            click_ripple: true,
            sound_enabled: true,
            volume: 100,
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
            social: self.pet_social && self.pet_interact > 0,
            avoid: self.pet_avoid,
        }
    }

    pub fn pet_tuning(&self) -> Tuning {
        Tuning {
            power: (self.pet_power as f32 / 100.0).clamp(0.0, 2.0),
            sway: (self.pet_sway as f32 / 100.0).clamp(0.0, 2.0),
            bounce: (self.pet_bounce as f32 / 100.0).clamp(0.0, 0.85),
        }
    }

    pub fn reset_pet_defaults(&mut self) {
        self.pet_lively = true;
        self.pet_activity = 70;
        self.pet_curiosity = 50;
        self.pet_sleepy = 30;
        self.pet_social = true;
        self.pet_avoid = true;
        self.pet_interact = 2;
        self.pet_power = 100;
        self.pet_sway = 100;
        self.pet_bounce = 30;
        self.pet_screens = 0;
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
                    "pet_social" => cfg.pet_social = parse_bool(v, true),
                    "pet_avoid" => cfg.pet_avoid = parse_bool(v, true),
                    "pet_interact" => cfg.pet_interact = v.parse::<u8>().unwrap_or(2).min(2),
                    "pet_power" => cfg.pet_power = v.parse::<u32>().unwrap_or(100).min(200) as u8,
                    "pet_sway" => cfg.pet_sway = v.parse::<u32>().unwrap_or(100).min(200) as u8,
                    "pet_bounce" => cfg.pet_bounce = v.parse::<u32>().unwrap_or(30).min(85) as u8,
                    "pet_screens" => cfg.pet_screens = v.parse::<u8>().unwrap_or(0).min(2),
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
                "coat={}\ncursor_mode={}\nclick_ripple={}\nsound_enabled={}\nvolume={}\npause_in_fullscreen={}\n"
            ),
            self.work_mode.id(),
            self.scale,
            self.pet_scale,
            self.dot_scale,
            self.dot_style,
            self.coat.id(),
            self.cursor_mode.id(),
            self.click_ripple,
            self.sound_enabled,
            self.volume,
            self.pause_in_fullscreen,
        );
        let behavior = format!(
            "lazy={}\npatience={}\nspeed={}\nradius={}\nplayful={}\neconomy={}\n",
            self.lazy, self.patience, self.speed, self.radius, self.playful, self.economy
        );
        let pet = format!(
            concat!(
                "pet_lively={}\npet_activity={}\npet_curiosity={}\npet_sleepy={}\n",
                "pet_social={}\npet_avoid={}\npet_interact={}\n",
                "pet_power={}\npet_sway={}\npet_bounce={}\npet_screens={}\n"
            ),
            self.pet_lively,
            self.pet_activity,
            self.pet_curiosity,
            self.pet_sleepy,
            self.pet_social,
            self.pet_avoid,
            self.pet_interact,
            self.pet_power,
            self.pet_sway,
            self.pet_bounce,
            self.pet_screens,
        );
        body + &behavior + &pet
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
fn pet_and_follow_settings_round_trip_independently() {
    let mut cfg = AppConfig::default();
    cfg.work_mode = WorkMode::Pet;
    cfg.scale = 1.25;
    cfg.pet_scale = 0.85;
    cfg.pet_lively = false;
    cfg.pet_activity = 35;
    cfg.pet_curiosity = 60;
    cfg.pet_sleepy = 80;
    cfg.pet_social = false;
    cfg.pet_avoid = true;
    cfg.pet_interact = 1;
    cfg.pet_bounce = 45;
    let parsed = AppConfig::parse_str(&cfg.serialize());
    assert_eq!(parsed.work_mode, WorkMode::Pet);
    assert!((parsed.scale - 1.25).abs() < 0.01);
    assert!((parsed.pet_scale - 0.85).abs() < 0.01);
    assert!((parsed.active_scale() - 0.85).abs() < 0.01);
    assert!(!parsed.pet_lively);
    assert_eq!(parsed.pet_activity, 35);
    assert_eq!(parsed.pet_curiosity, 60);
    assert_eq!(parsed.pet_sleepy, 80);
    assert!(!parsed.pet_social);
    assert_eq!(parsed.pet_interact, 1);
    assert_eq!(parsed.pet_bounce, 45);
}
