use crate::layout::Gap;
use crate::ui::{FADE, Id, Kind, Pointer};
use crate::{Align, Color, Event, Image, Painter, Rect, Style, Ui, test::Key};
use accesskit::{Action, Live, Role, Toggled};
use std::borrow::Cow;

/// A line of a [`Ui::list`].
///
/// ```
/// # let size = 3;
/// peechy::Item::new("holiday.jpg").detail(format!("{size} MB"));
/// ```
#[derive(Default)]
pub struct Item<'a> {
    text: Cow<'a, str>,
    detail: Cow<'a, str>,
    image: Option<&'a Image>,
}

impl<'a> Item<'a> {
    /// A line with this text.
    pub fn new(text: impl Into<Cow<'a, str>>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    /// Smaller text at the right.
    pub fn detail(self, text: impl Into<Cow<'a, str>>) -> Self {
        Self { detail: text.into(), ..self }
    }

    /// A small picture before the text.
    pub fn image(self, image: &'a Image) -> Self {
        Self { image: Some(image), ..self }
    }
}

const USE: &[Action] = &[Action::Click, Action::Focus];

impl Ui {
    /// The large title of a screen.
    pub fn title(&mut self, text: &str) {
        self.begin(Gap::Title, None);
        self.title_lines(text, 1);
    }

    pub(crate) fn title_lines(&mut self, text: &str, level: usize) {
        let style = Style::new(20.0, self.theme.text).weight(800.0);
        self.lines(text, style, Role::Heading);
        if let Some((_, node)) = self.nodes.last_mut() {
            node.set_level(level);
        }
    }

    /// The title of a part, above its widgets.
    pub fn heading(&mut self, text: &str) {
        self.begin(Gap::Heading, None);
        let r = self.take(24.0);
        let style = Style::new(self.theme.small_size, self.theme.accent).weight(700.0);
        self.paint.text(text, Rect::new(r.x, r.y, r.w, 20.0), style);
        let id = self.id("heading", text);
        let mut node = self.node(Role::Heading, text, r);
        node.set_level(2);
        self.add_node(id, node);
    }

    /// Text over as many lines as it needs.
    pub fn text(&mut self, text: &str) {
        self.any_text(text);
    }

    /// Text that a screen reader speaks by itself when it changes, such as
    /// "Saved.". Always call it, also while there is nothing to say.
    pub fn status(&mut self, text: &str) {
        self.any_text(text);
        if let Some((_, node)) = self.nodes.last_mut() {
            node.set_live(Live::Polite);
        }
    }

    fn any_text(&mut self, text: &str) {
        let style = Style::new(self.theme.text_size, self.theme.soft);
        let wide = self.in_row().then(|| self.paint.text_width(text, style).ceil() + 1.0);
        self.begin(Gap::Block, wide);
        let top = self.area.y;
        if self.in_row() {
            // In the middle beside buttons.
            let h = self.paint.text_height(text, self.area.w, style);
            self.take(((self.theme.button_height - h) / 2.0).max(0.0));
        }
        self.lines(text, style, Role::Label);
        if self.in_row() {
            let used = self.area.y - top;
            self.take((self.theme.button_height - used).max(0.0));
        }
    }

    fn lines(&mut self, text: &str, style: Style, role: Role) {
        let a = self.area;
        let h = self.paint.paragraph(text, a.x, a.y, a.w, style);
        let r = self.take(h);
        // Not known by its text, or a change would be a new widget.
        let id = self.id("text", "");
        let mut node = self.widget(role, "", r, &[]);
        if role == Role::Label {
            node.set_value(text);
            // The first text in a dialog is spoken when it opens.
            if self.inside.is_some() {
                self.edit_node(|n| {
                    if n.role() == Role::Dialog && n.description().is_none() {
                        n.set_description(text);
                    }
                });
            }
        } else {
            node.set_label(text);
        }
        self.add_node(id, node);
    }

    /// The main button of a screen. True when it was just pressed.
    pub fn primary(&mut self, text: &str) -> bool {
        self.any_button(text, true, self.theme.border)
    }

    /// A plain button. True when it was just pressed.
    pub fn button(&mut self, text: &str) -> bool {
        self.any_button(text, false, self.theme.border)
    }

    /// A plain button for something that stops or removes. True when it was
    /// just pressed.
    pub fn danger(&mut self, text: &str) -> bool {
        self.any_button(text, false, self.theme.danger)
    }

