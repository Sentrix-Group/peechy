use crate::layout::{Gap, hash};
use crate::motion::Part;
use crate::ui::{FADE, Id, Kind, Pointer};
use crate::{Align, Color, Event, Icon, Image, Painter, Rect, Style, Ui, test::Key};
use accesskit::{Action, Live, NodeId, Role, Toggled};
use std::{borrow::Cow, ops::Range};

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
    icon: Option<Icon>,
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

    /// An icon before the text.
    pub fn icon(self, icon: Icon) -> Self {
        Self { icon: Some(icon), ..self }
    }
}

/// Width of an icon beside text, with the gap.
const SIGN: f32 = 23.0;

const USE: &[Action] = &[Action::Click, Action::Focus];

impl Ui {
    /// The large title of a screen.
    pub fn title(&mut self, text: &str) {
        self.begin(Gap::Title, None);
        self.title_lines(text, 1);
    }

    pub(crate) fn title_lines(&mut self, text: &str, level: usize) {
        let t = &self.theme;
        let weight = if t.pixel { 800.0 } else { 600.0 };
        // In a dialog it is a little smaller.
        let size = if level > 1 && !t.pixel { t.title_size * 0.77 } else { t.title_size };
        let style = Style::new(size.round(), t.text).weight(weight);
        self.lines(text, style, Role::Heading, None);
        if let Some((_, node)) = self.nodes.last_mut() {
            node.set_level(level);
        }
    }

    /// The title of a part, above its widgets.
    pub fn heading(&mut self, text: &str) {
        self.begin(Gap::Heading, None);
        let t = &self.theme;
        let (style, h) = match t.pixel {
            true => (Style::new(t.small_size, t.accent).weight(700.0), 24.0),
            false => (Style::new(t.text_size, t.text).weight(600.0), 20.0),
        };
        let r = self.take(h);
        if self.block.is_some() {
            let s = self.paint.scale;
            let l = self.paint.text.layout(text, &style, s, None);
            let y = (r.y + 10.0) * s - self.paint.text.middle(&l);
            let marks = self.paragraph(&l, text, (r.x * s, y), r);
            self.paint.marked(&l, text, r.x * s, y, style.color, &marks);
        } else {
            self.paint.text(text, Rect::new(r.x, r.y, r.w, 20.0), style);
        }
        let id = self.id("heading", text);
        let mut node = self.node(Role::Heading, text, r);
        node.set_level(2);
        self.add_node(id, node);
    }

    /// Text over as many lines as it needs.
    pub fn text(&mut self, text: &str) {
        self.any_text(text, None, Role::Label);
    }

    /// Text that a screen reader speaks by itself when it changes, such as
    /// "Saved.". Always call it, also while there is nothing to say. It keeps
    /// its line then, so that nothing below it moves when a text comes. In a
    /// [`Ui::row`] after the button it takes no line of its own.
    pub fn status(&mut self, text: &str) {
        self.any_text(text, None, Role::Label);
        if let Some((_, node)) = self.nodes.last_mut() {
            node.set_live(Live::Polite);
        }
    }

    /// With links in it. `links` is the address of the whole text, or empty
    /// to look for them. Gives the one that was pressed.
    pub(crate) fn any_text(&mut self, text: &str, links: Option<&str>, role: Role) -> Option<Range<usize>> {
        let style = Style::new(self.theme.text_size, self.theme.soft);
        let wide = self.in_row().then(|| self.paint.text_width(text, style).ceil() + 1.0);
        self.begin(Gap::Block, wide);
        let top = self.area.y;
        if self.in_row() {
            // In the middle beside buttons.
            let h = self.paint.text_height(text, self.area.w, style);
            self.take(((self.theme.button_height - h) / 2.0).max(0.0));
        }
        let pressed = self.lines(text, style, role, links);
        if self.in_row() {
            let used = self.area.y - top;
            self.take((self.theme.button_height - used).max(0.0));
        }
        pressed
    }

