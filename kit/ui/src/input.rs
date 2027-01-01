//! Text input: single- or multi-line, IME-aware, optional secret masking.

use crate::{self as ui, actions::*};
use gpui::{
    div, fill, point, prelude::*, px, relative, size, App, Bounds, ClipboardItem, Context,
    CursorStyle, ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, GlobalElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ShapedLine, SharedString, Style, TextRun, UTF16Selection,
    UnderlineStyle, Window,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

pub enum InputEvent {
    Changed,
    Submit,
}

pub struct TextInput {
    pub focus_handle: FocusHandle,
    content: String,
    placeholder: SharedString,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    lines: Vec<(usize, ShapedLine)>, // (byte offset of line start, shaped)
    bounds: Option<Bounds<Pixels>>,
    line_h: Pixels,
    /// How far the text is moved left to keep the cursor in a full field.
    scroll_x: Pixels,
    selecting: bool,
    pub secret: bool,
    pub multiline: bool,
    pub mono: bool,
    pub min_lines: usize,
    /// Draw its own field box with a focus ring.
    pub boxed: bool,
}

impl EventEmitter<InputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub fn new(cx: &mut Context<Self>, placeholder: impl Into<SharedString>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: String::new(),
            placeholder: placeholder.into(),
            selected: 0..0,
            reversed: false,
            marked: None,
            lines: vec![],
            bounds: None,
            line_h: px(18.),
            scroll_x: px(0.),
            selecting: false,
            secret: false,
            multiline: false,
            mono: false,
            min_lines: 1,
            boxed: false,
        }
    }

    pub fn boxed(mut self) -> Self {
        self.boxed = true;
        self
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.content = text.into();
        self.selected = self.content.len()..self.content.len();
        self
    }

    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    pub fn multiline(mut self, min_lines: usize) -> Self {
        self.multiline = true;
        self.min_lines = min_lines;
        self
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.content = text.into();
        self.selected = self.content.len()..self.content.len();
        self.marked = None;
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    pub fn select_all_text(&mut self, cx: &mut Context<Self>) {
        self.selected = 0..self.content.len();
        self.reversed = false;
        cx.notify();
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn move_to(&mut self, off: usize, cx: &mut Context<Self>) {
        self.selected = off..off;
        cx.notify();
    }

    fn select_to(&mut self, off: usize, cx: &mut Context<Self>) {
        if self.reversed {
            self.selected.start = off
        } else {
            self.selected.end = off
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        cx.notify();
    }

    fn prev_boundary(&self, off: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(i, _)| (i < off).then_some(i))
            .unwrap_or(0)
    }

    fn next_boundary(&self, off: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(i, _)| (i > off).then_some(i))
            .unwrap_or(self.content.len())
    }

    fn prev_word(&self, off: usize) -> usize {
        let s = &self.content[..off];
        let trimmed = s.trim_end_matches(|c: char| !c.is_alphanumeric());
        trimmed
            .rfind(|c: char| !c.is_alphanumeric())
            .map(|i| i + trimmed[i..].chars().next().map_or(1, |c| c.len_utf8()))
            .unwrap_or(0)
    }

    fn next_word(&self, off: usize) -> usize {
        let s = &self.content[off..];
        let skip = s.len() - s.trim_start_matches(|c: char| !c.is_alphanumeric()).len();
        let rest = &s[skip..];
        off + skip
            + rest
                .find(|c: char| !c.is_alphanumeric())
                .unwrap_or(rest.len())
    }

    fn line_start(&self, off: usize) -> usize {
        self.content[..off].rfind('\n').map(|i| i + 1).unwrap_or(0)
    }

    fn line_end(&self, off: usize) -> usize {
        self.content[off..]
            .find('\n')
            .map(|i| off + i)
            .unwrap_or(self.content.len())
    }

    fn backspace(&mut self, _: &Backspace, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(self.prev_boundary(self.cursor()), cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }
    fn delete(&mut self, _: &Delete, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(self.next_boundary(self.cursor()), cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }
    fn delete_word_left(&mut self, _: &DeleteWordLeft, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(self.prev_word(self.cursor()), cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }
    fn delete_to_start(&mut self, _: &DeleteToStart, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(self.line_start(self.cursor()), cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }
    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.move_to(self.prev_boundary(self.cursor()), cx)
        } else {
            self.move_to(self.selected.start, cx)
        }
    }
    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.move_to(self.next_boundary(self.selected.end), cx)
        } else {
            self.move_to(self.selected.end, cx)
        }
    }
    fn word_left(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.prev_word(self.cursor()), cx)
    }
    fn word_right(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.next_word(self.cursor()), cx)
    }
    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.prev_boundary(self.cursor()), cx)
    }
    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor()), cx)
    }
    fn select_word_left(&mut self, _: &SelectWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.prev_word(self.cursor()), cx)
    }
    fn select_word_right(&mut self, _: &SelectWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_word(self.cursor()), cx)
    }
    fn select_home(&mut self, _: &SelectHome, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_start(self.cursor()), cx)
    }
    fn select_end(&mut self, _: &SelectEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_end(self.cursor()), cx)
    }
    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_start(self.cursor()), cx)
    }
    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_end(self.cursor()), cx)
    }
    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.select_all_text(cx)
    }
    fn newline(&mut self, _: &InsertNewline, w: &mut Window, cx: &mut Context<Self>) {
        if self.multiline {
            self.replace_text_in_range(None, "\n", w, cx);
        }
    }
    fn up(&mut self, _: &SelectPrevious, _: &mut Window, cx: &mut Context<Self>) {
        if !self.multiline {
            cx.propagate();
            return;
        }
        let cur = self.cursor();
        let ls = self.line_start(cur);
        if ls == 0 {
            self.move_to(0, cx);
            return;
        }
        let col = self.content[ls..cur].chars().count();
        let prev_start = self.line_start(ls - 1);
        let target: usize = self.content[prev_start..ls - 1]
            .char_indices()
            .nth(col)
            .map(|(i, _)| prev_start + i)
            .unwrap_or(ls - 1);
        self.move_to(target, cx);
    }
    fn down(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        if !self.multiline {
            cx.propagate();
            return;
        }
        let cur = self.cursor();
        let ls = self.line_start(cur);
        let le = self.line_end(cur);
        if le >= self.content.len() {
            self.move_to(self.content.len(), cx);
            return;
        }
        let col = self.content[ls..cur].chars().count();
        let next_start = le + 1;
        let next_end = self.line_end(next_start);
        let target = self.content[next_start..next_end]
            .char_indices()
            .nth(col)
            .map(|(i, _)| next_start + i)
            .unwrap_or(next_end);
        self.move_to(target, cx);
    }
    fn confirm(&mut self, _: &Confirm, _: &mut Window, cx: &mut Context<Self>) {
        if self.multiline {
            cx.propagate();
            return;
        }
        cx.emit(InputEvent::Submit);
        cx.propagate();
    }
    fn paste(&mut self, _: &Paste, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
            let text = text.replace("\r\n", "\n");
            let t = if self.multiline {
                text
            } else {
                // A copied line often brings its line break: not part of a
                // name, an address or a password.
                text.trim_end_matches(['\n', '\r'])
                    .replace(['\n', '\r'], " ")
            };
            self.replace_text_in_range(None, &t, w, cx);
        }
    }
    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() && !self.secret {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, w: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() && !self.secret {
            self.copy(&Copy, w, cx);
            self.replace_text_in_range(None, "", w, cx);
        }
    }

    fn index_for_point(&self, pos: Point<Pixels>) -> usize {
        let Some(b) = self.bounds else { return 0 };
        // The empty field is laid out using its placeholder. Its glyphs
        // do not represent positions in the actual input.
        if self.content.is_empty() || self.lines.is_empty() {
            return 0;
        }
        let row =
            (((pos.y - b.top()) / self.line_h).floor().max(0.0) as usize).min(self.lines.len() - 1);
        let (start, line) = &self.lines[row];
        let idx = line.closest_index_for_x(pos.x - b.left());
        let display = &line.text;
        if self.secret {
            // Each mask char (•, 3 bytes) maps to one source char.
            let nchars = display[..idx.min(display.len())].chars().count();
            return self
                .content
                .char_indices()
                .nth(nchars)
                .map(|(i, _)| i)
                .unwrap_or(self.content.len());
        }
        // Pointer events can also arrive after an edit, before layout.
        self.content.floor_char_boundary(start + idx)
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus_handle);
        self.selecting = true;
        let i = self.index_for_point(ev.position);
        if ev.click_count >= 2 {
            // The word stays picked if the pointer shifts before it's let go.
            self.selecting = false;
            self.selected = self.prev_word(i)..self.next_word(i);
            self.reversed = false;
            cx.notify();
            return;
        }
        if ev.modifiers.shift {
            self.select_to(i, cx)
        } else {
            self.move_to(i, cx)
        }
    }
    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }
    /// The pointer moved, over the field or, mid-drag, anywhere else.
    fn drag_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        if !self.selecting {
            return;
        }
        if ev.pressed_button == Some(MouseButton::Left) {
            self.select_to(self.index_for_point(ev.position), cx)
        } else {
            self.selecting = false;
        }
    }

    fn off_from_utf16(&self, off: usize) -> usize {
        let mut u8o = 0;
        let mut u16c = 0;
        for ch in self.content.chars() {
            if u16c >= off {
                break;
            }
            u16c += ch.len_utf16();
            u8o += ch.len_utf8();
        }
        u8o
    }
    fn off_to_utf16(&self, off: usize) -> usize {
        let mut u16o = 0;
        let mut u8c = 0;
        for ch in self.content.chars() {
            if u8c >= off {
                break;
            }
            u8c += ch.len_utf8();
            u16o += ch.len_utf16();
        }
        u16o
    }
    fn range_to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.off_to_utf16(r.start)..self.off_to_utf16(r.end)
    }
    fn range_from_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.off_from_utf16(r.start)..self.off_from_utf16(r.end)
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&r);
        actual.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected),
            reversed: self.reversed,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.range_to_utf16(r))
    }
    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked = None;
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        new: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new = if self.multiline {
            new.to_string()
        } else {
            new.replace(['\n', '\r'], "")
        };
        let range = r
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone());
        self.content = format!(
            "{}{}{}",
            &self.content[..range.start],
            new,
            &self.content[range.end..]
        );
        self.selected = range.start + new.len()..range.start + new.len();
        self.reversed = false;
        self.marked = None;
        cx.emit(InputEvent::Changed);
        cx.notify();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        new: &str,
        sel: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = r
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone());
        self.content = format!(
            "{}{}{}",
            &self.content[..range.start],
            new,
            &self.content[range.end..]
        );
        self.marked = (!new.is_empty()).then(|| range.start..range.start + new.len());
        self.selected = sel
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .map(|n| n.start + range.start..n.end + range.start)
            .unwrap_or_else(|| range.start + new.len()..range.start + new.len());
        cx.emit(InputEvent::Changed);
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (start, line) = self.lines.first()?;
        let range = self.range_from_utf16(&r);
        let x0 = line.x_for_index(range.start.saturating_sub(*start));
        Some(Bounds::new(
            point(bounds.left() + x0 - self.scroll_x, bounds.top()),
            size(px(2.), self.line_h),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.off_to_utf16(self.index_for_point(p)))
    }
}

