//! What is drawn over the screen for a moment: dialogs, context menus and
//! tooltips. The last two belong to the widget that was added last.

use crate::layout::Gap;
use crate::motion::Part;
use crate::paint::Over;
use crate::ui::{FADE, Id, Kind, Pointer};
use crate::{Event, Rect, Style, Ui, test::Key};
use accesskit::{Action, HasPopup, Node, NodeId, Role};
use std::time::Duration;

/// The context menu that is open.
pub(crate) struct Menu {
    owner: Id,
    id: Id,
    at: (f32, f32),
    pub rect: Rect,
    active: Option<usize>,
    items: Vec<(String, bool)>,
    name: String,
    /// The screen still has it. Known again for every picture.
    pub used: bool,
    /// A key moved it, so the active line has to come into view.
    follow: bool,
    /// Opened with a key, so it starts on its first line.
    first: bool,
}

/// The buttons in a context menu while the app names them.
pub(crate) struct Lines {
    items: Vec<(String, bool)>,
    chosen: Option<(usize, String)>,
}

impl Menu {
    fn item(&self, i: usize) -> Id {
        NodeId(self.id.0.wrapping_add(1 + i as u64))
    }

    pub fn point_at(&mut self, hover: Option<Id>) {
        if let Some(i) = (0..self.items.len()).find(|i| Some(self.item(*i)) == hover) {
            self.active = Some(i).filter(|i| self.items[*i].1);
        }
    }

    /// The next line that can be chosen, from the top again after the last.
    fn step(&self, down: bool) -> Option<usize> {
        let n = self.items.len();
        let from = self.active.unwrap_or(if down { n.saturating_sub(1) } else { 0 });
        (1..=n).map(|d| (from + if down { d } else { n - d }) % n).find(|i| self.items[*i].1)
    }
}

/// How long the pointer or the focus rests before a tooltip comes.
const PAUSE: Duration = Duration::from_millis(600);

/// The widget that has a tooltip now, also while it waits.
pub(crate) struct Tip {
    id: Id,
    since: Duration,
    /// A key or a click was faster.
    pub hidden: bool,
}

/// What a screen said about it for this picture.
pub(crate) struct TipText {
    id: Id,
    place: Rect,
    text: String,
    live: bool,
}

fn place(node: &Node) -> Rect {
    let b = node.bounds().unwrap_or_default();
    Rect::new(b.x0 as f32, b.y0 as f32, b.width() as f32, b.height() as f32)
}

