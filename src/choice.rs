//! One of several, or some of several: boxes to tick, a group of round ones,
//! and a dropdown.

use crate::layout::Gap;
use crate::menu::Place;
use crate::motion::Part;
use crate::ui::{Id, Kind, Pointer};
use crate::{Event, Icon, Rect, Style, Ui, test::Key};
use accesskit::{Action, HasPopup, Role, Toggled};

const USE: &[Action] = &[Action::Click, Action::Focus];

impl Ui {
    /// A box to tick, which changes `on` itself. True when it was just
    /// changed. For a choice that is saved later; for something that works at
    /// once there is [`Ui::switch`]. In a menu it is a line with a tick.
    pub fn checkbox(&mut self, name: &str, on: &mut bool) -> bool {
        if self.lines.is_some() {
            let changed = self.menu_line(name, Some(*on));
            *on ^= changed;
            return changed;
        }
        let wide = self.in_row().then(|| self.mark_width(name));
        self.begin(Gap::Check, wide);
        let note = self.now.note.take();
        let id = self.id("checkbox", name);
        let changed = self.activated(id);
        *on ^= changed;
        let r = self.mark(id, name, note.as_deref(), *on, false);
        self.focusable(id, r, Kind::Other);
        self.spot(id, r, Some(id), Pointer::Hand);
        let mut node = self.widget(Role::CheckBox, name, r, USE);
        node.set_toggled(if *on { Toggled::True } else { Toggled::False });
        if let Some(note) = note {
            node.set_description(note);
        }
        self.add_node(id, node);
        changed
    }

    /// One of a few that are all in view. Arrows go through them. Changes
    /// `chosen` itself, and is true when it was just changed.
    ///
    /// ```no_run
    /// # let mut size = 0;
    /// # peechy::run("Radio", move |ui| {
    /// ui.radio("Paper", &mut size, &["A4", "A5", "Letter"]);
    /// # }).unwrap();
    /// ```
    pub fn radio(&mut self, name: &str, chosen: &mut usize, options: &[impl AsRef<str>]) -> bool {
        self.begin(Gap::Block, None);
        let (before, n, top) = (*chosen, options.len(), self.area);
        self.field_label(name);
        let group = self.id("radio", name);
        let node = self.node(Role::RadioGroup, name, top);
        self.open_node(group, node);
        let ids: Vec<Id> = options.iter().map(|o| self.id("option", o.as_ref())).collect();
        // Tab goes to the chosen one, and arrows to the others.
        let stop = ids.get(*chosen).or(ids.first()).copied();
        self.shortcut_focus(stop.unwrap_or(group));
        if let Some(stop) = stop.filter(|s| self.takes_keys(*s))
            && let Some(Event::Key { key, mods, .. }) = self.event
            && !mods.command
        {
            let at = ids.iter().position(|i| *i == stop).unwrap_or(0);
            let new = match key {
                Key::Up | Key::Left => Some((at + n - 1) % n),
                Key::Down | Key::Right => Some((at + 1) % n),
                _ => None,
            };
            if let Some(new) = new {
                (*chosen, self.event) = (new, None);
            }
        }
        if let Some(i) = (0..n).find(|i| self.activated(ids[*i])) {
            *chosen = i;
        }
        if *chosen != before {
            self.focus = ids.get(*chosen).copied();
        }
        let stop = ids.get(*chosen).or(ids.first()).copied();
        for (i, o) in options.iter().enumerate() {
            let (o, id, on) = (o.as_ref(), ids[i], i == *chosen);
            let r = self.mark(id, o, None, on, true);
            if Some(id) == stop {
                self.focusable(id, r, Kind::Other);
            }
            self.spot(id, r, stop, Pointer::Hand);
            let mut node = self.widget(Role::RadioButton, o, r, USE);
            node.set_toggled(if on { Toggled::True } else { Toggled::False });
            node.set_position_in_set(i + 1);
            node.set_size_of_set(n);
            self.add_node(id, node);
        }
        let all = Rect { h: self.area.y - top.y, ..top };
        self.edit_node(|n| n.set_bounds(crate::ui::bounds(all)));
        self.close_node();
        *chosen != before
    }

    fn mark_size(&self) -> f32 {
        if self.theme.pixel { 20.0 } else { 18.0 }
    }

    fn mark_width(&mut self, name: &str) -> f32 {
        let style = Style::new(self.theme.text_size, self.theme.text);
        self.paint.text_width(name, style).ceil() + self.mark_size() + 10.0
    }

