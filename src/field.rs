//! Text fields of one line and of several. The cursor, the selection and
//! letters of several code points are handled by the editor of parley.

use crate::layout::Gap;
use crate::motion::Part;
use crate::text::Text;
use crate::ui::{Id, Kind, Pointer};
use crate::{
    Event, Rect, Style, Theme, Ui,
    test::{Key, Mods},
};
use accesskit::{Action, ActionData, NodeId, Role, TextDirection, TextPosition, TextSelection};
use parley::{Affinity, Cursor, Generation, OverflowWrap, PlainEditor, PlainEditorDriver, StyleProperty};
use std::{ops::Range, rc::Rc, time::Duration};

pub(crate) struct Field {
    editor: PlainEditor<()>,
    /// Several lines.
    tall: bool,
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

impl Field {
    /// The font of another theme.
    pub fn restyle(&mut self, text: &Text, theme: &Theme) {
        let styles = self.editor.edit_styles();
        styles.insert(StyleProperty::FontFamily(text.family()));
        styles.insert(StyleProperty::FontSize(theme.text_size));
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
fn clean(text: &str, tall: bool) -> String {
    let breaks = |s: &str, to| s.replace("\r\n", to).replace(['\r', '\n'], to);
    let text = match tall {
        true => breaks(text, "\n"),
        false => breaks(text.trim_end_matches(['\r', '\n']), " ").replace('\t', " "),
    };
    text.chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).collect()
}

impl Ui {
    /// One line of text, with its name above it. Changes `value` itself, and
    /// is true when it was just changed.
    pub fn text_field(&mut self, name: &str, value: &mut String) -> bool {
        self.any_field(name, value, false)
    }

    /// Text of several lines, 120 points high unless [`Ui::height`] says
    /// something else. It wraps and scrolls. Enter makes a new line, and Tab
    /// leaves the field. Changes `value` itself, and is true when it was just
    /// changed.
    pub fn text_area(&mut self, name: &str, value: &mut String) -> bool {
        self.any_field(name, value, true)
    }

