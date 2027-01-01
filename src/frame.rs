//! Our own title bar.

use crate::motion::Part;
use crate::ui::{Command, Kind, Pointer};
use crate::{Align, Color, Rect, Style, Ui};
use accesskit::{Action, Role};

/// How high macOS 26 makes its title bar, with the buttons in the middle of
/// that. Before it was 28.
const MAC_TITLE: f32 = 32.0;
/// Below this width the title bar uses less space.
const NARROW: f32 = 640.0;

/// How the buttons of a window look. People know them from their system.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Buttons {
    /// Wide, up to the corner.
    Windows,
    /// Round places at the right.
    Linux,
    /// Three small discs at the left.
    Mac,
}

impl Buttons {
    pub fn of_system() -> Self {
        match () {
            () if cfg!(target_os = "macos") => Self::Mac,
            () if cfg!(windows) => Self::Windows,
            () => Self::Linux,
        }
    }

    /// Width of the place for one of them, and the room beside them.
    fn size(self) -> (f32, f32) {
        match self {
            Self::Windows => (46.0, 0.0),
            Self::Linux => (34.0, 7.0),
            Self::Mac => (20.0, 12.0),
        }
    }
}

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
    /// The button in a password field that shows the password.
    pub show: String,
    /// The same button when the password is shown.
    pub hide: String,
    /// The button that empties a search field.
    pub clear: String,
    /// The button that makes a number smaller.
    pub less: String,
    /// The button that makes a number larger.
    pub more: String,
    /// In the menu of a text field.
    pub cut: String,
    /// In the menu of a text field, and of text that can be selected.
    pub copy: String,
    /// In the menu of a text field.
    pub paste: String,
    /// In the same menus as `copy`.
    pub select_all: String,
    /// Between a number and its decimals. Both a point and a comma can be
    /// typed.
    pub decimal: char,
    /// Other names for keys in shortcuts, such as `("Ctrl", "Strg")`.
    pub keys: Vec<(String, String)>,
}

impl Default for Words {
    fn default() -> Self {
        let [minimize, maximize, restore, close] =
            ["Minimize", "Maximize", "Restore", "Close"].map(str::to_owned);
        let [show, hide, clear, less, more] = ["Show", "Hide", "Clear", "Less", "More"].map(str::to_owned);
        let [cut, copy, paste, select_all] = ["Cut", "Copy", "Paste", "Select all"].map(str::to_owned);
        Self {
            minimize,
            maximize,
            restore,
            close,
            show,
            hide,
            clear,
            less,
            more,
            cut,
            copy,
            paste,
            select_all,
            decimal: '.',
            keys: Vec::new(),
        }
    }
}

