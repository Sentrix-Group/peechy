# Changelog

Nothing is released yet. Take peechy from git, and expect that names still change.

## Unreleased

### Added

- Buttons, switches, checkboxes, radio buttons, dropdowns, lists, menus, dialogs, tooltips,
  tabs, sliders, parts that fold, a progress bar and a spinner.
- Fields for text, several lines, numbers, passwords and searching. A right click cuts,
  copies and pastes.
- Text that can be selected, and links that only lead to web and mail addresses.
- Short messages at the bottom of the window, with a button to undo.
- 43 icons, and icons of your own. Emoji in colour.
- A light, a dark and a pixel theme, with an accent colour of your own.
- Keyboard shortcuts, and everything by keyboard. A tree for screen readers, which also
  tells what is selected in a text.
- `max_length` for text fields. Without it a field of one line takes 4096 characters, and a
  text area a million.
- A window with its own title bar that remembers its place, can hide for the tray, and
  shows its icon in the task bar of Windows and X11.
- Text and files on the clipboard, pictures with the feature `clipboard-images`, and files
  dropped on the window.
- Work in a thread, with progress and a way to stop it.
- Tests of a screen without a window.
- A guide in English and Indonesian.

### Changed

- Long words go on in the next line, and an address no longer breaks after `https://`.
- What an app adds with `context_menu` to a text field comes below Cut, Copy and Paste.
- On a Mac the system draws the frame: round corners, a shadow and the real buttons. The
  pixel theme keeps its own.
- Fewer crates of others: 201 on Linux, 101 on Windows and 104 on a Mac. `copy_image` and
  `paste_image` now need the feature `clipboard-images`, and `dbus` can be turned off.
- Of `Window::theme` and `Window::themes` the last one counts.
- A short message does not cover the widget with the focus.
- `text_with_links` finds at most 1000 links, of up to 4096 bytes each.

### Fixed

- Typing in a long text area was slow, and pasting a very long word, accents or only line
  breaks could stop the window. A change now costs the same in every text.
- Text with many brackets, accents or links could stop the window, and text with more than
  65535 groups of emoji ended the app.
