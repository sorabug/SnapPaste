use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct SnapAssets;

impl SnapAssets {
    fn get_bytes(path: &str) -> Option<&'static [u8]> {
        match path {
            "icons/app-logo.png" => Some(APP_LOGO_PNG),
            "icons/logo.svg" => Some(LOGO_SVG.as_bytes()),
            "icons/logo-mark.svg" => Some(LOGO_MARK_SVG.as_bytes()),
            "icons/note.svg" => Some(NOTE_SVG.as_bytes()),
            "icons/paste-plain.svg" => Some(PASTE_PLAIN_SVG.as_bytes()),
            "icons/external-link.svg" => Some(EXTERNAL_LINK_SVG.as_bytes()),
            "icons/search.svg" => Some(SEARCH_SVG.as_bytes()),
            "icons/pin.svg" => Some(PIN_SVG.as_bytes()),
            "icons/pin-filled.svg" => Some(PIN_FILLED_SVG.as_bytes()),
            "icons/settings.svg" => Some(SETTINGS_SVG.as_bytes()),
            "icons/copy.svg" => Some(COPY_SVG.as_bytes()),
            "icons/star.svg" => Some(STAR_SVG.as_bytes()),
            "icons/star-filled.svg" => Some(STAR_FILLED_SVG.as_bytes()),
            "icons/trash.svg" => Some(TRASH_SVG.as_bytes()),
            "icons/arrow-up-to-line.svg" => Some(ARROW_UP_TO_LINE_SVG.as_bytes()),
            "icons/clipboard.svg" => Some(CLIPBOARD_SVG.as_bytes()),
            "icons/history.svg" => Some(HISTORY_SVG.as_bytes()),
            "icons/keyboard.svg" => Some(KEYBOARD_SVG.as_bytes()),
            "icons/database.svg" => Some(DATABASE_SVG.as_bytes()),
            "icons/info.svg" => Some(INFO_SVG.as_bytes()),
            "icons/volume.svg" => Some(VOLUME_SVG.as_bytes()),
            "icons/folder-cog.svg" => Some(FOLDER_COG_SVG.as_bytes()),
            "icons/rotate-ccw.svg" => Some(ROTATE_CCW_SVG.as_bytes()),
            "icons/database-import.svg" => Some(DATABASE_IMPORT_SVG.as_bytes()),
            "icons/database-export.svg" => Some(DATABASE_EXPORT_SVG.as_bytes()),
            "icons/chevron-down.svg" => Some(CHEVRON_DOWN_SVG.as_bytes()),
            "icons/minus.svg" => Some(MINUS_SVG.as_bytes()),
            "icons/square.svg" => Some(SQUARE_SVG.as_bytes()),
            "icons/x.svg" => Some(X_SVG.as_bytes()),
            "icons/check.svg" => Some(CHECK_SVG.as_bytes()),
            "icons/folder.svg" => Some(FOLDER_SVG.as_bytes()),
            "icons/file.svg" => Some(FILE_SVG.as_bytes()),
            _ => None,
        }
    }
}

