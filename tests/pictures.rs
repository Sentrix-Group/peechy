//! Pictures on the clipboard.
#![cfg(feature = "clipboard-images")]

use peechy::Image;
use peechy::test::{Key, Mods, Test};

#[test]
fn pictures_and_files_go_over_the_clipboard() {
    type S = (Option<Image>, Vec<std::path::PathBuf>, String);
    let mut t = Test::new(S::default(), |s: &mut S, ui| {
        ui.text_field("Text", &mut s.2);
        if ui.button("Picture") {
            ui.copy_image(&Image::from_rgba(2, 1, &[255, 0, 0, 255, 0, 255, 0, 255]).unwrap());
        }
        if ui.button("Files") {
            ui.copy_files(&["/a/b.txt", "/a/c d.txt"]);
        }
        if ui.pressed("Ctrl+V") {
            (s.0, s.1) = (ui.paste_image(), ui.paste_files());
        }
    });
    t.click("Picture");
    t.click("Text");
    t.key(Key::Char('v'), Mods::CTRL);
    let image = t.state.0.take().expect("a picture");
    assert_eq!((image.size(), image.to_rgba()), ((2, 1), vec![255, 0, 0, 255, 0, 255, 0, 255]));
    // The menu of the field gives it to the app too.
    t.right_click("Text");
    t.click("Paste");
    assert!(t.state.0.take().is_some());
    t.click("Files");
    t.key(Key::Char('v'), Mods::CTRL);
    assert_eq!(t.state.1.len(), 2);
    // With text in it the field takes it.
    t.set_clipboard("words");
    t.click("Text");
    t.key(Key::Char('v'), Mods::CTRL);
    assert_eq!(t.state.2, "words");
    assert_eq!(t.state.1.len(), 2);
}
