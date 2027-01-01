//! Text fields of one line and of several. The cursor, the selection and
//! letters of several code points are handled by the editor of parley.

use crate::editor::Editor;
use crate::layout::{Gap, hash};
use crate::motion::Part;
use crate::prose::SPOKEN;
use crate::ui::{Id, Kind, Pointer};
use crate::{
    Event, Icon, Rect, Style, Ui,
    test::{Key, Mods},
};
use accesskit::{Action, ActionData, Node, NodeId, Role, TextDirection, TextPosition, TextSelection};
use parley::Cursor;
use std::{ops::Range, time::Duration};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Sort {
    Line,
    /// Several lines.
    Tall,
    Search,
    Password,
    Number,
}

pub(crate) struct Field {
    pub editor: Editor,
    sort: Sort,
    /// Several lines.
    tall: bool,
    /// The password can be read.
    shown: bool,
    /// Pixels that are out of view at the left, when there is one line.
    scroll: f32,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The kind of the last change, where it ended and when. None when the
    /// next change has to be a step of its own.
    last: Option<(Change, usize, Duration)>,
    /// From before the input method began.
    composing: Option<Step>,
    /// It takes no more characters than this.
    most: usize,
}

/// What undo brings back: the text, and both ends of the selection.
#[derive(Clone)]
struct Step(String, usize, usize);

#[derive(Clone, Copy, PartialEq)]
enum Change {
    Typing,
    Deleting,
    Other,
}

/// What fits in a field unless the app says something else.
const LINE: usize = 4096;
const AREA: usize = 1_000_000;
/// How many steps a field remembers, and how many bytes in them.
const STEPS: usize = 200;
const BYTES: usize = 16 << 20;
/// After a pause like this, typing is a new step.
const PAUSE: Duration = Duration::from_secs(2);
const SPACE: [char; 2] = [' ', '\n'];
/// Between the border and the text, when there are several lines.
const PAD: f32 = 12.0;
/// Width of a letter of a password, in points.
const DOT: f32 = 10.0;

impl Field {
    fn step(&self) -> Step {
        let (anchor, focus) = self.editor.ends();
        Step(self.editor.text(), anchor.0, focus.0)
    }

    /// Call after a change, with how it was before. Letters of one word are
    /// one step.
    fn remember(&mut self, before: Step, change: Change, now: Duration) {
        let Step(text, _, at) = self.step();
        if text == before.0 {
            if change == Change::Other {
                self.last = None;
            }
            return;
        }
        // With a selection the change also removed something.
        let joins = change != Change::Other
            && before.1 == before.2
            && self.last.is_some_and(|(kind, end, when)| {
                kind == change && end == before.2 && now.saturating_sub(when) < PAUSE
            });
        let word =
            change == Change::Typing && before.0[..before.2].ends_with(SPACE) && !text[..at].ends_with(SPACE);
        if !joins || word {
            self.undo.push(before);
            let mut bytes: usize = self.undo.iter().map(|s| s.0.len()).sum();
            while self.undo.len() > STEPS || (bytes > BYTES && self.undo.len() > 1) {
                bytes -= self.undo.remove(0).0.len();
            }
        }
        self.redo.clear();
        self.last = (change != Change::Other).then_some((change, at, now));
    }
}

/// Without control characters, and with one kind of line break or none.
fn clean(text: &str, sort: Sort) -> String {
    let tall = sort == Sort::Tall;
    let breaks = |s: &str, to| s.replace("\r\n", to).replace(['\r', '\n'], to);
    let text = match tall {
        true => breaks(text, "\n"),
        false => breaks(text.trim_end_matches(['\r', '\n']), " ").replace('\t', " "),
    };
    let number = |c: &char| sort != Sort::Number || c.is_ascii_digit() || "+-., ".contains(*c);
    text.chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).filter(number).collect()
}

impl Ui {
    /// One line of text, with its name above it. Changes `value` itself, and
    /// is true when it was just changed.
    pub fn text_field(&mut self, name: &str, value: &mut String) -> bool {
        self.any_field(name, value, Sort::Line).0
    }

