use crate::ui::{Command, FADE, Pointer, Region};
use crate::{Align, Event, Id, Image, Key, Painter, Rect, Style, Ui};
use accesskit::{Action, Live, Role, Toggled};

/// Below this width the title bar uses less space.
const NARROW: f32 = 640.0;

/// Our own title bar, with the menu in it.
pub struct TitleBar<'a> {
    pub icon: &'a Image,
    pub name: &'a str,
    pub menu: &'a [&'a str],
    /// For screen readers: minimise, maximise, restore and close.
    pub buttons: [&'a str; 4],
}

/// A line of a list.
pub struct Item<'a> {
    pub text: &'a str,
    pub detail: &'a str,
}

type Outside = (Rect, Rect, Option<usize>);

impl Ui {
    /// Put this at the top. Changes `chosen` when a menu is picked.
    pub fn title_bar(&mut self, bar: &TitleBar, chosen: &mut usize) {
        let t = self.theme.clone();
        let r = self.take(t.title_height);
        self.title = Some(r);
        self.paint.fill(r, t.panel);
        self.paint.fill(Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), t.line);
        let narrow = r.w < NARROW;
        let buttons = r.right() - 3.0 * 46.0;

        let brand = Style::new(15.0, t.soft).weight(800.0);
        self.paint.image(bar.icon, Rect::new(14.0, ((r.h - 20.0) / 2.0).round(), 20.0, 20.0));
        let mut left = 44.0;
        if !narrow {
            let w = self.paint.text_width(bar.name, brand) + 1.0;
            self.paint.text(bar.name, Rect::new(44.0, 0.0, w, r.h - 2.0), brand);
            left += w + 14.0;
        }
        self.menu(bar, chosen, r, (left, buttons));

