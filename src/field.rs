//! The text field. The cursor, the selection and letters of several code
//! points are handled by the editor of parley.

use crate::ui::Pointer;
use crate::{Event, Id, Key, Mods, Rect, Style, Ui};
use accesskit::{Action, ActionData, NodeId, Role, TextDirection, TextPosition, TextSelection};
use parley::{Affinity, Cursor, PlainEditor, PlainEditorDriver, StyleProperty};

pub(crate) struct Field {
    editor: PlainEditor<()>,
    /// Pixels that are out of view at the left.
    scroll: f32,
}

/// Without line breaks and control characters.
fn one_line(text: &str) -> String {
    let text = text.trim_end_matches(['\r', '\n']).replace("\r\n", " ");
    let text = text.replace(['\r', '\n', '\t'], " ");
    text.chars().filter(|c| !c.is_control()).collect()
}

impl Ui {
    /// One line of text. Changes `value` itself, and is true when it was just
    /// changed. `hint` is shown while the field is empty.
    pub fn text_field(&mut self, name: &str, value: &mut String, hint: &str) -> bool {
        let t = self.theme.clone();
        let label = self.take(26.0);
        let bold = Style::new(t.text_size, t.text).weight(700.0);
        self.paint.text(name, Rect { h: 20.0, ..label }, bold);
        let r = self.take(t.button_height);
        let id = self.id("field", name);
        self.focusable(id, r);
        self.spot(id, r, Some(id), Pointer::Text);
        let inner = Rect::new(r.x + 14.0, r.y, (r.w - 28.0).max(1.0), r.h);

        let mut field = self.fields.remove(&id).unwrap_or_else(|| {
            let mut editor = PlainEditor::new(t.text_size);
            editor.edit_styles().insert(StyleProperty::FontFamily(self.paint.text.family()));
            Field { editor, scroll: 0.0 }
        });
        if field.editor.get_scale() != self.paint.scale {
            field.editor.set_scale(self.paint.scale);
        }
        if field.editor.text() != value.as_str() {
            field.editor.set_text(value);
            self.drive(&mut field, |d| d.move_to_text_end());
        }
        if self.focus == Some(id) {
            if std::mem::take(&mut self.entered) {
                self.drive(&mut field, |d| d.select_all());
            }
        } else if field.editor.is_composing() {
            self.drive(&mut field, |d| d.clear_compose());
        }
        self.drive(&mut field, |d| d.refresh_layout());
        self.edit(id, inner, &mut field);

        let changed = field.editor.text() != value.as_str();
        if changed {
            *value = field.editor.text().to_string();
        }
        self.draw_field(id, r, inner, &mut field, hint);
        self.field_node(id, name, r, inner, &field, hint);
        self.fields.insert(id, field);
        changed
    }

