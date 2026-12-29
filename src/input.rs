//! Inline native text editor backed by GPUI's `ElementInputHandler`.
//!
//! Text and caret are held in memory next to the view. The editor is painted
//! by a custom element so it can register the platform input handler and draw
//! the value, placeholder, selection and caret without adding a heavyweight
//! editor dependency.
use crate::theme::*;
use gpui::{
    canvas, div, fill, prelude::*, px, rgb, App, Bounds, ClipboardItem, Context, CursorStyle,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable, Font, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseUpEvent, ParentElement, Pixels, Render, SharedString,
    TextAlign, TextRun, UTF16Selection, Window,
};
use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

const FONT_SIZE: Pixels = px(13.);
const LINE_HEIGHT: Pixels = px(18.);
const PADDING: Pixels = px(10.);

type InputCallback = Arc<dyn Fn(&mut App, &str)>;

pub struct NativeInput {
    id: &'static str,
    placeholder: SharedString,
    content: SharedString,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    focus: Option<FocusHandle>,
    enabled: bool,
    changed: InputCallback,
}

impl NativeInput {
    pub fn new(
        cx: &mut Context<Self>,
        id: &'static str,
        placeholder: SharedString,
        text: &str,
        enabled: bool,
        changed: InputCallback,
    ) -> Self {
        Self {
            id,
            placeholder,
            content: text.to_owned().into(),
            selected: text.len()..text.len(),
            reversed: false,
            marked: None,
            focus: Some(cx.focus_handle()),
            enabled,
            changed,
        }
    }

    /// Update the displayed value from the view model. A no-op when the
    /// callback only echoed the current editor value, which is important for
    /// not resetting the caret on each keystroke.
    #[allow(dead_code)]
    pub fn set(&mut self, text: &str) {
        if self.content.as_ref() != text {
            self.content = text.to_owned().into();
            self.selected = self.content.len()..self.content.len();
            self.reversed = false;
            self.marked = None;
        }
    }

    #[allow(dead_code)]
    pub fn text(&self) -> &str {
        &self.content
    }

    pub(crate) fn commit(&self, cx: &mut App) {
        self.changed(cx);
    }

    pub(crate) fn focus(&self) -> FocusHandle {
        self.focus
            .as_ref()
            .expect("native input is bound to a GPUI view")
            .clone()
    }

    fn changed(&self, cx: &mut App) {
        (self.changed)(cx, self.content.as_ref());
    }

