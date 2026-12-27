use crate::storage::ecopaste::{MigrationProgress, MigrationStage};
use crate::ui::theme::SnapPalette;
use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, App, ElementId, InteractiveElement, IntoElement,
    MouseButton, ObjectFit, ParentElement, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement, Styled, StyledImage, Transformation, Window, anchored, deferred,
    div, ease_out_quint, img, prelude::FluentBuilder, pulsating_between, px, radians, relative,
    svg,
};
use std::f32::consts::PI;
use std::time::Duration;

fn lerp_rgba(a: gpui::Rgba, b: gpui::Rgba, t: f32) -> gpui::Rgba {
    let t = t.clamp(0.0, 1.0);
    gpui::Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Crisp full-color Plan A SnapPaste brand icon rendered identically to app.ico
pub fn brand_logo(size: f32) -> impl IntoElement {
    img("icons/app-logo.png")
        .size(px(size))
        .object_fit(ObjectFit::Contain)
        .flex_shrink_0()
}

/// Ant Design v5 pill switch matching 6.png - 10.png (44 x 22 px capsule)
/// with smooth spring thumb slide + track color cross-fade.
pub fn ant_switch(
    id: impl Into<ElementId>,
    checked: bool,
    palette: SnapPalette,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let el_id = id.into();
    let spring_id = ElementId::NamedChild(std::sync::Arc::new(el_id.clone()), "sw-spring".into());
    let target = if checked { 1.0f32 } else { 0.0f32 };

    div()
        .id(el_id)
        .occlude()
        .w(px(44.))
        .h(px(22.))
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            on_toggle(!checked, window, cx);
        })
        .child(
            div()
                .relative()
                .size_full()
                .rounded_full()
                .with_spring(
                    spring_id,
                    SpringAnimation::new(SpringConfig::new(420.0, 32.0, 1.0))
                        .to(target)
                        .with_epsilon(0.004),
                    move |track, t| {
                        let clamped = t.clamp(0.0, 1.0);
                        let bg = lerp_rgba(palette.switch_off, palette.primary, clamped);
                        let thumb_left = 2.0 + clamped * 22.0;
                        track.bg(bg).child(
                            div()
                                .absolute()
                                .top(px(2.))
                                .left(px(thumb_left))
                                .size(px(18.))
                                .rounded_full()
                                .bg(palette.switch_thumb)
                                .shadow_sm(),
                        )
                    },
                ),
        )
}

/// Outlined button matching "自定义" in 7.png
pub fn ant_outline_btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    palette: SnapPalette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
        .occlude()
        .h(px(30.))
        .px(px(14.))
        .rounded(px(6.))
        .bg(palette.input_bg)
        .border_1()
        .border_color(palette.input_border)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .text_color(palette.text_primary)
        .cursor_pointer()
        .hover(move |s| s.border_color(palette.primary).text_color(palette.primary))
        .on_click(move |ev, window, cx| on_click(ev, window, cx))
        .child(label.into())
}

/// Compact dropdown selector trigger + popup menu matching 6.png / 7.png / 9.png
pub fn ant_select_menu<T: Copy + PartialEq + 'static>(
    id: impl Into<ElementId>,
    menu_id: &'static str,
    current: T,
    options: Vec<(T, &'static str)>,
    is_open: bool,
    palette: SnapPalette,
    min_w: f32,
    on_toggle_open: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    on_select: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let current_label = options
        .iter()
        .find(|(v, _)| *v == current)
        .map(|(_, l)| *l)
        .unwrap_or("");

    div()
        .relative()
        .child(
            div()
                .id(id.into())
                .occlude()
                .min_w(px(min_w))
                .h(px(32.))
                .px(px(12.))
                .rounded(px(6.))
                .bg(palette.input_bg)
                .border_1()
                .border_color(if is_open {
                    palette.primary
                } else {
                    palette.input_border
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .text_size(px(13.))
                .text_color(palette.text_primary)
                .cursor_pointer()
                .hover(move |s| s.border_color(palette.primary))
                .on_click(move |ev, window, cx| on_toggle_open(ev, window, cx))
                .child(current_label)
                .child(
                    svg()
                        .path("icons/chevron-down.svg")
                        .size(px(13.))
                        .text_color(palette.text_secondary)
                        .with_spring(
                            (menu_id, 9999usize),
                            SpringAnimation::new(SpringConfig::new(380.0, 28.0, 1.0))
                                .to(if is_open { PI } else { 0.0 })
                                .with_epsilon(0.01),
                            |icon, angle| {
                                icon.with_transformation(Transformation::rotate(radians(angle)))
                            },
                        ),
                ),
        )
        .when(is_open, |container| {
            container.child(
                div()
                    .absolute()
                    .top(px(36.))
                    .right_0()
                    .child(
                        deferred(
                            anchored()
                                .anchor(Anchor::TopRight)
                                .snap_to_window_with_margin(px(8.))
                                .child(
                                    div()
                                        .occlude()
                                        .min_w(px(min_w.max(112.)))
                                        .bg(palette.card_bg)
                                        .border_1()
                                        .border_color(palette.card_border)
                                        .rounded(px(8.))
                                        .shadow_lg()
                                        .py(px(4.))
                                        .flex()
                                        .flex_col()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation();
                                        })
                                        .children(options.into_iter().enumerate().map(
                                            |(idx, (val, label))| {
                                                let selected = val == current;
                                                let on_sel = on_select.clone();
                                                div()
                                                    .id((menu_id, idx))
                                                    .occlude()
                                                    .px(px(12.))
                                                    .py(px(7.))
                                                    .mx(px(4.))
                                                    .rounded(px(5.))
                                                    .text_size(px(13.))
                                                    .cursor_pointer()
                                                    .bg(if selected {
                                                        palette.primary_soft
                                                    } else {
                                                        gpui::rgba(0x00000000)
                                                    })
                                                    .text_color(if selected {
                                                        palette.primary
                                                    } else {
                                                        palette.text_primary
                                                    })
                                                    .hover(move |s| s.bg(palette.hover_bg))
                                                    .on_click(move |_, window, cx| {
                                                        on_sel(val, window, cx)
                                                    })
                                                    .child(label)
                                            },
                                        ))
                                        .with_animation(
                                            (menu_id, 8888usize),
                                            Animation::new(Duration::from_millis(160))
                                                .with_easing(ease_out_quint()),
                                            |el, t| el.opacity(t).mt(px((1.0 - t) * -6.0)),
                                        ),
                                ),
                        )
                        .with_priority(10),
                    ),
            )
        })
}