    /// Text of several lines, 120 points high unless [`Ui::height`] says
    /// something else. It wraps and scrolls. Enter makes a new line, and Tab
    /// leaves the field. Changes `value` itself, and is true when it was just
    /// changed.
    ///
    /// Typing stays quick in a long text. Only a paragraph of more than 16 kB
    /// can look a little different: one of its lines can end early. It takes a
    /// million characters, and [`Ui::max_length`] changes that.
    pub fn text_area(&mut self, name: &str, value: &mut String) -> bool {
        self.any_field(name, value, Sort::Tall).0
    }

    /// A field that shows dots instead of its text, with a button to show it.
    /// What is hidden cannot be copied, and a screen reader never gets it.
    /// Changes `value` itself, and is true when it was just changed.
    pub fn password(&mut self, name: &str, value: &mut String) -> bool {
        let (changed, r) = self.any_field(name, value, Sort::Password);
        let Some(id) = self.nodes.last().map(|n| n.0) else { return changed };
        let shown = self.fields.get(&id).is_some_and(|f| f.shown);
        let word = if shown { &self.words.hide } else { &self.words.show }.clone();
        let icon = if shown { Icon::EYE_OFF } else { Icon::EYE };
        let w = if self.theme.pixel { 40.0 } else { 30.0 };
        let place = Rect::new(r.right() - 2.0 - w, r.y, w, r.h);
        if self.inner_button((id, 0), &word, icon, place, true)
            && let Some(f) = self.fields.get_mut(&id)
        {
            f.shown = !shown;
        }
        changed
    }

    /// A field to search or filter with. Its name is inside it while it is
    /// empty. Its button or Escape makes it empty. Changes `value` itself, and
    /// is true when it was just changed.
    pub fn search(&mut self, name: &str, value: &mut String) -> bool {
        let (mut changed, r) = self.any_field(name, value, Sort::Search);
        let Some(id) = self.nodes.last().map(|n| n.0) else { return changed };
        if value.is_empty() {
            return changed;
        }
        let word = self.words.clear.clone();
        let w = if self.theme.pixel { 40.0 } else { 30.0 };
        let place = Rect::new(r.right() - 2.0 - w, r.y, w, r.h);
        let escape = self.takes_keys(id) && matches!(self.event, Some(Event::Key { key: Key::Escape, .. }));
        if self.inner_button((id, 0), &word, Icon::CLOSE, place, false) || escape {
            self.event = None;
            value.clear();
            changed = true;
        }
        changed
    }

    /// A button in a field. `stop` is for one that Tab has to reach, because
    /// no key of the field does the same. `n` tells several apart.
    pub(crate) fn inner_button(
        &mut self,
        (field, n): (Id, usize),
        name: &str,
        icon: Icon,
        r: Rect,
        stop: bool,
    ) -> bool {
        let t = self.theme.clone();
        let id = inner_id(field, n);
        // The field keeps the keys.
        self.spot(id, r, Some(if stop { id } else { field }), Pointer::Hand);
        if stop {
            self.focusable(id, r, Kind::Button);
        }
        let pressed = self.activated(id);
        let face = match t.pixel {
            true => r.inset(6.0),
            false => Rect::new(r.x + 1.0, r.y + 4.0, r.w - 2.0, r.h - 8.0),
        };
        let color = if t.pixel {
            if self.hover == Some(id) { t.accent } else { t.dim }
        } else {
            let (hover, press) = self.touch(id);
            let fill = t.card.with(t.text, 0.07 * hover + 0.08 * press);
            if fill != t.card {
                self.paint.round(face, t.small_radius, None, fill);
            }
            t.dim.with(t.text, hover)
        };
        let color = if self.disabled { color.with(t.card, 0.55) } else { color };
        self.paint.icon(icon, Rect { y: r.y + (r.h - 16.0) / 2.0, h: 16.0, ..r }, color);
        if self.shows_focus(id) {
            self.paint.round(face, t.small_radius, Some(2.0), t.focus);
        }
        let mut node = self.node(Role::Button, name, face);
        if self.disabled {
            node.set_disabled();
        } else {
            node.add_action(Action::Click);
        }
        self.add_node(id, node);
        pressed
    }

    /// The name above a field.
    pub(crate) fn field_label(&mut self, name: &str) {
        let t = self.theme.clone();
        let label = self.take(26.0);
        let bold = match t.pixel {
            true => Style::new(t.text_size, t.text).weight(700.0),
            false => {
                let color = if self.disabled { t.soft.with(self.behind, 0.55) } else { t.soft };
                Style::new(t.small_size, color).weight(500.0)
            }
        };
        self.paint.text(name, Rect { h: 20.0, ..label }, bold);
    }

