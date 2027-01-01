# Guide

From an empty window to a small app that keeps its data. [Bahasa Indonesia](guide.id.md)

Every block of code here is compiled in the tests, except the ones about
[what the system does](#what-the-system-does). Those need other crates, and
each says what was tried.

## The first window

peechy is not on crates.io yet, so take it from git:

```sh
cargo new notes
cd notes
cargo add peechy --git https://github.com/Sentrix-Group/peechy
```

It needs Rust 1.96 or newer. Put this in `src/main.rs`, in place of what is there:

```rust,no_run
fn main() -> peechy::Result {
    peechy::run("Hello", |ui| {
        ui.title("Hello");
        ui.text("This is a window.");
    })
}
```

Start it with `cargo run`. The first build takes some minutes, and later ones
seconds. All examples here are whole programs, so each can go in `src/main.rs`
like this one.

A build for trying things out draws slowly. When that is in your way, add this to
`Cargo.toml`. The first build then takes about twice as long:

```toml
[profile.dev]
opt-level = 1
```

`cargo run --release` is the fastest, and what you give to others.

peechy calls your function for every picture and for every event, such as a click.
Each time it names all widgets from top to bottom. So it has to be quick.
At rest it is not called, and the app uses no CPU.

## Your data

Your app keeps its own data. A widget gets it with `&mut` and changes it:

```rust,no_run
fn main() -> peechy::Result {
    let (mut name, mut loud, mut copies) = (String::new(), true, 1);
    peechy::run("Settings", move |ui| {
        ui.text_field("Name", &mut name);
        ui.switch("Sound", &mut loud);
        ui.number("Copies", &mut copies, 1..=99);
        if ui.primary("Save") {
            println!("{name} {loud} {copies}");
        }
    })
}
```

A widget also tells at once what happened. `ui.primary("Save")` is true in the one
call in which it was pressed, and `ui.switch(..)` when it was just changed.

Three rules help to find the rest:

- The name comes first, then the value.
- What is extra goes in front: `ui.hint("Optional").text_field("City", &mut city)`.
- What belongs to a widget comes after it: `ui.tooltip("Ctrl and a click works too")`.

## Where things go

Widgets stand below each other. The page scrolls by itself when it has to.

```rust,no_run
fn main() -> peechy::Result {
    let (mut first, mut last, mut page) = (String::new(), String::new(), Some(0));
    let (mut part, mut more, mut port) = (0, false, 8080u16);
    peechy::run("Places", move |ui| {
        // A list at the left, and the rest beside it.
        ui.side(180.0, |ui| {
            ui.list("Pages", 2, &mut page, |i| peechy::Item::new(["People", "Server"][i]));
        });
        // Next to each other, each as wide as it is.
        ui.row(|ui| {
            ui.primary("Save");
            ui.button("Cancel");
        });
        // Two that are equally wide.
        ui.columns(2, |ui| {
            ui.text_field("First name", &mut first);
            ui.text_field("Last name", &mut last);
        });
        ui.tabs("Server", &mut part, &["General", "Log"]);
        ui.fold("More settings", &mut more, |ui| {
            ui.number("Port", &mut port, 1024..=65535);
        });
    })
}
```

A widget is known by its name. When a screen repeats the same widgets, give each
group a key that stays with it, such as its number in a database:

```rust,no_run
fn main() -> peechy::Result {
    let mut people = vec![(1, String::from("Ana")), (2, String::from("Budi"))];
    peechy::run("People", move |ui| {
        for (id, name) in &mut people {
            ui.scope(*id, |ui| _ = ui.text_field("Name", name));
        }
    })
}
```

## Questions and short messages

A dialog is open for as long as you call it. So a `bool` or an `Option` in your data
says whether it is there:

```rust,no_run
fn main() -> peechy::Result {
    let (mut names, mut asking) = (vec!["Ana", "Budi"], false);
    peechy::run("Names", move |ui| {
        asking |= ui.danger("Remove all");
        if asking && let Some(yes) = ui.ask_danger("Remove all names?", "This stays so.", "Remove", "Keep") {
            asking = false;
            if yes {
                names.clear();
                ui.toast("All names are gone.");
            }
        }
    })
}
```

Often a way back is nicer than a question. Call a toast once, when it happened:

```rust,no_run
fn main() -> peechy::Result {
    let (mut names, mut old) = (vec!["Ana", "Budi"], None);
    peechy::run("Names", move |ui| {
        if ui.button("Remove the last") {
            old = names.pop();
            ui.toast_with("Removed.", "Undo");
        }
        if ui.toast_pressed("Undo") {
            names.extend(old.take());
        }
    })
}
```

## Work that takes long

Never wait inside the screen, or the window stands still. Give the work to a task:

```rust,no_run
use peechy::Task;

fn main() -> peechy::Result {
    let mut counting: Option<Task<u64>> = None;
    let mut answer = String::new();
    peechy::run("Count", move |ui| {
        if let Some(task) = &mut counting {
            ui.progress("Counting", task.progress());
            if let Some(sum) = task.result() {
                counting = None;
                answer = format!("The sum is {sum}.");
            }
        } else if ui.button("Count") {
            counting = Some(ui.task(|t| {
                let mut sum = 0;
                for i in 0..1000u64 {
                    if t.stopped() {
                        break;
                    }
                    sum += i;
                    t.set_progress(i as f32 / 1000.0);
                }
                sum
            }));
        }
        ui.status(&answer);
    })
}
```

When nobody knows how long it takes, use `ui.spinner("Counting")`. A thread of your own
can ask for a new picture with `ui.waker()`.

## Text from others

`ui.selectable` lets people select and copy, also with a right click.
`ui.text_with_links` finds addresses:

```rust,no_run
fn open(address: &str) {
    println!("{address}");
}

fn main() -> peechy::Result {
    let message = "The map is on https://example.com/map.";
    peechy::run("Message", move |ui| {
        let address = ui.selectable(|ui| {
            ui.heading("Ana");
            ui.text_with_links(message)
        });
        if let Some(address) = address {
            open(&address);
        }
    })
}
```

peechy opens nothing itself. It only gives addresses that begin with `https://`,
`http://` or `mailto:`, because text can come from strangers. The crate
[open](https://docs.rs/open) hands them to the browser.

A very long text costs time once, when it is first shown: about half a second for a
megabyte. When such texts can come in, show only a part.

Fields are careful with what is pasted. One of one line takes 4096 characters and a
text area a million, and the rest is left out. `ui.max_length(50).text_field(..)` sets
another limit. Typing stays quick in a long text area.

## A small real app

A shopping list. It keeps its lines and the place of its window in two files, and
asks nothing when it closes, because everything is saved already. Both files are in a
new folder `shopping`, in the folder where you start it.

```rust,no_run
use peechy::{Icon, Item, Ui, Window};
use std::{fs, path::PathBuf};

struct App {
    folder: PathBuf,
    lines: Vec<String>,
    chosen: Option<usize>,
    new: String,
    removed: Option<(usize, String)>,
}

impl App {
    fn save(&self, ui: &mut Ui) {
        if let Err(e) = fs::write(self.folder.join("list.txt"), self.lines.join("\n")) {
            ui.toast(&format!("Not saved: {e}"));
        }
    }

    fn screen(&mut self, ui: &mut Ui) {
        ui.title("Shopping");
        ui.row(|ui| {
            ui.hint("Six eggs").text_field("New", &mut self.new);
            let ready = !self.new.trim().is_empty();
            if ui.enabled(ready, |ui| ui.icon(Icon::PLUS).shortcut("Enter").primary("Add")) {
                self.lines.push(self.new.trim().to_owned());
                self.new.clear();
                self.save(ui);
            }
        });
        ui.list("Shopping", self.lines.len(), &mut self.chosen, |i| Item::new(&self.lines[i]));
        let some = self.chosen.filter(|i| *i < self.lines.len());
        let remove = ui.enabled(some.is_some(), |ui| {
            ui.icon(Icon::TRASH).shortcut("Delete").button("Remove")
        });
        if remove && let Some(i) = some {
            self.removed = Some((i, self.lines.remove(i)));
            self.chosen = None;
            ui.toast_with("Removed.", "Undo");
            self.save(ui);
        }
        if ui.toast_pressed("Undo") && let Some((i, line)) = self.removed.take() {
            self.lines.insert(i.min(self.lines.len()), line);
            self.save(ui);
        }
        if ui.closing() {
            _ = fs::write(self.folder.join("window.txt"), ui.place().to_string());
        }
    }
}

fn main() -> peechy::Result {
    // The crate `directories` knows a better folder on each system.
    let folder = PathBuf::from("shopping");
    _ = fs::create_dir_all(&folder);
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap_or_default();
    let lines = read("list.txt").lines().map(str::to_owned).collect();
    let place = read("window.txt").parse().ok();
    let mut app = App { folder, lines, chosen: None, new: String::new(), removed: None };
    Window::new("Shopping").size(480.0, 560.0).place(place).run(move |ui| app.screen(ui))
}
```

## Test it

A test uses the screen as a person would, without a window. Put this in a new file
`tests/names.rs`, and start it with `cargo test`:

```rust,test_harness
use peechy::test::{Key, Mods, Test};

#[test]
fn a_name_is_added() {
    let mut t = Test::new(vec![], |names: &mut Vec<String>, ui| {
        if ui.shortcut("Ctrl+N").button("Add") {
            names.push("Ana".into());
        }
        ui.text(&format!("{} names", names.len()));
    });
    t.click("Add");
    t.key(Key::Char('n'), Mods::CTRL);
    assert_eq!(t.state.len(), 2);
    assert!(t.has("2 names"));
}
```

To test a screen of your app, write it as a function that gets its state and `ui`, as
`App::screen` above, and put the test in the same file.

## What the system does

These belong to other crates. The code below was compiled for Linux and Windows,
with the versions that are named. None of it was run on a real desktop for this
guide, and nothing was tried on a Mac.

### Choosing a file

[rfd](https://docs.rs/rfd) 0.18 opens the dialog of the system. In a task, so that the
window goes on. On Linux it needs a desktop portal or the program Zenity.

```sh
cargo add rfd
```

```rust,ignore
use peechy::Task;
use std::path::PathBuf;

fn main() -> peechy::Result {
    let mut asking: Option<Task<Option<PathBuf>>> = None;
    let mut file = None;
    peechy::run("Files", move |ui| {
        if ui.enabled(asking.is_none(), |ui| ui.button("Open...")) {
            let dialog = rfd::FileDialog::new().set_parent(&ui.window_handle());
            asking = Some(ui.task(move |_| dialog.pick_file()));
        }
        if let Some(answer) = asking.as_mut().and_then(|t| t.result()) {
            asking = None;
            // None when nothing was chosen.
            file = answer.or(file.take());
        }
        ui.text(&file.as_ref().map_or("No file".into(), |f| f.display().to_string()));
    })
}
```

### A notification

[notify-rust](https://docs.rs/notify-rust) 4.19. On Windows it is shown under the name of
PowerShell, until an installer registers your app and you give its `app_id`.

```sh
cargo add notify-rust
```

```rust,ignore
fn main() -> peechy::Result {
    peechy::run("Notify", |ui| {
        if ui.button("Tell me") {
            // It can wait for the system, so not in the screen.
            std::thread::spawn(|| {
                _ = notify_rust::Notification::new().summary("Ready").body("The copy is done.").show();
            });
        }
    })
}
```

### An icon in the tray

[tray-icon](https://docs.rs/tray-icon) 0.29. On Linux it uses GTK 3, unless you take
its feature `ksni` in place of that, as here. GNOME shows no tray icons without an
extension.

```sh
cargo add tray-icon --no-default-features --features ksni
```

The close button hides the window here, and the tray brings it back. That only
happens when there is an icon, or nobody could reach the app any more. Hiding and
showing was tried on Linux with X11. Wayland cannot hide a window, so there it is
minimised, and an app cannot bring it back.

```rust,ignore
use std::sync::{Arc, mpsc};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIconBuilder};

fn main() -> peechy::Result {
    let (send, clicks) = mpsc::channel();
    let (mut started, mut tray) = (false, None);
    peechy::run("Tray", move |ui| {
        if !started {
            started = true;
            let (send, waker) = (send.clone(), ui.waker());
            MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
                _ = send.send(e.id.0);
                waker.wake();
            })));
            let menu = Menu::new();
            _ = menu.append(&MenuItem::with_id("show", "Show", true, None));
            _ = menu.append(&MenuItem::with_id("quit", "Quit", true, None));
            // 16 by 16 pixels of one colour.
            let icon = Icon::from_rgba([210, 63, 99, 255].repeat(256), 16, 16).ok();
            let builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Tray");
            tray = icon.and_then(|i| builder.with_icon(i).build().ok());
        }
        while let Ok(id) = clicks.try_recv() {
            match id.as_str() {
                "show" => ui.show(),
                _ => ui.close(),
            }
        }
        if ui.closing() && tray.is_some() {
            ui.keep_open();
            ui.hide();
        }
        ui.text("Close me, and look in the tray.");
    })
}
```

### An installer

None of these was tried with peechy.

- [cargo-packager](https://docs.rs/cargo-packager) makes `.exe` and `.msi` for Windows,
  `.app` and `.dmg` for a Mac, and `.deb`, AppImage and Pacman packages for Linux.
- [cargo-deb](https://docs.rs/cargo-deb) only makes `.deb`.
- On Windows add `#![windows_subsystem = "windows"]` at the top of `main.rs`, or a console
  window opens too.
- Windows and macOS warn about apps without a signature. A certificate for that
  costs money, and no crate takes that away.