    fn any_button(&mut self, text: &str, main: bool, line: Color) -> bool {
        if self.lines.is_some() {
            return self.menu_line(text);
        }
        let t = self.theme.clone();
        let style = Style::new(t.text_size, t.text).weight(700.0).align(Align::Center);
        let w = self.paint.text_width(text, style).ceil() + 42.0;
        self.begin(Gap::Block, Some(w));
        if self.in_row() {
            // Beside a text field, not beside its name.
            self.take((self.line_height() - t.button_height).max(0.0));
        }
        let r = self.take(t.button_height);
        let r = if self.flow.is_some() { r } else { Rect { w: w.min(r.w), ..r } };
        let id = self.id("button", text);
        self.focusable(id, r, if main { Kind::Main } else { Kind::Button });
        self.spot(id, r, Some(id), Pointer::Hand);
        let pressed = self.activated(id);
        let hover = self.hover == Some(id);
        let color = if main {
            let s = t.button_shadow;
            if s > 0.0 && !self.disabled {
                self.paint.round(Rect::new(r.x + s, r.y + s, r.w, r.h), t.radius, None, t.shadow);
            }
            self.paint.round(r, t.radius, None, if hover { t.accent_hover } else { t.accent });
            t.on_accent
        } else {
            self.paint.round(r, t.radius, Some(1.0), if hover { t.accent_hover } else { line });
            match hover {
                true => t.accent_hover,
                false if line == t.border => t.text,
                false => line,
            }
        };
        self.paint.text(text, r.inset(4.0), Style { color, ..style });
        self.ring(id, r);
        let node = self.widget(Role::Button, text, r, USE);
        self.add_node(id, node);
        pressed
    }

    /// What a switch and an open row share. `right` is the width of what
    /// comes at the end of the row.
    fn setting(&mut self, id: Id, name: &str, note: Option<&str>, right: f32) -> Rect {
        let t = self.theme.clone();
        let r = self.take(t.row_height);
        self.focusable(id, r, Kind::Other);
        self.spot(id, r, Some(id), Pointer::Hand);
        let color = if self.hover == Some(id) { t.accent } else { t.text };
        let w = r.w - right - 14.0;
        let style = Style::new(t.text_size, color);
        if let Some(note) = note {
            let half = (r.h - 14.0) / 2.0;
            self.paint.text(name, Rect::new(r.x, r.y + 7.0, w, half), style);
            let small = Style::new(t.small_size, t.dim);
            self.paint.text(note, Rect::new(r.x, r.y + 7.0 + half, w, half), small);
        } else {
            self.paint.text(name, Rect::new(r.x, r.y, w, r.h - 1.0), style);
        }
        self.paint.fill(Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), t.line);
        self.ring(id, r.inset(3.0));
        r
    }

    /// A switch that changes `on` itself. True when it was just changed.
    pub fn switch(&mut self, name: &str, on: &mut bool) -> bool {
        self.begin(Gap::Row, None);
        let note = self.now.note.take();
        let t = self.theme.clone();
        let id = self.id("switch", name);
        let changed = self.activated(id);
        *on ^= changed;
        let r = self.setting(id, name, note.as_deref(), 44.0);
        let color = if *on { t.accent } else { t.off };
        let s = Rect::new(r.right() - 44.0, r.y + ((r.h - 25.0) / 2.0).round(), 44.0, 24.0);
        let round = (t.radius * 2.0).min(12.0);
        self.paint.round(s, round, Some(2.0), color);
        let x = if *on { s.right() - 19.0 } else { s.x + 5.0 };
        self.paint.round(Rect::new(x, s.y + 5.0, 14.0, 14.0), round.min(7.0), None, color);

        let mut node = self.widget(Role::Switch, name, r, USE);
        node.set_toggled(if *on { Toggled::True } else { Toggled::False });
        if let Some(note) = note {
            node.set_description(note);
        }
        self.add_node(id, node);
        changed
    }

