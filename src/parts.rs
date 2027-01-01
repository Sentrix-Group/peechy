//! Parts of a page: tabs in it, one that folds, and a sign for waiting.

use crate::layout::Gap;
use crate::motion::Part;
use crate::ui::{Kind, Pointer};
use crate::{Align, Event, Icon, Rect, Style, Ui, test::Key};
use accesskit::{Action, NodeId, Role};
use std::time::Duration;

/// A spinner goes round in so many steps of this length. It takes little: ten
/// pictures in a second, and none when it is out of view.
const DOTS: u32 = 8;
const STEP: Duration = Duration::from_millis(100);

impl Ui {
    /// Tabs in the page. Show what belongs to `chosen` below them. Tab comes
    /// to the chosen one, and arrows go to the others. Changes `chosen` itself,
    /// and is true when it was just changed. For the parts of the whole window
    /// there is [`Ui::title_tabs`].
    ///
    /// ```no_run
    /// # let mut part = 0;
    /// # peechy::run("Tree", move |ui| {
    /// ui.tabs("Tree", &mut part, &["Fruit", "Water"]);
    /// match part {
    ///     0 => ui.text("Ripe in two days."),
    ///     _ => ui.text("Dry since Monday."),
    /// }
    /// # }).unwrap();
    /// ```
    pub fn tabs(&mut self, name: &str, chosen: &mut usize, tabs: &[impl AsRef<str>]) -> bool {
        self.begin(Gap::Block, None);
        let t = self.theme.clone();
        let before = *chosen;
        let list = self.id("tabs", name);
        self.shortcut_focus(list);
        self.tab_keys(list, chosen, tabs.len());
        let weight = if t.pixel { 700.0 } else { 500.0 };
        let style = Style::new(t.text_size, t.dim).weight(weight).align(Align::Center);
        let (pad, h) = if t.pixel { (14.0, 42.0) } else { (12.0, 36.0) };
        let r = self.take(h);
        // The name of the first stands on the line of the other widgets.
        let out = if t.pixel { 0.0 } else { pad - 2.0 };
        let widths: Vec<f32> =
            tabs.iter().map(|m| self.paint.text_width(m.as_ref(), style).ceil() + 2.0 * pad).collect();
        let left = |i: usize| widths[..i.min(widths.len())].iter().sum::<f32>();
        // When they do not fit, the chosen one is in view.
        let (start, end) = (left(*chosen), left(*chosen + 1));
        let over = (left(widths.len()) - r.w - out).max(0.0);
        let shift = out + (end - r.w + 24.0).min(start).clamp(0.0, over);

        self.focusable(list, r, Kind::Other);
        let node = self.widget(Role::TabList, name, r, &[Action::Focus]);
        self.open_node(list, node);
        let clip = self.clip;
        let room = Rect { x: r.x - out, w: r.w + out, ..r };
        self.set_clip(clip.intersect(room));
        let hair = self.paint.hair();
        self.paint.fill(Rect::new(r.x, r.bottom() - hair, r.w, hair), t.line);
        for (i, (name, w)) in tabs.iter().zip(&widths).enumerate() {
            let name = name.as_ref();
            let tab = Rect::new(r.x + left(i) - shift, r.y, *w, h);
            let id = self.id("tab", name);
            self.spot(id, tab, Some(list), Pointer::Hand);
            if self.activated(id) {
                *chosen = i;
            }
            let on = *chosen == i;
            let face = Rect { h: h - 6.0, ..tab };
            let color = if t.pixel {
                if on || self.hover == Some(id) { t.text } else { t.dim }
            } else {
                let (hover, press) = self.touch(id);
                if !on {
                    self.paint.wash(face, t.radius, t.text, 0.045 * hover + 0.05 * press);
                }
                if on { t.text } else { t.dim.with(t.text, hover) }
            };
            self.paint.text(name, face, Style { color, ..style });
            if on && self.shows_focus(list) {
                self.paint.round(face.inset(1.0), t.radius, Some(2.0), t.focus);
            }
            let mut node = self.widget(Role::Tab, name, tab.intersect(room), &[Action::Click]);
            node.set_selected(on);
            node.set_position_in_set(i + 1);
            node.set_size_of_set(tabs.len());
            self.add_node(id, node);
            if on {
                self.edit_node(|n| n.set_active_descendant(id));
            }
        }
        if *chosen < widths.len() {
            // One line that slides to the chosen tab.
            let x = self.glide(list, Part::X, left(*chosen) - shift, 160);
            let w = self.glide(list, Part::Width, widths[*chosen], 160);
            let (side, high) = if t.pixel { (0.0, 3.0) } else { (pad - 2.0, 2.5) };
            let bar = Rect::new(r.x + x + side, r.bottom() - high, w - 2.0 * side, high);
            self.paint.round(bar, if t.pixel { 0.0 } else { 1.25 }, None, t.accent);
        }
        self.set_clip(clip);
        self.close_node();
        *chosen != before
    }