    fn lines(&mut self, text: &str, style: Style, role: Role, links: Option<&str>) -> Option<Range<usize>> {
        let (a, s) = (self.area, self.paint.scale);
        let l = self.paint.text.layout(text, &style, s, Some(a.w.max(1.0)));
        let r = self.take(l.height() / s);
        let (x, y) = (r.x * s, r.y * s);
        let mut marks = self.paragraph(&l, text, (x, y), r);
        if role == Role::Link {
            // The whole text is one link, so that is the widget.
            let (more, pressed) = self.links(&l, text, (x, y), links.unwrap_or_default());
            marks.extend(more);
            self.paint.marked(&l, text, x, y, style.color, &marks);
            return pressed;
        }
        // Not known by its text, or a change would be a new widget.
        let id = self.id("text", "");
        if let Some(links) = links {
            let mut node = self.node(role, "", r);
            node.set_value(text);
            self.open_node(id, node);
            let (more, pressed) = self.links(&l, text, (x, y), links);
            marks.extend(more);
            self.paint.marked(&l, text, x, y, style.color, &marks);
            self.close_node();
            return pressed;
        }
        self.paint.marked(&l, text, x, y, style.color, &marks);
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
        None
    }

    /// The main button of a screen. True when it was just pressed.
    pub fn primary(&mut self, text: &str) -> bool {
        self.any_button(text, true, self.theme.border, false)
    }

    /// A plain button. True when it was just pressed.
    pub fn button(&mut self, text: &str) -> bool {
        self.any_button(text, false, self.theme.border, false)
    }

    /// A plain button for something that stops or removes. True when it was
    /// just pressed.
    pub fn danger(&mut self, text: &str) -> bool {
        self.any_button(text, false, self.theme.danger, false)
    }

    /// With `opens` it has a sign for a menu.
    pub(crate) fn any_button(&mut self, text: &str, main: bool, line: Color, opens: bool) -> bool {
        if self.lines.is_some() {
            return self.menu_line(text, None);
        }
        let t = self.theme.clone();
        let (icon, only) = self.next.icon.map_or((None, false), |(i, only)| (Some(i), only));
        let style = Style::new(t.text_size, t.text).align(Align::Center);
        let style = style.weight(if t.pixel { 700.0 } else { 500.0 });
        let words = self.paint.text_width(text, style).ceil();
        let after = if opens { SIGN - 2.0 } else { 0.0 };
        let signs = after + if icon.is_some() { SIGN } else { 0.0 };
        let w = match t.pixel {
            _ if only => t.button_height,
            true => words + signs + 42.0,
            false => (words + signs + 30.0).max(72.0),
        };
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
        let (face, color) = match t.pixel {
            true => self.pixel_button(id, r, main, line),
            false => self.soft_button(id, r, main, line, only),
        };
        if let Some(icon) = icon.filter(|_| only) {
            let size = if t.pixel { 20.0 } else { 18.0 };
            self.paint.icon(icon, Rect { y: face.y + (face.h - size) / 2.0, h: size, ..face }, color);
        } else {
            let inner = face.inset(4.0);
            let mut x = inner.x + ((inner.w - words - signs) / 2.0).max(0.0);
            if let Some(icon) = icon {
                self.paint.icon(icon, Rect::new(x, inner.y, 16.0, inner.h), color);
                x += SIGN;
            }
            let (place, align) = match signs > 0.0 {
                true => (Rect { x, w: (inner.right() - x - after).max(0.0), ..inner }, Align::Left),
                false => (inner, Align::Center),
            };
            self.paint.text(text, place, Style { color, ..style }.align(align));
            if opens {
                let sign = Rect::new(x + words + 6.0, inner.y, 16.0, inner.h);
                self.paint.icon(Icon::DOWN, sign, if main { color } else { color.with(t.dim, 0.7) });
            }
        }
        self.ring(id, r);
        let node = self.widget(Role::Button, text, r, USE);
        let keys = node.keyboard_shortcut().unwrap_or_default().to_owned();
        self.add_node(id, node);
        if only {
            self.tip_for(id, r, format!("{text}  {keys}").trim_end().to_owned());
        }
        pressed
    }

