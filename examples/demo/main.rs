//! A pretended settings screen in the style of srsendd.
//!
//! `demo` opens the window, `demo --plain` uses the other theme, and
//! `demo --pictures FOLDER` draws to PNG files without a window.

// No console next to the window.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod screen;

use peechy::{Event, Headless, Key, Mods, Theme, Window};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn main() -> Result<(), peechy::Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, folder] = &args[..]
        && flag == "--pictures"
    {
        return pictures(Path::new(folder));
    }
    let plain = args.iter().any(|a| a == "--plain");
    let theme = if plain { Theme::plain() } else { Theme::pixel() };
    let mut app = screen::App::new();
    let window = Window::new("srsendd", 760.0, 560.0).min_size(480.0, 320.0);
    peechy::run(window, theme, move |ui| app.screen(ui))
}

fn pictures(folder: &Path) -> Result<(), peechy::Error> {
    let key = |key| Event::Key { key, mods: Mods::default(), repeat: false };
    for (name, w, h, scale, theme) in [
        ("biasa", 760.0, 560.0, 1.0, Theme::pixel()),
        ("skala-1.5", 760.0, 560.0, 1.5, Theme::pixel()),
        ("skala-2", 760.0, 560.0, 2.0, Theme::pixel()),
        ("kecil", 480.0, 320.0, 1.0, Theme::pixel()),
        ("tema-polos", 760.0, 560.0, 1.0, Theme::plain()),
    ] {
        let start = Instant::now();
        let mut app = screen::App::new();
        let mut ui = Headless::new(w, h, scale, theme);
        ui.draw(|ui| app.screen(ui));
        let first = start.elapsed();
        ui.save_png(folder.join(format!("{name}-1-atas.png")))?;

        // Sound cannot be used, and there is nothing to stop yet.
        app.notify = false;
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-4-mati.png")))?;
        app.notify = true;

        // The bottom, with the keyboard on the button and halfway a transfer.
        ui.event(Event::Move(w / 2.0, h / 2.0), |ui| app.screen(ui));
        ui.event(Event::Wheel(5000.0), |ui| app.screen(ui));
        for _ in 0..8 {
            ui.event(key(Key::Tab), |ui| app.screen(ui));
        }
        ui.event(key(Key::Down), |ui| app.screen(ui));
        ui.event(key(Key::Tab), |ui| app.screen(ui));
        app.sending = Some(screen::Sending::halfway(462));
        app.status = "Mengirim ke Xiaomi 14T Pro.";
        ui.wait(Duration::from_millis(3700));
        ui.event(Event::Leave, |ui| app.screen(ui));
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-2-bawah.png")))?;

        let start = Instant::now();
        for _ in 0..100 {
            ui.draw(|ui| app.screen(ui));
        }
        println!("{name}: first {first:.1?}, then {:.2?} each", start.elapsed() / 100);

        ui.event(Event::Close, |ui| app.screen(ui));
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-5-keluar.png")))?;
        ui.event(key(Key::Escape), |ui| app.screen(ui));
        app.sending = None;
        app.sent = 0.0;
        app.status = "Dibatalkan.";
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-6-diam.png")))?;

        ui.event(Event::FilesOver(true), |ui| app.screen(ui));
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-3-seret.png")))?;
        ui.event(Event::File(PathBuf::from("liburan.zip")), |ui| app.screen(ui));

        // The other pages: text and photos, a tooltip, a menu and the code.
        app.menu = 0;
        app.chosen = Some(1);
        ui.draw(|ui| app.screen(ui));
        ui.event(key(Key::Tab), |ui| app.screen(ui));
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-7-kirim.png")))?;
        ui.event(key(Key::Tab), |ui| app.screen(ui));
        ui.event(key(Key::Tab), |ui| app.screen(ui));
        ui.draw(|ui| app.screen(ui));
        ui.wait(Duration::from_secs(1));
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-8-penjelasan.png")))?;
        ui.event(key(Key::Tab), |ui| app.screen(ui));
        ui.event(key(Key::Menu), |ui| app.screen(ui));
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-9-menu.png")))?;
        ui.event(key(Key::Escape), |ui| app.screen(ui));
        ui.event(Event::Move(8.0, h - 60.0), |ui| app.screen(ui));
        ui.event(Event::Wheel(5000.0), |ui| app.screen(ui));
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-10-foto.png")))?;
        app.menu = 1;
        ui.draw(|ui| app.screen(ui));
        ui.save_png(folder.join(format!("{name}-11-terima.png")))?;
    }
    Ok(())
}