    /// The box of a field. `on` while it is in use.
    pub(crate) fn field_box(&mut self, id: Id, r: Rect, on: bool) {
        let t = self.theme.clone();
        if t.pixel {
            self.paint.fill(r, t.back);
            self.paint.frame(r, 1.0, if on { t.accent } else { t.border });
        } else {
            let (hover, _) = self.touch(id);
            let focus = self.glide(id, Part::Focus, if on { 1.0 } else { 0.0 }, 120);
            // A soft edge of light around the one that gets the keys.
            self.paint.wash(r.inset(-3.0), t.radius + 3.0, t.tint, focus);
            self.paint.round(r, t.radius, None, t.card);
            let hair = self.paint.hair();
            let line = t.border.with(t.text, 0.3 * hover).with(t.accent, focus);
            self.paint.round(r, t.radius, Some(hair), line);
        }
    }

    pub(crate) fn field_ring(&mut self, id: Id, r: Rect) {
        if self.theme.pixel {
            self.ring(id, r);
        } else if self.shows_focus(id) {
            self.paint.round(r, self.theme.radius, Some(2.0), self.theme.focus);
        }
    }

    /// Gives true when `value` was just changed, and the place of the box.
    pub(crate) fn any_field(&mut self, name: &str, value: &mut String, sort: Sort) -> (bool, Rect) {
        let tall = sort == Sort::Tall;
        self.begin(Gap::Block, None);
        let hint = self.now.hint.take();
        let hint = hint.unwrap_or_else(|| if sort == Sort::Search { name } else { "" }.to_owned());
        let t = self.theme.clone();
        if sort != Sort::Search {
            self.field_label(name);
        }
        let id = self.id("field", name);
        let h = if tall { self.height_of(id, 120.0) } else { t.button_height };
        let r = self.take(h);
        self.focusable(id, r, Kind::Other);
        self.spot(id, r, Some(id), Pointer::Text);
        self.shortcut_focus(id);
        let pad = if t.pixel { 14.0 } else { 11.0 };
        let mut inner = Rect::new(r.x + pad, r.y, r.w - 2.0 * pad, r.h);
        // Room for a sign at the left and buttons at the right.
        let button = if t.pixel { 36.0 } else { 28.0 };
        let (left, right) = match sort {
            Sort::Search => (24.0, button),
            Sort::Password => (0.0, button),
            Sort::Number => (0.0, 2.0 * button - 4.0),
            _ => (0.0, 0.0),
        };
        (inner.x, inner.w) = (inner.x + left, (inner.w - left - right).max(1.0));

        let style = Style::new(t.text_size, t.text);
        let mut field = self.fields.remove(&id).unwrap_or_else(|| Field {
            editor: Editor::new(!tall, style),
            sort,
            tall,
            shown: false,
            scroll: 0.0,
            undo: vec![],
            redo: vec![],
            last: None,
            composing: None,
            most: 0,
        });
        field.most = self.now.most.unwrap_or(if tall { AREA } else { LINE });
        let text = &mut self.paint.text;
        let width = tall.then(|| (inner.w * self.paint.scale).floor());
        field.editor.fit(text, style, self.paint.scale, width);
        if !field.editor.is(value) {
            // The app changed it, so older steps are about another text.
            field.editor.set_text(text, value);
            field.undo.clear();
            field.redo.clear();
            (field.last, field.composing) = (None, None);
        }
        // The cursor has to come into view.
        let mut show = false;
        if self.takes_keys(id) {
            if std::mem::take(&mut self.entered) {
                show = true;
                if !tall {
                    field.editor.select_all();
                }
            }
        } else if field.editor.composing().is_some() {
            field.editor.clear_compose(&mut self.paint.text);
            if let Some(before) = field.composing.take() {
                field.remember(before, Change::Other, self.time);
            }
        }
        let undo = self.undo_key(id);
        if let Some(back) = undo {
            self.undo(&mut field, back);
            show = true;
        } else if self.event.is_some() {
            let change = match &self.event {
                Some(Event::Text(_)) => Change::Typing,
                Some(Event::Key { key: Key::Backspace | Key::Delete, .. }) => Change::Deleting,
                // Space comes as a key and as text, and only the text counts.
                Some(Event::Key { key: Key::Space | Key::Enter | Key::Char(_), mods, .. })
                    if !mods.command =>
                {
                    Change::Typing
                }
                _ => Change::Other,
            };
            // The pointer only scrolls when it is dragged out of the field.
            let still = match self.event {
                Some(Event::Press { .. }) => true,
                Some(Event::Move(..)) => self.pointer.is_none_or(|p| p.1 >= r.y && p.1 < r.bottom()),
                _ => false,
            };
            let before = field.composing.take().unwrap_or_else(|| field.step());
            self.edit(id, inner, &mut field);
            show |= self.event.is_none() && !still;
            if field.editor.composing().is_some() {
                field.composing = Some(before);
            } else {
                field.remember(before, change, self.time);
            }
        }

        let changed = !field.editor.is(value);
        if changed {
            *value = field.editor.text();
        }
        self.draw_field(id, name, r, inner, &mut field, &hint, show);
        if sort == Sort::Search {
            let color = if self.disabled { t.dim.with(self.behind, 0.55) } else { t.dim };
            self.paint.icon(Icon::SEARCH, Rect::new(inner.x - left - 2.0, r.y, 16.0, r.h), color);
        }
        self.fields.insert(id, field);
        (changed, r)
    }