    /// Draws a button without its name, and gives the place and colour for that.
    fn pixel_button(&mut self, id: Id, r: Rect, main: bool, line: Color) -> (Rect, Color) {
        let t = self.theme.clone();
        let hover = self.hover == Some(id);
        let press = hover && self.pressed == Some(id) && !self.disabled;
        let (shadow, s) = t.shadow;
        if main && !self.disabled {
            self.paint.fill(Rect::new(r.x + s, r.y + s, r.w, r.h), shadow);
        }
        // Pushed onto its shadow.
        let down = if press { s - 1.0 } else { 0.0 };
        let r = Rect::new(r.x + down, r.y + down, r.w, r.h);
        let color = if main {
            self.paint.fill(r, if hover { t.accent_hover } else { t.accent });
            t.on_accent
        } else {
            self.paint.frame(r, 1.0, if hover { t.accent_hover } else { line });
            match hover {
                true => t.accent_hover,
                false if line == t.border => t.text,
                false => line,
            }
        };
        (r, color)
    }

    /// The same. A `quiet` one is only its icon until the pointer comes.
    fn soft_button(&mut self, id: Id, r: Rect, main: bool, line: Color, quiet: bool) -> (Rect, Color) {
        let t = self.theme.clone();
        let (hover, press) = self.touch(id);
        let danger = line == t.danger;
        // It gets a little smaller under the finger.
        let r = r.inset((press * self.paint.scale).round() / self.paint.scale);
        let color = if main {
            let fill = t.accent.with(t.accent_hover, hover).with(t.accent_pressed, press);
            self.paint.round(r, t.radius, None, fill);
            t.on_accent
        } else {
            let color = if danger { t.danger } else { t.text };
            if quiet {
                let fill = self.behind.with(color, 0.07 * hover + 0.08 * press);
                if fill != self.behind {
                    self.paint.round(r, t.radius, None, fill);
                }
                return (r, if danger { color } else { t.soft.with(t.text, hover) });
            }
            // In the dark it is a little lighter than what is behind it.
            let rest = if t.is_dark() { self.behind.with(t.text, 0.06) } else { t.card };
            let fill = rest.with(color, 0.05 * hover + 0.08 * press);
            self.paint.round(r, t.radius, None, fill);
            let hair = self.paint.hair();
            let edge = if danger {
                t.border.with(t.danger, 0.35 + 0.4 * hover)
            } else {
                t.border.with(t.text, 0.3 * hover)
            };
            self.paint.round(r, t.radius, Some(hair), edge);
            color
        };
        (r, color)
    }