/// Animated live progress card for background EcoPaste migration
pub fn migration_progress_card(
    progress: &MigrationProgress,
    anim_frame: usize,
    palette: SnapPalette,
    is_en: bool,
) -> AnyElement {
    let ratio = progress.percent().clamp(0.05, 1.0);
    let pct = (ratio * 100.0).round() as u32;
    let dots = match (anim_frame / 5) % 4 {
        0 => "",
        1 => ".",
        2 => "..",
        _ => "...",
    };
    let stage_text = if is_en {
        match progress.stage {
            MigrationStage::Reading => format!("Reading EcoPaste database{}", dots),
            MigrationStage::Processing => format!(
                "Migrating items ({} / {}){}",
                progress.current, progress.total, dots
            ),
            MigrationStage::WritingDb => format!("Writing to local database{}", dots),
            MigrationStage::SyncingSettings => format!("Syncing preferences{}", dots),
        }
    } else {
        match progress.stage {
            MigrationStage::Reading => format!("正在读取 EcoPaste 数据库{}", dots),
            MigrationStage::Processing => format!(
                "正在迁移记录 ({} / {}){}",
                progress.current, progress.total, dots
            ),
            MigrationStage::WritingDb => format!("正在写入本地数据库{}", dots),
            MigrationStage::SyncingSettings => format!("正在同步偏好设置{}", dots),
        }
    };

    let sub_text = if is_en {
        format!(
            "Copied {} images · Running in background, please wait",
            progress.images_copied
        )
    } else {
        format!(
            "已复制 {} 张图片 · 后台迁移中，请稍候",
            progress.images_copied
        )
    };

    div()
        .w_full()
        .p(px(12.))
        .rounded(px(8.))
        .bg(palette.primary_soft)
        .border_1()
        .border_color(palette.primary)
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .size(px(8.))
                                .rounded_full()
                                .bg(palette.primary)
                                .flex_shrink_0()
                                .with_animation(
                                    "mig-dot-pulse",
                                    Animation::new(Duration::from_millis(1100))
                                        .repeat()
                                        .with_easing(pulsating_between(0.35, 1.0)),
                                    |el, op| el.opacity(op),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .truncate()
                                .child(stage_text),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.primary)
                        .flex_shrink_0()
                        .child(format!("{}%", pct)),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(8.))
                .rounded_full()
                .bg(if palette.is_dark {
                    gpui::rgba(0xFFFFFF1A)
                } else {
                    gpui::rgba(0x1677FF24)
                })
                .overflow_hidden()
                .child(
                    div()
                        .relative()
                        .h_full()
                        .rounded_full()
                        .bg(palette.primary)
                        .overflow_hidden()
                        .with_spring(
                            "mig-bar-spring",
                            SpringAnimation::new(SpringConfig::new(220.0, 26.0, 1.0))
                                .to(ratio)
                                .with_epsilon(0.002),
                            |bar, w| bar.w(relative(w.clamp(0.04, 1.0))),
                        )
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .w(relative(0.28))
                                .rounded_full()
                                .bg(gpui::rgba(0xFFFFFF4A))
                                .with_animation(
                                    "mig-shimmer",
                                    Animation::new(Duration::from_millis(1050)).repeat(),
                                    |el, t| el.left(relative(-0.28 + t * 1.28)),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(palette.text_secondary)
                .child(sub_text),
        )
        .into_any_element()
}

/// Settings group card with bold section title (1:1 with 6.png - 11.png)
pub fn setting_section(
    title: impl Into<SharedString>,
    palette: SnapPalette,
    rows: Vec<AnyElement>,
) -> AnyElement {
    let mut card = div()
        .w_full()
        .bg(palette.pref_card_bg)
        .rounded(px(10.))
        .border_1()
        .border_color(if palette.is_dark {
            palette.card_border
        } else {
            gpui::rgba(0x00000008)
        })
        .flex()
        .flex_col();

    let count = rows.len();
    for (i, row) in rows.into_iter().enumerate() {
        card = card.child(row);
        if i + 1 < count {
            card = card.child(div().w_full().h(px(1.)).bg(palette.divider));
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .px(px(4.))
                .text_size(px(14.))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(palette.text_primary)
                .child(title.into()),
        )
        .child(card)
        .into_any_element()
}

/// Single setting row with optional gray subtitle and right-aligned control
pub fn setting_row(
    title: impl Into<SharedString>,
    subtitle: Option<&'static str>,
    palette: SnapPalette,
    control: AnyElement,
) -> AnyElement {
    div()
        .w_full()
        .min_h(px(56.))
        .px(px(18.))
        .py(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(palette.text_primary)
                        .child(title.into()),
                )
                .when_some(subtitle, |d, sub| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .text_color(palette.text_secondary)
                            .child(sub),
                    )
                }),
        )
        .child(div().flex_shrink_0().child(control))
        .into_any_element()
}