    #[cfg(test)]
    fn select_all_plain(&mut self) {
        self.selected = 0..self.content.len();
        self.reversed = false;
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn clamp_boundary(&self, at: usize) -> usize {
        let mut at = at.min(self.content.len());
        while !self.content.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    fn replace_forced(&mut self, range: Range<usize>, value: &str, marked: bool) -> bool {
        if !self.enabled {
            return false;
        }
        let start = self.clamp_boundary(range.start);
        let end = self.clamp_boundary(range.end.max(start));
        let value = value.replace(['\r', '\n'], "");
        self.content = format!(
            "{}{}{}",
            &self.content[..start],
            value,
            &self.content[end..]
        )
        .into();
        let end = start + value.len();
        self.selected = end..end;
        self.reversed = false;
        self.marked = if marked && !value.is_empty() {
            Some(start..end)
        } else {
            None
        };
        true
    }

    fn prev(&self, at: usize) -> usize {
        let at = self.clamp_boundary(at);
        self.content[..at]
            .grapheme_indices(true)
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next(&self, at: usize) -> usize {
        let at = self.clamp_boundary(at);
        self.content[at..]
            .grapheme_indices(true)
            .nth(1)
            .map(|(i, _)| i + at)
            .unwrap_or(self.content.len())
    }

    fn utf8(&self, units: usize) -> usize {
        let mut units_seen = 0;
        let mut at = 0;
        for ch in self.content.chars() {
            if units_seen >= units {
                break;
            }
            units_seen += ch.len_utf16();
            at += ch.len_utf8();
        }
        at
    }

    fn utf16(&self, at: usize) -> usize {
        let at = self.clamp_boundary(at);
        self.content[..at].chars().map(char::len_utf16).sum()
    }

    fn to_utf8(&self, r: &Range<usize>) -> Range<usize> {
        let start = self.utf8(r.start);
        let end = self.utf8(r.end.max(r.start));
        start..end.max(start)
    }

    fn to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        let start = self.clamp_boundary(r.start);
        let end = self.clamp_boundary(r.end.max(r.start));
        self.utf16(start)..self.utf16(end)
    }

    fn replace_at(
        &mut self,
        range: Range<usize>,
        value: &str,
        cx: &mut Context<Self>,
        marked: bool,
    ) {
        if self.replace_forced(range, value, marked) {
            self.changed(cx);
            cx.notify();
        }
    }

    fn replace(
        &mut self,
        range: Option<Range<usize>>,
        value: &str,
        cx: &mut Context<Self>,
        marked: bool,
    ) {
        if !self.enabled {
            return;
        }
        let range = range
            .map(|r| self.to_utf8(&r))
            .or_else(|| self.marked.take())
            .unwrap_or_else(|| self.selected.clone());
        self.replace_at(range, value, cx, marked);
    }

    fn choose(&mut self, to: usize, cx: &mut Context<Self>) {
        let to = self.clamp_boundary(to);
        self.selected = to..to;
        self.reversed = false;
        self.marked = None;
        cx.notify();
    }

    fn select_to(&mut self, to: usize, cx: &mut Context<Self>) {
        let to = self.clamp_boundary(to);
        let anchor = if self.reversed {
            self.selected.end
        } else {
            self.selected.start
        };
        if to >= anchor {
            self.selected = anchor..to;
            self.reversed = false;
        } else {
            self.selected = to..anchor;
            self.reversed = true;
        }
        self.marked = None;
        cx.notify();
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selected = 0..self.content.len();
        self.reversed = false;
        self.marked = None;
        cx.notify();
    }

    fn delete_word_before_caret(&mut self, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            self.replace_at(self.selected.clone(), "", cx, false);
            return;
        }
        let end = self.clamp_boundary(self.selected.start);
        let mut start = end;
        while start > 0 {
            let prev = self.prev(start);
            let c = self.content[prev..start].chars().next().unwrap_or_default();
            if c.is_alphanumeric() {
                break;
            }
            start = prev;
        }
        while start > 0 {
            let prev = self.prev(start);
            let c = self.content[prev..start].chars().next().unwrap_or_default();
            if !c.is_alphanumeric() {
                break;
            }
            start = prev;
        }
        if start < end {
            self.replace_at(start..end, "", cx, false);
        }
    }

    fn click(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.click_with_to(event, self.content.len(), window, cx);
    }

    fn click_with_to(
        &mut self,
        event: &MouseDownEvent,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.enabled {
            return;
        }
        let handle = self.focus();
        handle.focus(window, cx);
        // Claim the press so a focusable ancestor cannot take it back after
        // this bubble listener has focused the field.
        window.prevent_default();
        if event.modifiers.shift {
            self.select_to(to, cx);
        } else {
            self.choose(to, cx);
        }
    }

    /// Pure editor transition used by native input handlers and unit tests.
    fn edit(&mut self, key: &str, key_char: Option<&str>, shift: bool) -> bool {
        if !self.enabled {
            return false;
        }
        let old = (
            self.content.clone(),
            self.selected.clone(),
            self.reversed,
            self.marked.clone(),
        );
        match key {
            "backspace" => {
                let at = if self.selected.is_empty() {
                    self.prev(self.selected.start)
                } else {
                    self.selected.start
                };
                let r = if self.selected.is_empty() {
                    at..self.selected.end
                } else {
                    self.selected.clone()
                };
                if !r.is_empty() {
                    self.replace_forced(r, "", false);
                }
            }
            "delete" => {
                let r = if self.selected.is_empty() {
                    self.selected.start..self.next(self.selected.end)
                } else {
                    self.selected.clone()
                };
                if !r.is_empty() {
                    self.replace_forced(r, "", false);
                }
            }
            "left" | "right" => {
                let forward = key == "right";
                if !self.selected.is_empty() && !shift {
                    let at = if forward {
                        self.selected.end
                    } else {
                        self.selected.start
                    };
                    self.selected = at..at;
                    self.reversed = false;
                } else if shift {
                    let anchor = if self.reversed {
                        self.selected.end
                    } else {
                        self.selected.start
                    };
                    let at = if forward {
                        self.next(anchor)
                    } else {
                        self.prev(anchor)
                    };
                    if at < anchor {
                        self.selected = at..anchor;
                        self.reversed = true;
                    } else {
                        self.selected = anchor..at;
                        self.reversed = false;
                    }
                } else {
                    let anchor = self.selected.end;
                    let at = if forward {
                        self.next(anchor)
                    } else {
                        self.prev(anchor)
                    };
                    self.selected = at..at;
                    self.reversed = false;
                }
                self.marked = None;
            }
            "home" | "up" if !shift => {
                self.selected = 0..0;
                self.reversed = false;
                self.marked = None;
            }
            "end" | "down" if !shift => {
                let end = self.content.len();
                self.selected = end..end;
                self.reversed = false;
                self.marked = None;
            }
            _ if !shift => {
                if let Some(ch) =
                    key_char.filter(|c| !c.is_empty() && !c.chars().any(char::is_control))
                {
                    self.replace_forced(self.selected.clone(), ch, false);
                }
            }
            _ => {}
        }
        (
            self.content.clone(),
            self.selected.clone(),
            self.reversed,
            self.marked.clone(),
        ) != old
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let shortcut = mods.control || mods.platform;
        if !self.enabled {
            return;
        }
        if !shortcut && !mods.alt {
            if self.edit(key, event.keystroke.key_char.as_deref(), mods.shift) {
                self.changed(cx);
                window.notify_text_input_changed(&self.focus());
                window.notify_text_selection_changed(&self.focus());
                window.refresh();
                cx.notify();
            }
            return;
        }
        match key {
            "backspace" if mods.alt || shortcut => self.delete_word_before_caret(cx),
            "a" if shortcut => self.select_all(cx),
            "c" if shortcut && !self.selected.is_empty() => {
                cx.write_to_clipboard(ClipboardItem::new_string(
                    self.content[self.selected.clone()].to_string(),
                ));
            }
            "x" if shortcut && !self.selected.is_empty() => {
                cx.write_to_clipboard(ClipboardItem::new_string(
                    self.content[self.selected.clone()].to_string(),
                ));
                let range = self.selected.clone();
                self.replace_at(range, "", cx, false);
            }
            "v" if shortcut => {
                if let Some(value) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace(None, &value.replace(['\r', '\n'], ""), cx, false);
                }
            }
            _ => {}
        }
        window.notify_text_input_changed(&self.focus());
        window.notify_text_selection_changed(&self.focus());
        window.refresh();
    }
}

