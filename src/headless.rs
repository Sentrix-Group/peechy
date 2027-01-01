use crate::clipboard::Clipboard;
use crate::ui::{Command, Id};
use crate::{Event, Ui, Waker, Window};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{path::Path, sync::Arc, time::Duration};

/// A screen without a window.
pub(crate) struct Headless {
    pub ui: Ui,
    wakes: Arc<AtomicUsize>,
}

impl Headless {
    pub fn new(window: Window, scale: f32) -> Self {
        let (w, h) = window.place.map_or(window.size, |p| (p.w, p.h));
        let wakes = Arc::new(AtomicUsize::new(0));
        let count = wakes.clone();
        let waker = Waker::new(move || _ = count.fetch_add(1, Ordering::Relaxed));
        let ui = Ui::new(window, Clipboard::Memory(Default::default()), waker);
        let mut new = Self { ui, wakes };
        new.resize(w, h, scale);
        new
    }

    /// `w` and `h` are in points.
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

    pub fn reveal(&mut self, id: Id) {
        self.ui.bring(id);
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