    /// True for undo and false for redo, when that was pressed here.
    fn undo_key(&mut self, id: Id) -> Option<bool> {
        let Some(Event::Key { key: Key::Char(c @ ('z' | 'y')), mods, .. }) = self.event else { return None };
        if !self.takes_keys(id) || !mods.command || mods.alt {
            return None;
        }
        self.event = None;
        Some(c == 'z' && !mods.shift)
    }

    fn undo(&mut self, field: &mut Field, back: bool) {
        // The input method first has to be ready.
        if field.editor.composing().is_some() {
            return;
        }
        let (from, to) = match back {
            true => (&mut field.undo, &mut field.redo),
            false => (&mut field.redo, &mut field.undo),
        };
        let Some(Step(text, anchor, focus)) = from.pop() else { return };
        let (a, b) = field.editor.ends();
        to.push(Step(field.editor.text(), a.0, b.0));
        field.last = None;
        field.editor.set_text(&mut self.paint.text, &text);
        field.editor.select(anchor, focus);
    }

    fn edit(&mut self, id: Id, inner: Rect, field: &mut Field) {
        let (left, top) = self.origin(id, inner, field);
        let p = self.pointer.unwrap_or_default();
        let x = p.0 * self.paint.scale - left;
        let y = match field.tall {
            true => p.1 * self.paint.scale - top,
            // There is one line, so any height in it will do.
            false => field.editor.height() / 2.0,
        };
        let focused = self.takes_keys(id);
        // Between the dots.
        let dot = field.hidden().then(|| field.byte_at((x / (DOT * self.paint.scale)).round() as usize));
        let Some(event) = self.event.take() else { return };
        let live = self.live();
        let (e, text) = (&mut field.editor, &mut self.paint.text);
        match &event {
            Event::Press { clicks } if self.pressed == Some(id) => {
                // Text of the input method that is not ready stays.
                e.finish_compose();
                match (clicks, dot) {
                    (1, Some(at)) => e.select(at, at),
                    // Where words begin is also hidden.
                    (_, Some(_)) => e.select_all(),
                    _ => e.click(*clicks, x, y),
                }
            }
            Event::Move(..) if self.pressed == Some(id) => match dot {
                Some(at) => e.select(e.ends().0.0, at),
                None => e.drag(x, y),
            },
            Event::Text(s) if focused => {
                e.clear_compose(text);
                field.insert(text, s);
            }
            Event::Preedit(s, _) if focused && s.is_empty() => e.clear_compose(text),
            Event::Preedit(s, at) if focused => {
                // Without a cursor when it would be inside a letter.
                let ok = |i: usize| s.is_char_boundary(i);
                e.set_compose(text, s, at.filter(|&(a, b)| ok(a) && ok(b)));
            }
            Event::Key { key, mods, .. } if focused => {
                if !self.edit_key(field, *key, *mods, (inner.h - 2.0 * PAD) * self.paint.scale) {
                    self.event = Some(event);
                }
            }
            Event::Access(r) if r.target_node == id && live => match (r.action, &r.data) {
                (Action::SetValue, Some(ActionData::Value(s))) => {
                    e.clear_compose(text);
                    e.select_all();
                    e.insert(text, "");
                    field.insert(text, s);
                }
                (Action::ReplaceSelectedText, Some(ActionData::Value(s))) => field.insert(text, s),
                (Action::SetTextSelection, Some(ActionData::SetTextSelection(s))) => {
                    let (pieces, end) = (e.pieces(), e.raw().len());
                    let at = |p: TextPosition| {
                        let line =
                            usize::try_from(p.node.0.wrapping_sub(run_id(id, 0).0)).unwrap_or(usize::MAX);
                        let piece = &pieces[pieces.partition_point(|p| p.first <= line).max(1) - 1];
                        let line = piece.lines().get(line - piece.first);
                        line.map_or(end, |l| {
                            piece.start + l.letters.get(p.character_index).map_or(l.range.end, |l| l.start)
                        })
                    };
                    let (from, to) = (at(s.anchor), at(s.focus));
                    e.select(from, to);
                }
                _ => self.event = Some(event),
            },
            _ => self.event = Some(event),
        }
    }

