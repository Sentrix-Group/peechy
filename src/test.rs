//! Tests a screen without a window. Widgets are found by their name.
//!
//! ```
//! use peechy::{Ui, test::Test};
//!
//! fn screen(saved: &mut bool, ui: &mut Ui) {
//!     *saved |= ui.primary("Save");
//!     ui.status(if *saved { "Saved." } else { "" });
//! }
//!
//! let mut t = Test::new(false, screen);
//! t.click("Save");
//! assert!(t.has("Saved.") && t.state);
//! ```

use crate::headless::Headless;
use crate::ui::{Command, Id, bounds};
use crate::{Error, Event, Rect, Ui, Window};
use accesskit::{Node, Role, Toggled};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A key of the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Key {
    /// To the next widget, or back with Shift.
    Tab,
    /// Presses a button, or makes a new line.
    Enter,
    /// Presses a button or a switch.
    Space,
    /// Closes a dialog or a menu.
    Escape,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// To the start.
    Home,
    /// To the end.
    End,
    /// Up by what fits.
    PageUp,
    /// Down by what fits.
    PageDown,
    /// Removes what is before the cursor.
    Backspace,
    /// Removes what is after the cursor.
    Delete,
    /// The menu key, or Shift+F10.
    Menu,
    /// A letter or digit, for shortcuts.
    Char(char),
    /// One of the keys F1, F2 and so on.
    F(u8),
}

/// Keys that are held while another one is pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Mods {
    /// Shift.
    pub shift: bool,
    /// Ctrl, or Command on a Mac.
    pub command: bool,
    /// Moves by word: Ctrl, or Option on a Mac.
    pub word: bool,
    /// Alt, or Option on a Mac.
    pub alt: bool,
}

impl Mods {
    /// No other key.
    pub const NONE: Self = Self { shift: false, command: false, word: false, alt: false };
    /// Shift.
    pub const SHIFT: Self = Self { shift: true, ..Self::NONE };
    /// Ctrl, for shortcuts and to move by word.
    pub const CTRL: Self = Self { command: true, word: true, ..Self::NONE };
}

type Screen<S> = Box<dyn FnMut(&mut S, &mut Ui)>;

/// A state, its screen, and a window that is not there. It is used like a
/// person would, and draws after every step.
///
/// Methods that take a name panic when there is no widget with it. A widget
/// that is out of view is scrolled into view first.
pub struct Test<S> {
    /// What the app knows. Call [`Test::draw`] after a change.
    pub state: S,
    ui: Headless,
    screen: Screen<S>,
    closed: bool,
    hidden: bool,
}

impl<S> Test<S> {
    /// In a window of the usual size.
    pub fn new(state: S, screen: impl FnMut(&mut S, &mut Ui) + 'static) -> Self {
        Self::window(Window::new("Test"), 1.0, state, screen)
    }

    /// In this window. `scale` is the number of pixels in a point.
    pub fn window(
        window: Window,
        scale: f32,
        state: S,
        screen: impl FnMut(&mut S, &mut Ui) + 'static,
    ) -> Self {
        let mut new = Self {
            state,
            ui: Headless::new(window, scale),
            screen: Box::new(screen),
            closed: false,
            hidden: false,
        };
        new.ui.ui.still = true;
        new.draw();
        new
    }

    /// Draws the screen again.
    pub fn draw(&mut self) {
        self.ui.draw(|ui| (self.screen)(&mut self.state, ui));
        for c in self.ui.commands() {
            match c {
                Command::Close => self.closed = true,
                Command::Hide => self.hidden = true,
                Command::Show => self.hidden = false,
                _ => {}
            }
        }
    }

    fn event(&mut self, e: Event) {
        self.ui.event(e, |ui| (self.screen)(&mut self.state, ui));
        self.draw();
    }

    // ---- Looking ---------------------------------------------------------

    /// A widget, a line or a text says exactly this. Behind an open dialog
    /// nothing is found.
    pub fn has(&self, name: &str) -> bool {
        self.ui.tree().nodes.iter().any(|(_, n)| n.label() == Some(name) || n.value() == Some(name))
    }

    /// It can be used.
    pub fn enabled(&self, name: &str) -> bool {
        !self.node(name).1.is_disabled()
    }

    /// A switch is on, or a tab or line is chosen.
    pub fn is_on(&self, name: &str) -> bool {
        let n = self.node(name).1;
        n.toggled() == Some(Toggled::True) || n.is_selected() == Some(true)
    }

    /// The text of a field, a number such as `25%` of a progress bar, or what
    /// a screen reader says after the name of another widget.
    pub fn value(&self, name: &str) -> String {
        let n = self.node(name).1;
        let number = n.numeric_value().map(|v| format!("{v}%"));
        n.value().map(str::to_owned).or(number).or(n.description().map(str::to_owned)).unwrap_or_default()
    }

    /// The keys of a widget, as a menu or its tooltip shows them.
    pub fn shortcut(&self, name: &str) -> String {
        self.node(name).1.keyboard_shortcut().unwrap_or_default().to_owned()
    }

    /// The name of the widget that gets the keys, or of the window.
    pub fn focus(&self) -> String {
        let tree = self.ui.tree();
        let node = tree.nodes.iter().find(|n| n.0 == tree.focus);
        node.and_then(|n| n.1.label()).unwrap_or_default().to_owned()
    }

