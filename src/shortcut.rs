//! Keys that do something wherever the focus is.

use crate::frame::{Buttons, Words};
use crate::test::{Key, Mods};
use crate::{Ui, ui::Id};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shortcut {
    key: Key,
    mods: Mods,
}

/// How a key is written, and its sign on a Mac.
const KEYS: [(&str, Key, &str); 14] = [
    ("Enter", Key::Enter, "↩"),
    ("Space", Key::Space, "␣"),
    ("Escape", Key::Escape, "⎋"),
    ("Tab", Key::Tab, "⇥"),
    ("Backspace", Key::Backspace, "⌫"),
    ("Delete", Key::Delete, "⌦"),
    ("Home", Key::Home, "↖"),
    ("End", Key::End, "↘"),
    ("PageUp", Key::PageUp, "⇞"),
    ("PageDown", Key::PageDown, "⇟"),
    ("Left", Key::Left, "←"),
    ("Right", Key::Right, "→"),
    ("Up", Key::Up, "↑"),
    ("Down", Key::Down, "↓"),
];

impl Shortcut {
    fn parse(text: &str) -> Option<Self> {
        let mut mods = Mods::NONE;
        let mut rest = text;
        // The key itself can be a plus: `Ctrl++`.
        while let Some((name, after)) = rest.split_once('+').filter(|(a, b)| !a.is_empty() && !b.is_empty()) {
            match name {
                "Ctrl" => mods.command = true,
                "Shift" => mods.shift = true,
                "Alt" => mods.alt = true,
                _ => return None,
            }
            rest = after;
        }
        let mut letters = rest.chars();
        let key = match (letters.next()?, letters.as_str()) {
            (c, "") => Key::Char(c.to_ascii_lowercase()),
            ('F', n) if n.parse::<u8>().is_ok() => Key::F(n.parse().ok()?),
            _ => KEYS.iter().find(|k| k.0 == rest)?.1,
        };
        Some(Self { key, mods })
    }

    fn is(self, key: Key, mods: Mods) -> bool {
        // On many keyboards a sign such as + needs Shift.
        let sign = matches!(self.key, Key::Char(c) if !c.is_alphanumeric());
        self.key == key
            && self.mods.command == mods.command
            && self.mods.alt == mods.alt
            && (self.mods.shift == mods.shift || (sign && !self.mods.shift))
    }

    /// As people on this system write it.
    fn show(self, mac: bool, words: &Words) -> String {
        let name = |name: &str| {
            let other = words.keys.iter().find(|k| k.0 == name);
            other.map_or(name, |k| &k.1).to_owned()
        };
        let key = match self.key {
            Key::Char(c) => c.to_uppercase().to_string(),
            Key::F(n) => format!("F{n}"),
            key => KEYS.iter().find(|k| k.1 == key).map_or(String::new(), |k| match key {
                _ if mac => k.2.to_owned(),
                Key::Left | Key::Right | Key::Up | Key::Down => k.2.to_owned(),
                _ => name(k.0),
            }),
        };
        let Mods { shift, command, alt, .. } = self.mods;
        if mac {
            let signs = [(alt, "⌥"), (shift, "⇧"), (command, "⌘")];
            return signs.iter().filter(|s| s.0).map(|s| s.1).collect::<String>() + &key;
        }
        let parts = [(command, "Ctrl"), (alt, "Alt"), (shift, "Shift")];
        let mut all: Vec<_> = parts.iter().filter(|p| p.0).map(|p| name(p.1)).collect();
        all.push(key);
        all.join("+")
    }
}

impl Ui {
    /// Keys that use the next widget from anywhere in the window:
    /// `ui.shortcut("Ctrl+S").button("Save")`. They press a button or a line
    /// of a menu, change a switch, and bring the focus to a field or a list.
    /// Tooltips and menus show them.
    ///
    /// `Ctrl` is the Command key on a Mac. Before it can come `Shift` and
    /// `Alt`, and then a letter or digit, `F1` and so on, or `Enter`,
    /// `Space`, `Escape`, `Tab`, `Backspace`, `Delete`, `Home`, `End`,
    /// `PageUp`, `PageDown`, `Left`, `Right`, `Up` or `Down`.
    ///
    /// The widget with the focus goes first. So in a text field Ctrl+C still
    /// copies text, and a shortcut without Ctrl does not disturb typing.
    /// Behind a dialog they do nothing.
    ///
    /// # Panics
    ///
    /// In a debug build, when the keys are not written like this.
    pub fn shortcut(&mut self, keys: &str) -> &mut Self {
        self.next.shortcut = read(keys);
        self
    }

    /// True when these keys were just pressed, for something that has no
    /// widget: `if ui.pressed("Ctrl+Tab") { .. }`. See [`Ui::shortcut`].
    pub fn pressed(&mut self, keys: &str) -> bool {
        read(keys).is_some_and(|s| self.hit(s))
    }

    fn hit(&mut self, s: Shortcut) -> bool {
        let yes = self.live() && self.hotkey.is_some_and(|(key, mods)| s.is(key, mods));
        if yes {
            self.hotkey = None;
        }
        yes
    }

    /// The shortcut of the widget that is added now was pressed.
    pub(crate) fn shortcut_hit(&mut self) -> bool {
        self.now.shortcut.is_some_and(|s| self.hit(s))
    }

    /// The same for a widget that only gets the focus.
    pub(crate) fn shortcut_focus(&mut self, id: Id) {
        if self.shortcut_hit() {
            self.focus = Some(id);
            self.entered = true;
        }
    }

    /// How Ctrl with this letter is written.
    pub(crate) fn control(&self, c: char) -> String {
        self.shown(Some(Shortcut { key: Key::Char(c), mods: Mods::CTRL }))
    }

    pub(crate) fn shown(&self, shortcut: Option<Shortcut>) -> String {
        shortcut.map_or(String::new(), |s| s.show(self.buttons == Buttons::Mac, &self.words))
    }
}

fn read(keys: &str) -> Option<Shortcut> {
    let found = Shortcut::parse(keys);
    debug_assert!(found.is_some(), "peechy: {keys:?} is not a shortcut, write it like \"Ctrl+Shift+S\"");
    found
}