    /// False when the key is not for a text field.
    fn edit_key(&mut self, field: &mut Field, key: Key, mods: Mods, page: f32) -> bool {
        let tall = field.tall;
        let (hidden, text) = (field.hidden(), &mut self.paint.text);
        let e = &mut field.editor;
        let selected = e.selected().map(str::to_owned);
        if let Key::Char(c) = key {
            if mods.command && mods.alt {
                return false;
            }
            // The text itself comes as another event. So no shortcut gets a
            // letter that is typed.
            if !mods.command {
                return true;
            }
            match (c, selected) {
                ('c' | 'x', _) if hidden || mods.shift => return hidden,
                ('a', _) => e.select_all(),
                ('c', Some(s)) => self.clipboard.set(&s),
                ('x', Some(s)) => {
                    self.clipboard.set(&s);
                    e.insert(text, "");
                }
                ('v', _) => {
                    let s = self.clipboard.get();
                    // A picture or files, and those are for the app.
                    if s.is_empty() {
                        return false;
                    }
                    field.insert(text, &s);
                }
                // With nothing selected they are still for text.
                ('c' | 'x', None) => {}
                _ => return false,
            }
            return true;
        }
        let end = e.raw().len();
        let (at, other) = (e.ends().1.0, e.ends().0.0);
        // Where words begin is also hidden.
        let hidden = hidden && mods.word;
        if hidden && selected.is_none() && matches!(key, Key::Backspace | Key::Delete) {
            e.select(at, if key == Key::Backspace { 0 } else { end });
            e.insert(text, "");
            return true;
        }
        let key = match key {
            Key::Left if hidden => Key::Home,
            Key::Right if hidden => Key::End,
            _ => key,
        };
        // Lines that fit in the field.
        let lines = e.pieces().iter().map(|p| p.count).sum::<usize>() as f32;
        let page = ((page * lines / e.height()) as isize - 1).max(1);
        // Without Shift an arrow first goes to the end of a selection.
        let range = selected.filter(|_| !mods.shift && !mods.word).map(|_| e.selection());
        let to = |e: &mut Editor, at| e.select(if mods.shift { other } else { at }, at);
        match (key, mods.word) {
            (Key::Up, _) if tall => e.go_lines(-1, mods.shift),
            (Key::Down, _) if tall => e.go_lines(1, mods.shift),
            (Key::PageUp, _) if tall => e.go_lines(-page, mods.shift),
            (Key::PageDown, _) if tall => e.go_lines(page, mods.shift),
            (Key::Enter, _) if tall && !mods.command && !mods.alt => field.insert(text, "\n"),
            (Key::Left, _) if let Some(r) = range => e.select(r.start, r.start),
            (Key::Right, _) if let Some(r) = range => e.select(r.end, r.end),
            (Key::Left, false) => e.go(Cursor::previous_visual, mods.shift),
            (Key::Left, true) => e.go(Cursor::previous_visual_word, mods.shift),
            (Key::Right, false) => e.go(Cursor::next_visual, mods.shift),
            (Key::Right, true) => e.go(Cursor::next_visual_word, mods.shift),
            (Key::Home | Key::End, false) if tall => e.go_edge(key == Key::End, mods.shift),
            (Key::Home, _) => to(e, 0),
            (Key::End, _) => to(e, end),
            (Key::Backspace, false) => e.backspace(text),
            (Key::Backspace, true) => e.delete(text, Cursor::previous_logical_word),
            (Key::Delete, false) => e.delete(text, next_letter),
            (Key::Delete, true) => e.delete(text, Cursor::next_logical_word),
            // Space also comes as text.
            _ => return key == Key::Space,
        }
        true
    }

