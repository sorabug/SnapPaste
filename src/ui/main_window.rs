use crate::app_state::AppShared;
use crate::models::{AppSettings, AutoPasteMode, Category, ClipItem, ClipKind, SearchPosition};
use crate::platform::{BRIDGE, paste, system, window_ctrl};
use crate::storage::{
    ecopaste::{
        self, EcoPasteSource, MigrationProgress, MigrationReport, MigrationStage, MigrationUpdate,
    },
    thumbs,
};
use crate::ui::image_cache::LruImageCache;
use crate::ui::theme::{SnapPalette, UI_FONT};
use crate::ui::widgets::{brand_logo, migration_progress_card};
use chrono::Utc;
use gpui::{
    Animation, AnimationExt, AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ObjectFit,
    ParentElement, Render, ScrollStrategy, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement, Styled, StyledImage, Subscription, Transformation,
    UniformListScrollHandle, Window, WindowControlArea, div, ease_out_quint, image_cache, img,
    prelude::FluentBuilder, px, radians, rgb, svg, uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

const PAGE_SIZE: usize = 80;
const IMAGE_CACHE_CAPACITY: usize = 24;

#[derive(Clone)]
struct ContextMenuState {
    item: ClipItem,
    x: f32,
    y: f32,
}

#[derive(Clone, Copy)]
struct ActionVisibility {
    copy: bool,
    paste_plain: bool,
    note: bool,
    favorite: bool,
    delete: bool,
}

pub struct MainWindow {
    focus_handle: FocusHandle,
    search_input: Entity<InputState>,
    note_input: Entity<InputState>,
    _search_sub: Subscription,
    _activation_sub: Subscription,

    category: Category,
    search_text: String,
    items: Arc<Vec<ClipItem>>,
    has_more: bool,
    image_cache: Entity<LruImageCache>,
    pending_thumbs: HashSet<String>,
    selected_index: usize,
    hovered_index: Option<usize>,
    is_pinned: bool,
    scroll_handle: UniformListScrollHandle,
    confirm_delete_id: Option<i64>,
    editing_note_id: Option<i64>,
    context_menu: Option<ContextMenuState>,
    show_back_to_top: bool,
    show_migration_guide: bool,
    migration_source: Option<EcoPasteSource>,
    migration_include_settings: bool,
    is_migrating: bool,
    migration_progress: Option<MigrationProgress>,
    migration_anim_frame: usize,
    migration_report: Option<MigrationReport>,
    migration_error: Option<String>,
    open_phase: u8,
    category_phase: u8,
}

impl Focusable for MainWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl MainWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索"));
        let note_input = cx.new(|cx| InputState::new(window, cx).placeholder("请输入备注内容..."));

        let _search_sub = cx.subscribe(&search_input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.search_text = state.read(cx).value().to_string();
                this.reload_items(cx);
            }
        });

        let _activation_sub = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active()
                && !BRIDGE.is_pinned.load(Ordering::SeqCst)
                && this.confirm_delete_id.is_none()
                && this.editing_note_id.is_none()
                && !this.show_migration_guide
            {
                this.context_menu = None;
                let main_hwnd = BRIDGE.main_hwnd.load(Ordering::SeqCst);
                if main_hwnd != 0 && window_ctrl::is_window_visible(main_hwnd) {
                    AppShared::hide_main_window(cx);
                }
            }
        });

        let (first_page, show_migration_guide) = {
            let shared = cx.global::<AppShared>();
            (
                shared.query_items_page(Category::All, "", PAGE_SIZE, 0),
                !shared.settings.onboarding_completed,
            )
        };
        let has_more = first_page.len() >= PAGE_SIZE;
        let migration_source = if show_migration_guide {
            ecopaste::detect_default_ecopaste()
        } else {
            None
        };
        let image_cache = LruImageCache::new(IMAGE_CACHE_CAPACITY, cx);

        Self {
            focus_handle,
            search_input,
            note_input,
            _search_sub,
            _activation_sub,
            category: Category::All,
            search_text: String::new(),
            items: Arc::new(first_page),
            has_more,
            image_cache,
            pending_thumbs: HashSet::new(),
            selected_index: 0,
            hovered_index: None,
            is_pinned: false,
            scroll_handle: UniformListScrollHandle::new(),
            confirm_delete_id: None,
            editing_note_id: None,
            context_menu: None,
            show_back_to_top: false,
            show_migration_guide,
            migration_source,
            migration_include_settings: true,
            is_migrating: false,
            migration_progress: None,
            migration_anim_frame: 0,
            migration_report: None,
            migration_error: None,
            open_phase: 0,
            category_phase: 0,
        }
    }

    pub fn reload_items(&mut self, cx: &mut Context<Self>) {
        let page = cx
            .global::<AppShared>()
            .query_items_page(self.category, &self.search_text, PAGE_SIZE, 0);
        self.has_more = page.len() >= PAGE_SIZE;
        self.items = Arc::new(page);
        if self.items.is_empty() {
            self.selected_index = 0;
        } else if self.selected_index >= self.items.len() {
            self.selected_index = self.items.len() - 1;
        }
        cx.notify();
    }

    fn load_more_items(&mut self, cx: &mut Context<Self>) {
        if !self.has_more {
            return;
        }
        let offset = self.items.len();
        let next_page = cx
            .global::<AppShared>()
            .query_items_page(self.category, &self.search_text, PAGE_SIZE, offset);
        if next_page.is_empty() {
            self.has_more = false;
            return;
        }
        self.has_more = next_page.len() >= PAGE_SIZE;
        let mut combined = (*self.items).clone();
        combined.extend(next_page);
        self.items = Arc::new(combined);
        cx.notify();
    }

    /// Invoked after the window stays hidden for 3 seconds: drops GPU textures & collapses paged items.
    pub fn clear_caches_on_hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.image_cache.update(cx, |cache, cx| {
            cache.clear(window, cx);
        });
        if self.items.len() > PAGE_SIZE {
            let trimmed: Vec<ClipItem> = self.items.iter().take(PAGE_SIZE).cloned().collect();
            self.items = Arc::new(trimmed);
            self.has_more = true;
            if self.selected_index >= self.items.len() {
                self.selected_index = 0;
            }
        }
        cx.notify();
    }

    fn schedule_lazy_thumb(&mut self, orig_path: String, data_dir: PathBuf, cx: &mut Context<Self>) {
        if !self.pending_thumbs.insert(orig_path.clone()) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let orig_clone = orig_path.clone();
            let generated = cx
                .background_executor()
                .spawn(async move {
                    thumbs::ensure_thumb_from_file(&data_dir, Path::new(&orig_clone)).is_some()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.pending_thumbs.remove(&orig_path);
                if generated {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn on_settings_changed(&mut self, cx: &mut Context<Self>) {
        let is_en = cx.global::<AppShared>().is_en();
        let search_ph = if is_en { "Search" } else { "搜索" };
        let note_ph = if is_en {
            "Enter note..."
        } else {
            "请输入备注内容..."
        };
        if let Some(handle) = cx.global::<AppShared>().main_handle {
            let si = self.search_input.clone();
            let ni = self.note_input.clone();
            let _ = handle.update(cx, |_, window, cx| {
                si.update(cx, |s, cx| s.set_placeholder(search_ph, window, cx));
                ni.update(cx, |s, cx| s.set_placeholder(note_ph, window, cx));
            });
        }
        cx.notify();
    }

    pub fn on_activated(&mut self, settings: &AppSettings, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.open_phase ^= 1;
        if settings.reset_group_on_activate {
            self.category = Category::All;
        }
        if settings.search_auto_clear && !self.search_text.is_empty() {
            self.search_text.clear();
            let handle = cx.global::<AppShared>().main_handle;
            if let Some(h) = handle {
                let si = self.search_input.clone();
                let _ = h.update(cx, |_, window, cx| {
                    si.update(cx, |s, cx| s.set_value("", window, cx));
                });
            }
        }
        self.reload_items(cx);
        if settings.scroll_top_on_activate {
            self.selected_index = 0;
            self.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
            self.show_back_to_top = false;
        }
        if settings.search_auto_focus {
            let handle = cx.global::<AppShared>().main_handle;
            if let Some(h) = handle {
                let si = self.search_input.clone();
                let _ = h.update(cx, |_, window, cx| {
                    let fh = si.read(cx).focus_handle(cx);
                    fh.focus(window, cx);
                });
            }
        }
        cx.notify();
    }

    pub fn paste_selected(&mut self, force_plain: bool, cx: &mut Context<Self>) {
        let Some(item) = self.items.get(self.selected_index).cloned() else {
            return;
        };
        self.paste_item(&item, force_plain, cx);
    }

    pub fn quick_paste_index(&mut self, idx: usize, cx: &mut Context<Self>) {
        let item_opt = cx.global::<AppShared>().get_nth_all_item(idx);
        if let Some(item) = item_opt {
            let (force_plain, auto_sort) = {
                let s = &cx.global::<AppShared>().settings;
                (s.paste_as_plain, s.auto_sort)
            };
            if auto_sort {
                let _ = cx.global::<AppShared>().db.bump_to_top(item.id);
                self.selected_index = 0;
            }
            paste::write_and_paste(&item, force_plain, true);
            if auto_sort {
                self.reload_items(cx);
            }
        }
    }

    fn paste_item(&mut self, item: &ClipItem, force_plain: bool, cx: &mut Context<Self>) {
        self.context_menu = None;
        let full_item = cx
            .global::<AppShared>()
            .get_item_by_id(item.id)
            .unwrap_or_else(|| item.clone());
        let (paste_plain_setting, auto_sort) = {
            let s = &cx.global::<AppShared>().settings;
            (s.paste_as_plain, s.auto_sort)
        };
        let plain = force_plain || paste_plain_setting;
        if auto_sort {
            let _ = cx.global::<AppShared>().db.bump_to_top(full_item.id);
            self.selected_index = 0;
        }
        paste::write_and_paste(&full_item, plain, true);
        self.reload_items(cx);
    }

    fn copy_only(&mut self, item: &ClipItem, cx: &mut Context<Self>) {
        self.context_menu = None;
        let full_item = cx
            .global::<AppShared>()
            .get_item_by_id(item.id)
            .unwrap_or_else(|| item.clone());
        let (force_plain, auto_sort) = {
            let s = &cx.global::<AppShared>().settings;
            (s.copy_as_plain, s.auto_sort)
        };
        let _ = paste::write_to_clipboard(&full_item, force_plain);
        if auto_sort {
            let _ = cx.global::<AppShared>().db.bump_to_top(full_item.id);
            self.selected_index = 0;
            self.reload_items(cx);
        }
    }

    fn toggle_favorite(&mut self, id: i64, cx: &mut Context<Self>) {
        self.context_menu = None;
        let _ = cx.global::<AppShared>().db.toggle_favorite(id);
        self.reload_items(cx);
    }

    fn open_note_modal(&mut self, item: &ClipItem, window: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.editing_note_id = Some(item.id);
        let initial = item.note.clone().unwrap_or_default();
        self.note_input.update(cx, |s, cx| {
            s.set_value(initial, window, cx);
        });
        let fh = self.note_input.read(cx).focus_handle(cx);
        fh.focus(window, cx);
        cx.notify();
    }

    fn save_note(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.editing_note_id.take() {
            let val = self.note_input.read(cx).value().to_string();
            let auto_fav = cx.global::<AppShared>().settings.auto_favorite;
            let _ = cx.global::<AppShared>().db.update_note(id, Some(&val), auto_fav);
            self.reload_items(cx);
        }
    }

    fn request_delete(&mut self, id: i64, cx: &mut Context<Self>) {
        self.context_menu = None;
        let confirm = cx.global::<AppShared>().settings.confirm_delete;
        if confirm {
            self.confirm_delete_id = Some(id);
            cx.notify();
        } else {
            let _ = cx.global::<AppShared>().db.delete_item(id);
            self.reload_items(cx);
        }
    }

    fn execute_confirmed_delete(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.confirm_delete_id.take() {
            let _ = cx.global::<AppShared>().db.delete_item(id);
            self.reload_items(cx);
        }
    }

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        self.is_pinned = !self.is_pinned;
        let main_hwnd = BRIDGE.main_hwnd.load(Ordering::SeqCst);
        window_ctrl::set_always_on_top(main_hwnd, self.is_pinned);
        cx.notify();
    }

    fn export_item_file(item: &ClipItem) {
        let dl = system::downloads_dir();
        let _ = std::fs::create_dir_all(&dl);
        match item.kind {
            ClipKind::Image => {
                if let Some(ref src) = item.image_path {
                    let dst = dl.join(format!("SnapPaste_{}.png", item.id));
                    if std::fs::copy(src, &dst).is_ok() {
                        system::reveal_file_in_explorer(&dst);
                    }
                }
            }
            ClipKind::Html => {
                let dst = dl.join(format!("SnapPaste_{}.html", item.id));
                let body = item.html_content.as_deref().unwrap_or(&item.text_content);
                if std::fs::write(&dst, body).is_ok() {
                    system::reveal_file_in_explorer(&dst);
                }
            }
            _ => {
                let dst = dl.join(format!("SnapPaste_{}.txt", item.id));
                if std::fs::write(&dst, &item.text_content).is_ok() {
                    system::reveal_file_in_explorer(&dst);
                }
            }
        }
    }

    fn dismiss_migration_guide(&mut self, cx: &mut Context<Self>) {
        self.show_migration_guide = false;
        self.migration_error = None;
        {
            let shared = cx.global_mut::<AppShared>();
            if !shared.settings.onboarding_completed {
                shared.settings.onboarding_completed = true;
                shared.save_settings();
            }
        }
        cx.notify();
    }

    fn pick_ecopaste_file(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("选择 EcoPaste.db 数据库文件")
            .add_filter("EcoPaste Database", &["db"])
            .pick_file()
        {
            match ecopaste::inspect_ecopaste_path(&path) {
                Ok(src) => {
                    self.migration_source = Some(src);
                    self.migration_error = None;
                    self.migration_report = None;
                }
                Err(e) => {
                    self.migration_error = Some(e);
                }
            }
            cx.notify();
        }
    }

    fn run_ecopaste_migration(&mut self, cx: &mut Context<Self>) {
        if self.is_migrating {
            return;
        }
        let Some(source) = self.migration_source.clone() else {
            return;
        };
        let include_settings = self.migration_include_settings;
        let (data_dir, base_settings) = {
            let shared = cx.global::<AppShared>();
            (
                shared.data_dir.clone(),
                if include_settings {
                    Some(shared.settings.clone())
                } else {
                    None
                },
            )
        };

        self.is_migrating = true;
        self.migration_error = None;
        self.migration_report = None;
        self.migration_anim_frame = 0;
        self.migration_progress = Some(MigrationProgress {
            stage: MigrationStage::Reading,
            current: 0,
            total: source.total_items,
            images_copied: 0,
        });
        cx.notify();

        let rx = ecopaste::spawn_ecopaste_migration(source, data_dir, base_settings);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(60))
                    .await;

                let mut latest_progress: Option<MigrationProgress> = None;
                let mut finished: Option<Result<(MigrationReport, Option<AppSettings>), String>> =
                    None;

                while let Ok(msg) = rx.try_recv() {
                    match msg {
                        MigrationUpdate::Progress(p) => latest_progress = Some(p),
                        MigrationUpdate::Finished(res) => {
                            finished = Some(res);
                            break;
                        }
                    }
                }

                if let Some(res) = finished {
                    let _ = this.update(cx, |this, cx| {
                        this.is_migrating = false;
                        this.migration_progress = None;
                        match res {
                            Ok((report, migrated_settings)) => {
                                crate::logger::info(&format!(
                                    "EcoPaste migration succeeded: imported={}, merged={}, images={}, skipped={}, settings={}",
                                    report.imported,
                                    report.merged_existing,
                                    report.images_copied,
                                    report.skipped,
                                    report.settings_migrated
                                ));
                                {
                                    let shared = cx.global_mut::<AppShared>();
                                    if let Some(mut s) = migrated_settings {
                                        s.onboarding_completed = true;
                                        shared.settings = s;
                                    } else {
                                        shared.settings.onboarding_completed = true;
                                    }
                                    shared.save_settings();
                                }
                                this.migration_report = Some(report);
                                this.migration_error = None;
                                AppShared::apply_settings_side_effects(cx, false);
                                this.reload_items(cx);
                            }
                            Err(e) => {
                                crate::logger::error(&format!("EcoPaste migration failed: {}", e));
                                this.migration_error = Some(e);
                                cx.notify();
                            }
                        }
                    });
                    break;
                }

                let still_alive = this
                    .update(cx, |this, cx| {
                        this.migration_anim_frame = this.migration_anim_frame.wrapping_add(1);
                        if let Some(p) = latest_progress {
                            this.migration_progress = Some(p);
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !still_alive {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;

        if self.show_migration_guide {
            if key == "escape" && !self.is_migrating {
                self.dismiss_migration_guide(cx);
            }
            return;
        }

        if self.editing_note_id.is_some() {
            if key == "escape" {
                self.editing_note_id = None;
                cx.notify();
            } else if key == "enter" {
                self.save_note(cx);
            }
            return;
        }

        if mods.control && key == "f" {
            let fh = self.search_input.read(cx).focus_handle(cx);
            fh.focus(window, cx);
            return;
        }
        if mods.control && key == "d" {
            if let Some(item) = self.items.get(self.selected_index) {
                let id = item.id;
                self.toggle_favorite(id, cx);
            }
            return;
        }

        match key {
            "home" => {
                if !self.items.is_empty() {
                    self.selected_index = 0;
                    self.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
                    self.show_back_to_top = false;
                    cx.notify();
                }
            }
            "space" => {
                if let Some(item) = self.items.get(self.selected_index) {
                    if item.kind == ClipKind::Image {
                        if let Some(ref p) = item.image_path {
                            system::open_with_default_app(p);
                        }
                    }
                }
            }
            "escape" => {
                if self.context_menu.is_some() {
                    self.context_menu = None;
                    cx.notify();
                } else if self.confirm_delete_id.is_some() {
                    self.confirm_delete_id = None;
                    cx.notify();
                } else {
                    AppShared::hide_main_window(cx);
                }
            }
            "down" => {
                if !self.items.is_empty() {
                    self.selected_index = (self.selected_index + 1).min(self.items.len() - 1);
                    self.scroll_handle
                        .scroll_to_item(self.selected_index, ScrollStrategy::Center);
                    self.show_back_to_top = self.selected_index > 2;
                    cx.notify();
                }
            }
            "up" => {
                if !self.items.is_empty() {
                    self.selected_index = self.selected_index.saturating_sub(1);
                    self.scroll_handle
                        .scroll_to_item(self.selected_index, ScrollStrategy::Center);
                    self.show_back_to_top = self.selected_index > 2;
                    cx.notify();
                }
            }
            "enter" => {
                if self.confirm_delete_id.is_some() {
                    self.execute_confirmed_delete(cx);
                } else {
                    let shift = event.keystroke.modifiers.shift;
                    self.paste_selected(shift, cx);
                }
            }
            "delete" => {
                if let Some(item) = self.items.get(self.selected_index) {
                    let id = item.id;
                    self.request_delete(id, cx);
                }
            }
            _ => {}
        }
    }

    fn render_search_bar(&self, palette: SnapPalette) -> AnyElement {
        div()
            .w_full()
            .flex()
            .items_center()
            .child(
                div()
                    .w(px(12.))
                    .h(px(34.))
                    .flex_shrink_0()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(34.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .bg(palette.input_bg)
                    .border_1()
                    .border_color(palette.input_border)
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        svg()
                            .path("icons/search.svg")
                            .size(px(15.))
                            .text_color(palette.text_primary)
                            .flex_shrink_0(),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.search_input)
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false)
                                .cleanable(true),
                        ),
                    ),
            )
            .child(
                div()
                    .w(px(12.))
                    .h(px(34.))
                    .flex_shrink_0()
                    .window_control_area(WindowControlArea::Drag),
            )
            .into_any_element()
    }

    fn render_category_bar(
        &self,
        palette: SnapPalette,
        is_en: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_pinned = self.is_pinned;

        div()
            .w_full()
            .py(px(2.))
            .flex()
            .items_center()
            .child(
                div()
                    .w(px(12.))
                    .h(px(28.))
                    .flex_shrink_0()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .flex_shrink_0()
                    .children(Category::ALL.into_iter().map(|cat| {
                        let active = self.category == cat;
                        let pill = div()
                            .id(SharedString::from(format!("cat-{:?}", cat)))
                            .px(px(9.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .text_size(px(13.))
                            .cursor_pointer()
                            .bg(if active {
                                palette.primary
                            } else {
                                gpui::rgba(0x00000000)
                            })
                            .text_color(if active {
                                rgb(0xFFFFFF)
                            } else {
                                palette.text_primary
                            })
                            .hover(move |s| {
                                if active {
                                    s.bg(palette.primary_hover)
                                } else {
                                    s.bg(palette.hover_bg)
                                }
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.context_menu = None;
                                if this.category != cat {
                                    this.category = cat;
                                    this.category_phase ^= 1;
                                }
                                this.selected_index = 0;
                                this.reload_items(cx);
                                this.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
                                this.show_back_to_top = false;
                            }))
                            .child(cat.label(is_en));

                        if active {
                            pill.with_animation(
                                ("cat-pill-in", self.category_phase as usize),
                                Animation::new(Duration::from_millis(160))
                                    .with_easing(ease_out_quint()),
                                |el, t| el.opacity(0.65 + 0.35 * t),
                            )
                            .into_any_element()
                        } else {
                            pill.into_any_element()
                        }
                    })),
            )
            // Pure native HTCAPTION drag spacer between tabs and pin/settings buttons (no on_mouse_down!)
            .child(
                div()
                    .flex_1()
                    .h(px(28.))
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("btn-pin")
                            .size(px(28.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if is_pinned {
                                palette.primary_soft
                            } else {
                                gpui::rgba(0x00000000)
                            })
                            .hover(move |s| s.bg(palette.hover_bg))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_pin(cx);
                            }))
                            .child(
                                svg()
                                    .path(if is_pinned {
                                        "icons/pin-filled.svg"
                                    } else {
                                        "icons/pin.svg"
                                    })
                                    .size(px(16.))
                                    .text_color(if is_pinned {
                                        palette.primary
                                    } else {
                                        palette.text_primary
                                    })
                                    .with_spring(
                                        "pin-icon-rot",
                                        SpringAnimation::new(SpringConfig::new(360.0, 26.0, 1.0))
                                            .to(if is_pinned { -0.35f32 } else { 0.0f32 })
                                            .with_epsilon(0.005),
                                        |ic, ang| {
                                            ic.with_transformation(Transformation::rotate(radians(
                                                ang,
                                            )))
                                        },
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("btn-settings")
                            .size(px(28.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(palette.hover_bg))
                            .on_click(|_, _, cx| {
                                AppShared::open_or_focus_pref(cx);
                            })
                            .child(
                                svg()
                                    .path("icons/settings.svg")
                                    .size(px(16.))
                                    .text_color(palette.text_primary),
                            ),
                    ),
            )
            .child(
                div()
                    .w(px(12.))
                    .h(px(28.))
                    .flex_shrink_0()
                    .window_control_area(WindowControlArea::Drag),
            )
            .into_any_element()
    }

    fn render_card(
        selected_index: usize,
        hovered_index: Option<usize>,
        ix: usize,
        item: ClipItem,
        palette: SnapPalette,
        is_en: bool,
        now_ts: i64,
        vis: ActionVisibility,
        auto_paste: AutoPasteMode,
        data_dir: &Path,
        lazy_thumbs: &mut Vec<String>,
        entity: Entity<MainWindow>,
    ) -> impl IntoElement + use<> {
        let selected = ix == selected_index;
        let hovered = hovered_index == Some(ix);
        let show_actions = selected || hovered;

        let meta = item.format_meta_header(now_ts, is_en);
        let item_id = item.id;
        let is_fav = item.is_favorite;
        let item_for_paste = item.clone();
        let item_for_plain = item.clone();
        let item_for_copy = item.clone();
        let item_for_note = item.clone();
        let item_for_ctx = item.clone();
        let e_hover = entity.clone();
        let e_click = entity.clone();
        let e_rclick = entity.clone();
        let e_copy = entity.clone();
        let e_plain = entity.clone();
        let e_note = entity.clone();
        let e_fav = entity.clone();
        let e_del = entity.clone();

        let border_color = if selected {
            palette.card_selected_border
        } else if hovered {
            palette.card_hover_border
        } else {
            palette.card_border
        };

        div()
            .id(("card-wrap", ix))
            .w_full()
            .h(px(122.))
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .h(px(112.))
                    .flex()
                    .child(
                        div()
                            .w(px(12.))
                            .h_full()
                            .flex_shrink_0()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(
                        div()
                            .id(("clip-card", item_id as usize))
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .rounded(px(8.))
                            .bg(palette.card_bg)
                            .border_1()
                            .border_color(border_color)
                            .px(px(11.))
                            .py(px(8.))
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .overflow_hidden()
                            .cursor_pointer()
                    .on_hover(move |is_hovered: &bool, _, cx| {
                        e_hover.update(cx, |this, cx| {
                            if *is_hovered {
                                this.hovered_index = Some(ix);
                            } else if this.hovered_index == Some(ix) {
                                this.hovered_index = None;
                            }
                            cx.notify();
                        });
                    })
                    .on_click(move |event: &gpui::ClickEvent, _, cx| {
                        let item_paste = item_for_paste.clone();
                        e_click.update(cx, |this, cx| {
                            this.context_menu = None;
                            this.selected_index = ix;
                            match auto_paste {
                                AutoPasteMode::SingleClick => {
                                    this.paste_item(&item_paste, false, cx);
                                }
                                AutoPasteMode::DoubleClick => {
                                    if event.click_count() >= 2 {
                                        this.paste_item(&item_paste, false, cx);
                                    } else {
                                        cx.notify();
                                    }
                                }
                                AutoPasteMode::Off => {
                                    cx.notify();
                                }
                            }
                        });
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let bounds = window.viewport_size();
                        let max_x = (f32::from(bounds.width) - 186.0).max(8.0);
                        let max_y = (f32::from(bounds.height) - 240.0).max(8.0);
                        let x = f32::from(event.position.x).clamp(8.0, max_x);
                        let y = f32::from(event.position.y).clamp(8.0, max_y);
                        let it = item_for_ctx.clone();
                        e_rclick.update(cx, |this, cx| {
                            this.selected_index = ix;
                            this.context_menu = Some(ContextMenuState { item: it, x, y });
                            cx.notify();
                        });
                    })
                    // Meta header + hover/selected actions
                    .child(
                        div()
                            .w_full()
                            .h(px(18.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(palette.text_secondary)
                                    .truncate()
                                    .child(meta),
                            )
                            .when(show_actions, |row| {
                                row.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.))
                                        .flex_shrink_0()
                                        .when(vis.copy, |g| {
                                            g.child(
                                                div()
                                                    .id(("act-copy", item_id as usize))
                                                    .size(px(20.))
                                                    .rounded(px(4.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .hover(move |s| s.bg(palette.hover_bg))
                                                    .on_click(move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        let item_c = item_for_copy.clone();
                                                        e_copy.update(cx, |this, cx| {
                                                            this.copy_only(&item_c, cx);
                                                        });
                                                    })
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .child(
                                                        svg()
                                                            .path("icons/copy.svg")
                                                            .size(px(13.5))
                                                            .text_color(palette.text_primary),
                                                    ),
                                            )
                                        })
                                        .when(vis.paste_plain, |g| {
                                            g.child(
                                                div()
                                                    .id(("act-plain", item_id as usize))
                                                    .size(px(20.))
                                                    .rounded(px(4.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .hover(move |s| s.bg(palette.hover_bg))
                                                    .on_click(move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        let item_p = item_for_plain.clone();
                                                        e_plain.update(cx, |this, cx| {
                                                            this.paste_item(&item_p, true, cx);
                                                        });
                                                    })
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .child(
                                                        svg()
                                                            .path("icons/paste-plain.svg")
                                                            .size(px(13.5))
                                                            .text_color(palette.text_primary),
                                                    ),
                                            )
                                        })
                                        .when(vis.note, |g| {
                                            g.child(
                                                div()
                                                    .id(("act-note", item_id as usize))
                                                    .size(px(20.))
                                                    .rounded(px(4.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .hover(move |s| s.bg(palette.hover_bg))
                                                    .on_click(move |_, window, cx| {
                                                        cx.stop_propagation();
                                                        let item_n = item_for_note.clone();
                                                        e_note.update(cx, |this, cx| {
                                                            this.open_note_modal(&item_n, window, cx);
                                                        });
                                                    })
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .child(
                                                        svg()
                                                            .path("icons/note.svg")
                                                            .size(px(13.5))
                                                            .text_color(palette.text_primary),
                                                    ),
                                            )
                                        })
                                        .when(vis.favorite, |g| {
                                            g.child(
                                                div()
                                                    .id(("act-fav", item_id as usize))
                                                    .size(px(20.))
                                                    .rounded(px(4.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .hover(move |s| s.bg(palette.hover_bg))
                                                    .on_click(move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        e_fav.update(cx, |this, cx| {
                                                            this.toggle_favorite(item_id, cx);
                                                        });
                                                    })
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .child(
                                                        svg()
                                                            .path(if is_fav {
                                                                "icons/star-filled.svg"
                                                            } else {
                                                                "icons/star.svg"
                                                            })
                                                            .size(px(14.))
                                                            .text_color(if is_fav {
                                                                palette.star_gold
                                                            } else {
                                                                palette.text_primary
                                                            }),
                                                    ),
                                            )
                                        })
                                        .when(vis.delete, |g| {
                                            g.child(
                                                div()
                                                    .id(("act-del", item_id as usize))
                                                    .size(px(20.))
                                                    .rounded(px(4.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .hover(move |s| s.bg(palette.danger_hover_bg))
                                                    .on_click(move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        e_del.update(cx, |this, cx| {
                                                            this.request_delete(item_id, cx);
                                                        });
                                                    })
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .child(
                                                        svg()
                                                            .path("icons/trash.svg")
                                                            .size(px(13.5))
                                                            .text_color(palette.text_primary),
                                                    ),
                                            )
                                        })
                                        .with_animation(
                                            ("card-act-in", item_id as usize),
                                            Animation::new(Duration::from_millis(150))
                                                .with_easing(ease_out_quint()),
                                            |el, t| el.opacity(t).mr(px((1.0 - t) * -5.0)),
                                        ),
                                )
                            }),
                    )
                    // Card body: show note by default when present (hover reveals original content, 1:1 with EcoPaste)
                    .child(if let Some(ref note) = item.note {
                        if !note.trim().is_empty() && !hovered {
                            div()
                                .flex_1()
                                .w_full()
                                .flex()
                                .items_start()
                                .gap(px(6.))
                                .pt(px(2.))
                                .overflow_hidden()
                                .child(
                                    svg()
                                        .path("icons/note.svg")
                                        .size(px(14.))
                                        .mt(px(3.))
                                        .text_color(palette.primary)
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(14.))
                                        .line_height(px(20.))
                                        .text_color(palette.text_primary)
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(note.clone()),
                                )
                                .into_any_element()
                        } else {
                            Self::render_card_body(&item, palette, data_dir, lazy_thumbs)
                        }
                    } else {
                        Self::render_card_body(&item, palette, data_dir, lazy_thumbs)
                    }),
                    )
                    .child(
                        div()
                            .w(px(12.))
                            .h_full()
                            .flex_shrink_0()
                            .window_control_area(WindowControlArea::Drag),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(10.))
                    .flex_shrink_0()
                    .window_control_area(WindowControlArea::Drag),
            )
    }

    fn render_card_body(
        item: &ClipItem,
        palette: SnapPalette,
        data_dir: &Path,
        lazy_thumbs: &mut Vec<String>,
    ) -> AnyElement {
        match item.kind {
            ClipKind::Color => {
                let swatch_rgb = crate::models::item::parse_hex_color(&item.text_content)
                    .unwrap_or(0x1677FF);
                let outer_rgba = (swatch_rgb << 8) | 0x66;
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .relative()
                            .size(px(22.))
                            .rounded_full()
                            .bg(gpui::rgba(outer_rgba))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(div().size(px(16.)).rounded_full().bg(rgb(swatch_rgb))),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(palette.text_primary)
                            .child(item.text_content.trim().to_string()),
                    )
                    .into_any_element()
            }
            ClipKind::PlainText | ClipKind::Link | ClipKind::Email | ClipKind::Html => div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(palette.text_primary)
                .child(
                    div()
                        .w_full()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(item.text_content.replace('\r', "")),
                )
                .into_any_element(),
            ClipKind::Image => {
                let path = item.image_path.as_deref().unwrap_or("");
                // Compute aspect-matched width so thumbnail hugs the LEFT edge (1:1 with 2.png / 3.png)
                let max_h = 72.0f32;
                let max_w = 310.0f32;
                let (box_w, box_h) = match (item.image_width, item.image_height) {
                    (Some(w), Some(h)) if w > 0 && h > 0 => {
                        let scale = (max_h / h as f32).min(max_w / w as f32).min(1.0);
                        ((w as f32 * scale).max(20.0), (h as f32 * scale).max(20.0))
                    }
                    _ => (120.0, max_h),
                };

                let thumb_opt = if !path.is_empty() {
                    let tp = thumbs::thumb_path_for(data_dir, Path::new(path));
                    if tp.is_file() {
                        Some(tp)
                    } else {
                        lazy_thumbs.push(path.to_string());
                        None
                    }
                } else {
                    None
                };

                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_start()
                    .overflow_hidden()
                    .when_some(thumb_opt, |d, tp| {
                        d.child(
                            img(tp)
                                .w(px(box_w))
                                .h(px(box_h))
                                .object_fit(ObjectFit::Contain)
                                .rounded(px(3.))
                                .flex_shrink_0(),
                        )
                    })
                    .when(thumb_opt_is_none(path, data_dir), |d| {
                        d.child(
                            div()
                                .w(px(box_w))
                                .h(px(box_h))
                                .rounded(px(3.))
                                .bg(palette.backup_tile_bg)
                                .flex_shrink_0(),
                        )
                    })
                    .into_any_element()
            }
            ClipKind::Files => {
                let name = item.display_file_name();
                let icon_path = item.icon_path.clone();
                let first_path = item.file_paths.first().map(|s| s.as_str()).unwrap_or("");
                let exists = !first_path.is_empty() && std::path::Path::new(first_path).exists();
                let is_dir = exists && std::path::Path::new(first_path).is_dir();

                if exists && item.file_paths.len() == 1 && is_image_file_path(first_path) {
                    let tp = thumbs::thumb_path_for(data_dir, Path::new(first_path));
                    let has_thumb = tp.is_file();
                    if !has_thumb {
                        lazy_thumbs.push(first_path.to_string());
                    }
                    return div()
                        .flex_1()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_start()
                        .overflow_hidden()
                        .when(has_thumb, |d| {
                            d.child(
                                img(tp)
                                    .max_h(px(72.))
                                    .max_w(px(280.))
                                    .object_fit(ObjectFit::Contain)
                                    .rounded(px(3.)),
                            )
                        })
                        .when(!has_thumb, |d| {
                            d.child(
                                div()
                                    .w(px(96.))
                                    .h(px(64.))
                                    .rounded(px(3.))
                                    .bg(palette.backup_tile_bg),
                            )
                        })
                        .into_any_element();
                }

                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .overflow_hidden()
                    .when(exists, |row| {
                        row.child(if let Some(ip) = icon_path {
                            img(PathBuf::from(ip))
                                .size(px(58.))
                                .object_fit(ObjectFit::Contain)
                                .flex_shrink_0()
                                .into_any_element()
                        } else {
                            svg()
                                .path(if is_dir {
                                    "icons/folder.svg"
                                } else {
                                    "icons/file.svg"
                                })
                                .size(px(52.))
                                .flex_shrink_0()
                                .into_any_element()
                        })
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(14.))
                            .text_color(if exists {
                                palette.text_primary
                            } else {
                                palette.danger
                            })
                            .when(!exists, |d| d.line_through())
                            .truncate()
                            .child(name),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_context_menu(
        &self,
        menu: ContextMenuState,
        palette: SnapPalette,
        is_en: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let item = menu.item;
        let kind = item.kind;
        let is_fav = item.is_favorite;
        let item_id = item.id;

        let mut rows: Vec<AnyElement> = Vec::new();
        let make_item = |id: &'static str,
                         label: &'static str,
                         danger: bool,
                         on_act: Box<dyn Fn(&mut MainWindow, &mut Window, &mut Context<MainWindow>)>,
                         cx: &mut Context<Self>| {
            div()
                .id(id)
                .w_full()
                .px(px(12.))
                .py(px(7.))
                .rounded(px(5.))
                .text_size(px(13.))
                .text_color(if danger {
                    palette.danger
                } else {
                    palette.text_primary
                })
                .cursor_pointer()
                .hover(move |s| {
                    if danger {
                        s.bg(palette.danger_hover_bg)
                    } else {
                        s.bg(palette.hover_bg)
                    }
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    on_act(this, window, cx);
                }))
                .child(label)
                .into_any_element()
        };

        // 1. Copy
        let it_copy = item.clone();
        rows.push(make_item(
            "ctx-copy",
            if is_en { "Copy" } else { "复制" },
            false,
            Box::new(move |this, _, cx| this.copy_only(&it_copy, cx)),
            cx,
        ));

        // 2. Note
        let it_note = item.clone();
        rows.push(make_item(
            "ctx-note",
            if is_en { "Note" } else { "备注" },
            false,
            Box::new(move |this, window, cx| this.open_note_modal(&it_note, window, cx)),
            cx,
        ));

        // 3. Paste as plain text / path
        if kind == ClipKind::Html {
            let it_plain = item.clone();
            rows.push(make_item(
                "ctx-paste-plain",
                if is_en {
                    "Paste as plain text"
                } else {
                    "粘贴为纯文本"
                },
                false,
                Box::new(move |this, _, cx| this.paste_item(&it_plain, true, cx)),
                cx,
            ));
        } else if kind == ClipKind::Files {
            let it_path = item.clone();
            rows.push(make_item(
                "ctx-paste-path",
                if is_en {
                    "Paste as path"
                } else {
                    "粘贴为路径"
                },
                false,
                Box::new(move |this, _, cx| this.paste_item(&it_path, true, cx)),
                cx,
            ));
        }

        // 4. Favorite / Unfavorite
        rows.push(make_item(
            "ctx-fav",
            if is_fav {
                if is_en { "Unstar" } else { "取消收藏" }
            } else if is_en {
                "Star"
            } else {
                "收藏"
            },
            false,
            Box::new(move |this, _, cx| this.toggle_favorite(item_id, cx)),
            cx,
        ));

        // 5. Contextual actions matching EcoPaste
        if kind == ClipKind::Link {
            let link_id = item.id;
            let fallback_url = item.text_content.trim().to_string();
            rows.push(make_item(
                "ctx-open-url",
                if is_en {
                    "Open in browser"
                } else {
                    "在浏览器中打开"
                },
                false,
                Box::new(move |this, _, cx| {
                    this.context_menu = None;
                    let url = cx
                        .global::<AppShared>()
                        .get_item_by_id(link_id)
                        .map(|i| i.text_content.trim().to_string())
                        .unwrap_or_else(|| fallback_url.clone());
                    system::open_with_default_app(&url);
                    cx.notify();
                }),
                cx,
            ));
        }
        if kind == ClipKind::Email {
            let mail_id = item.id;
            let fallback_mail = item.text_content.trim().to_string();
            rows.push(make_item(
                "ctx-mailto",
                if is_en { "Send email" } else { "发送邮件" },
                false,
                Box::new(move |this, _, cx| {
                    this.context_menu = None;
                    let addr = cx
                        .global::<AppShared>()
                        .get_item_by_id(mail_id)
                        .map(|i| i.text_content.trim().to_string())
                        .unwrap_or_else(|| fallback_mail.clone());
                    system::open_with_default_app(&format!("mailto:{}", addr));
                    cx.notify();
                }),
                cx,
            ));
        }
        if matches!(
            kind,
            ClipKind::PlainText | ClipKind::Link | ClipKind::Email | ClipKind::Color | ClipKind::Html
        ) {
            let it_exp = item.clone();
            rows.push(make_item(
                "ctx-export",
                if is_en {
                    "Export as file"
                } else {
                    "导出为文件"
                },
                false,
                Box::new(move |this, _, cx| {
                    this.context_menu = None;
                    let full = cx
                        .global::<AppShared>()
                        .get_item_by_id(it_exp.id)
                        .unwrap_or_else(|| it_exp.clone());
                    Self::export_item_file(&full);
                    cx.notify();
                }),
                cx,
            ));
        }
        if kind == ClipKind::Image {
            if let Some(ref p) = item.image_path {
                let p_prev = p.clone();
                rows.push(make_item(
                    "ctx-preview-img",
                    if is_en { "Preview image" } else { "预览图片" },
                    false,
                    Box::new(move |this, _, cx| {
                        this.context_menu = None;
                        system::open_with_default_app(&p_prev);
                        cx.notify();
                    }),
                    cx,
                ));
            }
            let it_save = item.clone();
            rows.push(make_item(
                "ctx-save-img",
                if is_en { "Download image" } else { "下载图片" },
                false,
                Box::new(move |this, _, cx| {
                    this.context_menu = None;
                    Self::export_item_file(&it_save);
                    cx.notify();
                }),
                cx,
            ));
        }
        if kind == ClipKind::Files {
            if let Some(first) = item.file_paths.first().cloned() {
                rows.push(make_item(
                    "ctx-reveal",
                    if is_en {
                        "Show in Explorer"
                    } else {
                        "在文件资源管理器中显示"
                    },
                    false,
                    Box::new(move |this, _, cx| {
                        this.context_menu = None;
                        system::reveal_file_in_explorer(std::path::Path::new(&first));
                        cx.notify();
                    }),
                    cx,
                ));
            }
        }

        // Divider + Delete
        rows.push(
            div()
                .w_full()
                .h(px(1.))
                .my(px(3.))
                .bg(palette.divider)
                .into_any_element(),
        );
        rows.push(make_item(
            "ctx-delete",
            if is_en { "Delete" } else { "删除" },
            true,
            Box::new(move |this, _, cx| this.request_delete(item_id, cx)),
            cx,
        ));

        div()
            .id("ctx-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.context_menu = None;
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                this.context_menu = None;
                cx.notify();
            }))
            .child(
                div()
                    .absolute()
                    .left(px(menu.x))
                    .top(px(menu.y))
                    .w(px(176.))
                    .p(px(4.))
                    .rounded(px(8.))
                    .bg(palette.card_bg)
                    .border_1()
                    .border_color(palette.card_border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .children(rows)
                    .with_animation(
                        "ctx-menu-pop",
                        Animation::new(Duration::from_millis(145)).with_easing(ease_out_quint()),
                        |el, t| el.opacity(t).mt(px((1.0 - t) * -6.0)),
                    ),
            )
    }

    fn render_note_modal(
        &self,
        palette: SnapPalette,
        is_en: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .absolute()
            .inset_0()
            .bg(palette.modal_backdrop)
            .flex()
            .items_center()
            .justify_center()
            .px(px(22.))
            .with_animation(
                "note-backdrop-in",
                Animation::new(Duration::from_millis(150)).with_easing(ease_out_quint()),
                |el, t| el.opacity(t),
            )
            .child(
                div()
                    .w_full()
                    .rounded(px(10.))
                    .bg(palette.card_bg)
                    .border_1()
                    .border_color(palette.card_border)
                    .shadow_lg()
                    .p(px(18.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .with_animation(
                        "note-card-in",
                        Animation::new(Duration::from_millis(190)).with_easing(ease_out_quint()),
                        |el, t| el.opacity(t).mt(px((1.0 - t) * 14.0)),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(if is_en { "Edit Note" } else { "编辑备注" }),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(34.))
                            .px(px(10.))
                            .rounded(px(6.))
                            .bg(palette.input_bg)
                            .border_1()
                            .border_color(palette.input_border)
                            .flex()
                            .items_center()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.note_input)
                                        .appearance(false)
                                        .bordered(false)
                                        .focus_bordered(false),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id("note-cancel")
                                    .h(px(30.))
                                    .px(px(14.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(palette.input_border)
                                    .flex()
                                    .items_center()
                                    .text_size(px(13.))
                                    .text_color(palette.text_primary)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(palette.hover_bg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.editing_note_id = None;
                                        cx.notify();
                                    }))
                                    .child(if is_en { "Cancel" } else { "取消" }),
                            )
                            .child(
                                div()
                                    .id("note-save")
                                    .h(px(30.))
                                    .px(px(14.))
                                    .rounded(px(6.))
                                    .bg(palette.primary)
                                    .flex()
                                    .items_center()
                                    .text_size(px(13.))
                                    .text_color(rgb(0xFFFFFF))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(palette.primary_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_note(cx);
                                    }))
                                    .child(if is_en { "Save" } else { "保存" }),
                            ),
                    ),
            )
    }

    fn render_delete_modal(
        &self,
        palette: SnapPalette,
        is_en: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .absolute()
            .inset_0()
            .bg(palette.modal_backdrop)
            .flex()
            .items_center()
            .justify_center()
            .px(px(24.))
            .with_animation(
                "del-backdrop-in",
                Animation::new(Duration::from_millis(150)).with_easing(ease_out_quint()),
                |el, t| el.opacity(t),
            )
            .child(
                div()
                    .w_full()
                    .rounded(px(10.))
                    .bg(palette.card_bg)
                    .border_1()
                    .border_color(palette.card_border)
                    .shadow_lg()
                    .p(px(18.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .with_animation(
                        "del-card-in",
                        Animation::new(Duration::from_millis(190)).with_easing(ease_out_quint()),
                        |el, t| el.opacity(t).mt(px((1.0 - t) * 14.0)),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(if is_en { "Delete item?" } else { "确认删除" }),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(palette.text_secondary)
                            .child(if is_en {
                                "This clipboard record will be permanently removed."
                            } else {
                                "确定要删除这条剪贴板记录吗？删除后无法恢复。"
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id("del-cancel")
                                    .h(px(30.))
                                    .px(px(14.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(palette.input_border)
                                    .flex()
                                    .items_center()
                                    .text_size(px(13.))
                                    .text_color(palette.text_primary)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(palette.hover_bg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_delete_id = None;
                                        cx.notify();
                                    }))
                                    .child(if is_en { "Cancel" } else { "取消" }),
                            )
                            .child(
                                div()
                                    .id("del-ok")
                                    .h(px(30.))
                                    .px(px(14.))
                                    .rounded(px(6.))
                                    .bg(palette.danger)
                                    .flex()
                                    .items_center()
                                    .text_size(px(13.))
                                    .text_color(rgb(0xFFFFFF))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.execute_confirmed_delete(cx);
                                    }))
                                    .child(if is_en { "Delete" } else { "删除" }),
                            ),
                    ),
            )
    }

    fn render_migration_guide_modal(
        &self,
        palette: SnapPalette,
        is_en: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let include_settings = self.migration_include_settings;
        let is_migrating = self.is_migrating;
        let progress_opt = self.migration_progress.clone();
        let anim_frame = self.migration_anim_frame;
        let report_opt = self.migration_report.clone();
        let source_opt = self.migration_source.clone();
        let err_opt = self.migration_error.clone();

        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(palette.modal_backdrop)
            .flex()
            .items_center()
            .justify_center()
            .px(px(16.))
            .with_animation(
                "mig-backdrop-in",
                Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                |el, t| el.opacity(t),
            )
            .child(
                div()
                    .w_full()
                    .rounded(px(12.))
                    .bg(palette.card_bg)
                    .border_1()
                    .border_color(palette.card_border)
                    .shadow_lg()
                    .p(px(18.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .with_animation(
                        "mig-card-in",
                        Animation::new(Duration::from_millis(210)).with_easing(ease_out_quint()),
                        |el, t| el.opacity(t).mt(px((1.0 - t) * 16.0)),
                    )
                    // Header with logo + welcome title
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(brand_logo(34.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(palette.text_primary)
                                            .child(if is_en {
                                                "Welcome to SnapPaste"
                                            } else {
                                                "欢迎使用 SnapPaste"
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(palette.text_secondary)
                                            .child(if is_en {
                                                "First-launch setup & EcoPaste migration"
                                            } else {
                                                "首次使用引导 · 支持从 EcoPaste 一键迁移"
                                            }),
                                    ),
                            ),
                    )
                    // Body: Migrating Progress / Completed / Detected EcoPaste / No EcoPaste found
                    .when(is_migrating, |modal| {
                        let fallback = MigrationProgress {
                            stage: MigrationStage::Reading,
                            current: 0,
                            total: source_opt.as_ref().map(|s| s.total_items).unwrap_or(0),
                            images_copied: 0,
                        };
                        let prog = progress_opt.as_ref().unwrap_or(&fallback);
                        modal.child(migration_progress_card(prog, anim_frame, palette, is_en))
                    })
                    .when_some(
                        if is_migrating { None } else { report_opt.clone() },
                        |modal, rep| {
                        let summary = if is_en {
                            format!(
                                "Imported {} items, merged {} existing, copied {} images.",
                                rep.imported, rep.merged_existing, rep.images_copied
                            )
                        } else {
                            format!(
                                "新增导入 {} 条，合并去重 {} 条，复制图片 {} 张。",
                                rep.imported, rep.merged_existing, rep.images_copied
                            )
                        };
                        modal.child(
                            div()
                                .w_full()
                                .p(px(12.))
                                .rounded(px(8.))
                                .bg(palette.primary_soft)
                                .border_1()
                                .border_color(palette.primary)
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(
                                            svg()
                                                .path("icons/check.svg")
                                                .size(px(15.))
                                                .text_color(palette.primary),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(palette.primary)
                                                .child(if is_en {
                                                    "Migration Complete"
                                                } else {
                                                    "数据迁移完成"
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(palette.text_primary)
                                        .child(summary),
                                )
                                .when(rep.settings_migrated, |box_el| {
                                    box_el.child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(palette.text_secondary)
                                            .child(if is_en {
                                                "Preferences synced (current SnapPaste hotkeys preserved)."
                                            } else {
                                                "已同步偏好设置（保留当前快捷键配置）。"
                                            }),
                                    )
                                }),
                        )
                    })
                    .when(!is_migrating && report_opt.is_none(), |modal| {
                        if let Some(src) = source_opt.clone() {
                            let db_str = src.db_path.to_string_lossy().to_string();
                            let detail_line = if is_en {
                                format!(
                                    "Text {} · Images {} · Files {} · Starred {}",
                                    src.text_count, src.image_count, src.files_count, src.favorite_count
                                )
                            } else {
                                format!(
                                    "文本 {} · 图片 {} · 文件 {} · 收藏 {}",
                                    src.text_count, src.image_count, src.files_count, src.favorite_count
                                )
                            };
                            modal
                                .child(
                                    div()
                                        .w_full()
                                        .p(px(12.))
                                        .rounded(px(8.))
                                        .bg(palette.primary_soft)
                                        .border_1()
                                        .border_color(palette.primary)
                                        .flex()
                                        .flex_col()
                                        .gap(px(5.))
                                        .child(
                                            div()
                                                .text_size(px(13.))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(palette.primary)
                                                .child(if is_en {
                                                    format!("EcoPaste detected ({} items)", src.total_items)
                                                } else {
                                                    format!("检测到本地 EcoPaste（共 {} 条记录）", src.total_items)
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(palette.text_primary)
                                                .child(detail_line),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_secondary)
                                                .truncate()
                                                .child(db_str),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_secondary)
                                                .child(if is_en {
                                                    "Read-only import. Original EcoPaste data will not be modified."
                                                } else {
                                                    "只读导入，不会修改或删除 EcoPaste 原数据。"
                                                }),
                                        ),
                                )
                                .when(src.store_json_path.is_some(), |m| {
                                    m.child(
                                        div()
                                            .id("mig-toggle-settings")
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.migration_include_settings =
                                                    !this.migration_include_settings;
                                                cx.notify();
                                            }))
                                            .child(
                                                div()
                                                    .size(px(16.))
                                                    .rounded(px(4.))
                                                    .border_1()
                                                    .border_color(if include_settings {
                                                        palette.primary
                                                    } else {
                                                        palette.input_border
                                                    })
                                                    .bg(if include_settings {
                                                        palette.primary
                                                    } else {
                                                        palette.input_bg
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .flex_shrink_0()
                                                    .when(include_settings, |b| {
                                                        b.child(
                                                            svg()
                                                                .path("icons/check.svg")
                                                                .size(px(11.))
                                                                .text_color(rgb(0xFFFFFF)),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .text_color(palette.text_primary)
                                                    .child(if is_en {
                                                        "Also import preferences (keep current hotkeys)"
                                                    } else {
                                                        "同时迁移偏好设置（保留当前快捷键）"
                                                    }),
                                            ),
                                    )
                                })
                                .child(
                                    div()
                                        .id("mig-pick-other")
                                        .text_size(px(12.))
                                        .text_color(palette.primary)
                                        .cursor_pointer()
                                        .hover(|s| s.underline())
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.pick_ecopaste_file(cx);
                                        }))
                                        .child(if is_en {
                                            "Choose another EcoPaste.db file..."
                                        } else {
                                            "选择其他位置的 EcoPaste.db..."
                                        }),
                                )
                        } else {
                            modal
                                .child(
                                    div()
                                        .w_full()
                                        .p(px(12.))
                                        .rounded(px(8.))
                                        .bg(palette.backup_tile_bg)
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(palette.text_primary)
                                                .child(if is_en {
                                                    "Default shortcuts: Alt + C (Clipboard) / Alt + X (Preferences)"
                                                } else {
                                                    "默认快捷键：Alt + C 呼出剪贴板，Alt + X 打开设置"
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(palette.text_secondary)
                                                .child(if is_en {
                                                    "No local EcoPaste database detected automatically. You can manually pick one if needed."
                                                } else {
                                                    "未在默认路径检测到 EcoPaste 数据库，如有备份可手动选择导入。"
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("mig-pick-manual")
                                        .w_full()
                                        .h(px(32.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(palette.input_border)
                                        .bg(palette.input_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .gap(px(6.))
                                        .text_size(px(12.5))
                                        .text_color(palette.text_primary)
                                        .cursor_pointer()
                                        .hover(move |s| {
                                            s.border_color(palette.primary)
                                                .text_color(palette.primary)
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.pick_ecopaste_file(cx);
                                        }))
                                        .child(
                                            svg()
                                                .path("icons/database-import.svg")
                                                .size(px(14.))
                                                .text_color(palette.text_primary),
                                        )
                                        .child(if is_en {
                                            "Select EcoPaste.db to migrate"
                                        } else {
                                            "手动选择 EcoPaste.db 迁移"
                                        }),
                                )
                        }
                    })
                    .when_some(err_opt, |modal, err| {
                        modal.child(
                            div()
                                .w_full()
                                .px(px(10.))
                                .py(px(7.))
                                .rounded(px(6.))
                                .bg(palette.danger_hover_bg)
                                .text_size(px(12.))
                                .text_color(palette.danger)
                                .child(err),
                        )
                    })
                    // Footer buttons
                    .child(
                        div()
                            .w_full()
                            .pt(px(2.))
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .when(is_migrating, |row| {
                                row.child(
                                    div()
                                        .h(px(32.))
                                        .px(px(16.))
                                        .rounded(px(6.))
                                        .bg(palette.primary)
                                        .opacity(0.65)
                                        .flex()
                                        .items_center()
                                        .text_size(px(13.))
                                        .text_color(rgb(0xFFFFFF))
                                        .child(if is_en { "Migrating..." } else { "正在迁移中..." }),
                                )
                            })
                            .when(!is_migrating && report_opt.is_none() && source_opt.is_some(), |row| {
                                row.child(
                                    div()
                                        .id("mig-skip")
                                        .h(px(32.))
                                        .px(px(14.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(palette.input_border)
                                        .flex()
                                        .items_center()
                                        .text_size(px(13.))
                                        .text_color(palette.text_primary)
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(palette.hover_bg))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.dismiss_migration_guide(cx);
                                        }))
                                        .child(if is_en { "Skip" } else { "暂不迁移" }),
                                )
                                .child(
                                    div()
                                        .id("mig-start")
                                        .h(px(32.))
                                        .px(px(16.))
                                        .rounded(px(6.))
                                        .bg(palette.primary)
                                        .flex()
                                        .items_center()
                                        .text_size(px(13.))
                                        .text_color(rgb(0xFFFFFF))
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(palette.primary_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.run_ecopaste_migration(cx);
                                        }))
                                        .child(if is_en {
                                            "Migrate Now"
                                        } else {
                                            "一键迁移"
                                        }),
                                )
                            })
                            .when(!is_migrating && (report_opt.is_some() || source_opt.is_none()), |row| {
                                row.child(
                                    div()
                                        .id("mig-finish")
                                        .h(px(32.))
                                        .px(px(18.))
                                        .rounded(px(6.))
                                        .bg(palette.primary)
                                        .flex()
                                        .items_center()
                                        .text_size(px(13.))
                                        .text_color(rgb(0xFFFFFF))
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(palette.primary_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.dismiss_migration_guide(cx);
                                        }))
                                        .child(if is_en {
                                            "Get Started"
                                        } else {
                                            "开始使用"
                                        }),
                                )
                            }),
                    ),
            )
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (is_dark, is_en, search_pos, vis, auto_paste) = {
            let s = cx.global::<AppShared>();
            (
                s.is_dark(),
                s.is_en(),
                s.settings.search_position,
                ActionVisibility {
                    copy: s.settings.show_copy_btn,
                    paste_plain: s.settings.show_paste_plain_btn,
                    note: s.settings.show_note_btn,
                    favorite: s.settings.show_favorite_btn,
                    delete: s.settings.show_delete_btn,
                },
                s.settings.auto_paste,
            )
        };
        let palette = SnapPalette::from_dark(is_dark);
        let now_ts = Utc::now().timestamp();
        let item_count = self.items.len();

        let list_area = if item_count == 0 {
            div()
                .flex_1()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .window_control_area(WindowControlArea::Drag)
                .child(
                    svg()
                        .path("icons/clipboard.svg")
                        .size(px(32.))
                        .text_color(palette.text_placeholder),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(palette.text_secondary)
                        .child(if is_en {
                            "No clipboard history yet"
                        } else {
                            "暂无剪贴板记录"
                        }),
                )
                .into_any_element()
        } else {
            let items_snapshot = Arc::clone(&self.items);
            let data_dir = cx.global::<AppShared>().data_dir.clone();
            let entity = cx.entity().clone();
            let scroll_handle = self.scroll_handle.clone();
            let content_h = (item_count as f32) * 122.0;
            let list_el = uniform_list(
                "clip-list",
                item_count,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    let mut out = Vec::with_capacity(range.len());
                    if range.start > 2 && !this.show_back_to_top {
                        this.show_back_to_top = true;
                    } else if range.start == 0 && this.show_back_to_top && this.selected_index <= 2 {
                        this.show_back_to_top = false;
                    }
                    if this.has_more && range.end + 12 >= items_snapshot.len() {
                        this.load_more_items(cx);
                    }
                    let sel = this.selected_index;
                    let hov = this.hovered_index;
                    let mut lazy_thumbs: Vec<String> = Vec::new();
                    for ix in range {
                        if let Some(item) = items_snapshot.get(ix) {
                            out.push(Self::render_card(
                                sel,
                                hov,
                                ix,
                                item.clone(),
                                palette,
                                is_en,
                                now_ts,
                                vis,
                                auto_paste,
                                &data_dir,
                                &mut lazy_thumbs,
                                entity.clone(),
                            ));
                        }
                    }
                    for orig in lazy_thumbs {
                        this.schedule_lazy_thumb(orig, data_dir.clone(), cx);
                    }
                    out
                }),
            )
            .track_scroll(&scroll_handle)
            .size_full();

            // Wrap list in bounded 24-entry LRU ImageCache so GPU textures & decoded bitmaps stay strictly capped
            let list_cached = image_cache(self.image_cache.clone())
                .size_full()
                .child(list_el);

            // Whenever cards don't fill the full viewport height, keep the blank white space below natively draggable!
            let avail_list_h = (f32::from(window.viewport_size().height) - 96.0).max(120.0);
            if content_h < avail_list_h {
                div()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .w_full()
                            .h(px(content_h))
                            .flex_shrink_0()
                            .child(list_cached),
                    )
                    .child(
                        div()
                            .flex_1()
                            .w_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .child(list_cached)
                    .into_any_element()
            }
        };

        let list_area = div()
            .flex_1()
            .w_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(list_area)
            .with_animation(
                ("list-cat-fade", self.category_phase as usize),
                Animation::new(Duration::from_millis(150)).with_easing(ease_out_quint()),
                |el, t| el.opacity(0.65 + 0.35 * t).pt(px((1.0 - t) * 5.0)),
            )
            .into_any_element();

        let search_el = self.render_search_bar(palette);
        let cat_el = self.render_category_bar(palette, is_en, cx);
        let show_fab = self.show_back_to_top && item_count > 4;
        let ctx_menu_opt = self.context_menu.clone();

        let drag_strip = |h: f32| {
            div()
                .w_full()
                .h(px(h))
                .flex_shrink_0()
                .window_control_area(WindowControlArea::Drag)
        };

        let focus_handle = self.focus_handle.clone();
        let mut root = div()
            .relative()
            .size_full()
            .bg(palette.main_bg)
            .font_family(UI_FONT)
            .track_focus(&focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .flex()
            .flex_col()
            .child(drag_strip(12.));

        if search_pos == SearchPosition::Top {
            root = root
                .child(search_el)
                .child(drag_strip(8.))
                .child(cat_el)
                .child(drag_strip(6.))
                .child(list_area);
        } else {
            root = root
                .child(cat_el)
                .child(drag_strip(6.))
                .child(list_area)
                .child(div().pt(px(6.)).pb(px(10.)).child(search_el));
        }

        root
            // Floating Back-to-Top circular button matching 1.png
            .when(show_fab, |root| {
                root.child(
                    div()
                        .id("fab-top")
                        .absolute()
                        .right(px(16.))
                        .size(px(40.))
                        .rounded_full()
                        .bg(palette.card_bg)
                        .border_1()
                        .border_color(palette.card_border)
                        .shadow_lg()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.border_color(palette.primary))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
                            this.selected_index = 0;
                            this.show_back_to_top = false;
                            cx.notify();
                        }))
                        .child(
                            svg()
                                .path("icons/arrow-up-to-line.svg")
                                .size(px(18.))
                                .text_color(palette.text_primary),
                        )
                        .with_animation(
                            "fab-top-enter",
                            Animation::new(Duration::from_millis(190)).with_easing(ease_out_quint()),
                            |el, t| el.opacity(t).bottom(px(6.0 + t * 12.0)),
                        ),
                )
            })
            .when_some(ctx_menu_opt, |root, menu| {
                root.child(self.render_context_menu(menu, palette, is_en, cx))
            })
            .when(self.editing_note_id.is_some(), |root| {
                root.child(self.render_note_modal(palette, is_en, cx))
            })
            .when(self.confirm_delete_id.is_some(), |root| {
                root.child(self.render_delete_modal(palette, is_en, cx))
            })
            .when(self.show_migration_guide, |root| {
                root.child(self.render_migration_guide_modal(palette, is_en, cx))
            })
            .with_animation(
                ("main-win-open", self.open_phase as usize),
                Animation::new(Duration::from_millis(145)).with_easing(ease_out_quint()),
                |el, t| el.opacity(0.86 + 0.14 * t),
            )
    }
}

fn thumb_opt_is_none(path: &str, data_dir: &Path) -> bool {
    !path.is_empty() && !thumbs::thumb_path_for(data_dir, Path::new(path)).is_file()
}

fn is_image_file_path(path: &str) -> bool {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp")
}
