//! A pretended settings screen in the style of srsendd.
//!
//! `demo` opens the window, `demo --plain` uses the default look, and
//! `demo --pictures FOLDER` draws to PNG files without a window.

// No console next to the window.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod screen;

use peechy::test::{Key, Mods, Test};
use peechy::{Task, Theme, Ui};
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

fn main() -> peechy::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, folder] = &args[..]
        && flag == "--pictures"
    {
        return pictures(Path::new(folder));
    }
    let plain = args.iter().any(|a| a == "--plain");
    let mut app = screen::App::new();
    let mut window = screen::window(Theme::pixel());
    if plain {
        window = window.themes(Theme::light(), Theme::dark());
    }
    window.run(move |ui| app.screen(ui))
}

/// A transfer that stands still, for pictures that are always the same.
fn half_way(ui: &Ui) -> Task<()> {
    let (told, tell) = channel();
    let task = ui.task(move |t| {
        t.set_progress(0.462);
        _ = told.send(());
        while !t.stopped() {
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    _ = tell.recv();
    task
}

fn pictures(folder: &Path) -> peechy::Result {
    for (name, w, h, scale, theme) in [
        ("biasa", 760.0, 560.0, 1.0, Theme::pixel()),
        ("skala-1.5", 760.0, 560.0, 1.5, Theme::pixel()),
        ("skala-2", 760.0, 560.0, 2.0, Theme::pixel()),
        ("kecil", 480.0, 320.0, 1.0, Theme::pixel()),
        ("tema-polos", 760.0, 560.0, 1.0, Theme::light()),
        ("tema-gelap", 760.0, 560.0, 1.0, Theme::dark()),
    ] {
        let save = |t: &Test<_>, n: &str| t.save_png(folder.join(format!("{name}-{n}.png")));
        let start = Instant::now();
        let mut half = false;
        let mut t = Test::window(
            screen::window(theme).size(w, h),
            scale,
            (screen::App::new(), false),
            move |(app, sending): &mut (screen::App, bool), ui| {
                if *sending && !half {
                    app.sending = Some(half_way(ui));
                    app.status = "Mengirim ke Xiaomi 14T Pro.";
                }
                half = *sending;
                app.screen(ui);
            },
        );
        let first = start.elapsed();
        save(&t, "1-atas")?;

        // Sound cannot be used, and there is nothing to stop yet.
        t.state.0.notify = false;
        t.draw();
        save(&t, "4-mati")?;
        t.state.0.notify = true;

        // The bottom, with the keyboard on the button and halfway a transfer.
        t.move_to(w / 2.0, h / 2.0);
        t.scroll(5000.0);
        for _ in 0..8 {
            t.key(Key::Tab, Mods::NONE);
        }
        t.key(Key::Down, Mods::NONE);
        t.key(Key::Tab, Mods::NONE);
        t.wait(Duration::from_millis(3700));
        t.state.1 = true;
        t.move_to(-1.0, -1.0);
        save(&t, "2-bawah")?;

        let start = Instant::now();
        for _ in 0..100 {
            t.draw();
        }
        println!("{name}: first {first:.1?}, then {:.2?} each", start.elapsed() / 100);

        t.close();
        save(&t, "5-keluar")?;
        t.key(Key::Escape, Mods::NONE);
        t.state.0.sending = None;
        t.state.0.sent = 0.0;
        t.state.0.status = "Dibatalkan.";
        t.draw();
        save(&t, "6-diam")?;

        t.hold_files(true);
        save(&t, "3-seret")?;
        t.drop_file("liburan.zip");

        // The other pages: text and photos, a tooltip, a menu and the code.
        t.state.0.menu = 0;
        t.state.0.chosen = Some(1);
        t.draw();
        t.key(Key::Tab, Mods::NONE);
        save(&t, "7-kirim")?;
        t.key(Key::Tab, Mods::NONE);
        t.key(Key::Tab, Mods::NONE);
        t.wait(Duration::from_secs(1));
        save(&t, "8-penjelasan")?;
        t.key(Key::Tab, Mods::NONE);
        t.key(Key::Menu, Mods::NONE);
        save(&t, "9-menu")?;
        t.key(Key::Escape, Mods::NONE);
        t.move_to(8.0, h - 60.0);
        t.scroll(5000.0);
        save(&t, "10-foto")?;
        t.state.0.menu = 1;
        t.draw();
        save(&t, "11-terima")?;
    }
    Ok(())
}
