//! The demo screen, without a window.

#[path = "../examples/demo/screen.rs"]
mod screen;

use peechy::{Command, Event, Headless, Key, Mods, Theme};
use screen::{App, Sending};
use std::time::{Duration, Instant};

fn progress(ui: &Headless) -> f64 {
    ui.tree().nodes.iter().find_map(|n| n.1.numeric_value()).unwrap()
}

fn press(ui: &mut Headless, app: &mut App, name: &str) {
    for _ in 0..20 {
        ui.key(Key::Tab, Mods::default(), |ui| app.screen(ui));
        let tree = ui.tree();
        if tree.nodes.iter().any(|(id, n)| *id == tree.focus && n.label() == Some(name)) {
            return ui.key(Key::Enter, Mods::default(), |ui| app.screen(ui));
        }
    }
    panic!("no {name}");
}

fn disabled(ui: &Headless, name: &str) -> bool {
    ui.tree().nodes.iter().find(|n| n.1.label() == Some(name)).unwrap().1.is_disabled()
}

/// Draws when the thread asks for it, until `done`.
fn follow(ui: &mut Headless, app: &mut App, done: impl Fn(&App) -> bool) {
    let start = Instant::now();
    while !done(app) {
        assert!(start.elapsed() < Duration::from_secs(20), "the thread is too slow");
        if ui.wakes() > 0 {
            ui.draw(|ui| app.screen(ui));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_thread_sends_and_wakes_the_window() {
    let mut app = App::new();
    app.trip = Duration::from_millis(400);
    let mut ui = Headless::new(760.0, 560.0, 1.0, Theme::pixel());
    ui.draw(|ui| app.screen(ui));
    assert!(disabled(&ui, "Batalkan"));
    press(&mut ui, &mut app, "Kirim file");
    assert!(!disabled(&ui, "Batalkan"));
    follow(&mut ui, &mut app, |a| a.sent > 0.2);
    assert!(progress(&ui) >= 20.0);
    // The window itself has no clock running.
    assert_eq!(ui.next_draw(), None);
    follow(&mut ui, &mut app, |a| a.sending.is_none());
    assert_eq!((progress(&ui), app.status), (100.0, "Terkirim ke Xiaomi 14T Pro."));
    // Another text, and still the same button with the focus.
    let tree = ui.tree();
    let focus = tree.nodes.iter().find(|n| n.0 == tree.focus).unwrap();
    assert_eq!(focus.1.label(), Some("Kirim lagi"));

    app.trip = Duration::from_secs(60);
    press(&mut ui, &mut app, "Kirim lagi");
    press(&mut ui, &mut app, "Batalkan");
    assert_eq!((progress(&ui), app.status), (0.0, "Dibatalkan."));
    assert!(disabled(&ui, "Batalkan"));
}

#[test]
fn closing_asks_only_while_sending() {
    let mut app = App::new();
    let mut ui = Headless::new(760.0, 560.0, 1.0, Theme::pixel());
    ui.draw(|ui| app.screen(ui));
    ui.event(Event::Close, |ui| app.screen(ui));
    assert_eq!(ui.commands(), [Command::Close]);

    app.sending = Some(Sending::halfway(400));
    ui.event(Event::Close, |ui| app.screen(ui));
    ui.draw(|ui| app.screen(ui));
    assert_eq!(ui.commands(), [Command::Show]);
    assert!(app.leaving);
    // Enter stays, because the main button has the focus.
    ui.key(Key::Enter, Mods::default(), |ui| app.screen(ui));
    assert!(!app.leaving && app.sending.is_some() && ui.commands().is_empty());

    ui.event(Event::Close, |ui| app.screen(ui));
    ui.draw(|ui| app.screen(ui));
    ui.commands();
    press(&mut ui, &mut app, "Keluar");
    assert_eq!(ui.commands(), [Command::Close]);

    // The question goes away when the transfer is ready.
    app.sending = Some(Sending::halfway(1000));
    ui.draw(|ui| app.screen(ui));
    assert!(!app.leaving);
}

#[test]
fn dropped_files_show_their_names() {
    let mut app = App::new();
    let mut ui = Headless::new(760.0, 1200.0, 1.0, Theme::pixel());
    ui.draw(|ui| app.screen(ui));
    ui.event(Event::FilesOver(true), |ui| app.screen(ui));
    for name in ["/tmp/liburan.zip", "/tmp/日本.txt"] {
        ui.event(Event::File(name.into()), |ui| app.screen(ui));
    }
    ui.draw(|ui| app.screen(ui));
    let names: Vec<_> = app.files.iter().rev().take(2).map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["日本.txt", "liburan.zip"]);
}

#[test]
fn the_other_pages_work() {
    let mut app = App::new();
    app.menu = 0;
    let mut ui = Headless::new(760.0, 900.0, 1.0, Theme::pixel());
    ui.draw(|ui| app.screen(ui));
    press(&mut ui, &mut app, "Kosongkan");
    assert_eq!(app.message, "");
    assert!(disabled(&ui, "Kosongkan"));
    // To the list, and the second file to the top with the menu.
    ui.key(Key::Tab, Mods::default(), |ui| app.screen(ui));
    for key in [Key::Down, Key::Down, Key::Menu, Key::Enter] {
        ui.key(key, Mods::default(), |ui| app.screen(ui));
    }
    assert_eq!((app.files[0].0.as_str(), app.files[1].0.as_str()), ("ocean-2.mp4", "ocean-1.mp4"));
    let has = |ui: &Headless, name| ui.tree().nodes.iter().any(|n| n.1.label() == Some(name));
    assert!(has(&ui, "Pratinjau ocean-2.mp4"));
    app.menu = 1;
    ui.draw(|ui| app.screen(ui));
    assert!(has(&ui, "Kode QR contoh"));
    // Never a real link.
    assert!(!screen::CODE.contains("://") && !screen::CODE.contains("srsendd"));
}
