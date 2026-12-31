//! A line of text to type in, after GPUI's own `input` example (Apache-2.0).

use std::ops::Range;
use std::time::Duration;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, KeyBinding, MouseButton, MouseDownEvent, Pixels,
    Point, ShapedLine, SharedString, Subscription, Task, TextAlign, TextRun, UTF16Selection,
    UnderlineStyle, Window, actions, canvas, div, fill, point, prelude::*, px, size,
};
use unicode_segmentation::UnicodeSegmentation;

use super::look::*;

/// The cursor is there this long, and then as long it is not.
const BLINK: Duration = Duration::from_millis(530);

actions!(
    field,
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
        Copy
    ]
);

/// The key with Command on a Mac and Control elsewhere.
macro_rules! chord {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}
pub(crate) use chord;

pub struct Field {
    focus: FocusHandle,
    pub text: SharedString,
    placeholder: SharedString,
    font_size: f32,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    line: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    /// It was tapped, so the on-screen keyboard may come. A field that is
    /// only focused shows its cursor and waits.
    pub typing: bool,
    /// The cursor shows in this half of its blink.
    pub lit: bool,
    blink: Task<()>,
    _watch: [Subscription; 2],
}

pub fn bind_keys(cx: &mut App) {
    let field = Some("Field");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, field),
        KeyBinding::new("delete", Delete, field),
        KeyBinding::new("left", Left, field),
        KeyBinding::new("right", Right, field),
        KeyBinding::new("shift-left", SelectLeft, field),
        KeyBinding::new("shift-right", SelectRight, field),
        KeyBinding::new(chord!("a"), SelectAll, field),
        KeyBinding::new("home", Home, field),
        KeyBinding::new("end", End, field),
        KeyBinding::new(chord!("v"), Paste, field),
        KeyBinding::new(chord!("x"), Cut, field),
        KeyBinding::new(chord!("c"), Copy, field),
    ]);
}

impl Field {
    pub fn new(
        text: &str,
        placeholder: &str,
        font_size: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let watch = [
            cx.on_focus(&focus, window, |field, _, cx| field.wake(cx)),
            cx.on_blur(&focus, window, |field, _, cx| {
                (field.typing, field.blink) = (false, Task::ready(()));
                cx.notify();
            }),
        ];
        Field {
            focus,
            text: text.replace('\n', " ").into(),
            placeholder: placeholder.to_string().into(),
            font_size,
            selected: text.len()..text.len(),
            reversed: false,
            marked: None,
            line: None,
            bounds: None,
            typing: false,
            lit: true,
            blink: Task::ready(()),
            _watch: watch,
        }
    }