impl Focusable for NativeInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus()
    }
}

impl EntityInputHandler for NativeInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.to_utf8(&range);
        actual.replace(self.to_utf16(&r));
        Some(self.content[r].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.to_utf16(&self.selected),
            reversed: self.reversed,
        })
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.to_utf8(&range);
        if r.start <= self.content.len() && r.end <= self.content.len() {
            Some(Bounds::from_corners(
                bounds.origin,
                bounds.origin + gpui::point(bounds.size.width.min(px(8.)), bounds.size.height),
            ))
        } else {
            None
        }
    }

    fn character_index_for_point(
        &mut self,
        _: gpui::Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.to_utf16(r))
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.utf16(self.content.len()))
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.enabled
    }

    fn text_input_editable_range(
        &mut self,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.enabled.then(|| 0..self.utf16(self.content.len()))
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.enabled {
            return;
        }
        let range = self.to_utf8(&range);
        self.selected = range.clone();
        self.reversed = false;
        self.marked = None;
        window.notify_text_selection_changed(&self.focus());
        cx.notify();
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus());
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace(range, text, cx, false);
        window.notify_text_input_changed(&self.focus());
        window.notify_text_selection_changed(&self.focus());
        window.refresh();
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace(range, text, cx, true);
        if let (Some(mark), Some(sel)) = (self.marked.clone(), selected) {
            let base = self.utf16(mark.start);
            self.selected = self.utf8(base + sel.start)..self.utf8(base + sel.end.max(sel.start));
        }
        window.notify_text_input_changed(&self.focus());
        cx.notify();
    }
}