impl Ui {
    /// Shows a dialog in the middle of the window while it is called. Until
    /// then nothing else can be used. True when Escape was pressed; the app
    /// decides what that means.
    ///
    /// ```no_run
    /// # let (mut open, mut name) = (true, String::new());
    /// # peechy::run("Dialog", move |ui| {
    /// if open {
    ///     let escape = ui.dialog("New name", |ui| {
    ///         ui.text_field("Name", &mut name);
    ///         if ui.primary("Save") {
    ///             open = false;
    ///         }
    ///     });
    ///     open &= !escape;
    /// }
    /// # }).unwrap();
    /// ```
    pub fn dialog(&mut self, title: &str, body: impl FnOnce(&mut Ui)) -> bool {
        let t = self.theme.clone();
        let window = self.window();
        let top = self.title.map_or(0.0, |r| r.bottom()).min(window.h);
        let room = Rect::new(0.0, top, window.w, window.h - top);
        self.now = std::mem::take(&mut self.next);
        let id = self.id("dialog", title);
        self.dialogs.push(id);

        // As high as its content was the last time, if there is room.
        let w = 430f32.min(room.w - 32.0).max(room.w.min(200.0));
        let most = if room.h > 160.0 { room.h - 24.0 } else { room.h };
        let content = self.heights.get(&id).copied().unwrap_or(0.0);
        let h = content.min(most);
        let r = Rect::new(((room.w - w) / 2.0).round(), top + ((room.h - h) / 2.0).round(), w, h);

        let outside = (self.inside.replace(id), self.behind, self.disabled, self.flow.take(), self.prev);
        let row = self.row.take();
        let (clip, region) = (self.clip, self.region.take());
        self.disabled = false;
        self.set_clip(window);
        let layer = self.paint.begin_layer();
        self.paint.fill(r, t.float);
        self.behind = t.float;

        let mut node = self.node(Role::Dialog, title, r);
        node.set_modal();
        let stops = self.order.len();
        let area = self.begin_region(id, r, FADE);
        self.open_node(id, node);
        let pad = t.padding.min(w / 8.0);
        let start = r.y - self.scroll_of(id);
        self.area = Rect::new(r.x + pad, start + pad, (r.w - 2.0 * pad).max(0.0), f32::MAX);
        self.title_lines(title, 2);
        self.prev = Gap::Title;
        body(self);
        let content = self.area.y - start + pad;
        self.heights.insert(id, content);
        // With only buttons it is a question.
        if self.order[stops..].iter().all(|o| o.kind != Kind::Other) {
            self.edit_node(|n| n.set_role(Role::AlertDialog));
        }
        self.end_region(area, content);
        self.close_node();
        self.paint.set_clip(window);
        let hair = if t.pixel { 1.0 } else { self.paint.hair() };
        let (edge, room) = if t.pixel { (t.border, room) } else { (self.edge_line(), window) };
        self.paint.round(r, t.large_radius, Some(hair), edge);
        let open = self.glide_from(id, Part::Open, 0.0, 1.0, 140);
        let look = Over {
            r,
            radius: t.large_radius,
            room,
            shade: t.shade,
            shadow: if t.pixel { 0.0 } else { 1.0 },
            open,
        };
        self.paint.end_layer(layer, look);

        let escape = self.live() && matches!(self.event, Some(Event::Key { key: Key::Escape, .. }));
        if escape {
            self.event = None;
        }
        (self.inside, self.behind, self.disabled, self.flow, self.prev) = outside;
        self.row = row;
        self.region = region;
        self.set_clip(clip);
        escape
    }

    /// The fine border of what floats.
    fn edge_line(&self) -> crate::Color {
        let t = &self.theme;
        t.line.with(t.text, if t.is_dark() { 0.1 } else { 0.06 })
    }

    /// A dialog with a question and two buttons. Gives true for `yes`, and
    /// false for `no` or Escape. Until then it gives nothing.
    ///
    /// ```no_run
    /// # let mut asking = true;
    /// # peechy::run("Question", move |ui| {
    /// if asking && let Some(yes) = ui.ask("Quit?", "The copy is not ready.", "Quit", "Stay") {
    ///     asking = false;
    ///     if yes {
    ///         ui.close();
    ///     }
    /// }
    /// # }).unwrap();
    /// ```
    pub fn ask(&mut self, title: &str, text: &str, yes: &str, no: &str) -> Option<bool> {
        let mut answer = None;
        let escape = self.dialog(title, |ui| {
            ui.text(text);
            ui.space(24.0);
            ui.columns(2, |ui| {
                if ui.button(no) {
                    answer = Some(false);
                }
                if ui.primary(yes) {
                    answer = Some(true);
                }
            });
        });
        if escape { Some(false) } else { answer }
    }