impl Ui {
    /// The title bar and an empty page. The name comes later, because tabs
    /// may need its place.
    pub(crate) fn start_frame(&mut self) {
        let t = self.theme.clone();
        let r = self.take(t.title_height);
        self.title = Some(r);
        if t.pixel {
            self.paint.fill(r, t.panel);
            self.paint.fill(Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), t.line);
        }
        self.start_page(self.area, 0, "");
    }

    pub(crate) fn end_frame(&mut self) {
        self.end_page();
        let Some(r) = self.title else { return };
        if !self.named {
            let h = if self.native { MAC_TITLE } else { r.h };
            self.brand(Rect { h, ..r }, true);
        }
        if !self.native {
            self.window_buttons(r);
        }
        // Windows draws the edge of a window itself, and a Mac its shadow.
        if self.buttons == Buttons::Linux && !self.theme.pixel && !self.maximized {
            let t = &self.theme;
            let edge = t.line.with(t.text, 0.12);
            self.paint.frame(self.window(), 0.7, edge);
        }
    }

    /// How they look with this theme.
    fn button_look(&self) -> Buttons {
        if self.theme.pixel && !self.native { Buttons::Windows } else { self.buttons }
    }

    /// Where the title bar is free: between these.
    fn free_title(&self, r: Rect) -> (f32, f32) {
        let look = self.button_look();
        let (w, side) = look.size();
        let all = 3.0 * w + side;
        if look == Buttons::Mac { (all + 8.0, r.right() - 8.0) } else { (0.0, r.right() - all) }
    }

    fn window_buttons(&mut self, r: Rect) {
        let look = self.button_look();
        // Not in the Tab order, the system has keys for these.
        let w = &self.words;
        let max = if self.maximized { &w.restore } else { &w.maximize };
        let names = [w.minimize.clone(), max.clone(), w.close.clone()];
        let commands = [Command::Minimize, Command::Maximize, Command::Close];
        let (w, side) = look.size();
        for (i, (name, command)) in names.iter().zip(commands).enumerate() {
            let x = match look {
                Buttons::Mac => side + w * [1.0, 2.0, 0.0][i],
                _ => r.right() - side - w * (3 - i) as f32,
            };
            let h = if self.theme.pixel { r.h - 1.0 } else { r.h };
            self.window_button(name, command, Rect::new(x, r.y, w, h), look);
        }
    }

    /// The icon and the name. Gives where they end.
    fn brand(&mut self, r: Rect, name: bool) -> f32 {
        self.named = true;
        let t = self.theme.clone();
        let (left, right) = self.free_title(r);
        let mut x = left + 14.0;
        if let Some(icon) = &self.icon {
            self.paint.image(icon, icon.fit(Rect::new(x, ((r.h - 20.0) / 2.0).round(), 20.0, 20.0)));
            x += if t.pixel { 30.0 } else { 28.0 };
        }
        if name {
            let (style, h) = match t.pixel {
                true => (Style::new(15.0, t.soft).weight(800.0), r.h - 2.0),
                false => {
                    let color = if self.active { t.text } else { t.dim };
                    (Style::new(13.0, color).weight(600.0), r.h)
                }
            };
            let w = self.paint.text_width(&self.name, style) + 1.0;
            let mut right = right;
            if let Some(side) = self.side_title {
                // Above the side, where its texts begin.
                if self.button_look() != Buttons::Mac {
                    x += t.padding / 2.0;
                }
                right = side;
            } else if self.button_look() != Buttons::Windows && self.icon.is_none() {
                // In the middle, as on these systems.
                x = ((r.w - w) / 2.0).min(right - w - 8.0).max(x);
            }
            let w = w.min(right - x - 8.0);
            self.paint.text(&self.name, Rect::new(x, 0.0, w, h), style);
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
        // Without an icon the tabs say enough.
        let name = !narrow && (t.pixel || self.icon.is_some());
        let (left, right) = (self.brand(r, name), self.free_title(r).1);
        let (pad, gap, size) = if narrow { (9.0, 0.0, 13.0) } else { (14.0, 4.0, 13.5) };
        let weight = if t.pixel { 700.0 } else { 500.0 };
        let style = Style::new(size, t.dim).weight(weight).align(Align::Center);
        let width = |m: &&str| self.paint.text_width(m, style).ceil() + 2.0 * pad;
        let widths: Vec<f32> = names.iter().map(width).collect();
        let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
        let mut x = match t.pixel {
            true => left + ((right - left - total) / 2.0).max(0.0),
            // In the middle of the window when there is room for it.
            false => ((r.w - total) / 2.0).min(right - total).max(left),
        };
        let all = Rect::new(x, r.y, total.min(right - x).max(0.0), r.h - 1.0);

        // One stop for Tab, the arrows go through it.
        let menu = self.id("tabs", "");
        self.tab_keys(menu, chosen, names.len());
        // It does not scroll with the page.
        let region = self.region.take();
        self.focusable(menu, all, Kind::Other);
        self.region = region;
        let name = self.name.clone();
        let node = self.widget(Role::TabList, &name, all, &[Action::Focus]);
        self.set_clip(self.clip.intersect(all));
        self.open_node(menu, node);
        if !t.pixel && *chosen < widths.len() {
            // One place that slides to the chosen tab.
            let before: f32 = widths[..*chosen].iter().map(|w| w + gap).sum();
            let from = self.glide(menu, Part::X, before, 160);
            let w = self.glide(menu, Part::Width, widths[*chosen], 160);
            let place = Rect::new(x + from, r.y + (r.h - 30.0) / 2.0, w, 30.0);
            self.paint.round(place, t.radius, None, t.tint);
        }
        for (i, (name, w)) in names.iter().zip(widths).enumerate() {
            let tab = Rect::new(x, r.y, w, r.h - 1.0);
            let id = self.id("tab", name);
            self.spot(id, tab, Some(menu), Pointer::Hand);
            if self.activated(id) {
                *chosen = i;
            }
            let on = *chosen == i;
            if t.pixel {
                let color = if on || self.hover == Some(id) { t.text } else { t.dim };
                self.paint.text(name, Rect::new(x, 2.0, w, r.h - 8.0), Style { color, ..style });
            } else {
                let (hover, press) = self.touch(id);
                let place = Rect::new(x, r.y + (r.h - 30.0) / 2.0, w, 30.0);
                if !on {
                    self.paint.wash(place, t.radius, t.text, 0.045 * hover + 0.05 * press);
                }
                let color = if on { t.text } else { t.dim.with(t.text, hover) };
                self.paint.text(name, place, Style { color, ..style });
                if on && self.shows_focus(menu) {
                    self.paint.round(place, t.radius, Some(2.0), t.focus);
                }
            }
            if on && !t.pixel {
                self.edit_node(|n| n.set_active_descendant(id));
            } else if on {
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

    fn window_button(&mut self, name: &str, command: Command, b: Rect, look: Buttons) {
        let t = self.theme.clone();
        let id = self.id("window button", name);
        self.always_spot(id, b, None, Pointer::Arrow);
        if self.always_activated(id) {
            match command {
                Command::Close => self.ask_close = true,
                _ => self.commands.push(command),
            }
        }
        let close = command == Command::Close;
        match look {
            Buttons::Mac => self.disc(command, b),
            _ => {
                let red = close && look == Buttons::Windows;
                let to = if red { Color::hex(0xc42b1c) } else { t.text };
                let rest =
                    if t.pixel { t.soft } else { t.soft.with(t.dim, if self.active { 0.0 } else { 1.0 }) };
                let hover = self.hover == Some(id);
                let (hover, press) = if t.pixel { (f32::from(u8::from(hover)), 0.0) } else { self.touch(id) };
                let strong = if red { hover * (1.0 - 0.15 * press) } else { 0.07 * hover + 0.06 * press };
                match look {
                    Buttons::Linux => {
                        let d = 26.0;
                        let place = Rect::new(b.x + (b.w - d) / 2.0, b.y + (b.h - d) / 2.0, d, d);
                        self.paint.wash(place, d / 2.0, to, strong);
                    }
                    _ if t.pixel && !close => self.paint.fill(b, t.panel.with(t.line, hover)),
                    _ => self.paint.wash(b, 0.0, to, strong),
                }
                let color = if red { rest.with(Color::hex(0xffffff), hover) } else { rest };
                self.window_sign(command, b, color);
            }
        }
        let mut node = self.node(Role::Button, name, b);
        node.add_action(Action::Click);
        self.add_node(id, node);
    }

    fn window_sign(&mut self, command: Command, b: Rect, color: Color) {
        let i = Rect::new(
            b.x + ((b.w - 10.0) / 2.0).round(),
            ((b.h - if self.theme.pixel { 9.0 } else { 10.0 }) / 2.0).round(),
            10.0,
            10.0,
        );
        match command {
            Command::Minimize => {
                // As thick as the others at every scale.
                let s = self.paint.scale;
                let y = ((i.y + 5.0) * s).floor() / s;
                self.paint.fill(Rect::new(i.x, y, 10.0, s.floor().max(1.0) / s), color);
            }
            Command::Maximize if self.maximized => {
                self.paint.frame(Rect::new(i.x, i.y + 2.0, 8.0, 8.0), 1.0, color);
                // The part of the other one that is not behind it.
                self.paint.fill(Rect::new(i.x + 2.0, i.y, 8.0, 1.0), color);
                self.paint.fill(Rect::new(i.x + 9.0, i.y, 1.0, 8.0), color);
            }
            Command::Maximize => self.paint.frame(i, 1.0, color),
            _ => {
                self.paint.line(&[(i.x, i.y), (i.right(), i.bottom())], 1.0, color);
                self.paint.line(&[(i.right(), i.y), (i.x, i.bottom())], 1.0, color);
            }
        }
    }

    /// A button of a Mac. The sign in it comes when the pointer is near.
    fn disc(&mut self, command: Command, b: Rect) {
        let t = &self.theme;
        let near = self.pointer.is_some_and(|(x, y)| x < 80.0 && y < b.h);
        let color = match command {
            _ if !self.active && !near => t.line.with(t.dim, 0.3),
            Command::Close => Color::hex(0xff5f57),
            Command::Minimize => Color::hex(0xfebc2e),
            _ => Color::hex(0x28c840),
        };
        let r = Rect::new(b.x + 4.0, ((b.h - 12.0) / 2.0).round(), 12.0, 12.0);
        self.paint.round(r, 6.0, None, color);
        self.paint.round(r, 6.0, Some(1.0), color.with(Color::hex(0), 0.12));
        if !near {
            return;
        }
        let ink = color.with(Color::hex(0), 0.6);
        let (x, y) = (r.x + 6.0, r.y + 6.0);
        match command {
            Command::Close => {
                self.paint.line(&[(x - 2.2, y - 2.2), (x + 2.2, y + 2.2)], 1.2, ink);
                self.paint.line(&[(x + 2.2, y - 2.2), (x - 2.2, y + 2.2)], 1.2, ink);
            }
            Command::Minimize => self.paint.line(&[(x - 3.0, y), (x + 3.0, y)], 1.2, ink),
            _ => {
                self.paint.line(&[(x - 3.0, y), (x + 3.0, y)], 1.2, ink);
                self.paint.line(&[(x, y - 3.0), (x, y + 3.0)], 1.2, ink);
            }
        }
    }
}
