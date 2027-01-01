//! A short message at the bottom that goes away by itself.

use crate::layout::hash;
use crate::motion::Part;
use crate::ui::{Id, Kind, Pointer};
use crate::{Align, Rect, Style, Ui};
use accesskit::{Action, Live, NodeId, Role};
use std::time::Duration;

/// How long it stays, and longer when there is something to press.
const STAY: Duration = Duration::from_secs(4);
const STAY_BUTTON: Duration = Duration::from_secs(8);
/// After the pointer or the focus left it.
const AFTER: Duration = Duration::from_secs(2);

pub(crate) struct Toast {
    pub id: Id,
    text: String,
    button: Option<String>,
    until: Duration,
    place: Rect,
}

impl Ui {
    /// Shows a short message at the bottom of the window for four seconds.
    /// Call it once, when something happened. A screen reader speaks it. A new
    /// one takes the place of the old one. When the widget with the focus is
    /// there, it goes above that.
    ///
    /// ```no_run
    /// # peechy::run("Notes", |ui| {
    /// if ui.primary("Save") {
    ///     ui.toast("Saved.");
    /// }
    /// # }).unwrap();
    /// ```
    pub fn toast(&mut self, text: &str) {
        self.new_toast(text, None);
    }

    /// The same with a button in it, for eight seconds. It stays while the
    /// pointer or the focus is on it. [`Ui::toast_pressed`] tells when the
    /// button was pressed.
    ///
    /// ```no_run
    /// # let (mut names, mut old) = (vec!["Ana"], None);
    /// # peechy::run("Names", move |ui| {
    /// if ui.button("Remove") {
    ///     old = names.pop();
    ///     ui.toast_with("Removed.", "Undo");
    /// }
    /// if ui.toast_pressed("Undo") {
    ///     names.extend(old.take());
    /// }
    /// # }).unwrap();
    /// ```
    pub fn toast_with(&mut self, text: &str, button: &str) {
        self.new_toast(text, Some(button.to_owned()));
    }

    fn new_toast(&mut self, text: &str, button: Option<String>) {
        self.toasts += 1;
        let stay = if button.is_some() { STAY_BUTTON } else { STAY };
        self.toast = Some(Toast {
            // A new one each time, so that a screen reader speaks it again.
            id: NodeId(hash(("toast", self.toasts)).max(2)),
            text: text.to_owned(),
            button,
            until: self.time + stay,
            place: Rect::default(),
        });
    }

    /// The button with this name in a toast was just pressed.
    pub fn toast_pressed(&mut self, button: &str) -> bool {
        self.toast_hit.take_if(|b| b == button).is_some()
    }

    /// At the bottom, or above the widget with the focus when it would cover
    /// that, or else at the top.
    fn toast_place(&self, toast: &Toast, button: Id, w: f32, h: f32) -> Rect {
        let window = self.window();
        let at = |y: f32| Rect::new(((window.w - w) / 2.0).round(), y.round(), w, h);
        let low = window.h - h - 20.0;
        // It stays where it is while somebody is at it.
        let used = self.pointing && self.pointer.is_some_and(|p| toast.place.contains(p));
        if toast.place.h > 0.0 && (used || self.focus == Some(button)) {
            return at(toast.place.y.min(low));
        }
        let top = self.title.map_or(0.0, |r| r.bottom()) + 12.0;
        let focus = self.order.iter().find(|o| Some(o.id) == self.focus).map(|o| o.rect);
        // In a field that fills the window only its cursor can stay free.
        for r in [focus, self.ime].into_iter().flatten().map(|r| r.inset(-8.0)) {
            let free = |y: &f32| {
                let over = at(*y).intersect(r);
                *y >= top && (over.w <= 0.0 || over.h <= 0.0)
            };
            if let Some(y) = [low, r.y - h, top].into_iter().find(free) {
                return at(y);
            }
        }
        at(low)
    }

    /// Over the screen and its dialogs, and below a menu.
    pub(crate) fn draw_toast(&mut self) {
        let Some(mut toast) = self.toast.take() else { return };
        let button = NodeId(toast.id.0 ^ (1 << 58));
        let held = self.focus == Some(button) || self.pointer.is_some_and(|p| toast.place.contains(p));
        if held {
            toast.until = toast.until.max(self.time + AFTER);
        }
        if toast.until <= self.time {
            return;
        }
        self.redraw_after(toast.until - self.time);

        let t = self.theme.clone();
        let (window, s) = (self.window(), self.paint.scale);
        let style = Style::new(t.text_size, t.text);
        let bold = Style::new(t.text_size, t.link_on(t.float)).weight(600.0).align(Align::Center);
        let end = toast.button.as_deref().map_or(0.0, |b| self.paint.text_width(b, bold).ceil() + 24.0);
        let most = (window.w - 32.0).min(460.0) - 28.0 - end;
        let l = self.paint.text.layout(&toast.text, &style, s, Some(most.max(40.0)));
        let high = (l.height() / s).ceil();
        let (w, h) = ((l.full_width() / s).ceil() + 28.0 + end, (high + 20.0).max(t.button_height + 8.0));
        let r = self.toast_place(&toast, button, w, h);
        toast.place = r;
        let layer = self.paint.begin_layer();
        self.paint.fill(r, t.float);
        let hair = if t.pixel { 1.0 } else { self.paint.hair() };
        let edge = if t.pixel { t.accent } else { self.edge_line() };
        self.paint.round(r, t.large_radius, Some(hair), edge);
        // The middle of its first line as high as that of the button.
        let line = high / l.len().max(1) as f32;
        let y = (r.y + (h - high + line) / 2.0) * s - self.paint.text.middle(&l);
        self.paint.layout(&l, &toast.text, (r.x + 14.0) * s, y, t.text);

        // Like a status, so it is spoken when it comes.
        let mut node = self.node(Role::Label, "", r);
        node.set_value(&*toast.text);
        node.set_live(Live::Polite);
        self.add_node(toast.id, node);
        let mut stays = true;
        if let Some(name) = &toast.button {
            let size = t.button_height - if t.pixel { 12.0 } else { 2.0 };
            let b = Rect::new(r.right() - end - 4.0, r.y + ((h - size) / 2.0).round(), end, size);
            self.focusable(button, b, Kind::Button);
            self.spot(button, b, Some(button), Pointer::Hand);
            if self.activated(button) {
                self.toast_hit = Some(name.clone());
                stays = false;
            }
            let (hover, press) = self.touch(button);
            self.paint.wash(b, t.radius, t.text, 0.05 * hover + 0.06 * press);
            self.paint.text(name, b, bold);
            if self.shows_focus(button) {
                self.paint.round(b, t.radius, Some(2.0), t.focus);
            }
            let node = self.widget(Role::Button, name, b, &[Action::Click, Action::Focus]);
            self.add_node(button, node);
        }
        let open = self.glide_from(toast.id, Part::Open, 0.0, 1.0, 160);
        self.float(layer, r, t.large_radius, 0.6, open);
        if stays {
            self.toast = Some(toast);
        }
    }
}
