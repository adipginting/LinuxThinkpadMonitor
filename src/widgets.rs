//! Small shared controls, with native accessibility metadata and consistent
//! keyboard and pointer states. Platform menus and dialogs handle true modality.
use crate::theme::*;
use gpui::{
    div, px, rgb, svg, AnyElement, CursorStyle, Div, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Toggled,
};

/// Display/layout modifiers for both plain and identified GPUI elements.
pub trait FlexColumnExt: gpui::Styled + Sized {
    fn flex_col_if(self, condition: bool) -> Self {
        if condition {
            self.flex_col()
        } else {
            self
        }
    }
}
impl<T: gpui::Styled> FlexColumnExt for T {}

pub trait CardExt: Sized {
    fn when_compat(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self;
}
impl<T> CardExt for T {
    fn when_compat(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition {
            f(self)
        } else {
            self
        }
    }
}

pub fn icon(name: &'static str, color: u32, size: f32) -> impl IntoElement {
    // Single stroke library, embedded in the binary rather than fetched at runtime.
    let data: &'static [u8] = match name {
        "fan" => include_bytes!("../assets/fan.svg"),
        "logo" => include_bytes!("../assets/logo.svg"),
        "home" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m3 10 9-7 9 7v10a1 1 0 0 1-1 1h-5v-8H9v8H4a1 1 0 0 1-1-1z"/></svg>"#,
        "battery" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><rect x="2" y="6" width="17" height="12" rx="3"/><path d="M22 11v2"/><path d="M6 10h7v4H6z" fill="currentColor" stroke="none"/></svg>"#,
        "performance" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="7" y="7" width="10" height="10" rx="2"/><path d="M9 2v5m6-5v5M9 17v5m6-5v5M2 9h5m-5 6h5m10-6h5m-5 6h5"/></svg>"#,
        "monitor" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M2 13h4l3 7 5-17 3 10h5"/></svg>"#,
        "system" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="10"/><path d="M2 12h20M12 2c7 7 7 13 0 20-7-7-7-13 0-20z"/></svg>"#,
        "security" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m12 2 8 3v7c0 6-8 11-8 11s-8-5-8-11V5l8-3z"/><path d="m8 12 3 3 5-6"/></svg>"#,
        "mcp" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2a4 4 0 0 1 4 4v2a4 4 0 0 1-8 0V6a4 4 0 0 1 4-4zM12 18v4M8 22h8M5 12h14a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-4m-6-8H5a2 2 0 0 0-2 2v4a2 2 0 0 0 2 2h4"/></svg>"#,
        "sync" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 4v6h-6M3 20v-6h6M3 10a9 9 0 0 1 15-4l3 4m0 4a9 9 0 0 1-15 4l-3-4"/></svg>"#,
        "info" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="10"/><path d="M12 11v6m0-10v1"/></svg>"#,
        "bolt" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m13 2-9 12h7l-1 8 10-13h-7l0-7z"/></svg>"#,
        "shield" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="m12 2 8 3v7c0 6-8 11-8 11s-8-5-8-11V5l8-3z"/></svg>"#,
        "refresh" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M21 4v6h-6M3 20v-6h6M3 10a9 9 0 0 1 15-4l3 4m0 4a9 9 0 0 1-15 4l-3-4"/></svg>"#,
        "plus" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>"#,
        "min" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.5"><path d="M5 12h14"/></svg>"#,
        "max" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><rect x="5" y="5" width="14" height="14"/></svg>"#,
        "close" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><path d="m6 6 12 12M6 18 18 6"/></svg>"#,
        _ => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor"><circle cx="12" cy="12" r="7"/></svg>"#,
    };
    svg()
        .size(px(size))
        .data(data)
        .text_color(rgb(color))
        .into_any_element()
}

pub fn label(title: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .font(font(size, FontWeight::NORMAL))
        .text_color(rgb(color))
        .child(title.into())
}

pub fn heading(title: impl Into<SharedString>, size: f32) -> Div {
    div()
        .text_size(px(size))
        .font(font(size, FontWeight::BOLD))
        .text_color(rgb(TEXT))
        .child(title.into())
}

pub fn caption(title: impl Into<SharedString>) -> Div {
    label(title, 13.0, MUTED)
}

pub fn hint(title: impl Into<SharedString>) -> Div {
    label(title, 12.0, DIM).line_height(px(18.))
}

pub fn rule() -> Div {
    div().w_full().h(px(1.)).bg(rgb(BORDER))
}

pub fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(CARD_RADIUS)
        .p(px(20.))
        .gap(px(12.))
}

pub fn badge(text: impl Into<SharedString>, color: u32) -> Div {
    label(text, 12., color)
        .bg(alpha(color, 0.13))
        .px(px(9.))
        .py(px(4.))
        .rounded(px(5.))
        .font(font(12., FontWeight::SEMIBOLD))
}