    /// What a switch and an open row share. `right` is the width of what
    /// comes at the end of the row. Gives the place for that.
    fn setting(&mut self, id: Id, name: &str, note: Option<&str>, right: f32) -> (Rect, Rect) {
        let t = self.theme.clone();
        let more = if t.pixel || note.is_none() { 0.0 } else { 14.0 };
        let r = self.take(t.row_height + more);
        self.focusable(id, r, Kind::Other);
        self.spot(id, r, Some(id), Pointer::Hand);
        let (inner, line) = match t.pixel {
            true => (Rect { h: r.h - 1.0, ..r }, 0.0),
            false => {
                self.row_back(id, r);
                (Rect::new(r.x + 14.0, r.y, (r.w - 28.0).max(1.0), r.h), 1.0)
            }
        };
        let color = if t.pixel && self.hover == Some(id) { t.accent } else { t.text };
        let full = inner;
        let mut inner = inner;
        if let Some((icon, _)) = self.now.icon {
            let color = if color == t.text { t.soft } else { color };
            // Not under the line of the focus.
            let free = if t.pixel { 4.0 } else { 0.0 };
            self.paint.icon(icon, Rect::new(inner.x + free, r.y, 18.0, inner.h), color);
            (inner.x, inner.w) = (inner.x + 30.0 + free, (inner.w - 30.0 - free).max(1.0));
        }
        let w = inner.w - right - 14.0;
        let style = Style::new(t.text_size, color);
        if let Some(note) = note {
            let half = (r.h - 14.0) / 2.0;
            self.paint.text(name, Rect::new(inner.x, r.y + 7.0 + line, w, half), style);
            let small = Style::new(t.small_size, t.dim);
            self.paint.text(note, Rect::new(inner.x, r.y + 7.0 + half - line, w, half), small);
        } else {
            self.paint.text(name, Rect { w, ..inner }, style);
        }
        if t.pixel {
            self.paint.fill(Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), t.line);
            self.ring(id, r.inset(3.0));
        } else {
            self.ring(id, r.inset(8.0));
        }
        (r, full)
    }

    /// The box of a row. It is drawn as if it is the last one. The next row
    /// makes the corners of this one straight.
    fn row_back(&mut self, id: Id, r: Rect) {
        let t = self.theme.clone();
        let (hover, press) = self.touch(id);
        let fill = t.card.with(t.text, 0.035 * hover + 0.05 * press);
        let (hair, radius) = (self.paint.hair(), t.large_radius);
        let clip = self.clip;
        let above = self.row.filter(|(a, _)| a.x == r.x && a.w == r.w);
        let all = match above {
            // Its round top is out of view.
            Some(_) => Rect { y: r.y - 3.0 * radius, h: r.h + 3.0 * radius, ..r },
            None => r,
        };
        if let Some((a, color)) = above {
            self.paint.some_corners(a.inset(hair), radius - hair, color, false);
            for x in [a.x, a.right() - hair] {
                self.paint.fill(Rect::new(x, a.bottom() - radius, hair, radius), t.line);
            }
            self.paint.fill(Rect::new(a.x + hair, a.bottom() - hair, a.w - 2.0 * hair, hair), color);
        }
        self.paint.set_clip(clip.intersect(r));
        self.paint.round(all, radius, None, fill);
        self.paint.round(all, radius, Some(hair), t.line);
        if above.is_some() {
            self.paint.fill(Rect { h: hair, ..r }, t.line);
        }
        self.paint.set_clip(clip);
        self.row = Some((r, fill));
    }

    /// A switch that changes `on` itself. True when it was just changed.
    /// In a menu it is a line with a tick.
    pub fn switch(&mut self, name: &str, on: &mut bool) -> bool {
        if self.lines.is_some() {
            return self.checkbox(name, on);
        }
        self.begin(Gap::Row, None);
        let note = self.now.note.take();
        let t = self.theme.clone();
        let id = self.id("switch", name);
        let changed = self.activated(id);
        *on ^= changed;
        let (r, inner) = self.setting(id, name, note.as_deref(), 44.0);
        if t.pixel {
            let color = if *on { t.accent } else { t.off };
            let s = Rect::new(r.right() - 44.0, r.y + ((r.h - 25.0) / 2.0).round(), 44.0, 24.0);
            self.paint.frame(s, 2.0, color);
            let x = if *on { s.right() - 19.0 } else { s.x + 5.0 };
            self.paint.fill(Rect::new(x, s.y + 5.0, 14.0, 14.0), color);
        } else {
            self.soft_switch(id, inner, *on);
        }

        let mut node = self.widget(Role::Switch, name, r, USE);
        node.set_toggled(if *on { Toggled::True } else { Toggled::False });
        if let Some(note) = note {
            node.set_description(note);
        }
        self.add_node(id, node);
        changed
    }

    fn soft_switch(&mut self, id: Id, inner: Rect, on: bool) {
        let t = self.theme.clone();
        let (hover, press) = self.touch(id);
        let v = self.glide(id, Part::On, if on { 1.0 } else { 0.0 }, 140);
        let r = Rect::new(inner.right() - 38.0, inner.y + ((inner.h - 22.0) / 2.0).round(), 38.0, 22.0);
        let off = t.off.with(t.text, 0.15 * hover);
        let track = off.with(t.accent.with(t.accent_hover, hover), v);
        self.paint.round(r, 11.0, None, track);
        // Held or on its way, the knob gets longer, as something soft does.
        let way = 1.0 - (2.0 * v - 1.0).powi(2);
        let w = 16.0 + (4.0 * way).max(3.0 * press);
        let x = r.x + 3.0 + (r.w - 6.0 - w) * v;
        let knob = if t.is_dark() { t.back } else { t.card };
        self.paint.round(Rect::new(x, r.y + 3.0, w, 16.0), 8.0, None, knob.with(t.on_accent, v));
    }

    /// A row that opens something, with what is chosen now. True when it was
    /// just pressed.
    pub fn open_row(&mut self, name: &str, value: &str) -> bool {
        self.value_row(name, value, false).2
    }

    /// An open row, or with `down` one that opens a list. Gives also the
    /// place of its value.
    pub(crate) fn value_row(&mut self, name: &str, value: &str, down: bool) -> (Id, Rect, bool) {
        self.begin(Gap::Row, None);
        let note = self.now.note.take();
        let t = self.theme.clone();
        let id = self.id(if down { "dropdown row" } else { "open row" }, name);
        let pressed = self.activated(id);
        let color = if t.pixel { t.accent } else { t.dim };
        let style = Style::new(t.text_size, color).align(Align::Right);
        let w = (self.paint.text_width(value, style) + 1.0).min(self.area.w / 2.0);
        let sign = if t.pixel { 26.0 } else { 18.0 };
        let (r, inner) = self.setting(id, name, note.as_deref(), w + sign);
        self.paint.text(value, Rect { x: inner.right() - sign - w, w, ..inner }, style);
        let color = if t.pixel && self.hover == Some(id) { t.accent } else { t.dim };
        let y = inner.y + inner.h / 2.0;
        if down {
            let end = if t.pixel { 15.0 } else { 14.0 };
            self.paint.icon(Icon::DOWN, Rect::new(inner.right() - end, inner.y, 16.0, inner.h), color);
        } else {
            let (x, size, wide) =
                if t.pixel { (r.right() - 7.0, 4.0, 1.8) } else { (inner.right() - 5.0, 4.0, 1.5) };
            self.paint.line(&[(x, y - size), (x + size, y), (x, y + size)], wide, color);
        }

        let mut node = self.widget(if down { Role::ComboBox } else { Role::Button }, name, r, USE);
        match (down, note) {
            (true, note) => {
                node.set_value(value);
                note.into_iter().for_each(|n| node.set_description(n));
            }
            (false, Some(note)) => node.set_description(format!("{value}. {note}")),
            (false, None) => node.set_description(value),
        }
        self.add_node(id, node);
        // Where a button of the usual height would be.
        let h = t.button_height.min(r.h - 8.0);
        let w = w + sign + 12.0;
        let place = Rect::new(inner.right() - w + 8.0, r.y + ((r.h - h) / 2.0).round(), w, h);
        (id, place, pressed)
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
        self.shortcut_focus(id);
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
        // In a side it is a menu of the window, without a box.
        let (plain, boxed) = (self.in_side, !self.in_side && !t.pixel);
        let behind = self.behind;
        if boxed {
            self.behind = t.card;
            self.paint.round(view, t.large_radius, None, t.card);
        }
        let hair = self.paint.hair();
        // In a side there is room for the scroll bar beside the lines.
        let room = if plain { self.theme.padding / 2.0 - 1.0 } else { 0.0 };
        let clip = self.clip;
        if plain {
            self.set_clip(Rect { w: clip.w + room, ..clip });
        }
        let outside = self.begin_region(id, Rect { w: view.w + room, ..view }, FADE);
        self.open_node(id, node);
        // Only what is in view, so a long list costs the same as a short one.
        let y = self.scroll_of(id).min((content - h).max(0.0));
        let first = (y / line) as usize;
        let end = (((y + h) / line).ceil() as usize).min(len);
        let hidden = chosen.filter(|c| *c < len && !(first..end).contains(c));
        let lines: Vec<_> = (first..end).chain(hidden).map(|i| (i, item(i))).collect();
        // With a picture in one line, all texts begin at the same place.
        let picture = match lines.iter().any(|l| l.1.image.is_some()) {
            true => line - if t.pixel { 12.0 } else { 8.0 },
            false if lines.iter().any(|l| l.1.icon.is_some()) => 18.0,
            false => 0.0,
        };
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
            if t.pixel {
                if on || self.hover == Some(row) {
                    self.paint.fill(r, t.tint);
                }
                if i > 0 {
                    self.paint.fill(Rect { h: 1.0, ..r }, t.line);
                }
                if on {
                    self.paint.fill(Rect { w: 3.0, ..r }, t.accent);
                }
            } else {
                self.soft_line(row, r, on, plain);
                if boxed && i > 0 {
                    self.paint.fill(Rect { h: hair, ..r }, t.line);
                }
                // The keys are for this line.
                if on && self.shows_focus(id) {
                    let radius = if plain { t.radius } else { t.small_radius };
                    let inset = if plain { 0.0 } else { 3.0 };
                    self.paint.round(r.inset(inset), radius, Some(2.0), t.focus);
                }
            }
            let mut inner = Rect::new(r.x + 14.0, r.y, (r.w - 32.0).max(0.0), r.h);
            if picture > 0.0 {
                if let Some(icon) = item.icon {
                    let color = if on { t.accent } else { t.soft };
                    self.paint.icon(
                        icon,
                        Rect::new(inner.x + (picture - 18.0) / 2.0, r.y, 18.0, line),
                        color,
                    );
                } else if let Some(image) = item.image {
                    let place = Rect::new(inner.x, r.y + (line - picture + 1.0) / 2.0, picture, picture);
                    let place = image.fit(place);
                    self.paint.image(image, place);
                    if !t.pixel && image.is_photo() {
                        let (hover, press) = self.touch(row);
                        let color = self.behind.with(t.text, 0.035 * hover + 0.05 * press);
                        let chosen = self.glide(row, Part::On, if on { 1.0 } else { 0.0 }, 100);
                        self.paint.corners(place, t.small_radius, color.with(t.tint, chosen));
                    }
                }
                inner.x += picture + 12.0;
                inner.w = (inner.w - picture - 12.0).max(0.0);
            }
            let small = Style::new(t.small_size, t.dim).align(Align::Right).tabular();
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
        if boxed && content < h {
            self.paint.fill(Rect::new(view.x, view.y + content, view.w, hair), t.line);
        }
        self.end_region(outside, content);
        self.close_node();
        self.set_clip(clip);
        self.behind = behind;
        if boxed {
            self.paint.corners(view, t.large_radius, behind);
            self.paint.round(view, t.large_radius, Some(hair), t.line);
        }
        if t.pixel {
            self.paint.frame(view, 1.0, t.line);
        }
        if t.pixel || chosen.is_none() {
            self.ring(id, view);
        }
        *chosen != before
    }

    /// The colour of a line in a list, and the sign of the chosen one.
    fn soft_line(&mut self, id: Id, r: Rect, on: bool, plain: bool) {
        let t = self.theme.clone();
        let (hover, press) = self.touch(id);
        let v = self.glide(id, Part::On, if on { 1.0 } else { 0.0 }, 100);
        let fill = self.behind.with(t.text, 0.035 * hover + 0.05 * press).with(t.tint, v);
        if fill != self.behind {
            self.paint.round(r, if plain { t.radius } else { 0.0 }, None, fill);
        }
        let h = 16.0 * v;
        if h > 0.5 {
            let bar = Rect::new(r.x + 5.0, r.y + (r.h - h) / 2.0, 3.0, h);
            self.paint.round(bar, 1.5, None, t.accent);
        }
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
        if image.is_photo() {
            self.paint.corners(r, self.theme.radius, self.behind);
        }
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

    /// A bar that shows how far something is, with its name and the percent
    /// above it. `value` goes from 0 to 1.
    pub fn progress(&mut self, name: &str, value: f32) {
        let t = self.theme.clone();
        let value = value.clamp(0.0, 1.0);
        let bar = if t.pixel { 12.0 } else { 6.0 };
        let id = NodeId(hash(("progress", name, self.scope)));
        let shown = self.glide(id, Part::X, value, 220);
        self.progress_with(name, value, 26.0 + bar, |p, r| {
            let words = Rect { h: 20.0, ..r };
            let number = Style::new(t.small_size, t.dim).align(Align::Right).tabular();
            p.text(&format!("{}%", (value * 100.0).round()), words, number);
            p.text(name, Rect { w: r.w - 50.0, ..words }, Style::new(t.text_size, t.text));
            let r = Rect::new(r.x, r.y + 26.0, r.w, bar);
            let radius = t.radius.min(bar / 2.0);
            p.round(r, radius, None, t.empty);
            // Never shorter than its round ends.
            let w = if shown > 0.0 { (r.w * shown).max(2.0 * radius) } else { 0.0 };
            p.round(Rect { w, ..r }, radius, None, t.accent);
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
