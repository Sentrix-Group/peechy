//! What is drawn over the screen for a moment: dialogs and tooltips. Menus are
//! in `menu.rs`.

use crate::layout::Gap;
use crate::motion::Part;
use crate::paint::Over;
use crate::ui::{FADE, Id, Kind, Pointer};
use crate::{Event, Rect, Style, Ui, test::Key};
use accesskit::{Node, NodeId, Role};
use std::time::Duration;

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

pub(crate) fn place(node: &Node) -> Rect {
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
    pub(crate) fn edge_line(&self) -> crate::Color {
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
        self.any_question(title, text, yes, no, false)
    }

    /// Like [`Ui::ask`], for something that cannot be undone. `yes` is red,
    /// and the focus starts on `no`.
    pub fn ask_danger(&mut self, title: &str, text: &str, yes: &str, no: &str) -> Option<bool> {
        self.any_question(title, text, yes, no, true)
    }

    fn any_question(&mut self, title: &str, text: &str, yes: &str, no: &str, danger: bool) -> Option<bool> {
        let mut answer = None;
        let escape = self.dialog(title, |ui| {
            ui.text(text);
            ui.space(24.0);
            ui.columns(2, |ui| {
                if ui.button(no) {
                    answer = Some(false);
                }
                if if danger { ui.danger(yes) } else { ui.primary(yes) } {
                    answer = Some(true);
                }
            });
        });
        if escape { Some(false) } else { answer }
    }

    /// Explains the widget before it, after the pointer or the focus rested
    /// on it. A screen reader gets it as the description.
    pub fn tooltip(&mut self, text: &str) {
        if self.lines.is_some() {
            return;
        }
        let Some((id, node)) = self.nodes.last_mut() else { return };
        let id = *id;
        let all = match node.description() {
            Some(d) => format!("{d}. {text}"),
            None => text.to_owned(),
        };
        node.set_description(all);
        let keys = node.keyboard_shortcut().unwrap_or_default();
        let text = format!("{text}  {keys}").trim_end().to_owned();
        let r = place(node);
        self.tip_for(id, r, text);
    }

    pub(crate) fn tip_for(&mut self, id: Id, r: Rect, text: String) {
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
            self.tip_text = Some(TipText { id, place, text, live });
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
        self.draw_toast();
        // A dialog that opened later takes its place.
        if let Some(m) = self.menu.take_if(|m| m.used && self.dialogs.last() == Some(&m.id)) {
            self.inside = Some(m.id);
            self.draw_menu(m);
        } else if let Some(m) = self.menu.take() {
            self.dialogs.retain(|d| *d != m.id);
        }
        self.draw_tip();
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
    pub(crate) fn float(&mut self, layer: usize, r: Rect, radius: f32, far: f32, open: f32) {
        self.set_clip(self.window());
        let none = Rect::default();
        let shadow = if self.theme.pixel { 0.0 } else { far };
        let look = Over { r, radius, room: none, shade: 0.0, shadow, open };
        self.paint.end_layer(layer, look);
        self.paint.flatten();
    }
}