    /// A menu for the widget before it, on a right click, Shift+F10 or the
    /// menu key. The buttons in `body` are its lines.
    ///
    /// ```no_run
    /// # let mut text = String::new();
    /// # peechy::run("Menu", move |ui| {
    /// ui.text_area("Text", &mut text);
    /// ui.context_menu(|ui| {
    ///     if ui.button("Copy all") {
    ///         ui.copy(&text);
    ///     }
    ///     if ui.enabled(!text.is_empty(), |ui| ui.button("Clear")) {
    ///         text.clear();
    ///     }
    /// });
    /// # }).unwrap();
    /// ```
    pub fn context_menu(&mut self, body: impl FnOnce(&mut Ui)) {
        let Some((owner, node)) = self.nodes.last_mut() else { return };
        let owner = *owner;
        if node.is_disabled() || self.lines.is_some() {
            return;
        }
        node.add_action(Action::ShowContextMenu);
        node.set_has_popup(HasPopup::Menu);
        let name = node.label().unwrap_or_default().to_owned();
        let (row, r) = (node.active_descendant(), place(node));

        if self.menu.is_none() && self.live() {
            let key = self.takes_keys(owner) && matches!(self.event, Some(Event::Key { key: Key::Menu, .. }));
            let at = if key || self.asked(owner, Action::ShowContextMenu).is_some() {
                // At the chosen line of a list.
                let row = self.nodes.iter().rev().find(|n| Some(n.0) == row);
                let r = row.map_or(r, |n| place(&n.1)).intersect(self.clip);
                Some((r.x + 14.0, r.bottom() - 4.0))
            } else if matches!(self.event, Some(Event::Menu)) {
                self.pointer.filter(|p| r.intersect(self.clip).contains(*p))
            } else {
                None
            };
            if let Some(at) = at {
                let by_key = !matches!(self.event.take(), Some(Event::Menu));
                self.menu = Some(Menu {
                    owner,
                    id: NodeId(owner.0 ^ (1 << 61)),
                    at,
                    rect: Rect::default(),
                    active: None,
                    items: Vec::new(),
                    name,
                    used: false,
                    follow: false,
                    first: by_key,
                });
            }
        }

        let Some(mut m) = self.menu.take_if(|m| m.owner == owner) else { return };
        m.used = true;
        let (mut chosen, mut open) = (None, true);
        // Not yet for the event that opened it.
        if self.modal == Some(m.id) {
            match &self.event {
                Some(Event::Key { key, repeat, .. }) => {
                    match key {
                        Key::Up | Key::Down => m.active = m.step(*key == Key::Down),
                        Key::Home | Key::End => {
                            m.active = None;
                            m.active = m.step(*key == Key::Home);
                        }
                        Key::Enter | Key::Space if !repeat => chosen = m.active,
                        Key::Escape | Key::Tab | Key::Menu => open = false,
                        _ => {}
                    }
                    m.follow = true;
                    self.event = None;
                }
                Some(Event::Release | Event::Access(_)) => {
                    chosen = (0..m.items.len()).find(|i| m.items[*i].1 && self.always_activated(m.item(*i)));
                }
                _ => {}
            }
        }
        let chosen = chosen.map(|i| (i, m.items[i].0.clone()));
        let done = chosen.is_some();
        m.items = self.menu_lines(body, chosen);
        m.active = m.active.filter(|i| m.items.get(*i).is_some_and(|i| i.1));
        if std::mem::take(&mut m.first) {
            m.active = m.step(true);
        }
        if open && !done && !m.items.is_empty() {
            self.dialogs.push(m.id);
            self.menu = Some(m);
        }
    }

    /// Lets the app name the lines. Whatever else it adds is left out.
    fn menu_lines(
        &mut self,
        body: impl FnOnce(&mut Ui),
        chosen: Option<(usize, String)>,
    ) -> Vec<(String, bool)> {
        self.lines = Some(Lines { items: Vec::new(), chosen });
        let before = (self.area, self.flow.take(), self.prev, self.paint.on);
        let row = self.row.take();
        let count = (self.nodes.len(), self.spots.len(), self.order.len());
        self.paint.on = false;
        body(self);
        (self.area, self.flow, self.prev, self.paint.on) = before;
        self.row = row;
        self.nodes.truncate(count.0);
        self.spots.truncate(count.1);
        self.order.truncate(count.2);
        self.lines.take().map(|l| l.items).unwrap_or_default()
    }

