//! A small desktop UI library. An early sample, not ready for real use.
//!
//! The app owns its state. For every event and every picture the library calls
//! one function of the app, which names its widgets from top to bottom:
//!
//! ```no_run
//! let mut sound = true;
//! let window = peechy::Window::new("Example", 760.0, 560.0);
//! peechy::run(window, peechy::Theme::pixel(), move |ui| {
//!     ui.heading("Settings");
//!     ui.switch("Sound", "", &mut sound);
//!     if ui.primary("Close") {
//!         ui.close();
//!     }
//! })
//! .unwrap();
//! ```

mod field;
mod geom;
mod headless;
mod input;
mod overlay;
mod paint;
mod text;
mod theme;
mod ui;
mod waker;
mod widgets;
mod window;

pub use accesskit;
pub use geom::Rect;
pub use headless::Headless;
pub use input::{Event, Key, Mods};
pub use overlay::MenuItem;
pub use paint::{Image, Painter};
pub use text::{Align, Style};
pub use theme::{Color, Theme};
pub use ui::{Command, Edge, Id, Ui};
pub use waker::Waker;
pub use widgets::{Item, TitleBar};
pub use window::{Error, Window, run};