    /// A row that opens something, with what is chosen now. True when it was
    /// just pressed.
    pub fn open_row(&mut self, name: &str, value: &str) -> bool {
        self.begin(Gap::Row, None);
        let note = self.now.note.take();
        let t = self.theme.clone();
        let id = self.id("open row", name);
        let pressed = self.activated(id);
        let style = Style::new(t.text_size, t.accent).align(Align::Right);
        let w = (self.paint.text_width(value, style) + 1.0).min(self.area.w / 2.0);
        let r = self.setting(id, name, note.as_deref(), w + 26.0);
        self.paint.text(value, Rect::new(r.right() - 26.0 - w, r.y, w, r.h - 1.0), style);
        let color = if self.hover == Some(id) { t.accent } else { t.dim };
        let (x, y) = (r.right() - 7.0, r.y + (r.h - 1.0) / 2.0);
        self.paint.line(&[(x, y - 4.0), (x + 4.0, y), (x, y + 4.0)], 1.8, color);

        let mut node = self.widget(Role::Button, name, r, USE);
        node.set_description(match note {
            Some(note) => format!("{value}. {note}"),
            None => value.to_owned(),
        });
        self.add_node(id, node);
        pressed
    }

    /// A list of `len` lines. `item` is asked for the lines that are in view,
    /// so a long list costs no more than a short one. Arrows, Page Up, Page
    /// Down, Home and End move `chosen`. True when it was just changed.
    ///
    /// It takes the height that is left in the window, and at least four
    /// lines. [`Ui::height`] sets another one.
    ///
    /// ```no_run
    /// # let (names, mut chosen) = (vec!["One", "Two"], None);
    /// # peechy::run("List", move |ui| {
    /// ui.list("Names", names.len(), &mut chosen, |i| peechy::Item::new(names[i]));
    /// # }).unwrap();
    /// ```
    pub fn list<'a>(
        &mut self,
        name: &str,
        len: usize,
        chosen: &mut Option<usize>,
        item: impl Fn(usize) -> Item<'a>,
    ) -> bool {
        self.begin(Gap::Block, None);
        let t = self.theme.clone();
        let id = self.id("list", name);
        let h = self.height_of(id, f32::INFINITY);
        let view = self.take(h);
        let line = t.list_row_height;
        let content = line * len as f32;
        let before = *chosen;
        self.focusable(id, view, Kind::Other);
        self.spot(id, view, Some(id), Pointer::Arrow);

        if self.takes_keys(id)
            && let Some(Event::Key { key, .. }) = self.event
            && let Some(new) = moved(key, *chosen, len, ((h / line) as usize).max(1))
        {
            *chosen = Some(new);
            self.event = None;
            let top = line * new as f32;
            let y = self.scroll_of(id);
            self.scroll_to(id, y.clamp((top + line - h + FADE.min(h / 3.0)).min(top), top));
        }

        let mut node = self.node(Role::ListBox, name, view);
        if self.disabled {
            node.set_disabled();
        } else {
            node.add_action(Action::Focus);
        }
        let outside = self.begin_region(id, view, FADE);
        self.open_node(id, node);
        // Only what is in view, so a long list costs the same as a short one.
        let y = self.scroll_of(id).min((content - h).max(0.0));
        let first = (y / line) as usize;
        let end = (((y + h) / line).ceil() as usize).min(len);
        let hidden = chosen.filter(|c| *c < len && !(first..end).contains(c));
        let lines: Vec<_> = (first..end).chain(hidden).map(|i| (i, item(i))).collect();
        // With a picture in one line, all texts begin at the same place.
        let picture = if lines.iter().any(|l| l.1.image.is_some()) { line - 12.0 } else { 0.0 };
        for (i, item) in &lines {
            let i = *i;
            let r = Rect::new(view.x, view.y + line * i as f32 - y, view.w, line);
            let row = self.id("item", &i.to_string());
            self.spot(row, r, Some(id), Pointer::Hand);
            // A context menu is about the line under the pointer.
            let menu = matches!(self.event, Some(Event::Menu)) && self.live() && self.hover == Some(row);
            if menu || self.activated(row) {
                *chosen = Some(i);
            }
            let on = *chosen == Some(i);
            if on || self.hover == Some(row) {
                self.paint.fill(r, t.hover);
            }
            if i > 0 {
                self.paint.fill(Rect::new(r.x, r.y, r.w, 1.0), t.line);
            }
            if on {
                self.paint.fill(Rect::new(r.x, r.y, 3.0, r.h), t.accent);
            }
            let mut inner = Rect::new(r.x + 14.0, r.y, (r.w - 32.0).max(0.0), r.h);
            if picture > 0.0 {
                if let Some(image) = item.image {
                    let place = Rect::new(inner.x, r.y + 6.5, picture, picture);
                    self.paint.image(image, image.fit(place));
                }
                inner.x += picture + 12.0;
                inner.w = (inner.w - picture - 12.0).max(0.0);
            }
            let small = Style::new(t.small_size, t.dim).align(Align::Right);
            let w = self.paint.text_width(&item.detail, small).ceil();
            self.paint.text(&item.detail, inner, small);
            let place = Rect { w: inner.w - w - 14.0, ..inner };
            self.paint.text(&item.text, place, Style::new(t.text_size, t.text));

            let mut node = self.widget(Role::ListBoxOption, &item.text, r, &[Action::Click]);
            if !item.detail.is_empty() {
                node.set_description(&*item.detail);
            }
            node.set_selected(on);
            node.set_position_in_set(i + 1);
            node.set_size_of_set(len);
            self.add_node(row, node);
            if on {
                self.edit_node(|n| n.set_active_descendant(row));
            }
        }
        self.end_region(outside, content);
        self.close_node();
        self.paint.corners(view, t.radius, self.behind);
        self.paint.round(view, t.radius, Some(1.0), t.line);
        self.ring(id, view);
        *chosen != before
    }

    /// A picture, as wide as there is room and never larger than it is.
    /// [`Ui::height`] makes it smaller. `name` tells a screen reader what is
    /// in it, and is empty when it is only decoration.
    pub fn image(&mut self, name: &str, image: &Image) {
        let (w, h) = (image.size().0 as f32, image.size().1 as f32);
        let k = (self.next.height.unwrap_or(h) / h).clamp(0.0, 1.0);
        let wide = self.in_row().then_some(w * k);
        self.begin(Gap::Block, wide);
        let k = k.min(self.area.w / w);
        let r = Rect { w: w * k, ..self.take(h * k) };
        self.paint.image(image, r);
        self.picture_node(name, r);
    }

    /// Takes a place of `h` points high and lets the app draw in it. `name`
    /// tells a screen reader what it shows.
    ///
    /// ```no_run
    /// # peechy::run("Colour", |ui| {
    /// let red = peechy::Color::hex(0xd03030);
    /// ui.canvas("A red box", 40.0, |p, r| p.fill(r, red));
    /// # }).unwrap();
    /// ```
    pub fn canvas(&mut self, name: &str, h: f32, draw: impl FnOnce(&mut Painter, Rect)) {
        self.begin(Gap::Block, None);
        let r = self.take(h);
        draw(&mut self.paint, r);
        self.picture_node(name, r);
    }

    fn picture_node(&mut self, name: &str, r: Rect) {
        if !name.is_empty() {
            let id = self.id("image", name);
            let node = self.widget(Role::Image, name, r, &[]);
            self.add_node(id, node);
        }
    }

    /// A bar that shows how far something is. `value` goes from 0 to 1.
    pub fn progress(&mut self, name: &str, value: f32) {
        let t = self.theme.clone();
        self.progress_with(name, value, 12.0, |p, r| {
            p.round(r, t.radius, None, t.empty);
            p.round(Rect { w: r.w * value.clamp(0.0, 1.0), ..r }, t.radius, None, t.accent);
        });
    }

    /// Like [`Ui::progress`], in a place of `h` points high that the app
    /// draws itself.
    pub fn progress_with(&mut self, name: &str, value: f32, h: f32, draw: impl FnOnce(&mut Painter, Rect)) {
        self.begin(Gap::Block, None);
        let r = self.take(h);
        draw(&mut self.paint, r);
        let id = self.id("progress", name);
        let mut node = self.node(Role::ProgressIndicator, name, r);
        node.set_numeric_value((value.clamp(0.0, 1.0) * 100.0).round().into());
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(100.0);
        self.add_node(id, node);
    }
}

/// Where a key brings the chosen line of a list of `n` lines.
fn moved(key: Key, chosen: Option<usize>, n: usize, page: usize) -> Option<usize> {
    let last = n.checked_sub(1)?;
    let new = match (key, chosen) {
        (Key::Home, _) => 0,
        (Key::End, _) => last,
        (Key::Up | Key::Down | Key::PageUp | Key::PageDown, None) => 0,
        (Key::Up, Some(i)) => i.saturating_sub(1),
        (Key::Down, Some(i)) => i + 1,
        (Key::PageUp, Some(i)) => i.saturating_sub(page),
        (Key::PageDown, Some(i)) => i + page,
        _ => return None,
    };
    Some(new.min(last))
}