/// Only use for text known not to be secret; remote diagnostics are never
/// passed here. Telemetry goes to stderr or the existing JSON store.
pub fn toast_view(message: &str, error: bool) -> AnyElement {
    let text = label(message.to_owned(), 13.0, INK)
        .bg(rgb(if error { BAD } else { OK }))
        .px(px(16.))
        .py(px(10.))
        .rounded(px(9.));
    div()
        .absolute()
        .bottom(px(24.))
        .left(px(0.))
        .w_full()
        .flex()
        .justify_center()
        .child(text)
        .into_any_element()
}

pub fn button(
    id: &'static str,
    text: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
    click: impl Fn(&(), &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let color = if primary { ACCENT } else { RAISED };
    let ink = TEXT;
    let text: SharedString = text.into();
    let spoken = text.clone();
    let press = std::sync::Arc::new(click);
    let key_press = press.clone();
    gpui::StatefulInteractiveElement::role(gpui::InteractiveElement::id(div(), id), Role::Button)
        .aria_label(spoken)
        .flex()
        .items_center()
        .justify_center()
        .gap_1()
        .h(px(36.))
        .occlude()
        .min_w(px(72.))
        .px(px(14.))
        .rounded(px(6.))
        .text_color(rgb(ink))
        .bg(rgb(color))
        .border_1()
        .border_color(rgb(if primary { ACCENT } else { BORDER }))
        .text_size(px(13.))
        .font(font(13., FontWeight::MEDIUM))
        .focusable()
        .tab_stop(true)
        .cursor(CursorStyle::PointingHand)
        .hover(|s| s.bg(rgb(if primary { ROSE } else { HOVER })))
        .opacity(if enabled { 1. } else { 0.45 })
        .focus_visible(focus_ring)
        .on_click(move |_, w, cx| {
            if enabled {
                press(&(), w, cx);
            }
        })
        .on_key_down(move |event: &gpui::KeyDownEvent, w, cx| {
            if enabled && event.keystroke.key == "enter" {
                key_press(&(), w, cx);
            }
        })
        .child(text)
        .into_any_element()
}

pub fn segment(
    id: &'static str,
    text: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    click: impl Fn(&(), &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let text: SharedString = text.into();
    let accessible_text = text.clone();
    let press = std::sync::Arc::new(click);
    let press_click = press.clone();
    gpui::InteractiveElement::id(div(), id)
        .on_click(move |_, w, cx| {
            if enabled {
                press_click(&(), w, cx);
            }
        })
        .role(Role::Button)
        .focusable()
        .tab_stop(true)
        .aria_label(accessible_text)
        .aria_selected(selected)
        .occlude()
        .flex_1()
        .min_w(px(0.))
        .h(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .text_size(px(13.))
        .font(font(13., FontWeight::MEDIUM))
        .bg(rgb(if selected { ACCENT_SOFT } else { RAISED }))
        .border_1()
        .border_color(rgb(if selected { 0x8b3343 } else { BORDER }))
        .text_color(rgb(if selected { ACCENT } else { TEXT }))
        .cursor(CursorStyle::PointingHand)
        .hover(|s| s.bg(rgb(if selected { 0x4a2630 } else { HOVER })))
        .opacity(if enabled { 1. } else { 0.43 })
        .focus_visible(focus_ring)
        .child(text)
        .into_any_element()
}

pub fn toggle(
    id: &'static str,
    enabled: bool,
    on: bool,
    click: impl Fn(&(), &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let press = std::sync::Arc::new(click);
    gpui::StatefulInteractiveElement::role(gpui::InteractiveElement::id(div(), id), Role::Switch)
        .aria_label("Toggle setting")
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .occlude()
        .w(px(44.))
        .h(px(24.))
        .rounded_full()
        .flex()
        .items_center()
        .p(px(3.))
        .flex_none()
        .bg(rgb(if on { ACCENT } else { BORDER }))
        .focusable()
        .tab_stop(true)
        .cursor(CursorStyle::PointingHand)
        .opacity(if enabled { 1. } else { 0.4 })
        .focus_visible(focus_ring)
        .on_click(move |_, w, cx| {
            if enabled {
                press(&(), w, cx)
            }
        })
        .child(
            div()
                .size(px(18.))
                .rounded_full()
                .bg(rgb(TEXT))
                .ml(if on { px(0.) } else { px(18.) })
                .into_any_element(),
        )
        .into_any_element()
}

pub fn meter(value: f64, color: u32) -> Div {
    let value = value.clamp(0., 100.) as f32 / 100.;
    div()
        .w_full()
        .h(px(6.))
        .rounded_full()
        .bg(rgb(RAISED))
        .child(
            div()
                .h_full()
                .w(gpui::relative(value))
                .bg(rgb(color))
                .rounded_full(),
        )
}

pub fn empty(message: &str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .p(px(20.))
        .text_color(rgb(DIM))
        .text_size(px(13.))
        .child(message.to_owned())
        .into_any_element()
}

pub fn short(text: &str, max: usize) -> SharedString {
    let mut chars = text.chars();
    let taken: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{taken}…").into()
    } else {
        taken.into()
    }
}
