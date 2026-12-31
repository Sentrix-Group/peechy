//! The demo screen, without a window.

#[path = "../examples/demo/screen.rs"]
mod screen;

use peechy::{Event, Headless, Key, Mods, Theme};
use screen::App;
use std::time::Duration;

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

#[test]
fn sending_runs_and_stops() {
    let mut app = App::new();
    let mut ui = Headless::new(760.0, 560.0, 1.0, Theme::pixel());
    ui.draw(|ui| app.screen(ui));
    assert_eq!((progress(&ui), ui.next_draw()), (0.0, None));
    press(&mut ui, &mut app, "Kirim file");
    assert!(ui.next_draw().is_some());
    ui.wait(Duration::from_secs(4));
    ui.draw(|ui| app.screen(ui));
    assert_eq!(progress(&ui), 50.0);
    ui.wait(Duration::from_secs(5));
    ui.draw(|ui| app.screen(ui));
    assert_eq!((progress(&ui), ui.next_draw()), (100.0, None));
    assert_eq!(app.status, "Terkirim ke Xiaomi 14T Pro.");

    press(&mut ui, &mut app, "Kirim file");
    press(&mut ui, &mut app, "Batalkan");
    assert_eq!((progress(&ui), ui.next_draw()), (0.0, None));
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
