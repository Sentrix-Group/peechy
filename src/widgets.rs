use crate::ui::{Command, FADE, Kind, Pointer, Region, Row, STEP};
use crate::{Align, Color, Event, Id, Image, Key, Painter, Rect, Style, Ui};
use accesskit::{Action, Live, NodeId, Role, Toggled};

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
#[derive(Default)]
pub struct Item<'a> {
    pub text: &'a str,
    /// At the right, may be empty.
    pub detail: &'a str,
    /// A small picture before the text.
    pub image: Option<&'a Image>,
}

type Outside = (Rect, Rect, Option<usize>);

const USE: &[Action] = &[Action::Click, Action::Focus];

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
        if self.takes_keys(menu)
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
        self.focusable(menu, all, Kind::Other);
        let node = self.widget(Role::TabList, bar.name, all, &[Action::Focus]);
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
            let mut node = self.widget(Role::Tab, name, tab, &[Action::Click]);
            node.set_selected(on);
            self.add_node(id, node);
            x += w + gap;
        }
        self.close_node();
        self.set_clip(clip);
    }

    fn window_button(&mut self, name: &str, command: Command, b: Rect) {
        let t = self.theme.clone();
        let id = self.id("window button", name);
        self.always_spot(id, b, None, Pointer::Arrow);
        if self.always_activated(id) {
            match command {
                Command::Close => self.ask_close = true,
                _ => self.commands.push(command),
            }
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
        let outside = self.begin_region(id, view, FADE);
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
    /// With `FADE` as the edge, the bottom fades when there is more.
    pub(crate) fn begin_region(&mut self, id: Id, view: Rect, edge: f32) -> Outside {
        let outside = (self.area, self.clip, self.region);
        let live = self.live();
        self.regions.push(Region { id, view, content: 0.0, parent: self.region, live, edge });
        self.region = Some(self.regions.len() - 1);
        self.set_clip(self.clip.intersect(view));
        outside
    }

    pub(crate) fn end_region(&mut self, outside: Outside, content: f32) {
        let Some(i) = self.region else { return };
        self.regions[i].content = content;
        let (id, v) = (self.regions[i].id, self.regions[i].view);
        let max = (content - v.h).max(0.0);
        let y = self.scroll_of(id).min(max);
        if max > 0.5 {
            if y < max - 0.5 && self.regions[i].edge == FADE {
                let h = FADE.min(v.h / 3.0);
                self.paint.fade(Rect::new(v.x, v.bottom() - h, v.w, h), self.behind);
            }
            self.scroll_bar(id, v, y, max);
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

    /// Can be dragged. A click above or below it moves by a page.
    fn scroll_bar(&mut self, region: Id, v: Rect, y: f32, max: f32) {
        let h = (v.h * v.h / (max + v.h)).max(24.0).min(v.h);
        let free = v.h - h;
        let bar = Rect::new(v.right() - 9.0, v.y + free * (y / max), 4.0, h);
        let id = NodeId(region.0 ^ (1 << 62));
        self.spot(id, Rect::new(v.right() - 14.0, v.y, 14.0, v.h), None, Pointer::Arrow);
        let held = self.live() && self.pressed == Some(id);
        if held && let Some(p) = self.pointer {
            match self.event {
                Some(Event::Press { .. }) => {
                    self.grab = (p.1 >= bar.y && p.1 < bar.bottom()).then_some(p.1 - bar.y);
                    if self.grab.is_none() {
                        let page = (v.h - STEP).max(STEP);
                        self.scroll_to(region, if p.1 < bar.y { y - page } else { y + page });
                    }
                }
                Some(Event::Move(..)) if free > 0.0 => {
                    if let Some(grab) = self.grab {
                        self.scroll_to(region, (p.1 - grab - v.y) / free * max);
                    }
                }
                _ => {}
            }
        }
        let on = held || self.hover == Some(id);
        let color = if on { self.theme.accent } else { self.theme.selection };
        self.paint.round(bar, self.theme.radius.min(2.0), None, color);
    }

    /// Shows a dialog over the window while it is called, so call it last in
    /// a screen. Until then nothing else can be used. `text` may be empty.
    /// True when Escape was pressed. The app decides what that means.
    pub fn dialog(&mut self, title: &str, text: &str, body: impl FnOnce(&mut Ui)) -> bool {
        let t = self.theme.clone();
        let window = self.window();
        let top = self.title.map_or(0.0, |r| r.bottom()).min(window.h);
        let room = Rect::new(0.0, top, window.w, window.h - top);
        let id = self.id("dialog", title);
        self.dialogs.push(id);

        // As high as its content was the last time, if there is room.
        let w = 430f32.min(room.w - 32.0).max(room.w.min(200.0));
        let most = if room.h > 160.0 { room.h - 24.0 } else { room.h };
        let content = self.heights.get(&id).copied().unwrap_or(0.0);
        let h = content.min(most);
        let r = Rect::new(((room.w - w) / 2.0).round(), top + ((room.h - h) / 2.0).round(), w, h);

        let outside = (self.inside.replace(id), self.behind, self.disabled, self.row.take());
        let (clip, region) = (self.clip, self.region.take());
        self.disabled = false;
        self.set_clip(window);
        self.paint.shade(room, 0, t.shade);
        self.paint.round(r, t.radius, None, t.panel);
        self.behind = t.panel;

        let mut node = self.node(Role::Dialog, title, r);
        node.set_modal();
        if !text.is_empty() {
            node.set_description(text);
        }
        let stops = self.order.len();
        let area = self.begin_region(id, r, FADE);
        self.open_node(id, node);
        let pad = t.padding.min(w / 8.0);
        let start = r.y - self.scroll_of(id);
        self.area = Rect::new(r.x + pad, start + pad, (r.w - 2.0 * pad).max(0.0), f32::MAX);
        let style = Style::new(20.0, t.text).weight(800.0);
        self.lines(title, style, Role::Heading);
        self.space(12.0);
        if !text.is_empty() {
            self.lines(text, Style::new(t.text_size, t.soft), Role::Label);
            self.space(24.0);
        }
        body(self);
        let content = self.area.y - start + pad;
        self.heights.insert(id, content);
        // With only buttons it is a question.
        if self.order[stops..].iter().all(|o| o.kind != Kind::Other) {
            self.edit_node(|n| n.set_role(Role::AlertDialog));
        }
        self.end_region(area, content);
        self.close_node();
        self.paint.round(r, t.radius, Some(1.0), t.border);

        let escape = self.live() && matches!(self.event, Some(Event::Key { key: Key::Escape, .. }));
        if escape {
            self.event = None;
        }
        (self.inside, self.behind, self.disabled, self.row) = outside;
        self.region = region;
        self.set_clip(clip);
        escape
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
        self.lines(text, Style::new(self.theme.text_size, self.theme.soft), Role::Label);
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
            // A dialog is spoken as a whole when it opens.
            if self.inside.is_none() {
                node.set_live(Live::Polite);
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
        let t = self.theme.clone();
        let style = Style::new(t.text_size, t.text).weight(700.0).align(Align::Center);
        let w = self.paint.text_width(text, style).ceil() + 42.0;
        let r = self.take_inline(w, t.button_height);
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

    /// Buttons in here stand next to each other, over more lines if needed.
    pub fn row(&mut self, body: impl FnOnce(&mut Ui)) {
        self.any_row(None, body);
    }

    /// Like `row`, with `n` buttons in a line that are equally wide. When
    /// their text does not fit, they stand below each other.
    pub fn row_of(&mut self, n: u16, body: impl FnOnce(&mut Ui)) {
        self.any_row(Some(n.max(1)), body);
    }

    fn any_row(&mut self, cells: Option<u16>, body: impl FnOnce(&mut Ui)) {
        let outside = self.area;
        self.row = Some(Row { left: outside.x, width: outside.w, height: 0.0, cells });
        body(self);
        let h = self.row.take().map_or(0.0, |r| r.height);
        let used = self.area.y + h - outside.y;
        self.area = outside;
        self.take(used);
    }

    fn take_inline(&mut self, mut w: f32, h: f32) -> Rect {
        let gap = 12.0;
        let Some(row) = &mut self.row else {
            let r = self.take(h);
            return Rect { w: w.min(r.w), ..r };
        };
        if let Some(n) = row.cells.map(f32::from) {
            let cell = (row.width - gap * (n - 1.0)) / n;
            w = if w <= cell { cell } else { row.width };
        }
        let (left, width, line) = (row.left, row.width, row.height);
        row.height = line.max(h);
        // Half a point, because widths are rounded.
        if self.area.x > left && w > self.area.w + 0.5 {
            self.take(line + gap);
            (self.area.x, self.area.w) = (left, width);
        }
        let r = Rect::new(self.area.x, self.area.y, w.min(self.area.w), h);
        self.area.x += r.w + gap;
        self.area.w -= r.w + gap;
        r
    }

    /// What a switch and a choice share. `right` is the width of what comes
    /// at the end of the row.
    fn setting(&mut self, id: Id, name: &str, note: &str, right: f32) -> Rect {
        let t = self.theme.clone();
        let r = self.take(t.row_height);
        self.focusable(id, r, Kind::Other);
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

        let mut node = self.widget(Role::Switch, name, r, USE);
        node.set_toggled(if *on { Toggled::True } else { Toggled::False });
        if !note.is_empty() {
            node.set_description(note);
        }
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

        let mut node = self.widget(Role::Button, name, r, USE);
        node.set_description(value);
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
        self.focusable(id, view, Kind::Other);
        self.spot(id, view, Some(id), Pointer::Arrow);

        if self.takes_keys(id)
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
        if self.disabled {
            node.set_disabled();
        } else {
            node.add_action(Action::Focus);
        }
        let outside = self.begin_region(id, view, FADE);
        self.open_node(id, node);
        // With a picture in one line, all texts begin at the same place.
        let picture = if items.iter().any(|i| i.image.is_some()) { line - 12.0 } else { 0.0 };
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
            let w = self.paint.text_width(item.detail, small).ceil();
            self.paint.text(item.detail, inner, small);
            let place = Rect { w: inner.w - w - 14.0, ..inner };
            self.paint.text(item.text, place, Style::new(t.text_size, t.text));

            let mut node = self.widget(Role::ListBoxOption, item.text, r, &[Action::Click]);
            if !item.detail.is_empty() {
                node.set_description(item.detail);
            }
            node.set_selected(on);
            node.set_position_in_set(i + 1);
            node.set_size_of_set(items.len());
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

    /// A picture, at most `h` points high and never larger than it is. `text`
    /// tells a screen reader what is in it. Empty when it is only decoration.
    pub fn image(&mut self, image: &Image, text: &str, h: f32) {
        let (w, most) = (self.area.w.min(image.size().0 as f32), h.min(image.size().1 as f32));
        let place = image.fit(Rect::new(self.area.x, self.area.y, w.max(1.0), most.max(1.0)));
        let r = Rect { x: self.area.x, w: place.w, ..self.take(place.h) };
        self.paint.image(image, r);
        self.picture_node(text, r);
    }

    /// A code to scan, such as a QR code, `size` points wide with its border.
    /// `cells` has the rows of a square one after another, true for dark. Do
    /// not put a secret that is in the code into `text`.
    pub fn code(&mut self, cells: &[bool], text: &str, size: f32) {
        let side = cells.len().isqrt();
        if side == 0 || side * side != cells.len() {
            return;
        }
        let size = size.min(self.area.w).max(1.0);
        let r = Rect { w: size, ..self.take(size) };
        self.paint.squares(cells, side, r);
        self.picture_node(text, r);
    }

    fn picture_node(&mut self, text: &str, r: Rect) {
        if !text.is_empty() {
            let id = self.id("image", text);
            let node = self.widget(Role::Image, text, r, &[]);
            self.add_node(id, node);
        }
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