    /// A box or a circle with its name.
    fn mark(&mut self, id: Id, name: &str, note: Option<&str>, on: bool, circle: bool) -> Rect {
        let t = self.theme.clone();
        let line = if t.pixel { 36.0 } else { 30.0 };
        let small = Style::new(t.small_size, t.dim);
        let mut w = self.mark_width(name);
        let size = self.mark_size();
        let mut r = self.take(line);
        let words = Rect { x: r.x + size + 10.0, w: (r.w - size - 10.0).max(0.0), ..r };
        if let Some(note) = note {
            w = w.max(self.paint.text_width(note, small).ceil() + size + 10.0);
            let more = self.take(18.0);
            self.paint.text(note, Rect { x: words.x, w: words.w, y: more.y - 4.0, ..more }, small);
            r.h += more.h;
        }
        r.w = r.w.min(w);
        let hover = self.hover == Some(id);
        let color = if t.pixel && hover { t.accent } else { t.text };
        self.paint.text(name, words, Style::new(t.text_size, color));

        let b = Rect::new(r.x, r.y + (line - size) / 2.0, size, size);
        if t.pixel {
            self.paint.frame(b, 2.0, if on { t.accent } else { t.off });
            match circle {
                true if on => self.paint.fill(b.inset(5.0), t.accent),
                false if on => self.paint.icon(Icon::CHECK, b.inset(3.0), t.accent),
                _ => {}
            }
        } else {
            let (hover, press) = self.touch(id);
            let v = self.glide(id, Part::On, if on { 1.0 } else { 0.0 }, 120);
            let radius = if circle { size / 2.0 } else { t.small_radius };
            let rest = if t.is_dark() { self.behind.with(t.text, 0.06) } else { t.card };
            let rest = rest.with(t.text, 0.05 * hover + 0.08 * press);
            let accent = t.accent.with(t.accent_hover, hover).with(t.accent_pressed, press);
            let fill = rest.with(accent, v);
            self.paint.round(b, radius, None, fill);
            let hair = self.paint.hair();
            let edge = t.border.with(t.text, 0.3 * hover).with(accent, v);
            self.paint.round(b, radius, Some(hair), edge);
            if v > 0.0 {
                let sign = fill.with(t.on_accent, v);
                if circle {
                    let dot = 8.0 * v;
                    self.paint.round(b.inset((size - dot) / 2.0), dot / 2.0, None, sign);
                } else {
                    self.paint.icon(Icon::CHECK, b.inset(2.0), sign);
                }
            }
        }
        if self.shows_focus(id) {
            let around = if t.pixel { r.inset(2.0) } else { Rect { w: r.w + 5.0, ..r } };
            let around = Rect { x: around.x - 5.0, w: around.w + 5.0, ..around };
            self.paint.round(around, t.radius, Some(2.0), t.focus);
        }
        r
    }

    /// One of many, which open below it. Besides the pointer there are the
    /// arrows, Enter and Escape, and letters jump to what begins with them.
    /// Changes `chosen` itself, and is true when it was just changed.
    ///
    /// ```no_run
    /// # let mut city = 0;
    /// # peechy::run("Dropdown", move |ui| {
    /// ui.dropdown("City", &mut city, &["Bandung", "Medan", "Solo"]);
    /// # }).unwrap();
    /// ```
    pub fn dropdown(&mut self, name: &str, chosen: &mut usize, options: &[impl AsRef<str>]) -> bool {
        self.begin(Gap::Block, None);
        let hint = self.now.hint.take().unwrap_or_default();
        let t = self.theme.clone();
        self.field_label(name);
        let id = self.id("dropdown", name);
        let r = self.take(t.button_height);
        self.focusable(id, r, Kind::Other);
        self.spot(id, r, Some(id), Pointer::Hand);
        let pressed = self.activated(id);
        let open = self.menu_of(id);
        self.field_box(id, r, open);
        let pad = if t.pixel { 14.0 } else { 11.0 };
        let inner = Rect::new(r.x + pad, r.y, (r.w - 2.0 * pad).max(1.0), r.h);
        let value = options.get(*chosen).map(AsRef::as_ref);
        let color = if value.is_some() { t.text } else { t.dim };
        let words = Rect { w: (inner.w - 24.0).max(0.0), ..inner };
        self.paint.text(value.unwrap_or(&hint), words, Style::new(t.text_size, color));
        self.paint.icon(Icon::DOWN, Rect::new(inner.right() - 15.0, r.y, 16.0, r.h), t.dim);
        self.field_ring(id, r);

        let mut node = self.widget(Role::ComboBox, name, r, USE);
        node.set_value(value.unwrap_or_default());
        node.set_has_popup(HasPopup::Listbox);
        node.set_expanded(open);
        self.add_node(id, node);
        self.choose(id, name, Place::Below(r, false), pressed, chosen, options)
    }

    /// The same as [`Ui::dropdown`], as a row of a group between switches and
    /// open rows.
    pub fn dropdown_row(&mut self, name: &str, chosen: &mut usize, options: &[impl AsRef<str>]) -> bool {
        let value = options.get(*chosen).map_or("", AsRef::as_ref);
        let (id, place, pressed) = self.value_row(name, value, true);
        let open = self.menu_of(id);
        if let Some((_, node)) = self.nodes.last_mut() {
            node.set_has_popup(HasPopup::Listbox);
            node.set_expanded(open);
        }
        self.choose(id, name, Place::Below(place, true), pressed, chosen, options)
    }

    fn choose(
        &mut self,
        id: Id,
        name: &str,
        place: Place,
        pressed: bool,
        chosen: &mut usize,
        options: &[impl AsRef<str>],
    ) -> bool {
        let new = self.run_list(id, name, place, pressed, options, *chosen);
        new.is_some_and(|new| std::mem::replace(chosen, new) != new)
    }
}
