//! Simple native UI for desktop apps. An early version.
//!
//! The app owns its state. For every event and every picture the library calls
//! one function of the app, which names its widgets from top to bottom:
//!
//! ```no_run
//! fn main() -> peechy::Result {
//!     let mut name = String::new();
//!     let mut greeting = String::new();
//!     peechy::run("Hello", move |ui| {
//!         ui.title("Hello");
//!         ui.text_field("Your name", &mut name);
//!         if ui.primary("Greet") {
//!             greeting = format!("Hello, {name}!");
//!         }
//!         ui.status(&greeting);
//!     })
//! }
//! ```
//!
//! The window has a title bar with its buttons, and the page scrolls when it
//! has to. Three rules help to remember the rest:
//!
//! - The name comes first and then the value: `ui.switch("Sound", &mut on)`.
//! - What is extra goes in front: `ui.note("At night too").switch(..)`.
//!   [`Ui::key`], [`Ui::note`], [`Ui::hint`] and [`Ui::height`] work this way.
//! - What belongs to a widget comes after it: [`Ui::tooltip`] and
//!   [`Ui::context_menu`].
//!
//! The window is light or dark as the system has it. A [`Theme`] changes
//! colours and sizes: [`Window::themes`] for both, [`Window::theme`] for one.
//!
//! Slow work goes in a [`Task`], and [`mod@test`] tests a screen without a window.

#![warn(missing_docs)]

mod field;
mod frame;
mod geom;
mod headless;
mod input;
mod layout;
mod motion;
mod overlay;
mod paint;
mod task;
pub mod test;
#[cfg(test)]
mod tests;
mod text;
mod theme;
mod ui;
mod waker;
mod widgets;
mod window;

pub use frame::Words;
pub use geom::Rect;
pub(crate) use input::Event;
pub use paint::{Image, Painter};
pub use task::{Task, Worker};
pub use text::{Align, Style};
pub use theme::{Color, Theme};
pub use ui::Ui;
pub use waker::Waker;
pub use widgets::Item;
pub use window::{Error, Result, Window, run};
