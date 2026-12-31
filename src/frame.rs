//! Our own title bar.

use crate::ui::{Command, Kind, Pointer};
use crate::{Align, Color, Event, Rect, Style, Ui, test::Key};
use accesskit::{Action, Role};

/// Below this width the title bar uses less space.
const NARROW: f32 = 640.0;
/// Width of a button of the window.
const BUTTON: f32 = 46.0;

/// The words of the library itself. A screen reader speaks them. They are
/// English unless [`Window::words`](crate::Window::words) gets others.
///
/// ```
/// let mut words = peechy::Words::default();
/// words.close = "Tutup".into();
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Words {
    /// The button that hides the window in the task bar.
    pub minimize: String,
    /// The button that makes the window as large as the screen.
    pub maximize: String,
    /// The same button when the window is that large.
    pub restore: String,
    /// The button that closes the window.
    pub close: String,
}

impl Default for Words {
    fn default() -> Self {
        let [minimize, maximize, restore, close] =
            ["Minimize", "Maximize", "Restore", "Close"].map(str::to_owned);
        Self { minimize, maximize, restore, close }
    }
}

impl Ui {
    /// The title bar and an empty page. The name comes later, because tabs
    /// may need its place.
    pub(crate) fn start_frame(&mut self) {
        let t = self.theme.clone();
        let r = self.take(t.title_height);
        self.title = Some(r);
        self.paint.fill(r, t.panel);
        self.paint.fill(Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), t.line);

        // Not in the Tab order, the system has keys for these.
        let w = &self.words;
        let max = if self.maximized { &w.restore } else { &w.maximize };
        let names = [w.minimize.clone(), max.clone(), w.close.clone()];
        let commands = [Command::Minimize, Command::Maximize, Command::Close];
        for (i, (name, command)) in names.iter().zip(commands).enumerate() {
            let x = r.right() - BUTTON * (3 - i) as f32;
            self.window_button(name, command, Rect::new(x, r.y, BUTTON, r.h - 1.0));
        }
        self.start_page(self.area, 0, "");
    }

    pub(crate) fn end_frame(&mut self) {
        self.end_page();
        if let Some(r) = self.title.filter(|_| !self.named) {
            self.brand(r, true);
        }
    }

    /// The icon and the name. Gives where they end.
    fn brand(&mut self, r: Rect, name: bool) -> f32 {
        self.named = true;
        let mut x = 14.0;
        if let Some(icon) = &self.icon {
            self.paint.image(icon, icon.fit(Rect::new(x, ((r.h - 20.0) / 2.0).round(), 20.0, 20.0)));
            x += 30.0;
        }
        if name {
            let style = Style::new(15.0, self.theme.soft).weight(800.0);
            let w = self.paint.text_width(&self.name, style) + 1.0;
            let w = w.min(r.right() - 3.0 * BUTTON - x - 8.0);
            self.paint.text(&self.name, Rect::new(x, 0.0, w, r.h - 2.0), style);
            x += w + 14.0;
        }
        x
    }

    /// Puts tabs in the title bar and changes `chosen` when one is picked.
    /// Call it first, and show what belongs to `chosen` after it. Every tab
    /// has its own place to scroll.
    pub fn title_tabs(&mut self, names: &[&str], chosen: &mut usize) {
        self.now = std::mem::take(&mut self.next);
        let Some(r) = self.title else { return };
        // The page starts again below, as the page of this tab.
        let view = self.page_is_empty().then(|| self.cut_page());
        let t = self.theme.clone();
        let narrow = r.w < NARROW;
        let clip = self.clip;
        self.set_clip(self.window());
        let (left, right) = (self.brand(r, !narrow), r.right() - 3.0 * BUTTON);
        let (pad, gap, size) = if narrow { (9.0, 0.0, 13.0) } else { (14.0, 4.0, 13.5) };
        let style = Style::new(size, t.dim).weight(700.0).align(Align::Center);
        let width = |m: &&str| self.paint.text_width(m, style).ceil() + 2.0 * pad;
        let widths: Vec<f32> = names.iter().map(width).collect();
        let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
        let mut x = left + ((right - left - total) / 2.0).max(0.0);
        let all = Rect::new(x, r.y, total.min(right - x).max(0.0), r.h - 1.0);

        // One stop for Tab, the arrows go through it.
        let menu = self.id("tabs", "");
        if self.takes_keys(menu)
            && let Some(Event::Key { key, .. }) = self.event
        {
            let last = names.len().saturating_sub(1);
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
        // It does not scroll with the page.
        let region = self.region.take();
        self.focusable(menu, all, Kind::Other);
        self.region = region;
        let name = self.name.clone();
        let node = self.widget(Role::TabList, &name, all, &[Action::Focus]);
        self.set_clip(self.clip.intersect(all));
        self.open_node(menu, node);
        for (i, (name, w)) in names.iter().zip(widths).enumerate() {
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
        if let Some(view) = view {
            self.start_page(view, 1 + *chosen as u64, names.get(*chosen).copied().unwrap_or_default());
        }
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
            Command::Close if hover => (Color::hex(0xc42b1c), Color::hex(0xffffff)),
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
}