    /// A button in a context menu.
    pub(crate) fn menu_line(&mut self, text: &str) -> bool {
        self.next = Default::default();
        let on = !self.disabled;
        let Some(l) = &mut self.lines else { return false };
        // Not when another line is at this place now.
        let hit = l.chosen.as_ref().is_some_and(|(i, was)| *i == l.items.len() && was == text);
        l.items.push((text.to_owned(), on));
        hit && on
    }

    /// Explains the widget before it, after the pointer or the focus rested
    /// on it. A screen reader gets it as the description.
    pub fn tooltip(&mut self, text: &str) {
        let Some((id, node)) = self.nodes.last_mut() else { return };
        let id = *id;
        let all = match node.description() {
            Some(d) => format!("{d}. {text}"),
            None => text.to_owned(),
        };
        node.set_description(all);
        let r = place(node);
        let live = self.inside == self.modal;
        if live && !self.spots.iter().any(|s| s.id == id) {
            // Disabled, or not for clicking. The pointer still has to notice it.
            self.always_spot(id, r, None, Pointer::Arrow);
        }
        let place = r.intersect(self.clip);
        let here = match self.pointing {
            true => self.pointer.is_some_and(|p| place.contains(p)),
            false => self.has_focus(id) && place.w > 0.0 && place.h > 0.0,
        };
        if here {
            self.tip_text = Some(TipText { id, place, text: text.to_owned(), live });
        }
    }

    /// Over everything, so after the screen.
    pub(crate) fn overlays(&mut self) {
        self.disabled = false;
        self.region = None;
        self.flow = None;
        self.set_clip(self.window());
        self.paint.flatten();
        self.behind = self.theme.float;
        // A dialog that opened later takes its place.
        if let Some(m) = self.menu.take_if(|m| m.used && self.dialogs.last() == Some(&m.id)) {
            self.inside = Some(m.id);
            self.draw_menu(m);
        } else if let Some(m) = self.menu.take() {
            self.dialogs.retain(|d| *d != m.id);
        }
        self.draw_tip();
    }

    fn draw_menu(&mut self, mut m: Menu) {
        let t = self.theme.clone();
        let style = Style::new(t.text_size, t.text);
        let line = t.list_row_height - if t.pixel { 8.0 } else { 6.0 };
        // The round corners stay free.
        let pad = if t.pixel { 6.0 } else { 5.0 };
        let content = line * m.items.len() as f32 + 2.0 * pad;
        let widest = m.items.iter().map(|i| self.paint.text_width(&i.0, style).ceil()).fold(108.0, f32::max);

        let window = self.window();
        let top = self.title.map_or(0.0, |r| r.bottom()).min(window.h);
        // Free of the edges, where a window can have a border of its own.
        let free = 8f32.min(window.w / 8.0).min((window.h - top) / 8.0);
        let (right, bottom) = (window.w - free, window.h - free);
        let (w, h) = ((widest + 34.0).min(right - free), content.min(bottom - top));
        // To the other side of the pointer when there is no room.
        let fit = |at: f32, size: f32, from: f32, to: f32| {
            let start = if at + size > to && at - size >= from { at - size } else { at };
            start.min(to - size).max(from).round()
        };
        let r = Rect::new(fit(m.at.0, w, free, right), fit(m.at.1, h, top, bottom), w, h);
        m.rect = r;
        let layer = self.paint.begin_layer();
        self.paint.fill(r, t.float);

        self.focusable(m.id, r, Kind::Other);
        let mut node = self.node(Role::Menu, &m.name, r);
        if let Some(i) = m.active {
            node.set_active_descendant(m.item(i));
        }
        let outside = self.begin_region(m.id, r, pad);
        self.open_node(m.id, node);
        let y = r.y + pad - self.scroll_of(m.id).min((content - h).max(0.0));
        for (i, (text, enabled)) in m.items.iter().enumerate() {
            let id = m.item(i);
            let row = Rect::new(r.x, y + line * i as f32, r.w, line);
            self.spot(id, row, None, if *enabled { Pointer::Hand } else { Pointer::Arrow });
            let on = m.active == Some(i);
            if on {
                if t.pixel {
                    self.paint.fill(row.inset(1.0), t.tint);
                    self.paint.fill(Rect::new(row.x + 1.0, row.y + 1.0, 3.0, line - 2.0), t.accent);
                } else {
                    let row = Rect::new(row.x + pad, row.y, row.w - 2.0 * pad, row.h);
                    self.paint.round(row, t.large_radius - pad, None, t.tint);
                }
                if std::mem::take(&mut m.follow) {
                    self.show = self.region.map(|region| (row, region));
                }
            }
            let color = if on && t.pixel { t.accent } else { t.text };
            let place = Rect::new(row.x + 16.0, row.y, (row.w - 32.0).max(0.0), row.h);
            self.paint.text(text, place, Style { color, ..style });
            self.disabled = !enabled;
            let mut node = self.widget(Role::MenuItem, text, row.inset(1.0), &[Action::Click]);
            self.disabled = false;
            node.set_position_in_set(i + 1);
            node.set_size_of_set(m.items.len());
            self.add_node(id, node);
        }
        m.follow = false;
        self.end_region(outside, content);
        self.close_node();
        let hair = if t.pixel { 1.0 } else { self.paint.hair() };
        let edge = if t.pixel { t.border } else { self.edge_line() };
        self.paint.round(r, t.large_radius, Some(hair), edge);
        let open = self.glide_from(m.id, Part::Open, 0.0, 1.0, 110);
        self.float(layer, r, t.large_radius, 0.75, open);
        self.menu = Some(m);
    }