    /// As a tap into it does: the cursor and the keyboard come.
    pub fn start_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.typing = true;
        self.wake(cx);
        window.request_virtual_keyboard();
    }

    /// Needs no keyboard until it is tapped again.
    pub fn rest(&mut self, cx: &mut Context<Self>) {
        self.typing = false;
        cx.notify();
    }

    /// Shows the cursor, and lets it blink from now on.
    fn wake(&mut self, cx: &mut Context<Self>) {
        self.lit = true;
        self.blink = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let turned = this.update(cx, |field, cx| {
                    field.lit = !field.lit;
                    cx.notify();
                });
                if turned.is_err() {
                    return;
                }
            }
        });
        cx.notify();
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn before(&self, at: usize) -> usize {
        let mut all = self.text.grapheme_indices(true).rev();
        all.find_map(|(i, _)| (i < at).then_some(i)).unwrap_or(0)
    }

    fn after(&self, at: usize) -> usize {
        let mut all = self.text.grapheme_indices(true);
        all.find_map(|(i, _)| (i > at).then_some(i))
            .unwrap_or(self.text.len())
    }

    fn move_to(&mut self, at: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected = at..at;
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        self.wake(cx);
    }

    fn select_to(&mut self, at: usize, window: &Window, cx: &mut Context<Self>) {
        let fixed = if self.reversed {
            self.selected.end
        } else {
            self.selected.start
        };
        self.reversed = at < fixed;
        self.selected = at.min(fixed)..at.max(fixed);
        window.notify_text_selection_changed(&self.focus);
        self.wake(cx);
    }

    fn erase(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(to, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            let text = self.text[self.selected.clone()].to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn utf8(&self, at: usize) -> usize {
        let mut seen = 0;
        for (i, c) in self.text.char_indices() {
            if seen >= at {
                return i;
            }
            seen += c.len_utf16();
        }
        self.text.len()
    }

    fn utf16(&self, at: usize) -> usize {
        self.text[..at].encode_utf16().count()
    }

    fn wide(&self, range: &Range<usize>) -> Range<usize> {
        self.utf16(range.start)..self.utf16(range.end)
    }

    fn narrow(&self, range: &Range<usize>) -> Range<usize> {
        self.utf8(range.start)..self.utf8(range.end)
    }

    /// Puts `new` in place of `range`, what is being composed or the selection.
    fn put(&mut self, range: Option<Range<usize>>, new: &str) -> usize {
        let range = range.map(|r| self.narrow(&r)).or(self.marked.take());
        let range = range.unwrap_or(self.selected.clone());
        let new = new.replace('\n', " ");
        self.text = format!(
            "{}{new}{}",
            &self.text[..range.start],
            &self.text[range.end..]
        )
        .into();
        let end = range.start + new.len();
        self.selected = end..end;
        self.reversed = false;
        range.start
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.start_typing(window, cx);
        if let (Some(bounds), Some(line)) = (&self.bounds, &self.line)
            && !self.text.is_empty()
        {
            let at = line.closest_index_for_x(event.position.x - bounds.left());
            match event.modifiers.shift {
                true => self.select_to(at, window, cx),
                false => self.move_to(at, window, cx),
            }
        }
    }

    fn paint(field: &Entity<Self>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let this = field.read(cx);
        let (focus, empty, lit) = (this.focus.clone(), this.text.is_empty(), this.lit);
        let (text, color) = match empty {
            true => (this.placeholder.clone(), c(SOFT)),
            false => (this.text.clone(), c(INK)),
        };
        let run = |len, underline: bool| TextRun {
            len,
            font: window.text_style().font(),
            color,
            background_color: None,
            underline: underline.then_some(UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            strikethrough: None,
        };
        let marked = this.marked.clone().filter(|_| !empty).unwrap_or(0..0);
        let runs = [
            run(marked.start, false),
            run(marked.len(), true),
            run(text.len() - marked.end, false),
        ];
        let runs: Vec<_> = runs.into_iter().filter(|run| run.len > 0).collect();
        let line = window
            .text_system()
            .shape_line(text, px(this.font_size), &runs, None);
        let x = |at| bounds.left() + if empty { px(0.) } else { line.x_for_index(at) };
        let (from, to, cursor) = (
            x(this.selected.start),
            x(this.selected.end),
            x(this.cursor()),
        );
        window.handle_input(&focus, ElementInputHandler::new(bounds, field.clone()), cx);
        if from != to {
            let chosen =
                Bounds::from_corners(point(from, bounds.top()), point(to, bounds.bottom()));
            window.paint_quad(fill(chosen, c(BLUE).opacity(0.4)));
        }
        // The cursor stands before the placeholder, not on it.
        let beside = empty && focus.is_focused(window);
        let aside = px(if beside { 4. } else { 0. });
        line.paint(
            bounds.origin + point(aside, px(0.)),
            bounds.size.height,
            TextAlign::Left,
            None,
            window,
            cx,
        )
        .ok();
        if lit && focus.is_focused(window) && from == to {
            let bar = Bounds::new(
                point(cursor, bounds.top()),
                size(px(2.), bounds.size.height),
            );
            window.paint_quad(fill(bar, c(INK)));
        }
        field.update(cx, |field, _| {
            (field.line, field.bounds) = (Some(line), Some(bounds))
        });
    }
}

impl EntityInputHandler for Field {
    /// On Wayland the on-screen keyboard comes to whatever says yes here.
    /// Keys that are really pressed get in either way.
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.typing || !cfg!(target_os = "linux")
    }

    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.narrow(&range);
        *actual = Some(self.wide(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.wide(&self.selected),
            reversed: self.reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected = self.narrow(&range);
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        self.wake(cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.utf16(self.text.len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.wide(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        self.wake(cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.put(range, text);
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        self.wake(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        chosen: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = self.put(range, text);
        let end = self.selected.end;
        self.marked = (end > start).then_some(start..end);
        if let Some(chosen) = chosen {
            let base = self.utf16(start);
            let chosen = self.narrow(&(base + chosen.start..base + chosen.end));
            self.selected = chosen.start.min(end)..chosen.end.min(end);
        }
        window.notify_text_input_changed(&self.focus);
        self.wake(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.narrow(&range);
        let line = self.line.as_ref()?;
        let x = |at| bounds.left() + line.x_for_index(at);
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let x = at.x - self.bounds?.left();
        Some(
            self.utf16(
                self.line
                    .as_ref()?
                    .closest_index_for_x(x)
                    .min(self.text.len()),
            ),
        )
    }
}

impl Focusable for Field {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = cx.entity();
        div()
            .key_context("Field")
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .overflow_hidden()
            .on_action(cx.listener(|f, _: &Backspace, w, cx| f.erase(f.before(f.cursor()), w, cx)))
            .on_action(cx.listener(|f, _: &Delete, w, cx| f.erase(f.after(f.cursor()), w, cx)))
            .on_action(cx.listener(|f, _: &Left, w, cx| {
                let to = if f.selected.is_empty() {
                    f.before(f.cursor())
                } else {
                    f.selected.start
                };
                f.move_to(to, w, cx)
            }))
            .on_action(cx.listener(|f, _: &Right, w, cx| {
                let to = if f.selected.is_empty() {
                    f.after(f.cursor())
                } else {
                    f.selected.end
                };
                f.move_to(to, w, cx)
            }))
            .on_action(
                cx.listener(|f, _: &SelectLeft, w, cx| f.select_to(f.before(f.cursor()), w, cx)),
            )
            .on_action(
                cx.listener(|f, _: &SelectRight, w, cx| f.select_to(f.after(f.cursor()), w, cx)),
            )
            .on_action(cx.listener(|f, _: &SelectAll, w, cx| {
                f.move_to(0, w, cx);
                f.select_to(f.text.len(), w, cx)
            }))
            .on_action(cx.listener(|f, _: &Home, w, cx| f.move_to(0, w, cx)))
            .on_action(cx.listener(|f, _: &End, w, cx| f.move_to(f.text.len(), w, cx)))
            .on_action(cx.listener(|f, _: &Copy, _, cx| f.copy(cx)))
            .on_action(cx.listener(|f, _: &Cut, w, cx| {
                f.copy(cx);
                f.replace_text_in_range(None, "", w, cx)
            }))
            .on_action(cx.listener(|f, _: &Paste, w, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    f.replace_text_in_range(None, &text, w, cx)
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| Self::paint(&field, bounds, window, cx),
                )
                .w_full()
                .h(px(self.font_size * 1.35)),
            )
    }
}
