//! What is drawn over the screen for a moment: context menus and tooltips.
//! Both belong to the widget that was added last.

use crate::ui::{Kind, Pointer};
use crate::{Event, Id, Key, Rect, Style, Ui};
use accesskit::{Action, HasPopup, Node, NodeId, Role};
use std::time::Duration;

/// A line of a context menu.
pub struct MenuItem<'a> {
    pub text: &'a str,
    pub enabled: bool,
}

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
        let from = self.active.unwrap_or(if down { n - 1 } else { 0 });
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
    /// A menu for the widget before it, on a right click, Shift+F10 or the
    /// menu key. Gives the line that was just chosen.
    pub fn context_menu(&mut self, items: &[MenuItem]) -> Option<usize> {
        let (owner, node) = self.nodes.last_mut()?;
        let owner = *owner;
        if node.is_disabled() || items.is_empty() {
            return None;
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
                    active: items.iter().position(|i| i.enabled).filter(|_| by_key),
                    items: Vec::new(),
                    name,
                    used: false,
                    follow: false,
                });
            }
        }

        let mut m = self.menu.take_if(|m| m.owner == owner)?;
        m.items = items.iter().map(|i| (i.text.to_owned(), i.enabled)).collect();
        m.active = m.active.filter(|i| items.get(*i).is_some_and(|i| i.enabled));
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
                    chosen =
                        (0..items.len()).find(|i| items[*i].enabled && self.always_activated(m.item(*i)));
                }
                _ => {}
            }
        }
        if open && chosen.is_none() {
            self.dialogs.push(m.id);
            self.menu = Some(m);
        }
        chosen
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
        self.row = None;
        self.set_clip(self.window());
        self.behind = self.theme.panel;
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
        let line = t.list_row_height - 8.0;
        // The round corners stay free.
        let pad = 6.0;
        let content = line * m.items.len() as f32 + 2.0 * pad;
        let widest = m.items.iter().map(|i| self.paint.text_width(&i.0, style).ceil()).fold(108.0, f32::max);

        let window = self.window();
        let top = self.title.map_or(0.0, |r| r.bottom()).min(window.h);
        let (w, h) = ((widest + 32.0).min(window.w), content.min(window.h - top));
        // To the other side of the pointer when there is no room.
        let fit = |at: f32, size: f32, from: f32, to: f32| {
            let start = if at + size > to && at - size >= from { at - size } else { at };
            start.min(to - size).max(from).round()
        };
        let r = Rect::new(fit(m.at.0, w, 0.0, window.w), fit(m.at.1, h, top, window.h), w, h);
        m.rect = r;
        self.paint.round(r, t.radius, None, t.panel);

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
                self.paint.fill(row.inset(1.0), t.hover);
                self.paint.fill(Rect::new(row.x + 1.0, row.y + 1.0, 3.0, line - 2.0), t.accent);
                if std::mem::take(&mut m.follow) {
                    self.show = self.region.map(|region| (row, region));
                }
            }
            let color = if on { t.accent } else { t.text };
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
        self.paint.round(r, t.radius, Some(1.0), t.border);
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
        let x = new.place.x.min(window.w - w - 4.0).max(4.0);
        let r = Rect::new(x.round(), y.max(0.0).round(), w, h);
        self.paint.round(r, t.radius, None, t.panel);
        self.paint.round(r, t.radius, Some(1.0), t.off);
        self.paint.layout(&text, &new.text, (r.x + 10.0) * s, (r.y + 7.0) * s, t.text);
    }
}
