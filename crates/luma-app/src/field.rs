//! Campo de texto de una línea, con selección, portapapeles y entrada IME.

use crate::theme::{self, px};
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ShapedLine, SharedString,
    Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, actions, div, fill, point,
    prelude::*, relative, size,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

const CONTEXT: &str = "TextField";

actions!(
    text_field,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Submit,
        Above,
        Below
    ]
);

pub fn key_bindings() -> Vec<KeyBinding> {
    let on = Some(CONTEXT);
    vec![
        KeyBinding::new("backspace", Backspace, on),
        KeyBinding::new("delete", Delete, on),
        KeyBinding::new("left", Left, on),
        KeyBinding::new("right", Right, on),
        KeyBinding::new("shift-left", SelectLeft, on),
        KeyBinding::new("shift-right", SelectRight, on),
        KeyBinding::new("home", Home, on),
        KeyBinding::new("end", End, on),
        KeyBinding::new(shortcut!("a"), SelectAll, on),
        KeyBinding::new(shortcut!("v"), Paste, on),
        KeyBinding::new(shortcut!("x"), Cut, on),
        KeyBinding::new(shortcut!("c"), Copy, on),
        KeyBinding::new("enter", Submit, on),
        KeyBinding::new("up", Above, on),
        KeyBinding::new("down", Below, on),
    ]
}

/// El usuario pulsó Intro.
pub struct Submitted(pub String);

pub struct TextField {
    focus: FocusHandle,
    text: String,
    placeholder: SharedString,
    /// Extremo fijo y extremo móvil de la selección, en bytes.
    anchor: usize,
    cursor: usize,
    /// Texto que el IME aún está componiendo.
    composing: Option<Range<usize>>,
    scroll: Pixels,
    line: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    dragging: bool,
}

impl EventEmitter<Submitted> for TextField {}

