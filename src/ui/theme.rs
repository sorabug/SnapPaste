use gpui::{App, Rgba, rgb, rgba};

#[derive(Debug, Clone, Copy)]
pub struct SnapPalette {
    pub is_dark: bool,
    pub primary: Rgba,
    pub primary_hover: Rgba,
    pub primary_soft: Rgba,

    pub main_bg: Rgba,
    pub card_bg: Rgba,
    pub card_border: Rgba,
    pub card_hover_border: Rgba,
    pub card_selected_border: Rgba,

    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_placeholder: Rgba,

    pub input_bg: Rgba,
    pub input_border: Rgba,

    pub pref_sidebar_bg: Rgba,
    pub pref_content_bg: Rgba,
    pub pref_card_bg: Rgba,
    pub pref_titlebar_bg: Rgba,
    pub divider: Rgba,
    pub hover_bg: Rgba,

    pub switch_off: Rgba,
    pub switch_thumb: Rgba,

    pub star_gold: Rgba,
    pub danger: Rgba,
    pub danger_hover_bg: Rgba,

    pub unit_bg: Rgba,
    pub backup_tile_bg: Rgba,
    pub backup_tile_hover: Rgba,
    pub modal_backdrop: Rgba,
}

impl SnapPalette {
    /// Exact 1:1 palette sampled from screenshots 1.png - 11.png
    pub fn light() -> Self {
        Self {
            is_dark: false,
            primary: rgb(0x1677FF),
            primary_hover: rgb(0x4096FF),
            primary_soft: rgba(0x1677FF1A),

            main_bg: rgb(0xFFFFFF),
            card_bg: rgb(0xFFFFFF),
            card_border: rgb(0xEBEBEB),
            card_hover_border: rgb(0x91CAFF),
            card_selected_border: rgb(0x1677FF),

            text_primary: rgb(0x1F1F1F),
            text_secondary: rgb(0x8C8C8C),
            text_placeholder: rgb(0xBFBFBF),

            input_bg: rgb(0xFFFFFF),
            input_border: rgb(0xE0E0E0),

            pref_sidebar_bg: rgb(0xFFFFFF),
            pref_content_bg: rgb(0xF5F5F5),
            pref_card_bg: rgb(0xFFFFFF),
            pref_titlebar_bg: rgb(0xFFFFFF),
            divider: rgb(0xF0F0F0),
            hover_bg: rgba(0x0000000D),

            switch_off: rgb(0xBFBFBF),
            switch_thumb: rgb(0xFFFFFF),

            star_gold: rgb(0xFAAD14),
            danger: rgb(0xFF4D4F),
            danger_hover_bg: rgba(0xFF4D4F12),

            unit_bg: rgb(0xFAFAFA),
            backup_tile_bg: rgb(0xF8F9FA),
            backup_tile_hover: rgb(0xF0F2F5),
            modal_backdrop: rgba(0x00000059),
        }
    }

    /// Harmonized dark theme matching the exact Ant Design v5 hierarchy
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            primary: rgb(0x1677FF),
            primary_hover: rgb(0x3C89E8),
            primary_soft: rgba(0x1677FF2E),

            main_bg: rgb(0x18181B),
            card_bg: rgb(0x222226),
            card_border: rgb(0x323238),
            card_hover_border: rgb(0x3C89E8),
            card_selected_border: rgb(0x1677FF),

            text_primary: rgb(0xF0F0F2),
            text_secondary: rgb(0x9CA3AF),
            text_placeholder: rgb(0x6B7280),

            input_bg: rgb(0x222226),
            input_border: rgb(0x3A3A42),

            pref_sidebar_bg: rgb(0x1C1C20),
            pref_content_bg: rgb(0x121215),
            pref_card_bg: rgb(0x1C1C20),
            pref_titlebar_bg: rgb(0x1C1C20),
            divider: rgb(0x2C2C32),
            hover_bg: rgba(0xFFFFFF12),

            switch_off: rgb(0x4B5563),
            switch_thumb: rgb(0xF5F5F5),

            star_gold: rgb(0xFAAD14),
            danger: rgb(0xFF4D4F),
            danger_hover_bg: rgba(0xFF4D4F24),

            unit_bg: rgb(0x27272C),
            backup_tile_bg: rgb(0x242429),
            backup_tile_hover: rgb(0x2E2E35),
            modal_backdrop: rgba(0x0000008C),
        }
    }

    pub fn from_dark(is_dark: bool) -> Self {
        if is_dark {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

pub const UI_FONT: &str = "Microsoft YaHei UI";

pub fn sync_gpui_component_theme(is_dark: bool, cx: &mut App) {
    let mode = if is_dark {
        gpui_component::ThemeMode::Dark
    } else {
        gpui_component::ThemeMode::Light
    };
    gpui_component::Theme::change(mode, None, cx);
    let theme = gpui_component::Theme::global_mut(cx);
    theme.primary = rgb(0x1677FF).into();
}