    fn draw_tip(&mut self) {
        let Some(new) = self.tip_text.take() else {
            self.tip = None;
            return;
        };
        let old = self.tip.take().filter(|t| t.id == new.id);
        let mut tip = old.unwrap_or(Tip { id: new.id, since: self.time, hidden: false });
        tip.hidden |= !new.live;
        let wait = (tip.since + PAUSE).saturating_sub(self.time);
        let hidden = tip.hidden;
        self.tip = Some(tip);
        if hidden {
            return;
        }
        if !wait.is_zero() {
            // Once, and not before.
            return self.redraw_after(wait);
        }

        let t = self.theme.clone();
        let (window, s) = (self.window(), self.paint.scale);
        let style = Style::new(t.small_size, t.text);
        let most = 280f32.min(window.w - 28.0).max(1.0);
        let text = self.paint.text.layout(&new.text, &style, s, Some(most));
        let (w, h) = ((text.width() / s).ceil() + 20.0, text.height() / s + 14.0);
        let below = new.place.bottom() + 8.0;
        let y = if below + h > window.h { new.place.y - 8.0 - h } else { below };
        let x = new.place.x.min(window.w - w - 8.0).max(8.0);
        let r = Rect::new(x.round(), y.max(0.0).round(), w, h);
        let layer = self.paint.begin_layer();
        self.paint.fill(r, t.float);
        let hair = if t.pixel { 1.0 } else { self.paint.hair() };
        let edge = if t.pixel { t.off } else { self.edge_line() };
        self.paint.round(r, t.radius, Some(hair), edge);
        self.paint.layout(&text, &new.text, (r.x + 10.0) * s, (r.y + 7.0) * s, t.text);
        let open = self.glide_from(NodeId(new.id.0 ^ (1 << 60)), Part::Open, 0.0, 1.0, 110);
        self.float(layer, r, t.radius, 0.45, open);
    }

    /// Puts what was just drawn over the rest, with its shadow.
    fn float(&mut self, layer: usize, r: Rect, radius: f32, far: f32, open: f32) {
        self.set_clip(self.window());
        let none = Rect::default();
        let shadow = if self.theme.pixel { 0.0 } else { far };
        let look = Over { r, radius, room: none, shade: 0.0, shadow, open };
        self.paint.end_layer(layer, look);
        self.paint.flatten();
    }
}