impl TextField {
    pub fn new(placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            text: String::new(),
            placeholder: SharedString::from(placeholder.to_owned()),
            anchor: 0,
            cursor: 0,
            composing: None,
            scroll: px(0.),
            line: None,
            bounds: None,
            dragging: false,
        }
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = text.to_owned();
        self.anchor = self.text.len();
        self.cursor = self.anchor;
        self.composing = None;
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.anchor = 0;
        self.cursor = self.text.len();
        cx.notify();
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn go(&mut self, to: usize, extend: bool, window: &Window, cx: &mut Context<Self>) {
        self.cursor = to;
        if !extend {
            self.anchor = to;
        }
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn before(&self, at: usize) -> usize {
        self.text[..at]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn after(&self, at: usize) -> usize {
        self.text[at..]
            .graphemes(true)
            .next()
            .map_or(at, |g| at + g.len())
    }

    fn step(&mut self, forward: bool, extend: bool, window: &Window, cx: &mut Context<Self>) {
        let selection = self.selection();
        let to = match (forward, extend || selection.is_empty()) {
            (true, true) => self.after(self.cursor),
            (false, true) => self.before(self.cursor),
            (true, false) => selection.end,
            (false, false) => selection.start,
        };
        self.go(to, extend, window, cx);
    }

    fn erase(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection().is_empty() {
            self.cursor = if forward {
                self.after(self.cursor)
            } else {
                self.before(self.cursor)
            };
        }
        self.splice(self.selection(), "", window, cx);
    }

    /// Única vía por la que cambia el texto. Devuelve lo insertado.
    fn splice(
        &mut self,
        range: Range<usize>,
        new: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Range<usize> {
        self.text.replace_range(range.clone(), new);
        self.cursor = range.start + new.len();
        self.anchor = self.cursor;
        self.composing = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
        range.start..self.cursor
    }

    fn copy(&self, cx: &mut App) {
        let selection = self.selection();
        if !selection.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.text[selection].to_owned()));
        }
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        match (&self.line, &self.bounds) {
            (Some(line), Some(bounds)) if !self.text.is_empty() => {
                line.closest_index_for_x(position.x - bounds.left() + self.scroll)
            }
            _ => 0,
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if event.click_count > 1 {
            self.select_all(cx);
            return;
        }
        self.dragging = true;
        self.go(
            self.index_at(event.position),
            event.modifiers.shift,
            window,
            cx,
        );
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging {
            self.go(self.index_at(event.position), true, window, cx);
        }
    }

    fn to_utf16(&self, at: usize) -> usize {
        self.text[..at].encode_utf16().count()
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        from_utf16(&self.text, range.start)..from_utf16(&self.text, range.end)
    }

    fn replaced_range(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .map(|range| self.range_from_utf16(&range))
            .or_else(|| self.composing.clone())
            .unwrap_or_else(|| self.selection())
    }
}

/// Posición en bytes de un desplazamiento en unidades UTF-16.
fn from_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    text.char_indices()
        .find(|(_, c)| {
            let reached = units >= offset;
            units += c.len_utf16();
            reached
        })
        .map_or(text.len(), |(at, _)| at)
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range);
        *actual = Some(self.range_to_utf16(&range));
        self.text.get(range).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selection()),
            reversed: self.cursor < self.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.range_from_utf16(&range);
        self.anchor = range.start;
        self.go(range.end, true, window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.to_utf16(self.text.len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.composing
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.composing = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.splice(self.replaced_range(range), text, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inserted = self.splice(self.replaced_range(range), text, window, cx);
        if let Some(selected) = selected {
            self.anchor = inserted.start + from_utf16(text, selected.start);
            self.cursor = inserted.start + from_utf16(text, selected.end);
        }
        self.composing = (!text.is_empty()).then_some(inserted);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range);
        let line = self.line.as_ref()?;
        let x = |index| bounds.left() + line.x_for_index(index) - self.scroll;
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.to_utf16(self.index_at(position)))
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .w_full()
            .overflow_hidden()
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(|this, _: &Backspace, window, cx| this.erase(false, window, cx)))
            .on_action(cx.listener(|this, _: &Delete, window, cx| this.erase(true, window, cx)))
            .on_action(cx.listener(|this, _: &Left, window, cx| {
                this.step(false, false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Right, window, cx| {
                this.step(true, false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectLeft, window, cx| {
                this.step(false, true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectRight, window, cx| {
                this.step(true, true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &Home, window, cx| this.go(0, false, window, cx)))
            .on_action(cx.listener(|this, _: &End, window, cx| {
                this.go(this.text.len(), false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Cut, window, cx| {
                this.copy(cx);
                this.splice(this.selection(), "", window, cx);
            }))
            .on_action(cx.listener(|this, _: &Paste, window, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let line = text.replace(['\r', '\n'], " ");
                    this.splice(this.selection(), &line, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Submit, _, cx| {
                cx.emit(Submitted(this.text.trim().to_owned()));
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .child(Line { field: cx.entity() })
    }
}

/// Dibuja el texto, la selección y el cursor.
struct Line {
    field: Entity<TextField>,
}

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = ShapedLine;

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
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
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
    ) -> ShapedLine {
        let field = self.field.read(cx);
        let style = window.text_style();
        let empty = field.text.is_empty();
        let text = if empty {
            SharedString::from(luma_core::i18n::translate(&field.placeholder).to_owned())
        } else {
            SharedString::from(field.text.clone())
        };
        let run = |len: usize, underlined: bool| TextRun {
            len,
            font: style.font(),
            color: if empty {
                theme::hsla(theme::DIM)
            } else {
                style.color
            },
            background_color: None,
            underline: underlined.then(|| UnderlineStyle {
                thickness: px(1.),
                ..UnderlineStyle::default()
            }),
            strikethrough: None,
        };
        let runs: Vec<TextRun> = match &field.composing {
            Some(marked) => [
                run(marked.start, false),
                run(marked.len(), true),
                run(text.len() - marked.end, false),
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect(),
            None => vec![run(text.len(), false)],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(text, font_size, &runs, None);

        self.field.update(cx, |field, _| {
            // Desplaza lo justo para que el cursor siempre se vea.
            let cursor = if empty {
                px(0.)
            } else {
                line.x_for_index(field.cursor)
            };
            let width = bounds.size.width - px(2.);
            if cursor < field.scroll {
                field.scroll = cursor;
            } else if cursor > field.scroll + width {
                field.scroll = cursor - width;
            }
            field.bounds = Some(bounds);
        });
        line
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        line: &mut ShapedLine,
        window: &mut Window,
        cx: &mut App,
    ) {
        let field = self.field.read(cx);
        let focus = field.focus.clone();
        let (selection, cursor, scroll) = (field.selection(), field.cursor, field.scroll);
        let empty = field.text.is_empty();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.field.clone()),
            cx,
        );

        let x = |index| bounds.left() - scroll + line.x_for_index(index);
        let focused = focus.is_focused(window);
        if focused && !selection.is_empty() {
            window.paint_quad(fill(
                Bounds::from_corners(
                    point(x(selection.start), bounds.top()),
                    point(x(selection.end), bounds.bottom()),
                ),
                theme::hsla(theme::GLOW).opacity(0.35),
            ));
        }
        let origin = point(bounds.left() - scroll, bounds.top());
        let height = window.line_height();
        if let Err(error) = line.paint(origin, height, TextAlign::Left, None, window, cx) {
            log::error!("No se pudo dibujar el texto: {error}");
        }
        if focused && selection.is_empty() {
            let left = if empty { bounds.left() } else { x(cursor) };
            window.paint_quad(fill(
                Bounds::new(point(left, bounds.top()), size(px(1.5), bounds.size.height)),
                theme::color(theme::TEXT),
            ));
        }
        let line = line.clone();
        self.field.update(cx, |field, _| field.line = Some(line));
    }
}

#[cfg(test)]
mod tests {
    use super::from_utf16;

    #[test]
    fn utf16_offsets_land_on_character_boundaries() {
        let text = "añ🎵b";
        assert_eq!(from_utf16(text, 0), 0);
        assert_eq!(from_utf16(text, 2), 3);
        assert_eq!(from_utf16(text, 4), 7);
        assert_eq!(from_utf16(text, 99), text.len());
    }
}
