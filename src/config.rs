use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coat {
    Black,
    Orange,
    Calico,
    Tuxedo,
    White,
}

impl Coat {
    pub const ALL: [Coat; 5] = [
        Coat::Black,
        Coat::Orange,
        Coat::Calico,
        Coat::Tuxedo,
        Coat::White,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Coat::Black => "black",
            Coat::Orange => "orange",
            Coat::Calico => "calico",
            Coat::Tuxedo => "tuxedo",
            Coat::White => "white",
        }
    }

    pub fn from_id(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "orange" => Coat::Orange,
            "calico" => Coat::Calico,
            "tuxedo" => Coat::Tuxedo,
            "white" => Coat::White,
            _ => Coat::Black,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Coat::Black => "黑猫 (Black)",
            Coat::Orange => "橘猫 (Orange Tabby)",
            Coat::Calico => "三花猫 (Calico)",
            Coat::Tuxedo => "奶牛猫 (Tuxedo)",
            Coat::White => "白猫 (White)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorMode {
    /// Keep the standard Windows cursor visible and have the cat walk beside & swat clicks.
    Follow,
    /// Swap standard Windows cursor to a tiny precision dot so the cat acts as your cursor.
    ReplaceDot,
}

impl CursorMode {
    pub fn id(self) -> &'static str {
        match self {
            CursorMode::Follow => "follow",
            CursorMode::ReplaceDot => "replace_dot",
        }
    }

    pub fn from_id(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "replace_dot" | "replace" | "dot" => CursorMode::ReplaceDot,
            _ => CursorMode::Follow,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub coat: Coat,
    pub scale: f32,
    pub cursor_mode: CursorMode,
    pub click_ripple: bool,
    pub sound_enabled: bool,
    pub pause_in_fullscreen: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            coat: Coat::Black,
            scale: 1.0,
            cursor_mode: CursorMode::Follow,
            click_ripple: true,
            sound_enabled: true,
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
                .map(|p| p.join("cat-cursor").join("config.ini"))
        }
        #[cfg(not(windows))]
        {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join(".config").join("cat-cursor").join("config.ini"))
        }
    }

    pub fn load() -> Self {
        let mut cfg = Self::default();
        let Some(path) = Self::config_path() else {
            return cfg;
        };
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
                    "coat" => cfg.coat = Coat::from_id(v),
                    "scale" => {
                        if let Ok(s) = v.parse::<f32>() {
                            cfg.scale = s.clamp(0.5, 2.5);
                        }
                    }
                    "cursor_mode" => cfg.cursor_mode = CursorMode::from_id(v),
                    "click_ripple" => cfg.click_ripple = parse_bool(v, true),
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
            "# Cat Cursor configuration\ncoat={}\nscale={:.2}\ncursor_mode={}\nclick_ripple={}\nsound_enabled={}\npause_in_fullscreen={}\n",
            self.coat.id(),
            self.scale,
            self.cursor_mode.id(),
            self.click_ripple,
            self.sound_enabled,
            self.pause_in_fullscreen,
        );
        let _ = fs::write(path, body);
    }
}

fn parse_bool(v: &str, default: bool) -> bool {
    match v.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => default,
    }
}
