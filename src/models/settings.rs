use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WindowPosition {
    #[default]
    Remember,
    Cursor,
    Center,
}

impl WindowPosition {
    pub const ALL: [WindowPosition; 3] = [
        WindowPosition::Remember,
        WindowPosition::Cursor,
        WindowPosition::Center,
    ];

    pub fn label(self, is_en: bool) -> &'static str {
        if is_en {
            match self {
                WindowPosition::Remember => "Remember",
                WindowPosition::Cursor => "Follow cursor",
                WindowPosition::Center => "Center",
            }
        } else {
            match self {
                WindowPosition::Remember => "记住位置",
                WindowPosition::Cursor => "跟随鼠标",
                WindowPosition::Center => "屏幕居中",
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SearchPosition {
    #[default]
    Top,
    Bottom,
}

impl SearchPosition {
    pub const ALL: [SearchPosition; 2] = [SearchPosition::Top, SearchPosition::Bottom];

    pub fn label(self, is_en: bool) -> &'static str {
        if is_en {
            match self {
                SearchPosition::Top => "Top",
                SearchPosition::Bottom => "Bottom",
            }
        } else {
            match self {
                SearchPosition::Top => "顶部",
                SearchPosition::Bottom => "底部",
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AutoPasteMode {
    #[default]
    DoubleClick,
    SingleClick,
    Off,
}

impl AutoPasteMode {
    pub const ALL: [AutoPasteMode; 3] = [
        AutoPasteMode::DoubleClick,
        AutoPasteMode::SingleClick,
        AutoPasteMode::Off,
    ];

    pub fn label(self, is_en: bool) -> &'static str {
        if is_en {
            match self {
                AutoPasteMode::DoubleClick => "Double click",
                AutoPasteMode::SingleClick => "Single click",
                AutoPasteMode::Off => "Off",
            }
        } else {
            match self {
                AutoPasteMode::DoubleClick => "双击",
                AutoPasteMode::SingleClick => "单击",
                AutoPasteMode::Off => "关闭",
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    ZhCn,
    EnUs,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::ZhCn, Language::EnUs];

    pub fn label(self) -> &'static str {
        match self {
            Language::ZhCn => "简体中文",
            Language::EnUs => "English",
        }
    }

    pub fn is_en(self) -> bool {
        self == Language::EnUs
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub fn label(self, is_en: bool) -> &'static str {
        if is_en {
            match self {
                ThemeMode::System => "System",
                ThemeMode::Light => "Light",
                ThemeMode::Dark => "Dark",
            }
        } else {
            match self {
                ThemeMode::System => "跟随系统",
                ThemeMode::Light => "亮色",
                ThemeMode::Dark => "暗色",
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    // Window settings
    pub window_position: WindowPosition,
    pub last_window_pos: Option<(i32, i32)>,
    pub scroll_top_on_activate: bool,
    pub reset_group_on_activate: bool,

    // Sound settings
    pub copy_sound: bool,

    // Search settings
    pub search_position: SearchPosition,
    pub search_auto_focus: bool,
    pub search_auto_clear: bool,

    // Content settings (OCR intentionally excluded)
    pub auto_paste: AutoPasteMode,
    pub copy_as_plain: bool,
    pub paste_as_plain: bool,
    pub show_copy_btn: bool,
    pub show_paste_plain_btn: bool,
    pub show_note_btn: bool,
    pub show_favorite_btn: bool,
    pub show_delete_btn: bool,
    pub auto_favorite: bool,
    pub confirm_delete: bool,
    pub auto_sort: bool,

    // History settings
    pub retention_days: u32,
    pub max_items: u32,

    // General settings
    pub launch_at_login: bool,
    pub silent_start: bool,
    pub show_tray_icon: bool,
    pub show_taskbar_icon: bool,
    pub language: Language,
    pub theme_mode: ThemeMode,
    pub auto_check_update: bool,
    pub beta_channel: bool,

    // Shortcut settings (default Alt+C / Alt+X matching EcoPaste)
    pub open_main_hotkey: String,
    pub open_pref_hotkey: String,
    pub quick_paste_enabled: bool,
    pub quick_paste_modifiers: String,
    pub paste_plain_hotkey: String,

    // Backup / Paths
    pub custom_data_dir: Option<String>,

    // First-launch onboarding / EcoPaste migration guide
    pub onboarding_completed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            window_position: WindowPosition::Remember,
            last_window_pos: None,
            scroll_top_on_activate: false,
            reset_group_on_activate: false,
            copy_sound: false,
            search_position: SearchPosition::Top,
            search_auto_focus: false,
            search_auto_clear: false,
            auto_paste: AutoPasteMode::DoubleClick,
            copy_as_plain: false,
            paste_as_plain: false,
            show_copy_btn: true,
            show_paste_plain_btn: false,
            show_note_btn: false,
            show_favorite_btn: true,
            show_delete_btn: true,
            auto_favorite: false,
            confirm_delete: true,
            auto_sort: true,
            retention_days: 120,
            max_items: 500,
            launch_at_login: false,
            silent_start: false,
            show_tray_icon: true,
            show_taskbar_icon: false,
            language: Language::ZhCn,
            theme_mode: ThemeMode::System,
            auto_check_update: false,
            beta_channel: false,
            open_main_hotkey: "Alt + C".to_string(),
            open_pref_hotkey: "Alt + X".to_string(),
            quick_paste_enabled: false,
            quick_paste_modifiers: "Win + Shift".to_string(),
            paste_plain_hotkey: String::new(),
            custom_data_dir: None,
            onboarding_completed: false,
        }
    }
}

pub fn default_data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("SnapPaste")
}

pub fn default_logs_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("SnapPaste").join("logs")
}

/// One-time seamless migration from legacy `%APPDATA%\com.snappaste.app` -> `%APPDATA%\SnapPaste`.
pub fn migrate_legacy_data_dir_if_needed() {
    let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) else {
        return;
    };
    let legacy_dir = appdata.join("com.snappaste.app");
    let new_dir = appdata.join("SnapPaste");
    if legacy_dir.is_dir() && !new_dir.exists() {
        let _ = fs::rename(&legacy_dir, &new_dir);
    }
}

impl AppSettings {
    pub fn effective_data_dir(&self) -> PathBuf {
        self.custom_data_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_data_dir)
    }

    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("settings.json");
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(settings) = serde_json::from_str::<AppSettings>(&raw) {
                return settings;
            }
        }
        Self::default()
    }

    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(data_dir)?;
        let path = data_dir.join("settings.json");
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_roundtrip() {
        let s = AppSettings::default();
        assert_eq!(s.open_main_hotkey, "Alt + C");
        assert_eq!(s.open_pref_hotkey, "Alt + X");
        assert_eq!(s.retention_days, 120);
        assert_eq!(s.max_items, 500);
        let json = serde_json::to_string(&s).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.open_main_hotkey, "Alt + C");
        assert_eq!(parsed.auto_paste, AutoPasteMode::DoubleClick);
    }
}