    /// Where the text begins in the window, in pixels.
    fn origin(&mut self, id: Id, inner: Rect, field: &Field) -> (f32, f32) {
        let s = self.paint.scale;
        if field.tall {
            return (inner.x * s, ((inner.y + PAD - self.scroll_of(id)) * s).round());
        }
        let middle = self.paint.text.middle(&field.editor.pieces()[0].layout);
        (inner.x * s - field.scroll, ((inner.y + inner.h / 2.0) * s - middle).round())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_field(
        &mut self,
        id: Id,
        name: &str,
        r: Rect,
        inner: Rect,
        field: &mut Field,
        hint: &str,
        show: bool,
    ) {
        let t = self.theme.clone();
        // Its menu has the keys, and it still shows what is selected.
        let focused = self.has_focus(id) || (self.active && self.menu_of(id));
        let s = self.paint.scale;
        let dots = field.dots();
        let content = field.editor.height() / s + 2.0 * PAD;
        if field.tall {
            // The app may have made the text shorter.
            let y = self.scroll_of(id).min((content - r.h).max(0.0));
            self.scroll_to(id, y);
        } else {
            // Keep the cursor in view, and no empty space at the end.
            let mut caret = field.editor.cursor().map_or(0.0, |c| c.x0 as f32);
            let mut full = field.editor.pieces()[0].layout.full_width();
            if let Some(d) = &dots {
                (caret, full) = (d.focus as f32 * DOT * s, d.count as f32 * DOT * s);
            }
            let room = inner.w * s - 2.0;
            let most = (full - room).max(0.0);
            field.scroll = field.scroll.min(most).min(caret).max(caret - room).max(0.0);
        }

        self.field_box(id, r, focused);
        let outside = field.tall.then(|| self.begin_region(id, r, PAD));
        let editor = &field.editor;
        let clip = if field.tall { inner.inset(-2.0).intersect(r.inset(2.0)) } else { inner.inset(-2.0) };
        self.paint.set_clip(self.clip.intersect(clip));
        let (x, y) = self.origin(id, inner, field);
        let view = r.y * s - y..r.bottom() * s - y;
        let place = |b: parley::BoundingBox| {
            let (w, h) = ((b.x1 - b.x0) as f32, (b.y1 - b.y0) as f32);
            Rect::new((x + b.x0 as f32) / s, (y + b.y0 as f32) / s, w / s, h / s)
        };
        let caret = editor.cursor().map(place).map(|c| match &dots {
            Some(d) => Rect { x: x / s + d.focus as f32 * DOT, ..c },
            None => c,
        });
        if let (true, Some(d), Some(c)) = (focused, &dots, caret) {
            let (from, to) = (d.anchor.min(d.focus), d.anchor.max(d.focus));
            let place = Rect { x: x / s + from as f32 * DOT, w: (to - from) as f32 * DOT, ..c };
            self.paint.fill(place, t.selection);
        } else if focused {
            for b in editor.boxes(editor.selection(), view.clone()) {
                self.paint.fill(place(b), t.selection);
            }
        }
        if editor.raw().is_empty() {
            let style = Style::new(t.text_size, t.dim);
            match field.tall {
                true => _ = self.paint.paragraph(hint, inner.x, y / s, inner.w, style),
                false => self.paint.text(hint, inner, style),
            }
        }
        match &dots {
            Some(d) => {
                for i in 0..d.count {
                    let left = x / s + i as f32 * DOT + 2.0;
                    if left > inner.right() {
                        break;
                    }
                    let dot = Rect::new(left, r.y + (r.h - 6.0) / 2.0, 6.0, 6.0);
                    self.paint.round(dot, t.radius.min(3.0), None, t.text);
                }
            }
            None => {
                for p in editor.seen(view.clone()) {
                    self.paint.layout(&p.layout, &editor.raw()[p.range()], x, y + p.y, t.text);
                }
            }
        }
        // Text of the input method that is not ready has a line under it.
        if let Some(part) = editor.composing().filter(|_| dots.is_none()) {
            for b in editor.boxes(part, view.clone()) {
                let b = place(b);
                self.paint.fill(Rect::new(b.x, b.bottom() - 1.0, b.w, 1.0), t.accent);
            }
        }
        if focused {
            // It does not blink, so a window at rest does nothing.
            if let Some(c) = caret {
                self.paint.fill(Rect { w: 1.5, ..c }, t.accent);
                if show && let Some(region) = self.region.filter(|_| field.tall) {
                    self.show = Some((c, region));
                }
            }
            // An input method would show what is hidden.
            if field.sort != Sort::Password && self.has_focus(id) {
                self.ime = Some(place(editor.ime_area(view)).intersect(self.window()));
            }
        }
        self.paint.set_clip(self.clip);

        self.field_node(id, name, r, inner, field, hint);
        if let Some(outside) = outside {
            self.end_region(outside, content);
        }
        self.close_node();
        self.field_ring(id, r);
        let some = field.editor.selected().is_some() && !field.hidden();
        self.text_menu(id, true, some, !field.editor.raw().is_empty());
    }

    /// The field, with a part for every line in it. Leaves the node open.
    fn field_node(&mut self, id: Id, name: &str, r: Rect, inner: Rect, field: &mut Field, hint: &str) {
        let (left, top) = self.origin(id, inner, field);
        let s = self.paint.scale;
        let editor = &field.editor;

        let actions =
            [Action::Focus, Action::SetValue, Action::SetTextSelection, Action::ReplaceSelectedText];
        let role = match field.sort {
            Sort::Line => Role::TextInput,
            Sort::Tall => Role::MultilineTextInput,
            Sort::Search => Role::SearchInput,
            Sort::Password => Role::PasswordInput,
            Sort::Number => Role::SpinButton,
        };
        let secret = field.sort == Sort::Password;
        let mut node = self.widget(role, name, r, &actions);
        node.set_value(match secret {
            true => "\u{2022}".repeat(field.letters().count()),
            false => editor.raw().to_owned(),
        });
        if !hint.is_empty() {
            node.set_placeholder(hint);
        }
        let (anchor, focus) = editor.ends();
        let ends = [anchor, focus].map(|s| (editor.piece_of(s), s.0));
        let [anchor, focus] = ends.map(|(p, at)| position(id, p.first, p.lines(), at - p.start));
        node.set_text_selection(TextSelection { anchor, focus });
        self.open_node(id, node);

        // Of a very long text only what is in view or selected.
        let view = r.y * s - top..r.bottom() * s - top;
        let near = match editor.raw().len() > SPOKEN {
            true => editor.seen(view).as_ptr_range(),
            false => editor.pieces().as_ptr_range(),
        };
        for p in editor.pieces() {
            if !near.contains(&std::ptr::from_ref(p)) && !ends.iter().any(|e| std::ptr::eq(e.0, p)) {
                continue;
            }
            for (i, line) in p.lines().iter().enumerate() {
                let place = match field.tall {
                    true => Rect::new(inner.x, (top + p.y + line.y) / s, inner.w, line.h / s),
                    false => inner,
                };
                let text = &editor.raw()[p.range()];
                let run = self.text_run(line, text, place, left, (secret, field.hidden()));
                self.add_node(run_id(id, p.first + i), run);
            }
        }
    }

    /// A line for a screen reader. `left` is where it begins, in pixels. What
    /// is secret is only dots there, and what is hidden also in the window.
    pub(crate) fn text_run(
        &self,
        line: &Line,
        text: &str,
        place: Rect,
        left: f32,
        (secret, hidden): (bool, bool),
    ) -> Node {
        let (s, letters) = (self.paint.scale, &line.letters);
        let mut run = self.node(Role::TextRun, "", place);
        // The length of a letter has to fit in a byte.
        let spoken = |l: &Letter| match secret {
            true => "\u{2022}",
            false => &text[l.start..text.floor_char_boundary(l.end.min(l.start + 255))],
        };
        run.set_value(letters.iter().map(spoken).collect::<String>());
        run.set_text_direction(TextDirection::LeftToRight);
        run.set_character_lengths(letters.iter().map(|l| spoken(l).len() as u8).collect::<Vec<_>>());
        let places = letters.iter().enumerate().map(|(i, l)| {
            let x = if hidden { i as f32 * DOT * s } else { l.x };
            (left + x) / s - place.x
        });
        run.set_character_positions(places.collect::<Vec<_>>());
        let wide = |l: &Letter| if hidden { DOT } else { l.w / s };
        run.set_character_widths(letters.iter().map(wide).collect::<Vec<_>>());
        let words = letters.iter().enumerate().filter(|(_, l)| l.word && !secret);
        run.set_word_starts(words.filter_map(|(i, _)| u8::try_from(i).ok()).collect::<Vec<_>>());
        run
    }
}

pub(crate) fn inner_id(field: Id, n: usize) -> Id {
    NodeId(hash((field.0, "button", n)).max(2))
}

/// The part of a field that holds one line.
pub(crate) fn run_id(field: Id, line: usize) -> Id {
    NodeId((field.0 ^ (1 << 63)).wrapping_add(line as u64))
}

/// For a screen reader: a place in lines, of which the first is number
/// `first` in `id`.
pub(crate) fn position(id: Id, first: usize, lines: &[Line], byte: usize) -> TextPosition {
    let i = lines.partition_point(|l| l.range.end <= byte).min(lines.len().saturating_sub(1));
    let letters = lines.get(i).map_or(&[][..], |l| &l.letters);
    TextPosition { node: run_id(id, first + i), character_index: letters.partition_point(|l| l.start < byte) }
}

/// Over one letter.
fn next_letter(at: &Cursor, layout: &parley::Layout<()>) -> Cursor {
    let next = at.logical_clusters(layout)[1].map(|c| c.text_range().end);
    next.map_or(*at, |end| Cursor::from_byte_index(layout, end, parley::Affinity::Downstream))
}

/// A hidden password: how many dots, and which ones are selected.
struct Dots {
    count: usize,
    anchor: usize,
    focus: usize,
}

/// A line as it is drawn, with its line break. `y` and `h` are in pixels.
pub(crate) struct Line {
    range: Range<usize>,
    pub y: f32,
    pub h: f32,
    letters: Vec<Letter>,
}

/// A letter as people see it, which can be several code points.
pub(crate) struct Letter {
    start: usize,
    end: usize,
    x: f32,
    w: f32,
    word: bool,
}

impl Field {
    fn hidden(&self) -> bool {
        self.sort == Sort::Password && !self.shown
    }