    fn any_field(&mut self, name: &str, value: &mut String, tall: bool) -> bool {
        self.begin(Gap::Block, None);
        let hint = self.now.hint.take().unwrap_or_default();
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
        let id = self.id("field", name);
        let h = if tall { self.height_of(id, 120.0) } else { t.button_height };
        let r = self.take(h);
        self.focusable(id, r, Kind::Other);
        self.spot(id, r, Some(id), Pointer::Text);
        let pad = if t.pixel { 14.0 } else { 11.0 };
        let inner = Rect::new(r.x + pad, r.y, (r.w - 2.0 * pad).max(1.0), r.h);

        let mut field = self.fields.remove(&id).unwrap_or_else(|| {
            let mut new = Field {
                editor: PlainEditor::new(t.text_size),
                tall,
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
        self.fields.insert(id, field);
        changed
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
        let tall = field.tall;
        let focused = self.takes_keys(id);
        let Some(event) = self.event.take() else { return };
        match &event {
            Event::Press { clicks } if self.pressed == Some(id) => self.drive(field, |d| {
                // Text of the input method that is not ready stays.
                d.finish_compose();
                match clicks {
                    1 => d.move_to_point(x, y),
                    2 => {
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
                self.drive(field, |d| d.extend_selection_to_point(x, y));
            }
            Event::Text(s) if focused => self.drive(field, |d| {
                d.clear_compose();
                insert(d, s, tall);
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
                    insert(d, s, tall);
                }),
                (Action::ReplaceSelectedText, Some(ActionData::Value(s))) => {
                    self.drive(field, |d| insert(d, s, tall));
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
        let tall = field.tall;
        let selected = field.editor.selected_text().map(str::to_owned);
        if let Key::Char(c) = key {
            if !mods.command || mods.alt {
                return false;
            }
            match (c, selected) {
                ('a', _) => self.drive(field, |d| d.select_all()),
                ('c', Some(s)) => self.clipboard.set(&s),
                ('x', Some(s)) => {
                    self.clipboard.set(&s);
                    self.drive(field, |d| d.delete_selection());
                }
                ('v', _) => {
                    let s = self.clipboard.get();
                    self.drive(field, |d| insert(d, &s, tall));
                }
                _ => return false,
            }
            return true;
        }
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
                self.drive(field, |d| insert(d, "\n", true));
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
        let focused = self.has_focus(id);
        let s = self.paint.scale;
        let Some(layout) = field.editor.try_layout() else { return };
        let content = layout.height() / s + 2.0 * PAD;
        if field.tall {
            // The app may have made the text shorter.
            let y = self.scroll_of(id).min((content - r.h).max(0.0));
            self.scroll_to(id, y);
        } else {
            // Keep the cursor in view, and no empty space at the end.
            let caret = field.editor.cursor_geometry(0.0).map_or(0.0, |c| c.x0 as f32);
            let room = inner.w * s - 2.0;
            let most = (layout.full_width() - room).max(0.0);
            field.scroll = field.scroll.min(most).min(caret).max(caret - room).max(0.0);
        }

        if t.pixel {
            self.paint.fill(r, t.back);
            self.paint.frame(r, 1.0, if focused { t.accent } else { t.border });
        } else {
            let (hover, _) = self.touch(id);
            let focus = self.glide(id, Part::Focus, if focused { 1.0 } else { 0.0 }, 120);
            // A soft edge of light around the one that gets the keys.
            self.paint.wash(r.inset(-3.0), t.radius + 3.0, t.tint, focus);
            self.paint.round(r, t.radius, None, t.card);
            let hair = self.paint.hair();
            let line = t.border.with(t.text, 0.3 * hover).with(t.accent, focus);
            self.paint.round(r, t.radius, Some(hair), line);
        }
        let outside = field.tall.then(|| self.begin_region(id, r, PAD));
        let editor = &field.editor;
        let clip = if field.tall { inner.inset(-2.0).intersect(r.inset(2.0)) } else { inner.inset(-2.0) };
        self.paint.set_clip(self.clip.intersect(clip));
        let (x, y) = self.origin(id, inner, field);
        let place = |b: parley::BoundingBox| {
            let (w, h) = ((b.x1 - b.x0) as f32, (b.y1 - b.y0) as f32);
            Rect::new((x + b.x0 as f32) / s, (y + b.y0 as f32) / s, w / s, h / s)
        };
        if focused {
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
        self.paint.layout(layout, editor.raw_text(), x, y, t.text);
        // Text of the input method that is not ready has a line under it.
        if let Some(part) = editor.raw_compose() {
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
            if let Some(c) = editor.cursor_geometry(0.0).map(place) {
                self.paint.fill(Rect { w: 1.5, ..c }, t.accent);
                if show && let Some(region) = self.region.filter(|_| field.tall) {
                    self.show = Some((c, region));
                }
            }
            self.ime = Some(place(editor.ime_cursor_area()).intersect(self.window()));
        }
        self.paint.set_clip(self.clip);

        self.field_node(id, name, r, inner, field, hint);
        if let Some(outside) = outside {
            self.end_region(outside, content);
        }
        self.close_node();
        if t.pixel {
            self.ring(id, r);
        } else if self.shows_focus(id) {
            self.paint.round(r, t.radius, Some(2.0), t.focus);
        }
    }

    /// The field, with a part for every line in it. Leaves the node open.
    fn field_node(&mut self, id: Id, name: &str, r: Rect, inner: Rect, field: &mut Field, hint: &str) {
        let lines = field.lines();
        let (left, top) = self.origin(id, inner, field);
        let s = self.paint.scale;
        let editor = &field.editor;

        let actions =
            [Action::Focus, Action::SetValue, Action::SetTextSelection, Action::ReplaceSelectedText];
        let role = if field.tall { Role::MultilineTextInput } else { Role::TextInput };
        let mut node = self.widget(role, name, r, &actions);
        node.set_value(editor.raw_text());
        if !hint.is_empty() {
            node.set_placeholder(hint);
        }
        let at = |byte: usize| {
            let i = lines.partition_point(|l| l.range.end <= byte).min(lines.len().saturating_sub(1));
            let letters = lines.get(i).map_or(&[][..], |l| &l.letters);
            TextPosition { node: run_id(id, i), character_index: letters.partition_point(|l| l.start < byte) }
        };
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
            let mut run = self.node(Role::TextRun, "", place);
            run.set_value(&editor.raw_text()[line.range.clone()]);
            run.set_text_direction(TextDirection::LeftToRight);
            let letters = &line.letters;
            let lengths = letters.iter().map(|l| u8::try_from(l.end - l.start).unwrap_or(u8::MAX));
            run.set_character_lengths(lengths.collect::<Vec<_>>());
            let places = letters.iter().map(|l| (left + l.x) / s - inner.x);
            run.set_character_positions(places.collect::<Vec<_>>());
            run.set_character_widths(letters.iter().map(|l| l.w / s).collect::<Vec<_>>());
            let words = letters.iter().enumerate().filter(|(_, l)| l.word);
            run.set_word_starts(words.filter_map(|(i, _)| u8::try_from(i).ok()).collect::<Vec<_>>());
            self.add_node(run_id(id, i), run);
        }
    }
}

/// The part of a field that holds one line.
fn run_id(field: Id, line: usize) -> Id {
    NodeId((field.0 ^ (1 << 63)).wrapping_add(line as u64))
}

fn insert(d: &mut PlainEditorDriver<'_, ()>, text: &str, tall: bool) {
    let text = clean(text, tall);
    if !text.is_empty() {
        d.insert_or_replace_selection(&text);
    }
}

/// A line as it is drawn, with its line break. `y` and `h` are in pixels.
struct Line {
    range: Range<usize>,
    y: f32,
    h: f32,
    letters: Vec<Letter>,
}

/// A letter as people see it, which can be several code points.
struct Letter {
    start: usize,
    end: usize,
    x: f32,
    w: f32,
    word: bool,
}

impl Field {
    /// Made again only when the text or its place changed.
    fn lines(&mut self) -> Rc<Vec<Line>> {
        let now = self.editor.generation();
        if let Some((made, lines)) = &self.lines
            && *made == now
        {
            return lines.clone();
        }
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
        let lines = Rc::new(self.editor.try_layout().into_iter().flat_map(|l| l.lines()).map(line).collect());
        self.lines = Some((now, Rc::clone(&lines)));
        lines
    }
}