    /// Left, Right, Home and End go through tabs.
    pub(crate) fn tab_keys(&mut self, list: NodeId, chosen: &mut usize, n: usize) {
        if self.takes_keys(list)
            && let Some(Event::Key { key, .. }) = self.event
        {
            let last = n.saturating_sub(1);
            let new = match key {
                Key::Left => chosen.saturating_sub(1),
                Key::Right => (*chosen + 1).min(last),
                Key::Home => 0,
                Key::End => last,
                _ => return,
            };
            (*chosen, self.event) = (new, None);
        }
    }

    /// A part of the page that folds away below its name. Changes `open`
    /// itself, and is true when it was just changed.
    ///
    /// ```no_run
    /// # let (mut more, mut port) = (false, 8080);
    /// # peechy::run("Server", move |ui| {
    /// ui.fold("More settings", &mut more, |ui| {
    ///     ui.number("Port", &mut port, 1024..=65535);
    /// });
    /// # }).unwrap();
    /// ```
    pub fn fold(&mut self, name: &str, open: &mut bool, body: impl FnOnce(&mut Ui)) -> bool {
        self.begin(Gap::Block, None);
        let t = self.theme.clone();
        let id = self.id("fold", name);
        let changed = self.activated(id);
        *open ^= changed;
        let weight = if t.pixel { 700.0 } else { 600.0 };
        let style = Style::new(t.text_size, t.text).weight(weight);
        let row = self.take(if t.pixel { 40.0 } else { 32.0 });
        let w = (self.paint.text_width(name, style).ceil() + 34.0).min(row.w);
        // Its sign stands on the line of the other widgets.
        let r = Rect { w, ..row };
        self.focusable(id, r, Kind::Other);
        self.spot(id, r, Some(id), Pointer::Hand);
        let mut color = t.text;
        if t.pixel {
            color = if self.hover == Some(id) { t.accent } else { t.text };
        } else {
            let (hover, press) = self.touch(id);
            let face = Rect::new(r.x - 6.0, r.y, r.w + 6.0, r.h);
            self.paint.wash(face, t.radius, t.text, 0.045 * hover + 0.05 * press);
        }
        let icon = if *open { Icon::DOWN } else { Icon::RIGHT };
        self.paint.icon(icon, Rect::new(r.x - 1.0, r.y, 16.0, r.h), if t.pixel { t.accent } else { t.dim });
        self.paint.text(name, Rect::new(r.x + 23.0, r.y, r.w - 23.0, r.h), Style { color, ..style });
        if self.shows_focus(id) {
            let face = Rect::new(r.x - 6.0, r.y, r.w + 6.0, r.h);
            self.paint.round(face, t.radius, Some(2.0), t.focus);
        }
        let mut node = self.widget(Role::Button, name, r, &[Action::Click, Action::Focus]);
        node.set_expanded(*open);
        self.add_node(id, node);
        if *open {
            // What is in it belongs to its name.
            self.prev = if self.flow.is_none() { Gap::Heading } else { self.prev };
            body(self);
        }
        changed
    }

    /// A sign that something is going on and nobody knows for how long, with
    /// a text beside it. When it is known there is [`Ui::progress`]. It does
    /// not move when the system asks for less motion.
    pub fn spinner(&mut self, text: &str) {
        let t = self.theme.clone();
        let style = Style::new(t.text_size, t.soft);
        let wide = self.paint.text_width(text, style).ceil() + 27.0;
        let wide = self.in_row().then_some(wide);
        self.begin(Gap::Block, wide);
        let r = self.take(if self.in_row() { t.button_height } else { 24.0 });
        let seen = self.paint.on && r.intersect(self.clip).h > 0.0;
        let moves = !self.still;
        if seen && moves {
            // On the clock, so that two of them go together.
            let part = self.time.as_millis() as u64 % STEP.as_millis() as u64;
            self.redraw_after(STEP - Duration::from_millis(part));
        }
        let step = (self.time.as_millis() / STEP.as_millis()) as u32 % DOTS;
        let (x, y) = (r.x + 8.0, r.y + r.h / 2.0);
        for i in 0..DOTS {
            let (sin, cos) = (i as f32 / DOTS as f32 * std::f32::consts::TAU).sin_cos();
            // The newest one is strong, and the others fade behind it.
            let age = (step + DOTS - i) % DOTS;
            let strength = if moves { 1.0 - age as f32 * 0.12 } else { 0.7 };
            let size = if t.pixel { 3.0 } else { 3.2 };
            let dot = Rect::new(x + sin * 6.4 - size / 2.0, y - cos * 6.4 - size / 2.0, size, size);
            self.paint.dot(dot, self.behind.with(t.accent, strength));
        }
        self.paint.text(text, Rect { x: r.x + 26.0, w: (r.w - 26.0).max(0.0), ..r }, style);
        let id = self.id("spinner", text);
        let mut node = self.node(Role::ProgressIndicator, text, r);
        node.set_busy();
        self.add_node(id, node);
    }
}