struct InputElement {
    input: Entity<TextInput>,
}

struct InputFrame {
    lines: Vec<(usize, ShapedLine)>,
    cursor: Option<Bounds<Pixels>>,
    selections: Vec<Bounds<Pixels>>,
    line_h: Pixels,
    scroll_x: Pixels,
}

impl IntoElement for InputElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl gpui::Element for InputElement {
    type RequestLayoutState = ();
    type PrepaintState = InputFrame;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let input = self.input.read(cx);
        let n = if input.multiline {
            input.content.split('\n').count().max(input.min_lines)
        } else {
            1
        };
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = (window.line_height() * n as f32).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> InputFrame {
        let input = self.input.read(cx);
        let p = ui::palette(cx);
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_h = window.line_height();
        let empty = input.content.is_empty();
        let mut lines = Vec::new();
        let mut cursor_b = None;
        let mut selections = Vec::new();
        let cursor_off = input.cursor();
        let (mut caret_x, mut widest) = (px(0.), px(0.));
        let source: Vec<(usize, String)> = if empty {
            vec![(0, String::new())]
        } else {
            let mut v = Vec::new();
            let mut start = 0;
            for l in input.content.split('\n') {
                v.push((start, l.to_string()));
                start += l.len() + 1;
            }
            v
        };
        for (row, (start, text)) in source.iter().enumerate() {
            let display: String = if empty && row == 0 {
                input.placeholder.to_string()
            } else if input.secret {
                "•".repeat(text.chars().count())
            } else {
                text.clone()
            };
            let color = if empty { p.fg_faint } else { style.color };
            let mut runs = vec![TextRun {
                len: display.len(),
                font: style.font(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }];
            if let Some(m) = input.marked.as_ref().filter(|_| !input.secret && !empty) {
                let ls = *start;
                let le = start + text.len();
                if m.start >= ls && m.end <= le {
                    let a = m.start - ls;
                    let b = m.end - ls;
                    let base = runs[0].clone();
                    runs = vec![
                        TextRun {
                            len: a,
                            ..base.clone()
                        },
                        TextRun {
                            len: b - a,
                            underline: Some(UnderlineStyle {
                                color: Some(color),
                                thickness: px(1.),
                                wavy: false,
                            }),
                            ..base.clone()
                        },
                        TextRun {
                            len: display.len() - b,
                            ..base
                        },
                    ]
                    .into_iter()
                    .filter(|r| r.len > 0)
                    .collect();
                }
            }
            let shaped = window.text_system().shape_line(
                SharedString::from(display.clone()),
                font_size,
                &runs,
                None,
            );
            let y = bounds.top() + line_h * row as f32;
            let map = |off: usize| -> Pixels {
                let local = off - start;
                if input.secret {
                    let n = text[..local].chars().count();
                    shaped.x_for_index(n * '•'.len_utf8())
                } else {
                    shaped.x_for_index(local)
                }
            };
            let ls = *start;
            let le = start + text.len();
            widest = widest.max(shaped.width);
            if !empty && cursor_off >= ls && cursor_off <= le {
                caret_x = map(cursor_off);
            }
            if !empty && cursor_off >= ls && cursor_off <= le && input.selected.is_empty() {
                cursor_b = Some(Bounds::new(
                    point(bounds.left() + map(cursor_off), y + px(2.)),
                    size(px(1.5), line_h - px(4.)),
                ));
            }
            if empty && row == 0 && input.selected.is_empty() {
                cursor_b = Some(Bounds::new(
                    point(bounds.left(), y + px(2.)),
                    size(px(1.5), line_h - px(4.)),
                ));
            }
            if !input.selected.is_empty() {
                let s = input.selected.start.max(ls);
                let e = input.selected.end.min(le);
                if s < e || (input.selected.start <= ls && input.selected.end > le) {
                    let x0 = map(s.min(le));
                    let x1 = if input.selected.end > le {
                        map(le) + px(4.)
                    } else {
                        map(e)
                    };
                    selections.push(Bounds::new(
                        point(bounds.left() + x0, y),
                        size(x1 - x0, line_h),
                    ));
                }
            }
            lines.push((*start, shaped));
        }
        // Text wider than the field follows the cursor; left alone, the
        // field shows its start again.
        let room = (bounds.size.width - px(2.)).max(px(0.));
        let scroll_x = if empty || widest <= room || !input.focus_handle.is_focused(window) {
            px(0.)
        } else {
            input
                .scroll_x
                .min(caret_x)
                .max(caret_x - room)
                .min(widest - room)
                .max(px(0.))
        };
        for b in cursor_b.iter_mut().chain(selections.iter_mut()) {
            b.origin.x -= scroll_x;
        }
        InputFrame {
            lines,
            cursor: cursor_b,
            selections,
            line_h,
            scroll_x,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        frame: &mut InputFrame,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.input.read(cx).focus_handle.clone();
        let p = ui::palette(cx);
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        // A drag carries on outside the field, where its own handlers go quiet.
        let input = self.input.downgrade();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
            if phase == gpui::DispatchPhase::Capture {
                let _ = input.update(cx, |i, cx| i.drag_move(ev, cx));
            }
        });
        let mut sel = p.accent;
        sel.a = 0.28;
        let origin = point(bounds.left() - frame.scroll_x, bounds.top());
        let mask = gpui::ContentMask {
            bounds: bounds.extend(gpui::Edges {
                top: px(2.),
                right: px(1.),
                bottom: px(2.),
                left: px(1.),
            }),
        };
        window.with_content_mask(Some(mask), |window| {
            for b in frame.selections.drain(..) {
                window.paint_quad(fill(b, sel));
            }
            for (row, (_, line)) in frame.lines.iter().enumerate() {
                let _ = line.paint(
                    point(origin.x, origin.y + frame.line_h * row as f32),
                    frame.line_h,
                    window,
                    cx,
                );
            }
            if focus.is_focused(window) {
                if let Some(c) = frame.cursor {
                    window.paint_quad(fill(c, p.accent));
                }
            }
        });
        let lines = std::mem::take(&mut frame.lines);
        let (line_h, scroll_x) = (frame.line_h, frame.scroll_x);
        self.input.update(cx, |i, _| {
            i.lines = lines;
            i.bounds = Some(Bounds::new(origin, bounds.size));
            i.line_h = line_h;
            i.scroll_x = scroll_x;
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let font = if self.mono {
            ui::mono_font(cx)
        } else {
            ui::ui_font(cx)
        };
        let p = ui::palette(cx);
        // Secret fields only turn plum when focused; at rest the lock on the
        // label marks them, so nothing looks focused that isn't.
        let (ring, border) = if self.secret {
            (p.secret_line, p.line)
        } else {
            (p.accent_line, p.line)
        };
        div()
            .when(self.boxed, |d| {
                d.min_h(px(ui::CTRL_H))
                    .px(px(9.))
                    .py(px(3.))
                    .flex()
                    .items_center()
                    .rounded(px(ui::RADIUS))
                    .border_1()
                    .border_color(border)
                    // Secret: a slim plum bar on the left edge (the design's cue).
                    .when(self.secret, |d| {
                        d.relative().child(
                            div()
                                .absolute()
                                .left(px(-1.))
                                .top(px(5.))
                                .bottom(px(5.))
                                .w(px(2.))
                                .rounded(px(1.))
                                .bg(p.secret),
                        )
                    })
                    .bg(p.bg)
                    .text_size(px(12.5))
                    .text_color(p.fg)
                    .focus(move |s| s.border_color(ring).bg(p.terminal))
            })
            .key_context(if self.multiline {
                "TextInput MultilineInput"
            } else {
                "TextInput"
            })
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .font_family(font)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_to_start))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .child(InputElement { input: cx.entity() })
    }
}