impl Render for NativeInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = self.enabled;
        let placeholder = self.placeholder.clone();
        let input = cx.entity();
        let focus = self.focus();
        let id = self.id;
        div()
            .relative()
            .h(px(24.))
            .w_full()
            .min_w(px(0.))
            .flex()
            .items_center()
            .child(
                gpui::InteractiveElement::id(div(), id)
                    .track_focus(&focus)
                    .when(enabled, |d| d.tab_stop(true))
                    .when(!enabled, |d| d.opacity(0.55))
                    .role(gpui::Role::TextInput)
                    .aria_label(placeholder.clone())
                    .aria_value(self.content.clone())
                    .cursor(CursorStyle::IBeam)
                    .flex()
                    .items_center()
                    .h_full()
                    .w_full()
                    .min_w(px(0.))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::click))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseUpEvent, _, cx| {
                            let _ = (this, cx);
                        }),
                    )
                    .on_key_down(cx.listener(Self::key))
                    .child({
                        canvas(
                            move |_, _, _| {},
                            move |bounds, _metrics, window, cx| {
                                let focus = input.read(cx).focus();
                                if input.read(cx).enabled && focus.is_focused(window) {
                                    window.handle_input(
                                        &focus,
                                        ElementInputHandler::new(bounds, input.clone()),
                                        cx,
                                    );
                                }
                                let input = input.read(cx);
                                let focused = input.enabled && focus.is_focused(window);
                                let disabled = !input.enabled;
                                let text = input.content.clone();
                                let placeholder = input.placeholder.clone();
                                let selected = input.selected.clone();
                                let caret = input.cursor();
                                let style = window.text_style();
                                let font = Font {
                                    family: style.font_family,
                                    features: style.font_features,
                                    fallbacks: style.font_fallbacks,
                                    weight: style.font_weight,
                                    style: style.font_style,
                                };
                                let run = |color: u32, len: usize| TextRun {
                                    len,
                                    font: font.clone(),
                                    color: rgb(color).into(),
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                };
                                let origin = gpui::point(
                                    bounds.origin.x + PADDING,
                                    bounds.origin.y + (bounds.size.height - LINE_HEIGHT) / 2.,
                                );
                                if text.is_empty() {
                                    if placeholder.is_empty() {
                                        return;
                                    }
                                    let line = window.text_system().shape_line(
                                        placeholder.clone(),
                                        FONT_SIZE,
                                        &[run(DIM, placeholder.len())],
                                        None,
                                    );
                                    let _ = line.paint(
                                        origin,
                                        LINE_HEIGHT,
                                        TextAlign::Left,
                                        None,
                                        window,
                                        cx,
                                    );
                                    if focused {
                                        let caret = Bounds::from_corners(
                                            gpui::point(
                                                origin.x + px(1.),
                                                bounds.origin.y + px(3.),
                                            ),
                                            gpui::point(
                                                origin.x + px(2.),
                                                bounds.origin.y + bounds.size.height - px(3.),
                                            ),
                                        );
                                        window.paint_quad(fill(caret, rgb(ACCENT)));
                                    }
                                    return;
                                }
                                if focused
                                    && selected.start < selected.end
                                    && selected.end <= text.len()
                                {
                                    let x0 = window
                                        .text_system()
                                        .shape_line(
                                            SharedString::from(text[..selected.start].to_owned()),
                                            FONT_SIZE,
                                            &[run(TEXT, selected.start)],
                                            None,
                                        )
                                        .width();
                                    let x1 = window
                                        .text_system()
                                        .shape_line(
                                            SharedString::from(text[..selected.end].to_owned()),
                                            FONT_SIZE,
                                            &[run(TEXT, selected.end)],
                                            None,
                                        )
                                        .width();
                                    window.paint_quad(fill(
                                        Bounds::from_corners(
                                            gpui::point(origin.x + x0, bounds.origin.y + px(2.)),
                                            gpui::point(
                                                origin.x + x1,
                                                bounds.origin.y + bounds.size.height - px(2.),
                                            ),
                                        ),
                                        rgb(ACCENT_SOFT),
                                    ));
                                }
                                let line = window.text_system().shape_line(
                                    text.clone(),
                                    FONT_SIZE,
                                    &[run(if disabled { DIM } else { TEXT }, text.len())],
                                    None,
                                );
                                let _ = line.paint(
                                    origin,
                                    LINE_HEIGHT,
                                    TextAlign::Left,
                                    None,
                                    window,
                                    cx,
                                );
                                if focused {
                                    let caret_x = window
                                        .text_system()
                                        .shape_line(
                                            SharedString::from(
                                                text[..caret.min(text.len())].to_owned(),
                                            ),
                                            FONT_SIZE,
                                            &[run(TEXT, caret)],
                                            None,
                                        )
                                        .width();
                                    let caret = Bounds::from_corners(
                                        gpui::point(
                                            origin.x + caret_x + px(1.),
                                            bounds.origin.y + px(3.),
                                        ),
                                        gpui::point(
                                            origin.x + caret_x + px(2.),
                                            bounds.origin.y + bounds.size.height - px(3.),
                                        ),
                                    );
                                    window.paint_quad(fill(caret, rgb(ACCENT)));
                                }
                            },
                        )
                        .absolute()
                        .size_full()
                    }),
            )
    }
}

