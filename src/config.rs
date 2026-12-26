use std::fs;
use std::path::PathBuf;

use crate::rig::CoatKind;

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
    pub scale: f32,
    pub lazy: bool,
    pub patience: i32,
    pub speed: i32,
    pub radius: i32,
    pub playful: bool,
    pub economy: bool,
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
            scale: 1.0,
            lazy: true,
            patience: 60,
            speed: 100,
            radius: 100,
            playful: true,
            economy: true,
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

    pub fn load() -> Self {
        let mut cfg = Self::default();
        let Some(path) = Self::config_path() else {
            return cfg;
        };
        if let Some(dir) = path.parent() {
            if let Some(base) = dir.parent() {
                migrate_config(&base.join("cat-cursor"), dir);
            }
        }
        let Ok(content) = fs::read_to_string(path) else {
            return cfg;
        };
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim();
                let v = v.trim();
                match k {
                    "lazy" => cfg.lazy = parse_bool(v, true),
                    "patience" => cfg.patience = v.parse::<i32>().unwrap_or(60).clamp(0, 100),
                    "speed" => cfg.speed = v.parse::<i32>().unwrap_or(100).clamp(20, 200),
                    "radius" => cfg.radius = v.parse::<i32>().unwrap_or(100).clamp(20, 300),
                    "playful" => cfg.playful = parse_bool(v, true),
                    "economy" => cfg.economy = parse_bool(v, true),
                    "scale" => {
                        if let Ok(s) = v.parse::<f32>() {
                            cfg.scale = s.clamp(0.5, 2.5);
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

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = format!(
            "# PawStep v0.5 configuration\nscale={:.2}\ndot_scale={:.5}\ndot_style={}\ncoat={}\ncursor_mode={}\nclick_ripple={}\nsound_enabled={}\nvolume={}\npause_in_fullscreen={}\n",
            self.scale, self.dot_scale, self.dot_style,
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
        let _ = fs::write(path, body + &behavior);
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