    /// The place of a widget in the window.
    pub fn place(&self, name: &str) -> Rect {
        let b = self.node(name).1.bounds().unwrap_or(bounds(Rect::default()));
        Rect::new(b.x0 as f32, b.y0 as f32, b.width() as f32, b.height() as f32)
    }

    /// The window was closed.
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// The app hid the window with [`Ui::hide`].
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// When the screen wants to be drawn again by itself. None means that the
    /// window rests.
    pub fn next_draw(&self) -> Option<Duration> {
        self.ui.next_draw()
    }

    /// Width and height in pixels, and four bytes for each: red, green, blue
    /// and 255.
    pub fn pixels(&self) -> (u32, u32, &[u8]) {
        self.ui.pixels()
    }

    /// Writes what the window shows to a file.
    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        self.ui.save_png(path)
    }

    /// A list can have the name of its heading, and a page that of its tab.
    /// Of two that are the same the last counts, because a dialog comes after
    /// its button.
    fn node(&self, name: &str) -> (Id, Node) {
        let nodes = self.ui.tree().nodes;
        let mut names: Vec<_> = nodes.iter().filter_map(|n| n.1.label()).map(str::to_owned).collect();
        let rank = |n: &Node| match n.role() {
            Role::ScrollView | Role::Window => 0,
            Role::Heading => 1,
            _ => 2,
        };
        let found = nodes.into_iter().filter(|n| n.1.label() == Some(name)).max_by_key(|n| rank(&n.1));
        names.dedup();
        found.unwrap_or_else(|| panic!("no widget {name:?}, only {names:?}"))
    }

    // ---- Using -----------------------------------------------------------

    fn point_at(&mut self, name: &str) {
        let id = self.node(name).0;
        self.ui.reveal(id);
        self.draw();
        let r = self.place(name);
        self.move_to(r.x + r.w / 2.0, r.y + r.h / 2.0);
    }

    /// A click in the middle of a widget.
    pub fn click(&mut self, name: &str) {
        self.point_at(name);
        self.press();
    }

    /// A click where the pointer is, see [`Test::move_to`].
    pub fn press(&mut self) {
        self.hold();
        self.release();
    }

    /// The button of the mouse goes down where the pointer is. Move it then to
    /// drag, or let time go by to hold it.
    pub fn hold(&mut self) {
        self.event(Event::Press { clicks: 1 });
    }

    /// The button of the mouse goes up.
    pub fn release(&mut self) {
        self.event(Event::Release);
    }

    /// A click with the other button, for a context menu.
    pub fn right_click(&mut self, name: &str) {
        self.point_at(name);
        self.event(Event::Menu);
    }

    /// Moves the pointer to a place in the window, in points.
    pub fn move_to(&mut self, x: f32, y: f32) {
        self.event(Event::Move(x, y));
    }

    /// Turns the wheel. Above 0 the content goes up.
    pub fn scroll(&mut self, points: f32) {
        self.event(Event::Wheel(points));
    }

    /// Presses a key.
    pub fn key(&mut self, key: Key, mods: Mods) {
        self.event(Event::Key { key, mods, repeat: false });
    }

    /// Types text where the focus is.
    pub fn write(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\n' => self.key(Key::Enter, Mods::NONE),
                ' ' => self.key(Key::Space, Mods::NONE),
                c => self.key(Key::Char(c), Mods::NONE),
            }
            if c != '\n' {
                self.event(Event::Text(c.into()));
            }
        }
    }

    /// Holds files over the window, or no longer.
    pub fn hold_files(&mut self, over: bool) {
        self.event(Event::FilesOver(over));
    }

    /// Drops a file on the window.
    pub fn drop_file(&mut self, path: impl Into<PathBuf>) {
        self.event(Event::File(path.into()));
    }

    /// Asks to close the window, as its button does.
    pub fn close(&mut self) {
        self.event(Event::Close);
    }

    /// Lets time go by at once, for the screen only. Work in a
    /// [`Task`](crate::Task) does not notice; for that there is
    /// [`Test::wait_for`].
    pub fn wait(&mut self, time: Duration) {
        self.ui.wait(time);
        self.draw();
    }

    /// Waits until the state is like this, and draws when a thread asks for
    /// it. Panics after 20 seconds.
    pub fn wait_for(&mut self, done: impl Fn(&S) -> bool) {
        let start = Instant::now();
        while !done(&self.state) {
            assert!(start.elapsed() < Duration::from_secs(20), "waited too long");
            if self.ui.wakes() > 0 {
                self.draw();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.draw();
    }

    /// Lets colours and switches glide, as in a window. Without it every
    /// picture shows how it ends. With it, [`Test::wait`] goes through the
    /// steps.
    pub fn animate(&mut self, yes: bool) {
        self.ui.ui.still = !yes;
        self.draw();
    }

    /// The system becomes dark or light.
    pub fn dark(&mut self, yes: bool) {
        self.ui.ui.dark = yes;
        self.draw();
    }

    /// Another size, in points.
    pub fn resize(&mut self, w: f32, h: f32, scale: f32) {
        self.ui.resize(w, h, scale);
        self.draw();
    }

    /// The text on the clipboard, which is only for this test.
    pub fn clipboard(&mut self) -> String {
        self.ui.clipboard()
    }

    /// Puts text on the clipboard.
    pub fn set_clipboard(&mut self, text: &str) {
        self.ui.set_clipboard(text);
    }
}