    fn drive(&mut self, field: &mut Field, f: impl FnOnce(&mut PlainEditorDriver<'_, ()>)) {
        let text = &mut self.paint.text;
        f(&mut field.editor.driver(&mut text.fonts, &mut text.layouts));
    }

    fn edit(&mut self, id: Id, inner: Rect, field: &mut Field) {
        let x = self.pointer.map_or(0.0, |p| (p.0 - inner.x) * self.paint.scale + field.scroll);
        // There is one line, so any height in it will do.
        let y = field.editor.try_layout().map_or(1.0, |l| l.height() / 2.0);
        let focused = self.focus == Some(id);
        let Some(event) = self.event.take() else { return };
        match &event {
            Event::Press { clicks } if self.pressed == Some(id) => self.drive(field, |d| {
                // Text of the input method that is not ready stays.
                d.finish_compose();
                match clicks {
                    1 => d.move_to_point(x, y),
                    2 => d.select_word_at_point(x, y),
                    _ => d.select_all(),
                }
            }),
            Event::Move(..) if self.pressed == Some(id) => {
                self.drive(field, |d| d.extend_selection_to_point(x, y));
            }
            Event::Text(s) if focused => self.drive(field, |d| {
                d.clear_compose();
                insert(d, s);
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
                if !self.edit_key(field, *key, *mods) {
                    self.event = Some(event);
                }
            }
            Event::Access(r) if r.target_node == id => match (r.action, &r.data) {
                (Action::SetValue, Some(ActionData::Value(s))) => self.drive(field, |d| {
                    d.clear_compose();
                    d.select_all();
                    d.delete_selection();
                    insert(d, s);
                }),
                (Action::ReplaceSelectedText, Some(ActionData::Value(s))) => {
                    self.drive(field, |d| insert(d, s));
                }
                (Action::SetTextSelection, Some(ActionData::SetTextSelection(s))) => {
                    let letters = letters(&field.editor);
                    let end = field.editor.raw_text().len();
                    let at = |p: TextPosition| letters.get(p.character_index).map_or(end, |l| l.start);
                    self.drive(field, |d| d.select_byte_range(at(s.anchor), at(s.focus)));
                }
                _ => self.event = Some(event),
            },
            _ => self.event = Some(event),
        }
    }

    /// False when the key is not for a text field.
    fn edit_key(&mut self, field: &mut Field, key: Key, mods: Mods) -> bool {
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
                    self.drive(field, |d| insert(d, &s));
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
                && let Some(l) = letters(&field.editor).iter().find(|l| l.end == at)
            {
                self.drive(field, |d| {
                    d.select_byte_range(l.start, l.end);
                    d.delete_selection();
                });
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

    fn draw_field(&mut self, id: Id, r: Rect, inner: Rect, field: &mut Field, hint: &str) {
        let t = self.theme.clone();
        let focused = self.has_focus(id);
        let s = self.paint.scale;
        let editor = &field.editor;
        let Some(layout) = editor.try_layout() else { return };

        // Keep the cursor in view, and no empty space at the end.
        let caret = editor.cursor_geometry(0.0).map_or(0.0, |c| c.x0 as f32);
        let room = inner.w * s - 2.0;
        let most = (layout.full_width() - room).max(0.0);
        field.scroll = field.scroll.min(most).min(caret).max(caret - room).max(0.0);

        self.paint.round(r, t.radius, None, t.back);
        self.paint.round(r, t.radius, Some(1.0), if focused { t.accent } else { t.border });
        self.paint.set_clip(self.clip.intersect(inner.inset(-2.0)));
        let x = inner.x * s - field.scroll;
        let y = ((inner.y + inner.h / 2.0) * s - layout.height() / 2.0).round();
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
            self.paint.text(hint, inner, Style::new(t.text_size, t.dim));
        }
        self.paint.layout(layout, x, y, t.text);
        // Text of the input method that is not ready has a line under it.
        if let Some(part) = editor.raw_compose() {
            let end =
                |i| place(Cursor::from_byte_index(layout, i, Affinity::Downstream).geometry(layout, 0.0));
            let (a, b) = (end(part.start), end(part.end));
            self.paint.fill(Rect::new(a.x, a.bottom() - 1.0, b.x - a.x, 1.0), t.accent);
        }
        if focused {
            // It does not blink, so a window at rest does nothing.
            if let Some(c) = editor.cursor_geometry(0.0).map(place) {
                self.paint.fill(Rect { w: 1.5, ..c }, t.accent);
            }
            self.ime = Some(place(editor.ime_cursor_area()).intersect(self.window()));
        }
        self.paint.set_clip(self.clip);
        self.ring(id, r);
    }

    fn field_node(&mut self, id: Id, name: &str, r: Rect, inner: Rect, field: &Field, hint: &str) {
        let editor = &field.editor;
        let run_id = NodeId(id.0 ^ (1 << 63));
        let letters = letters(editor);
        let s = self.paint.scale;

        let mut run = self.node(Role::TextRun, "", inner);
        run.set_value(editor.raw_text());
        run.set_text_direction(TextDirection::LeftToRight);
        let lengths = letters.iter().map(|l| u8::try_from(l.end - l.start).unwrap_or(u8::MAX));
        run.set_character_lengths(lengths.collect::<Vec<_>>());
        let places = letters.iter().map(|l| (l.x - field.scroll) / s);
        run.set_character_positions(places.collect::<Vec<_>>());
        run.set_character_widths(letters.iter().map(|l| l.w / s).collect::<Vec<_>>());
        let words = letters.iter().enumerate().filter(|(_, l)| l.word);
        run.set_word_starts(words.filter_map(|(i, _)| u8::try_from(i).ok()).collect::<Vec<_>>());

        let mut node = self.node(Role::TextInput, name, r);
        node.set_value(editor.raw_text());
        if !hint.is_empty() {
            node.set_placeholder(hint);
        }
        let at = |byte: usize| TextPosition {
            node: run_id,
            character_index: letters.iter().filter(|l| l.start < byte).count(),
        };
        let selection = editor.raw_selection();
        node.set_text_selection(TextSelection {
            anchor: at(selection.anchor().index()),
            focus: at(selection.focus().index()),
        });
        for a in [Action::Focus, Action::SetValue, Action::SetTextSelection, Action::ReplaceSelectedText] {
            node.add_action(a);
        }
        self.open_node(id, node);
        self.add_node(run_id, run);
        self.close_node();
    }
}

fn insert(d: &mut PlainEditorDriver<'_, ()>, text: &str) {
    let text = one_line(text);
    if !text.is_empty() {
        d.insert_or_replace_selection(&text);
    }
}

/// A letter as people see it, which can be several code points.
struct Letter {
    start: usize,
    end: usize,
    x: f32,
    w: f32,
    word: bool,
}

fn letters(editor: &PlainEditor<()>) -> Vec<Letter> {
    let runs = editor.try_layout().into_iter().flat_map(|l| l.lines()).flat_map(|l| l.runs());
    let mut all: Vec<Letter> = runs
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
    all.sort_by_key(|l| l.start);
    all
}
