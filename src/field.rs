//! Text fields of one line and of several. The cursor, the selection and
//! letters of several code points are handled by the editor of parley.

use crate::layout::{Gap, hash};
use crate::motion::Part;
use crate::text::Text;
use crate::ui::{Id, Kind, Pointer};
use crate::{
    Event, Icon, Rect, Style, Theme, Ui,
    test::{Key, Mods},
};
use accesskit::{Action, ActionData, Node, NodeId, Role, TextDirection, TextPosition, TextSelection};
use parley::{
    Affinity, Cursor, FontVariations, Generation, OverflowWrap, PlainEditor, PlainEditorDriver, StyleProperty,
};
use std::{ops::Range, rc::Rc, time::Duration};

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
    editor: PlainEditor<()>,
    sort: Sort,
    /// Several lines.
    tall: bool,
    /// The password can be read.
    shown: bool,
    /// Width of the lines in pixels, when there are several.
    width: f32,
    /// Pixels that are out of view at the left, when there is one line.
    scroll: f32,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The kind of the last change, where it ended and when. None when the
    /// next change has to be a step of its own.
    last: Option<(Change, usize, Duration)>,
    /// From before the input method began.
    composing: Option<Step>,
    /// The letters, and the text they were made from.
    lines: Option<(Generation, Rc<Vec<Line>>)>,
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
    /// The font of another theme.
    pub fn restyle(&mut self, text: &Text, theme: &Theme) {
        let styles = self.editor.edit_styles();
        styles.insert(StyleProperty::FontFamily(text.family()));
        styles.insert(StyleProperty::FontSize(theme.text_size));
        let optical = crate::text::optical(theme.text_size);
        styles.insert(StyleProperty::FontVariations(FontVariations::List(optical.to_vec().into())));
        styles.insert(text.line_height(theme.text_size));
        // A long link also has to stay inside.
        styles.insert(StyleProperty::OverflowWrap(OverflowWrap::Anywhere));
    }

    fn step(&self) -> Step {
        let s = self.editor.raw_selection();
        Step(self.editor.text().to_string(), s.anchor().index(), s.focus().index())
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

        let mut field = self.fields.remove(&id).unwrap_or_else(|| {
            let mut new = Field {
                editor: PlainEditor::new(t.text_size),
                sort,
                tall,
                shown: false,
                width: 0.0,
                scroll: 0.0,
                undo: vec![],
                redo: vec![],
                last: None,
                composing: None,
                lines: None,
            };
            new.restyle(&self.paint.text, &t);
            new
        });
        if field.editor.get_scale() != self.paint.scale {
            field.editor.set_scale(self.paint.scale);
        }
        let width = (inner.w * self.paint.scale).floor();
        if tall && field.width != width {
            field.width = width;
            field.editor.set_width(Some(width));
        }
        if field.editor.text() != value.as_str() {
            // The app changed it, so older steps are about another text.
            field.editor.set_text(value);
            field.undo.clear();
            field.redo.clear();
            (field.last, field.composing) = (None, None);
            self.drive(&mut field, |d| d.move_to_text_end());
        }
        // The cursor has to come into view.
        let mut show = false;
        if self.takes_keys(id) {
            if std::mem::take(&mut self.entered) {
                show = true;
                if !tall {
                    self.drive(&mut field, |d| d.select_all());
                }
            }
        } else if field.editor.is_composing() {
            self.drive(&mut field, |d| d.clear_compose());
            if let Some(before) = field.composing.take() {
                field.remember(before, Change::Other, self.time);
            }
        }
        self.drive(&mut field, |d| d.refresh_layout());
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
            if field.editor.is_composing() {
                field.composing = Some(before);
            } else {
                field.remember(before, change, self.time);
            }
        }

        let changed = field.editor.text() != value.as_str();
        if changed {
            *value = field.editor.text().to_string();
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
        if field.editor.is_composing() {
            return;
        }
        let (from, to) = match back {
            true => (&mut field.undo, &mut field.redo),
            false => (&mut field.redo, &mut field.undo),
        };
        let Some(Step(text, anchor, focus)) = from.pop() else { return };
        let s = field.editor.raw_selection();
        to.push(Step(field.editor.text().to_string(), s.anchor().index(), s.focus().index()));
        field.last = None;
        field.editor.set_text(&text);
        self.drive(field, |d| d.select_byte_range(anchor, focus));
    }

    fn drive(&mut self, field: &mut Field, f: impl FnOnce(&mut PlainEditorDriver<'_, ()>)) {
        let text = &mut self.paint.text;
        f(&mut field.editor.driver(&mut text.fonts, &mut text.layouts));
    }

    fn edit(&mut self, id: Id, inner: Rect, field: &mut Field) {
        let (left, top) = self.origin(id, inner, field);
        let p = self.pointer.unwrap_or_default();
        let x = p.0 * self.paint.scale - left;
        let y = match field.tall {
            true => p.1 * self.paint.scale - top,
            // There is one line, so any height in it will do.
            false => field.editor.try_layout().map_or(1.0, |l| l.height() / 2.0),
        };
        let (tall, sort) = (field.tall, field.sort);
        let focused = self.takes_keys(id);
        // Between the dots.
        let dot = field.hidden().then(|| field.byte_at((x / (DOT * self.paint.scale)).round() as usize));
        let Some(event) = self.event.take() else { return };
        match &event {
            Event::Press { clicks } if self.pressed == Some(id) => self.drive(field, |d| {
                // Text of the input method that is not ready stays.
                d.finish_compose();
                match (clicks, dot) {
                    (1, Some(at)) => d.move_to_byte(at),
                    // Where words begin is also hidden.
                    (_, Some(_)) => d.select_all(),
                    (1, _) => d.move_to_point(x, y),
                    (2, _) => {
                        d.select_word_at_point(x, y);
                        // Beside the end of a line, the last word and not
                        // the line break.
                        let range = d.editor.raw_selection().text_range();
                        if range.start > 0 && d.editor.raw_text().get(range.clone()) == Some("\n") {
                            d.move_to_byte(range.start);
                            d.select_word_left();
                        }
                    }
                    _ if tall => d.select_hard_line_at_point(x, y),
                    _ => d.select_all(),
                }
            }),
            Event::Move(..) if self.pressed == Some(id) => {
                let from = field.editor.raw_selection().anchor().index();
                self.drive(field, |d| match dot {
                    Some(at) => d.select_byte_range(from, at),
                    None => d.extend_selection_to_point(x, y),
                });
            }
            Event::Text(s) if focused => self.drive(field, |d| {
                d.clear_compose();
                insert(d, s, sort);
            }),
            Event::Preedit(s, at) if focused => self.drive(field, |d| {
                if s.is_empty() {
                    d.clear_compose();
                } else {
                    // Without a cursor when it would be inside a letter.
                    let ok = |i: usize| s.is_char_boundary(i);
                    d.set_compose(s, at.filter(|&(a, b)| ok(a) && ok(b)));
                }
            }),
            Event::Key { key, mods, .. } if focused => {
                if !self.edit_key(field, *key, *mods, (inner.h - 2.0 * PAD) * self.paint.scale) {
                    self.event = Some(event);
                }
            }
            Event::Access(r) if r.target_node == id && self.live() => match (r.action, &r.data) {
                (Action::SetValue, Some(ActionData::Value(s))) => self.drive(field, |d| {
                    d.clear_compose();
                    d.select_all();
                    d.delete_selection();
                    insert(d, s, sort);
                }),
                (Action::ReplaceSelectedText, Some(ActionData::Value(s))) => {
                    self.drive(field, |d| insert(d, s, sort));
                }
                (Action::SetTextSelection, Some(ActionData::SetTextSelection(s))) => {
                    let lines = field.lines();
                    let end = field.editor.raw_text().len();
                    let at = |p: TextPosition| {
                        let line = usize::try_from(p.node.0.wrapping_sub(run_id(id, 0).0)).ok();
                        let line = line.and_then(|i| lines.get(i));
                        line.map_or(end, |l| {
                            l.letters.get(p.character_index).map_or(l.range.end, |l| l.start)
                        })
                    };
                    self.drive(field, |d| d.select_byte_range(at(s.anchor), at(s.focus)));
                }
                _ => self.event = Some(event),
            },
            _ => self.event = Some(event),
        }
    }

    /// False when the key is not for a text field.
    fn edit_key(&mut self, field: &mut Field, key: Key, mods: Mods, page: f32) -> bool {
        let (tall, sort) = (field.tall, field.sort);
        let selected = field.editor.selected_text().map(str::to_owned);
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
                ('c' | 'x', _) if field.hidden() || mods.shift => return field.hidden(),
                ('a', _) => self.drive(field, |d| d.select_all()),
                ('c', Some(s)) => self.clipboard.set(&s),
                ('x', Some(s)) => {
                    self.clipboard.set(&s);
                    self.drive(field, |d| d.delete_selection());
                }
                ('v', _) => {
                    let s = self.clipboard.get();
                    // A picture or files, and those are for the app.
                    if s.is_empty() {
                        return false;
                    }
                    self.drive(field, |d| insert(d, &s, sort));
                }
                // With nothing selected they are still for text.
                ('c' | 'x', None) => {}
                _ => return false,
            }
            return true;
        }
        // Where words begin is also hidden.
        let hidden = field.hidden() && mods.word;
        if hidden && selected.is_none() && matches!(key, Key::Backspace | Key::Delete) {
            self.drive(field, |d| {
                if key == Key::Backspace {
                    d.select_to_text_start()
                } else {
                    d.select_to_text_end()
                }
                d.delete_selection();
            });
            return true;
        }
        let key = match key {
            Key::Left if hidden => Key::Home,
            Key::Right if hidden => Key::End,
            _ => key,
        };
        if key == Key::Backspace && !mods.word && selected.is_none() {
            // The editor would take half of a flag or of a boxed digit.
            let at = field.editor.raw_selection().focus().index();
            let half = |c| matches!(c, '\u{1f1e6}'..='\u{1f1ff}' | '\u{20e3}');
            if field.editor.raw_text()[..at].ends_with(half)
                && let lines = field.lines()
                && let Some(l) = lines.iter().flat_map(|l| &l.letters).find(|l| l.end == at)
            {
                self.drive(field, |d| {
                    d.select_byte_range(l.start, l.end);
                    d.delete_selection();
                });
                return true;
            }
        }
        if tall {
            // Lines that fit in the field.
            let page = field.editor.try_layout().map_or(1.0, |l| page * l.len() as f32 / l.height());
            let page = (page as isize - 1).max(1);
            let lines = match key {
                Key::Up => -1,
                Key::Down => 1,
                Key::PageUp => -page,
                Key::PageDown => page,
                _ => 0,
            };
            if lines != 0 {
                let Some(layout) = field.editor.try_layout() else { return true };
                let new = field.editor.raw_selection().move_lines(layout, lines, mods.shift);
                self.drive(field, |d| d.set_selection(new));
                return true;
            }
            if key == Key::Enter && !mods.command && !mods.alt {
                self.drive(field, |d| insert(d, "\n", sort));
                return true;
            }
        }
        // Without Shift an arrow first goes to the end of a selection.
        let range = selected.map(|_| field.editor.raw_selection().text_range());
        let mut known = true;
        self.drive(field, |d| match (key, mods.word, mods.shift) {
            (Key::Left, false, false) => match range {
                Some(r) => d.move_to_byte(r.start),
                None => d.move_left(),
            },
            (Key::Right, false, false) => match range {
                Some(r) => d.move_to_byte(r.end),
                None => d.move_right(),
            },
            (Key::Left, false, true) => d.select_left(),
            (Key::Left, true, false) => d.move_word_left(),
            (Key::Left, true, true) => d.select_word_left(),
            (Key::Right, false, true) => d.select_right(),
            (Key::Right, true, false) => d.move_word_right(),
            (Key::Right, true, true) => d.select_word_right(),
            (Key::Home, false, false) if tall => d.move_to_line_start(),
            (Key::Home, false, true) if tall => d.select_to_line_start(),
            (Key::End, false, false) if tall => d.move_to_line_end(),
            (Key::End, false, true) if tall => d.select_to_line_end(),
            (Key::Home, _, false) => d.move_to_text_start(),
            (Key::Home, _, true) => d.select_to_text_start(),
            (Key::End, _, false) => d.move_to_text_end(),
            (Key::End, _, true) => d.select_to_text_end(),
            (Key::Backspace, false, _) => d.backdelete(),
            (Key::Backspace, true, _) => d.backdelete_word(),
            (Key::Delete, false, _) => d.delete(),
            (Key::Delete, true, _) => d.delete_word(),
            // Space also comes as text.
            _ => known = key == Key::Space,
        });
        known
    }

    /// Where the text begins in the window, in pixels.
    fn origin(&mut self, id: Id, inner: Rect, field: &Field) -> (f32, f32) {
        let s = self.paint.scale;
        if field.tall {
            return (inner.x * s, ((inner.y + PAD - self.scroll_of(id)) * s).round());
        }
        let middle = field.editor.try_layout().map_or(0.0, |l| self.paint.text.middle(l));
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
        let Some(layout) = field.editor.try_layout() else { return };
        let content = layout.height() / s + 2.0 * PAD;
        if field.tall {
            // The app may have made the text shorter.
            let y = self.scroll_of(id).min((content - r.h).max(0.0));
            self.scroll_to(id, y);
        } else {
            // Keep the cursor in view, and no empty space at the end.
            let mut caret = field.editor.cursor_geometry(0.0).map_or(0.0, |c| c.x0 as f32);
            let mut full = layout.full_width();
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
        let place = |b: parley::BoundingBox| {
            let (w, h) = ((b.x1 - b.x0) as f32, (b.y1 - b.y0) as f32);
            Rect::new((x + b.x0 as f32) / s, (y + b.y0 as f32) / s, w / s, h / s)
        };
        let caret = editor.cursor_geometry(0.0).map(place).map(|c| match &dots {
            Some(d) => Rect { x: x / s + d.focus as f32 * DOT, ..c },
            None => c,
        });
        if let (true, Some(d), Some(c)) = (focused, &dots, caret) {
            let (from, to) = (d.anchor.min(d.focus), d.anchor.max(d.focus));
            let place = Rect { x: x / s + from as f32 * DOT, w: (to - from) as f32 * DOT, ..c };
            self.paint.fill(place, t.selection);
        } else if focused {
            for (b, _) in editor.selection_geometry() {
                self.paint.fill(place(b), t.selection);
            }
        }
        if editor.raw_text().is_empty() {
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
            None => self.paint.layout(layout, editor.raw_text(), x, y, t.text),
        }
        // Text of the input method that is not ready has a line under it.
        if let Some(part) = editor.raw_compose().as_ref().filter(|_| dots.is_none()) {
            let end = |i, side| Cursor::from_byte_index(layout, i, side);
            let part = parley::Selection::new(
                end(part.start, Affinity::Downstream),
                end(part.end, Affinity::Upstream),
            );
            for (b, _) in part.geometry(layout) {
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
                self.ime = Some(place(editor.ime_cursor_area()).intersect(self.window()));
            }
        }
        self.paint.set_clip(self.clip);

        self.field_node(id, name, r, inner, field, hint);
        if let Some(outside) = outside {
            self.end_region(outside, content);
        }
        self.close_node();
        self.field_ring(id, r);
        let some = field.editor.selected_text().is_some() && !field.hidden();
        self.text_menu(id, true, some, !field.editor.raw_text().is_empty());
    }

    /// The field, with a part for every line in it. Leaves the node open.
    fn field_node(&mut self, id: Id, name: &str, r: Rect, inner: Rect, field: &mut Field, hint: &str) {
        let lines = field.lines();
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
        let masked = |text: &str, letters: usize| match secret {
            true => "\u{2022}".repeat(letters),
            false => text.to_owned(),
        };
        let mut node = self.widget(role, name, r, &actions);
        let count = lines.iter().map(|l| l.letters.len()).sum();
        node.set_value(masked(editor.raw_text(), count));
        if !hint.is_empty() {
            node.set_placeholder(hint);
        }
        let at = |byte: usize| position(id, 0, &lines, byte);
        let selection = editor.raw_selection();
        node.set_text_selection(TextSelection {
            anchor: at(selection.anchor().index()),
            focus: at(selection.focus().index()),
        });
        self.open_node(id, node);

        for (i, line) in lines.iter().enumerate() {
            let place = match field.tall {
                true => Rect::new(inner.x, (top + line.y) / s, inner.w, line.h / s),
                false => inner,
            };
            let run = self.text_run(line, editor.raw_text(), place, left, (secret, field.hidden()));
            self.add_node(run_id(id, i), run);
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

fn insert(d: &mut PlainEditorDriver<'_, ()>, text: &str, sort: Sort) {
    let text = clean(text, sort);
    if !text.is_empty() {
        d.insert_or_replace_selection(&text);
    }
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

    /// Where a letter begins in the text.
    fn byte_at(&mut self, letter: usize) -> usize {
        let lines = self.lines();
        let found = lines.iter().flat_map(|l| &l.letters).nth(letter);
        found.map_or(self.editor.raw_text().len(), |l| l.start)
    }

    fn dots(&mut self) -> Option<Dots> {
        if !self.hidden() {
            return None;
        }
        let lines = self.lines();
        let before = |byte| lines.iter().flat_map(|l| &l.letters).filter(|l| l.start < byte).count();
        let s = self.editor.raw_selection();
        Some(Dots {
            count: before(usize::MAX),
            anchor: before(s.anchor().index()),
            focus: before(s.focus().index()),
        })
    }

    /// Made again only when the text or its place changed.
    fn lines(&mut self) -> Rc<Vec<Line>> {
        let now = self.editor.generation();
        if let Some((made, lines)) = &self.lines
            && *made == now
        {
            return lines.clone();
        }
        let lines: Rc<Vec<Line>> = Rc::new(self.editor.try_layout().map(lines_of).unwrap_or_default());
        self.lines = Some((now, Rc::clone(&lines)));
        lines
    }
}

/// The lines and letters of a layout.
pub(crate) fn lines_of(layout: &parley::Layout<()>) -> Vec<Line> {
    let line = |l: parley::Line<'_, ()>| {
        let mut letters: Vec<Letter> = l
            .runs()
            .flat_map(|r| r.clusters())
            .map(|c| Letter {
                start: c.text_range().start,
                end: c.text_range().end,
                x: c.visual_offset().unwrap_or(0.0),
                w: c.advance(),
                word: c.is_word_boundary(),
            })
            .filter(|l| l.end > l.start)
            .collect();
        letters.sort_by_key(|l| l.start);
        let m = l.metrics();
        Line {
            range: l.text_range(),
            y: m.block_min_coord,
            h: m.block_max_coord - m.block_min_coord,
            letters,
        }
    };
    layout.lines().map(line).collect()
}