pub fn display(input: &Entity<NativeInput>, cx: &mut gpui::App) -> gpui::AnyElement {
    let enabled = input.read(cx).enabled;
    div()
        .h(px(34.))
        .w_full()
        .min_w(px(0.))
        .flex_1()
        .px(px(0.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .bg(rgb(INK))
        .border_1()
        .border_color(rgb(BORDER))
        .text_size(px(13.))
        .text_color(rgb(if enabled { TEXT } else { DIM }))
        .child(input.clone())
        .into_any_element()
}

#[allow(dead_code)]
pub fn input(
    id: &'static str,
    placeholder: gpui::SharedString,
    text: &str,
    enabled: bool,
    cx: &mut App,
    changed: impl Fn(&mut App, &str) + 'static,
) -> Entity<NativeInput> {
    cx.new(|cx| NativeInput::new(cx, id, placeholder, text, enabled, Arc::new(changed)))
}

#[cfg(test)]
mod pure_tests {
    use super::*;

    fn input(text: &str, selected: Range<usize>) -> NativeInput {
        NativeInput {
            id: "test",
            placeholder: "placeholder".into(),
            content: text.to_owned().into(),
            selected,
            reversed: false,
            marked: None,
            focus: None,
            enabled: true,
            changed: Arc::new(|_, _| {}),
        }
    }

    #[test]
    fn utf16_and_utf8_ranges_roundtrip_astral_text() {
        let input = input("a😀é", 0..1);
        assert_eq!(input.to_utf16(&(0..5)), 0..3);
        assert_eq!(input.to_utf8(&(0..3)), 0..5);
        assert_eq!(input.next(0), 1);
        assert_eq!(input.next(1), 5);
        assert_eq!(input.prev(5), 1);
        assert_eq!(input.prev(1), 0);
        assert_eq!(input.prev(0), 0);
    }

    #[test]
    fn cursor_tracks_reversed_selection() {
        let mut input = input("hello", 1..4);
        assert_eq!(input.cursor(), 4);
        input.reversed = true;
        assert_eq!(input.cursor(), 1);
    }

    #[test]
    fn clamp_boundary_never_lands_inside_a_character() {
        let input = input("é", 0..2);
        assert_eq!(input.clamp_boundary(1), 0);
        assert_eq!(input.clamp_boundary(2), 2);
        assert_eq!(input.clamp_boundary(99), 2);
    }

    #[test]
    fn changed_only_resets_caret_for_real_external_changes() {
        let mut input = input("abc", 1..1);
        input.set("abc");
        assert_eq!(input.selected, 1..1);
        input.set("abcd");
        assert_eq!(input.selected, 4..4);
    }

    #[test]
    fn unmodified_keys_update_caret_and_delete_by_grapheme() {
        let mut input = input("ab😀", 0..0);
        assert!(input.edit("right", None, false));
        assert_eq!(input.cursor(), 1);
        assert!(input.edit("right", None, false));
        assert_eq!(input.cursor(), 2);
        assert!(input.edit("right", None, false));
        assert_eq!(input.cursor(), 6);
        assert!(input.edit("left", None, false));
        assert_eq!(input.cursor(), 2);
        assert!(input.edit("z", Some("z"), false));
        assert_eq!(input.text(), "abz😀");
        assert!(input.edit("left", None, false));
        assert!(input.edit("left", None, false));
        assert!(input.edit("backspace", None, false));
        assert_eq!(input.text(), "bz😀");
    }

    #[test]
    fn shortcut_state_shift_selection_and_disabled_input_is_inert() {
        let mut input = input("hello", 5..5);
        assert!(input.edit("left", None, true));
        assert_eq!(input.selected, 4..5);
        assert_eq!(input.cursor(), 4);
        assert!(input.edit("left", None, false));
        assert_eq!(input.selected, 4..4);
        input.select_all_plain();
        assert_eq!(input.selected, 0..5);
        input.enabled = false;
        assert!(!input.edit("backspace", None, false));
        assert!(!input.edit("x", Some("x"), false));
        assert_eq!(input.text(), "hello");
    }

    #[test]
    fn prev_next_use_grapheme_clusters() {
        let input = input("e\u{301}😀", 0..1);
        assert_eq!(input.next(0), "e\u{301}".len());
        assert_eq!(input.next("e\u{301}".len()), "e\u{301}😀".len());
        assert_eq!(input.prev("e\u{301}😀".len()), "e\u{301}".len());
        assert_eq!(input.prev("e\u{301}".len()), 0);
    }
}
