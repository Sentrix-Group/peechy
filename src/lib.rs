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
//!   [`Ui::key`], [`Ui::note`], [`Ui::hint`], [`Ui::max_length`], [`Ui::height`], [`Ui::icon`],
//!   [`Ui::shortcut`] and [`Ui::step`] work this way.
//! - What belongs to a widget comes after it: [`Ui::tooltip`] and
//!   [`Ui::context_menu`].
//!
//! A widget is known by its name. Two with the same name in one place work, but
//! when one of them goes away the other can get its focus. Put things that
//! repeat in a [`Ui::scope`] of their own. A debug build says when it happens.
//!
//! The window is light or dark as the system has it. A [`Theme`] changes
//! colours and sizes: [`Window::themes`] for both, [`Window::theme`] for one.
//!
//! There are two features of Cargo. `dbus` is on: screen readers and the look of
//! the system, on Linux. `clipboard-images` is off: `Ui::copy_image` and
//! `Ui::paste_image`.
//!
//! Slow work goes in a [`Task`], and [`mod@test`] tests a screen without a window.

#![warn(missing_docs)]

/// The code in the guide has to compile too.
#[cfg(doctest)]
#[doc = include_str!("../docs/guide.md")]
#[doc = include_str!("../docs/guide.id.md")]
#[doc = include_str!("../README.md")]
struct Guide;

mod choice;
mod clipboard;
mod editor;
mod emoji;
mod field;
mod frame;
mod geom;
mod headless;
mod icons;
mod input;
mod layout;
mod menu;
mod motion;
mod number;
mod overlay;
mod paint;
mod parts;
mod place;
mod prose;
mod shortcut;
mod system;
mod task;
pub mod test;
#[cfg(test)]
mod tests;
mod text;
mod theme;
mod toast;
mod ui;
mod waker;
mod widgets;
mod window;

pub use frame::Words;
pub use geom::Rect;
pub use icons::Icon;
pub(crate) use input::Event;
pub use number::Number;
pub use paint::{Image, Painter};
pub use place::Place;
pub use task::{Task, Worker};
pub use text::{Align, Style};
pub use theme::{Color, Theme};
pub use ui::Ui;
pub use waker::Waker;
pub use widgets::Item;
pub use window::{Error, Result, Window, WindowHandle, run};
