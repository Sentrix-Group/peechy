use crate::ui::Clipboard;
use crate::{Command, Event, Key, Mods, Theme, Ui, Waker};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{path::Path, sync::Arc, time::Duration};

/// A screen without a window, for tests and pictures.
pub struct Headless {
    ui: Ui,
    wakes: Arc<AtomicUsize>,
}

impl Headless {
    /// `w` and `h` are in points.
    pub fn new(w: f32, h: f32, scale: f32, theme: Theme) -> Self {
        let wakes = Arc::new(AtomicUsize::new(0));
        let count = wakes.clone();
        let waker = Waker::new(move || _ = count.fetch_add(1, Ordering::Relaxed));
        let ui = Ui::new("peechy", theme, Clipboard::Memory(String::new()), waker);
        let mut new = Self { ui, wakes };
        new.resize(w, h, scale);
        new
    }

    pub fn resize(&mut self, w: f32, h: f32, scale: f32) {
        self.ui.resize((w * scale).round() as u32, (h * scale).round() as u32, scale);
    }

    /// Handles an event. Says whether a new picture is needed.
    pub fn event(&mut self, event: Event, mut screen: impl FnMut(&mut Ui)) -> bool {
        self.ui.event(event, &mut screen)
    }

    pub fn draw(&mut self, mut screen: impl FnMut(&mut Ui)) {
        self.ui.waker().done();
        self.ui.draw(&mut screen);
    }

    pub fn click(&mut self, x: f32, y: f32, mut screen: impl FnMut(&mut Ui)) {
        for e in [Event::Move(x, y), Event::Press { clicks: 1 }, Event::Release] {
            self.event(e, &mut screen);
        }
        self.draw(screen);
    }

    pub fn key(&mut self, key: Key, mods: Mods, mut screen: impl FnMut(&mut Ui)) {
        self.event(Event::Key { key, mods, repeat: false }, &mut screen);
        self.draw(screen);
    }

    /// Moves the clock.
    pub fn wait(&mut self, time: Duration) {
        self.ui.time += time;
    }

    /// How long until the screen wants to be drawn again by itself.
    pub fn next_draw(&self) -> Option<Duration> {
        self.ui.wake.map(|w| w.saturating_sub(self.ui.time))
    }

    /// How often a [`Waker`] reached the window since the last time.
    pub fn wakes(&mut self) -> usize {
        self.wakes.swap(0, Ordering::Relaxed)
    }

    /// What the screen asked of its window since the last time.
    pub fn commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.ui.commands)
    }

    pub fn clipboard(&mut self) -> String {
        self.ui.clipboard.get()
    }

    pub fn set_clipboard(&mut self, text: &str) {
        self.ui.clipboard.set(text);
    }

    /// The whole tree a screen reader gets.
    pub fn tree(&self) -> accesskit::TreeUpdate {
        self.ui.tree()
    }

    /// Width and height in pixels, and RGBA bytes.
    pub fn pixels(&self) -> (u32, u32, &[u8]) {
        let p = &self.ui.paint.pixels;
        (p.width(), p.height(), p.data())
    }

    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<(), crate::Error> {
        self.ui.save_png(path.as_ref())
    }
}
