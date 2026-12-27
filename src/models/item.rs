use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

static URL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?i)https?://[^\s<>]+$").expect("valid URL regex"));
static EMAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$").expect("valid email regex")
});
static HEX_COLOR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$").expect("valid hex color regex")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ClipKind {
    PlainText,
    Link,
    Email,
    Color,
    Html,
    Image,
    Files,
}

impl ClipKind {
    pub fn as_db_str(self) -> &'static str {
        match self {
            ClipKind::PlainText => "plain_text",
            ClipKind::Link => "link",
            ClipKind::Email => "email",
            ClipKind::Color => "color",
            ClipKind::Html => "html",
            ClipKind::Image => "image",
            ClipKind::Files => "files",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "link" => ClipKind::Link,
            "email" => ClipKind::Email,
            "color" => ClipKind::Color,
            "html" => ClipKind::Html,
            "image" => ClipKind::Image,
            "files" => ClipKind::Files,
            _ => ClipKind::PlainText,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            ClipKind::PlainText => "纯文本",
            ClipKind::Link => "链接",
            ClipKind::Email => "邮箱",
            ClipKind::Color => "颜色",
            ClipKind::Html => "HTML",
            ClipKind::Image => "图片",
            ClipKind::Files => "文件",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            ClipKind::PlainText => "Text",
            ClipKind::Link => "Link",
            ClipKind::Email => "Email",
            ClipKind::Color => "Color",
            ClipKind::Html => "HTML",
            ClipKind::Image => "Image",
            ClipKind::Files => "Files",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Category {
    #[default]
    All,
    Text,
    Image,
    Files,
    Favorite,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::All,
        Category::Text,
        Category::Image,
        Category::Files,
        Category::Favorite,
    ];

    pub fn label(self, is_en: bool) -> &'static str {
        if is_en {
            match self {
                Category::All => "All",
                Category::Text => "Text",
                Category::Image => "Image",
                Category::Files => "Files",
                Category::Favorite => "Starred",
            }
        } else {
            match self {
                Category::All => "全部",
                Category::Text => "文本",
                Category::Image => "图片",
                Category::Files => "文件",
                Category::Favorite => "收藏",
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipItem {
    pub id: i64,
    pub kind: ClipKind,
    pub text_content: String,
    pub html_content: Option<String>,
    pub image_path: Option<String>,
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
    pub file_paths: Vec<String>,
    pub icon_path: Option<String>,
    pub byte_size: u64,
    pub char_count: usize,
    pub content_hash: String,
    pub is_favorite: bool,
    #[serde(default)]
    pub note: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl ClipItem {
    pub fn format_meta_header(&self, now_ts: i64, is_en: bool) -> String {
        let rel = format_relative_time(self.updated_at, now_ts, is_en);
        match self.kind {
            ClipKind::PlainText | ClipKind::Link | ClipKind::Email | ClipKind::Color | ClipKind::Html => {
                if is_en {
                    format!(
                        "{}  {} chars  {}",
                        self.kind.label_en(),
                        self.char_count,
                        rel
                    )
                } else {
                    format!(
                        "{}  {}个字符  {}",
                        self.kind.label_zh(),
                        self.char_count,
                        rel
                    )
                }
            }
            ClipKind::Image => {
                let sz = format_byte_size(self.byte_size);
                let dims = match (self.image_width, self.image_height) {
                    (Some(w), Some(h)) => format!("{}×{}", w, h),
                    _ => String::new(),
                };
                let label = if is_en {
                    self.kind.label_en()
                } else {
                    self.kind.label_zh()
                };
                if dims.is_empty() {
                    format!("{}  {}  {}", label, sz, rel)
                } else {
                    format!("{}  {}  {}  {}", label, sz, dims, rel)
                }
            }
            ClipKind::Files => {
                let n = self.file_paths.len().max(1);
                let sz = format_byte_size(self.byte_size);
                if is_en {
                    let noun = if n == 1 { "item" } else { "items" };
                    format!("{} {}  {}  {}", n, noun, sz, rel)
                } else {
                    format!("{}个文件（夹）  {}  {}", n, sz, rel)
                }
            }
        }
    }

    pub fn display_file_name(&self) -> String {
        let Some(first) = self.file_paths.first() else {
            return self.text_content.clone();
        };
        std::path::Path::new(first)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(first.as_str())
            .to_string()
    }
}

pub fn classify_text(plain: &str, html: Option<&str>) -> ClipKind {
    if let Some(h) = html {
        if !h.trim().is_empty() {
            return ClipKind::Html;
        }
    }
    let trimmed = plain.trim();
    if !trimmed.contains('\n') && !trimmed.contains('\r') {
        if HEX_COLOR_RE.is_match(trimmed) {
            return ClipKind::Color;
        }
        if URL_RE.is_match(trimmed) {
            return ClipKind::Link;
        }
        if EMAIL_RE.is_match(trimmed) {
            return ClipKind::Email;
        }
    }
    ClipKind::PlainText
}

pub fn parse_hex_color(s: &str) -> Option<u32> {
    let hex = s.trim().strip_prefix('#')?;
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
        }
        6 => u32::from_str_radix(hex, 16).ok(),
        8 => u32::from_str_radix(&hex[0..6], 16).ok(),
        _ => None,
    }
}

pub fn compute_hash_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(32);
    for b in &digest[..16] {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", b);
    }
    out
}

pub fn format_byte_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if b < MB {
        format!("{:.2} KB", b / KB)
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

pub fn format_relative_time(ts: i64, now_ts: i64, is_en: bool) -> String {
    let diff = (now_ts - ts).max(0);
    if is_en {
        if diff < 60 {
            "just now".to_string()
        } else if diff < 3600 {
            format!("{} min ago", diff / 60)
        } else if diff < 86_400 {
            format!("{} hr ago", diff / 3600)
        } else if diff < 30 * 86_400 {
            format!("{} d ago", diff / 86_400)
        } else if diff < 365 * 86_400 {
            format!("{} mo ago", diff / (30 * 86_400))
        } else {
            format!("{} yr ago", diff / (365 * 86_400))
        }
    } else if diff < 60 {
        "几秒前".to_string()
    } else if diff < 3600 {
        format!("{} 分钟前", diff / 60)
    } else if diff < 86_400 {
        format!("{} 小时前", diff / 3600)
    } else if diff < 30 * 86_400 {
        format!("{} 天前", diff / 86_400)
    } else if diff < 365 * 86_400 {
        format!("{} 个月前", diff / (30 * 86_400))
    } else {
        format!("{} 年前", diff / (365 * 86_400))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_text() {
        assert_eq!(classify_text("hello world", None), ClipKind::PlainText);
        assert_eq!(
            classify_text("https://example.com/docs", None),
            ClipKind::Link
        );
        assert_eq!(
            classify_text("formatted text", Some("<span>formatted text</span>")),
            ClipKind::Html
        );
        assert_eq!(
            classify_text("https://a.com\nhttps://b.com", None),
            ClipKind::PlainText
        );
        assert_eq!(classify_text("#1677FF", None), ClipKind::Color);
        assert_eq!(classify_text("dev@example.com", None), ClipKind::Email);
        assert_eq!(parse_hex_color("#1677FF"), Some(0x1677FF));
        assert_eq!(parse_hex_color("#fff"), Some(0xFFFFFF));
    }

    #[test]
    fn test_format_byte_size() {
        assert_eq!(format_byte_size(512), "512 B");
        assert_eq!(format_byte_size(108_165), "105.63 KB");
        assert_eq!(format_byte_size(133_336_924), "127.16 MB");
    }

    #[test]
    fn test_format_relative_time() {
        let now = 1_700_000_000;
        assert_eq!(format_relative_time(now - 5, now, false), "几秒前");
        assert_eq!(format_relative_time(now - 19 * 60, now, false), "19 分钟前");
        assert_eq!(format_relative_time(now - 2 * 86_400, now, false), "2 天前");
        assert_eq!(format_relative_time(now - 18 * 86_400, now, false), "18 天前");
        assert_eq!(
            format_relative_time(now - 120 * 86_400, now, false),
            "4 个月前"
        );
    }
}
