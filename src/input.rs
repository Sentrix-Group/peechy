use std::path::PathBuf;

/// What can happen to a window. The window makes these, and so do tests.
#[derive(Clone, Debug)]
pub enum Event {
    Move(f32, f32),
    Leave,
    /// Main button down. `clicks` is 2 for a double click and 3 for a triple.
    Press {
        clicks: u8,
    },
    Release,
    /// The other button, for a context menu or the menu of the window.
    Menu,
    /// Points to move the content down (above 0) or up.
    Wheel(f32),
    Key {
        key: Key,
        mods: Mods,
        repeat: bool,
    },
    /// Typed text, or text from an input method that is ready.
    Text(String),
    /// Text an input method is still working on, with its cursor in bytes.
    Preedit(String, Option<(usize, usize)>),
    /// Files are held over the window, or no longer.
    FilesOver(bool),
    File(PathBuf),
    /// The window became active, or no longer.
    Active(bool),
    /// Somebody wants to close the window.
    Close,
    /// A request from a screen reader.
    Access(accesskit::ActionRequest),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Tab,
    Enter,
    Space,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    /// The menu key, or Shift+F10.
    Menu,
    /// A letter or digit, for shortcuts.
    Char(char),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mods {
    pub shift: bool,
    /// Ctrl, or Command on a Mac.
    pub command: bool,
    /// Moves by word: Ctrl, or Option on a Mac.
    pub word: bool,
    pub alt: bool,
}