    /// Puts it in place of what is selected, as much as fits.
    fn insert(&mut self, t: &mut crate::text::Text, text: &str) {
        let text = clean(text, self.sort);
        let e = &mut self.editor;
        let used = e.raw().chars().count() - e.raw()[e.selection()].chars().count();
        let end = text.char_indices().nth(self.most.saturating_sub(used)).map_or(text.len(), |c| c.0);
        if end > 0 {
            e.insert(t, &text[..end]);
        }
    }

    /// Of a field with one line.
    fn letters(&self) -> impl Iterator<Item = &Letter> {
        self.editor.pieces()[0].lines().iter().flat_map(|l| &l.letters)
    }

    /// Where a letter begins in the text.
    fn byte_at(&self, letter: usize) -> usize {
        self.letters().nth(letter).map_or(self.editor.raw().len(), |l| l.start)
    }

    fn dots(&self) -> Option<Dots> {
        let before = |byte| self.letters().filter(|l| l.start < byte).count();
        let (anchor, focus) = self.editor.ends();
        self.hidden().then(|| Dots {
            count: before(usize::MAX),
            anchor: before(anchor.0),
            focus: before(focus.0),
        })
    }
}

/// The lines and letters of a layout.
pub(crate) fn lines_of(layout: &parley::Layout<()>) -> Vec<Line> {
    let line = |l: parley::Line<'_, ()>| {
        let m = l.metrics();
        // From left to right, because parley looks for a place from the start.
        let mut x = m.offset + m.inline_min_coord;
        let mut letters = Vec::new();
        for c in l.runs().flat_map(|r| r.visual_clusters()) {
            let (range, w) = (c.text_range(), c.advance());
            if !range.is_empty() {
                letters.push(Letter { start: range.start, end: range.end, x, w, word: c.is_word_boundary() });
            }
            x += w;
        }
        letters.sort_by_key(|l| l.start);
        Line {
            range: l.text_range(),
            y: m.block_min_coord,
            h: m.block_max_coord - m.block_min_coord,
            letters,
        }
    };
    layout.lines().map(line).collect()
}