impl AssetSource for SnapAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(Self::get_bytes(path).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let all = [
            "icons/app-logo.png",
            "icons/logo.svg",
            "icons/logo-mark.svg",
            "icons/note.svg",
            "icons/paste-plain.svg",
            "icons/external-link.svg",
            "icons/search.svg",
            "icons/pin.svg",
            "icons/pin-filled.svg",
            "icons/settings.svg",
            "icons/copy.svg",
            "icons/star.svg",
            "icons/star-filled.svg",
            "icons/trash.svg",
            "icons/arrow-up-to-line.svg",
            "icons/clipboard.svg",
            "icons/history.svg",
            "icons/keyboard.svg",
            "icons/database.svg",
            "icons/info.svg",
            "icons/volume.svg",
            "icons/folder-cog.svg",
            "icons/rotate-ccw.svg",
            "icons/database-import.svg",
            "icons/database-export.svg",
            "icons/chevron-down.svg",
            "icons/minus.svg",
            "icons/square.svg",
            "icons/x.svg",
            "icons/check.svg",
            "icons/folder.svg",
            "icons/file.svg",
        ];
        Ok(all
            .into_iter()
            .filter(|p| p.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

static APP_LOGO_PNG: &[u8] = include_bytes!("../assets/logo_256.png");

const LOGO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none">
  <rect x="3" y="3" width="58" height="58" rx="14" fill="#1677FF"/>
  <rect x="24.5" y="13.5" width="15" height="7" rx="3" fill="#FFFFFF"/>
  <rect x="16.5" y="18.5" width="31" height="34" rx="5.5" fill="#FFFFFF"/>
</svg>"##;

// Monochrome white clipboard + bolt cutout mark for crisp GPUI svg() rendering on #1677FF badge
const LOGO_MARK_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="2.5" width="8" height="3.5" rx="1"/><path d="M16 4.2h2a2 2 0 0 1 2 2v13.3a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6.2a2 2 0 0 1 2-2h2"/><path d="M13 8.5L8.8 14h3.2l-1 4.5L15.2 13H12l1-4.5z" fill="currentColor" stroke="none"/></svg>"##;

const NOTE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/></svg>"##;

const PASTE_PLAIN_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7V4h16v3"/><path d="M9 20h6"/><path d="M12 4v16"/></svg>"##;

const EXTERNAL_LINK_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><polyline points="15 3 21 3 21 9"/><line x1="10" y1="14" x2="21" y2="3"/></svg>"##;

const SEARCH_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7.5"/><line x1="20" y1="20" x2="16.5" y2="16.5"/></svg>"##;

const PIN_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 4h6l-1 6 3 3v2H7v-2l3-3-1-6z"/><line x1="12" y1="15" x2="12" y2="21"/></svg>"##;

const PIN_FILLED_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M9 4h6l-1 6 3 3v2H7v-2l3-3-1-6z"/><line x1="12" y1="15" x2="12" y2="21"/></svg>"##;

// Hexagon nut icon matching 1.png & 9.png
const SETTINGS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2.8l7.6 4.4c.5.3.8.8.8 1.4v6.8c0 .6-.3 1.1-.8 1.4L12 21.2l-7.6-4.4a1.6 1.6 0 0 1-.8-1.4V8.6c0-.6.3-1.1.8-1.4L12 2.8z"/><circle cx="12" cy="12" r="3.1"/></svg>"##;

const COPY_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>"##;

const STAR_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2.8 14.9 8.7 21.4 9.6 16.7 14.2 17.8 20.6 12 17.6 6.2 20.6 7.3 14.2 2.6 9.6 9.1 8.7 12 2.8"/></svg>"##;

const STAR_FILLED_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"><polygon points="12 2.8 14.9 8.7 21.4 9.6 16.7 14.2 17.8 20.6 12 17.6 6.2 20.6 7.3 14.2 2.6 9.6 9.1 8.7 12 2.8"/></svg>"##;

const TRASH_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M10 11v6"/><path d="M14 11v6"/><path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/></svg>"##;

const ARROW_UP_TO_LINE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 5h14"/><path d="M12 19V9"/><path d="M7.5 13.5L12 9l4.5 4.5"/></svg>"##;

const CLIPBOARD_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="2.5" width="8" height="4" rx="1.2"/><path d="M16 4.5h2a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2h2"/><line x1="9" y1="11.5" x2="15" y2="11.5"/><line x1="9" y1="15.5" x2="13.5" y2="15.5"/></svg>"##;

const HISTORY_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 12a8.5 8.5 0 1 0 2.5-6L3 8.5"/><path d="M3 3.5v5h5"/><path d="M12 7.5V12l3.2 2"/></svg>"##;

const KEYBOARD_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="5" width="19" height="14" rx="2.5"/><path d="M6.5 9.5h.01M10 9.5h.01M13.5 9.5h.01M17 9.5h.01M6.5 13h.01M17 13h.01M8.5 15.8h7"/></svg>"##;

const DATABASE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5.5" rx="7.5" ry="2.8"/><path d="M4.5 5.5v13c0 1.6 3.4 2.8 7.5 2.8s7.5-1.2 7.5-2.8v-13"/><path d="M4.5 12c0 1.6 3.4 2.8 7.5 2.8s7.5-1.2 7.5-2.8"/></svg>"##;

const INFO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><line x1="12" y1="11" x2="12" y2="16.5"/><circle cx="12" cy="7.5" r="0.8" fill="currentColor" stroke="none"/></svg>"##;

const VOLUME_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2.5 9 2.5 15 6 15 11 19 11 5"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.8 5.8a9 9 0 0 1 0 12.4"/></svg>"##;

const FOLDER_COG_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/><circle cx="12" cy="13" r="2.2"/></svg>"##;

const ROTATE_CCW_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/></svg>"##;

const DATABASE_IMPORT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5" rx="7.5" ry="2.6"/><path d="M4.5 5v11.5c0 1.4 3.4 2.6 7.5 2.6"/><path d="M4.5 10.7c0 1.4 3.4 2.6 7.5 2.6"/><path d="M19.5 5v7"/><path d="M17.5 13v7.5"/><path d="M14.5 17.5l3 3 3-3"/></svg>"##;

const DATABASE_EXPORT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5" rx="7.5" ry="2.6"/><path d="M4.5 5v11.5c0 1.4 3.4 2.6 7.5 2.6"/><path d="M4.5 10.7c0 1.4 3.4 2.6 7.5 2.6"/><path d="M19.5 5v7"/><path d="M17.5 20.5V13"/><path d="M14.5 16l3-3 3 3"/></svg>"##;

const CHEVRON_DOWN_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>"##;

const MINUS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><line x1="6" y1="12" x2="18" y2="12"/></svg>"##;

const SQUARE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><rect x="6.5" y="6.5" width="11" height="11" rx="1"/></svg>"##;

const X_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><line x1="6.5" y1="6.5" x2="17.5" y2="17.5"/><line x1="17.5" y1="6.5" x2="6.5" y2="17.5"/></svg>"##;

const CHECK_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="5 12.5 10 17.5 19 7.5"/></svg>"##;

const FOLDER_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#FADB68" stroke="#D9A520" stroke-width="1"><path d="M3 6.5A2.5 2.5 0 0 1 5.5 4H9l2 2.5h7.5A2.5 2.5 0 0 1 21 9v8.5a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-11z"/></svg>"##;

const FILE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#F5F5F5" stroke="#BFBFBF" stroke-width="1.2"><path d="M6 2.5h8l4 4V20a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 20V4A1.5 1.5 0 0 1 6.5 2.5z"/><path d="M14 2.5V6.5h4" fill="#E5E5E5"/></svg>"##;