        // Not in the Tab order, the system has keys for these.
        let names = [bar.buttons[0], bar.buttons[1 + usize::from(self.maximized)], bar.buttons[3]];
        let commands = [Command::Minimize, Command::Maximize, Command::Close];
        for (i, (name, command)) in names.into_iter().zip(commands).enumerate() {
            let b = Rect::new(buttons + 46.0 * i as f32, r.y, 46.0, r.h - 1.0);
            self.window_button(name, command, b);
        }
    }

    /// One stop for Tab, the arrows go through it.
    fn menu(&mut self, bar: &TitleBar, chosen: &mut usize, r: Rect, (left, right): (f32, f32)) {
        let t = self.theme.clone();
        let (pad, gap, size) = if r.w < NARROW { (9.0, 0.0, 13.0) } else { (14.0, 4.0, 13.5) };
        let style = Style::new(size, t.dim).weight(700.0).align(Align::Center);
        let width = |m: &&str| self.paint.text_width(m, style).ceil() + 2.0 * pad;
        let widths: Vec<f32> = bar.menu.iter().map(width).collect();
        let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
        let mut x = left + ((right - left - total) / 2.0).max(0.0);
        let all = Rect::new(x, r.y, total.min(right - x).max(0.0), r.h - 1.0);

        let menu = self.id("menu", bar.name);
        if self.focus == Some(menu)
            && let Some(Event::Key { key, .. }) = self.event
        {
            let last = bar.menu.len().saturating_sub(1);
            let new = match key {
                Key::Left => Some(chosen.saturating_sub(1)),
                Key::Right => Some((*chosen + 1).min(last)),
                Key::Home => Some(0),
                Key::End => Some(last),
                _ => None,
            };
            if let Some(new) = new {
                *chosen = new;
                self.event = None;
            }
        }
        self.focusable(menu, all);
        let mut node = self.node(Role::TabList, bar.name, all);
        node.add_action(Action::Focus);
        let clip = self.clip;
        self.set_clip(clip.intersect(all));
        self.open_node(menu, node);
        for (i, (name, w)) in bar.menu.iter().zip(widths).enumerate() {
            let tab = Rect::new(x, r.y, w, r.h - 1.0);
            let id = self.id("tab", name);
            self.spot(id, tab, Some(menu), Pointer::Hand);
            if self.activated(id) {
                *chosen = i;
            }
            let on = *chosen == i;
            let color = if on || self.hover == Some(id) { t.text } else { t.dim };
            self.paint.text(name, Rect::new(x, 2.0, w, r.h - 8.0), Style { color, ..style });
            if on {
                self.paint.fill(Rect::new(x, r.bottom() - 4.0, w, 3.0), t.accent);
                self.edit_node(|n| n.set_active_descendant(id));
                self.ring(menu, tab.inset(5.0));
            }
            let mut node = self.node(Role::Tab, name, tab);
            node.set_selected(on);
            node.add_action(Action::Click);
            self.add_node(id, node);
            x += w + gap;
        }
        self.close_node();
        self.set_clip(clip);
    }

    fn window_button(&mut self, name: &str, command: Command, b: Rect) {
        let t = self.theme.clone();
        let id = self.id("window button", name);
        self.spot(id, b, None, Pointer::Arrow);
        if self.activated(id) {
            self.commands.push(command);
        }
        let hover = self.hover == Some(id);
        let (back, color) = match command {
            Command::Close if hover => (0xc42b1c, 0xffffff),
            _ if hover => (t.line, t.soft),
            _ => (t.panel, t.soft),
        };
        self.paint.fill(b, back);
        let i = Rect::new(b.x + 18.0, ((b.h - 9.0) / 2.0).round(), 10.0, 10.0);
        match command {
            Command::Minimize => self.paint.fill(Rect::new(i.x, i.y + 5.0, 10.0, 1.0), color),
            Command::Maximize if self.maximized => {
                self.paint.frame(Rect::new(i.x + 2.0, i.y, 8.0, 8.0), 1.0, color);
                let front = Rect::new(i.x, i.y + 2.0, 8.0, 8.0);
                self.paint.fill(front, back);
                self.paint.frame(front, 1.0, color);
            }
            Command::Maximize => self.paint.frame(i, 1.0, color),
            _ => {
                self.paint.line(&[(i.x, i.y), (i.right(), i.bottom())], 1.0, color);
                self.paint.line(&[(i.right(), i.y), (i.x, i.bottom())], 1.0, color);
            }
        }
        let mut node = self.node(Role::Button, name, b);
        node.add_action(Action::Click);
        self.add_node(id, node);
    }

    /// The rest of the window. Scrolls when its content does not fit.
    pub fn scroll(&mut self, name: &str, body: impl FnOnce(&mut Ui)) {
        let pad = self.theme.padding;
        let view = self.take(self.area.h);
        let id = self.id("scroll", name);
        let node = self.node(Role::ScrollView, name, view);
        let outside = self.begin_region(id, view);
        self.open_node(id, node);
        let top = view.y + pad * 0.75 - self.scroll_of(id);
        // Room for the scroll bar, also when there is none.
        let w = (view.w - 2.0 * pad - 14.0).clamp(0.0, self.theme.max_width);
        let x = view.x + pad.max((view.w - w) / 2.0 - 7.0);
        self.area = Rect::new(x, top, w, f32::MAX);
        body(self);
        let content = self.area.y - top + pad * 1.75;
        self.end_region(outside, content);
        self.close_node();
    }

    /// Everything until `end_region` is cut off at `view`.
    fn begin_region(&mut self, id: Id, view: Rect) -> Outside {
        let outside = (self.area, self.clip, self.region);
        self.regions.push(Region { id, view, content: 0.0, parent: self.region });
        self.region = Some(self.regions.len() - 1);
        self.set_clip(self.clip.intersect(view));
        outside
    }

    fn end_region(&mut self, outside: Outside, content: f32) {
        let Some(i) = self.region else { return };
        self.regions[i].content = content;
        let (id, v) = (self.regions[i].id, self.regions[i].view);
        let max = (content - v.h).max(0.0);
        let y = self.scroll_of(id).min(max);
        if max > 0.5 {
            if y < max - 0.5 {
                let h = FADE.min(v.h / 3.0);
                self.paint.fade(Rect::new(v.x, v.bottom() - h, v.w, h), self.theme.back);
            }
            let h = (v.h * v.h / content).max(24.0).min(v.h);
            let bar = Rect::new(v.right() - 9.0, v.y + (v.h - h) * (y / max), 4.0, h);
            self.paint.round(bar, self.theme.radius.min(2.0), None, self.theme.selection);
        }
        self.edit_node(|n| {
            n.set_scroll_y(y.into());
            n.set_scroll_y_min(0.0);
            n.set_scroll_y_max(max.into());
            n.set_clips_children();
            n.add_action(Action::ScrollDown);
            n.add_action(Action::ScrollUp);
        });
        self.area = outside.0;
        self.region = outside.2;
        self.set_clip(outside.1);
    }

    pub fn heading(&mut self, text: &str) {
        let r = self.take(24.0);
        let style = Style::new(self.theme.small_size, self.theme.accent).weight(700.0);
        self.paint.text(text, Rect::new(r.x, r.y, r.w, 20.0), style);
        let id = self.id("heading", text);
        let mut node = self.node(Role::Heading, text, r);
        node.set_level(2);
        self.add_node(id, node);
    }

    /// Text over as many lines as it needs. A screen reader also speaks it
    /// when it changes.
    pub fn text(&mut self, text: &str) {
        let style = Style::new(self.theme.text_size, self.theme.soft);
        let a = self.area;
        let h = self.paint.paragraph(text, a.x, a.y, a.w, style);
        let r = self.take(h);
        // Not known by its text, or a change would be a new widget.
        let id = self.id("text", "");
        let mut node = self.node(Role::Label, "", r);
        node.set_value(text);
        node.set_live(Live::Polite);
        self.add_node(id, node);
    }

    /// The main button of a screen. True when it was just pressed.
    pub fn primary(&mut self, text: &str) -> bool {
        self.any_button(text, true)
    }

    /// A plain button. True when it was just pressed.
    pub fn button(&mut self, text: &str) -> bool {
        self.any_button(text, false)
    }

    fn any_button(&mut self, text: &str, main: bool) -> bool {
        let t = self.theme.clone();
        let style = Style::new(t.text_size, t.text).weight(700.0).align(Align::Center);
        let w = self.paint.text_width(text, style).ceil() + 42.0;
        let r = self.take_inline(w, t.button_height);
        let id = self.id("button", text);
        self.focusable(id, r);
        self.spot(id, r, Some(id), Pointer::Hand);
        let pressed = self.activated(id);
        let hover = self.hover == Some(id);
        let color = if main {
            let s = t.button_shadow;
            if s > 0.0 {
                self.paint.round(Rect::new(r.x + s, r.y + s, r.w, r.h), t.radius, None, t.shadow);
            }
            self.paint.round(r, t.radius, None, if hover { t.accent_hover } else { t.accent });
            t.on_accent
        } else {
            self.paint.round(r, t.radius, Some(1.0), if hover { t.accent_hover } else { t.border });
            if hover { t.accent_hover } else { t.text }
        };
        self.paint.text(text, r.inset(4.0), Style { color, ..style });
        self.ring(id, r);
        let mut node = self.node(Role::Button, text, r);
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
        self.add_node(id, node);
        pressed
    }

    /// Buttons in here stand next to each other, over more lines if needed.
    pub fn row(&mut self, body: impl FnOnce(&mut Ui)) {
        let outside = self.area;
        self.row = Some((outside.x, 0.0));
        body(self);
        let (_, h) = self.row.take().unwrap_or_default();
        let used = self.area.y + h - outside.y;
        self.area = outside;
        self.take(used);
    }

    fn take_inline(&mut self, w: f32, h: f32) -> Rect {
        let gap = 12.0;
        let Some((left, line)) = self.row else {
            let r = self.take(h);
            return Rect { w: w.min(r.w), ..r };
        };
        if self.area.x > left && w > self.area.w {
            let right = self.area.right();
            self.take(line + gap);
            self.area.x = left;
            self.area.w = right - left;
        }
        let r = Rect::new(self.area.x, self.area.y, w.min(self.area.w), h);
        self.area.x += r.w + gap;
        self.area.w -= r.w + gap;
        self.row = Some((left, line.max(h)));
        r
    }

    /// What a switch and a choice share. `right` is the width of what comes
    /// at the end of the row.
    fn setting(&mut self, id: Id, name: &str, note: &str, right: f32) -> Rect {
        let t = self.theme.clone();
        let r = self.take(t.row_height);
        self.focusable(id, r);
        self.spot(id, r, Some(id), Pointer::Hand);
        let color = if self.hover == Some(id) { t.accent } else { t.text };
        let w = r.w - right - 14.0;
        let style = Style::new(t.text_size, color);
        if note.is_empty() {
            self.paint.text(name, Rect::new(r.x, r.y, w, r.h - 1.0), style);
        } else {
            let half = (r.h - 14.0) / 2.0;
            self.paint.text(name, Rect::new(r.x, r.y + 7.0, w, half), style);
            let small = Style::new(t.small_size, t.dim);
            self.paint.text(note, Rect::new(r.x, r.y + 7.0 + half, w, half), small);
        }
        self.paint.fill(Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), t.line);
        self.ring(id, r.inset(3.0));
        r
    }

    /// A switch that changes `on` itself. True when it was just changed.
    /// `note` may be empty.
    pub fn switch(&mut self, name: &str, note: &str, on: &mut bool) -> bool {
        let t = self.theme.clone();
        let id = self.id("switch", name);
        let changed = self.activated(id);
        *on ^= changed;
        let r = self.setting(id, name, note, 44.0);
        let color = if *on { t.accent } else { t.off };
        let s = Rect::new(r.right() - 44.0, r.y + ((r.h - 25.0) / 2.0).round(), 44.0, 24.0);
        let round = (t.radius * 2.0).min(12.0);
        self.paint.round(s, round, Some(2.0), color);
        let x = if *on { s.right() - 19.0 } else { s.x + 5.0 };
        self.paint.round(Rect::new(x, s.y + 5.0, 14.0, 14.0), round.min(7.0), None, color);

        let mut node = self.node(Role::Switch, name, r);
        node.set_toggled(if *on { Toggled::True } else { Toggled::False });
        if !note.is_empty() {
            node.set_description(note);
        }
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
        self.add_node(id, node);
        changed
    }

    /// A row that opens something, with what is chosen now. True when it was
    /// just pressed.
    pub fn choice(&mut self, name: &str, value: &str) -> bool {
        let t = self.theme.clone();
        let id = self.id("choice", name);
        let pressed = self.activated(id);
        let style = Style::new(t.text_size, t.accent).align(Align::Right);
        let w = (self.paint.text_width(value, style) + 1.0).min(self.area.w / 2.0);
        let r = self.setting(id, name, "", w + 26.0);
        self.paint.text(value, Rect::new(r.right() - 26.0 - w, r.y, w, r.h - 1.0), style);
        let color = if self.hover == Some(id) { t.accent } else { t.dim };
        let (x, y) = (r.right() - 7.0, r.y + (r.h - 1.0) / 2.0);
        self.paint.line(&[(x, y - 4.0), (x + 4.0, y), (x, y + 4.0)], 1.8, color);

        let mut node = self.node(Role::Button, name, r);
        node.set_description(value);
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
        self.add_node(id, node);
        pressed
    }

    /// A list of `h` points high. Arrows, Page Up, Page Down, Home and End
    /// move `chosen`. True when it was just changed.
    pub fn list(&mut self, name: &str, h: f32, items: &[Item], chosen: &mut Option<usize>) -> bool {
        let t = self.theme.clone();
        let id = self.id("list", name);
        let view = self.take(h);
        let line = t.list_row_height;
        let content = line * items.len() as f32;
        let before = *chosen;
        self.focusable(id, view);
        self.spot(id, view, Some(id), Pointer::Arrow);

        if self.focus == Some(id)
            && let Some(Event::Key { key, .. }) = self.event
            && let Some(new) = moved(key, *chosen, items.len(), ((h / line) as usize).max(1))
        {
            *chosen = Some(new);
            self.event = None;
            let top = line * new as f32;
            let y = self.scroll_of(id);
            self.scroll_to(id, y.clamp((top + line - h + FADE.min(h / 3.0)).min(top), top));
        }

        let mut node = self.node(Role::ListBox, name, view);
        node.add_action(Action::Focus);
        let outside = self.begin_region(id, view);
        self.open_node(id, node);
        // Only what is in view, so a long list costs the same as a short one.
        let y = self.scroll_of(id).min((content - h).max(0.0));
        let first = (y / line) as usize;
        let end = (((y + h) / line).ceil() as usize).min(items.len());
        let hidden = chosen.filter(|c| *c < items.len() && !(first..end).contains(c));
        for i in (first..end).chain(hidden) {
            let item = &items[i];
            let r = Rect::new(view.x, view.y + line * i as f32 - y, view.w, line);
            let row = self.id("item", &i.to_string());
            self.spot(row, r, Some(id), Pointer::Hand);
            if self.activated(row) {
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
            let inner = Rect::new(r.x + 14.0, r.y, (r.w - 32.0).max(0.0), r.h);
            let small = Style::new(t.small_size, t.dim).align(Align::Right);
            let w = self.paint.text_width(item.detail, small).ceil();
            self.paint.text(item.detail, inner, small);
            let place = Rect { w: inner.w - w - 14.0, ..inner };
            self.paint.text(item.text, place, Style::new(t.text_size, t.text));

            let mut node = self.node(Role::ListBoxOption, item.text, r);
            if !item.detail.is_empty() {
                node.set_description(item.detail);
            }
            node.set_selected(on);
            node.set_position_in_set(i + 1);
            node.set_size_of_set(items.len());
            node.add_action(Action::Click);
            self.add_node(row, node);
            if on {
                self.edit_node(|n| n.set_active_descendant(row));
            }
        }
        self.end_region(outside, content);
        self.close_node();
        self.paint.round(view, t.radius, Some(1.0), t.line);
        self.ring(id, view);
        *chosen != before
    }

    /// `value` goes from 0 to 1.
    pub fn progress(&mut self, name: &str, value: f32) {
        let t = self.theme.clone();
        self.progress_with(name, value, 12.0, |p, r| {
            p.round(r, t.radius, None, t.empty);
            p.round(Rect { w: r.w * value.clamp(0.0, 1.0), ..r }, t.radius, None, t.accent);
        });
    }

    /// A progress bar that the app draws itself.
    pub fn progress_with(&mut self, name: &str, value: f32, h: f32, draw: impl FnOnce(&mut Painter, Rect)) {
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
