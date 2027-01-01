//! What an app needs every day: text to select, links, toasts, tabs, sliders,
//! parts that fold, and a window that hides.

use peechy::test::{Key, Mods, Test};
use peechy::{Image, Place, Window};
use std::time::Duration;

const NONE: Mods = Mods::NONE;
const SHIFT: Mods = Mods::SHIFT;
const CTRL: Mods = Mods::CTRL;
const SEC: Duration = Duration::from_secs(1);

// ---- Selecting -----------------------------------------------------------

const LINES: [&str; 3] = ["The first line.", "Another one here.", "And the end."];

fn letter() -> Test<u32> {
    Test::new(0, |s: &mut u32, ui| {
        ui.button("Before");
        ui.selectable(|ui| {
            ui.heading("Letter");
            LINES.iter().for_each(|l| ui.text(l));
            *s += u32::from(ui.button("Answer"));
        });
        ui.button("After");
    })
}

#[test]
fn text_is_selected_over_paragraphs_with_the_mouse() {
    let mut t = letter();
    let (top, left) = (t.place("Letter").bottom(), t.place("Letter").x);
    // From the middle of the first to the middle of the second.
    t.move_to(left + 1.0, top + 18.0);
    t.hold();
    t.move_to(left + 600.0, top + 52.0);
    t.release();
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.clipboard(), format!("{}\n{}", LINES[0], LINES[1]));
    // A click only puts the start of another one.
    t.press();
    t.set_clipboard("old");
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.clipboard(), "old");
    // A button in it still works.
    t.click("Answer");
    assert_eq!(t.state, 1);
}

#[test]
fn text_is_selected_with_the_keyboard() {
    let mut t = letter();
    t.key(Key::Tab, NONE);
    t.key(Key::Tab, NONE);
    t.key(Key::Char('a'), CTRL);
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.clipboard(), format!("Letter\n{}", LINES.join("\n")));
    t.key(Key::Escape, NONE);
    let mut copied = |keys: &[(Key, Mods)]| {
        keys.iter().for_each(|k| t.key(k.0, k.1));
        t.key(Key::Char('c'), CTRL);
        t.clipboard()
    };
    // Back from the end, where Ctrl+A left it.
    let mut word = CTRL;
    word.shift = true;
    assert_eq!(copied(&[(Key::Left, SHIFT), (Key::Left, SHIFT)]), "d.");
    assert_eq!(copied(&[(Key::Home, SHIFT)]), LINES[2]);
    assert_eq!(copied(&[(Key::Left, SHIFT)]), format!("\n{}", LINES[2]));
    assert_eq!(copied(&[(Key::Home, word)]), format!("Letter\n{}", LINES.join("\n")));
    // Tab goes on to what is in it, and then out of it.
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Answer");
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "After");
}

#[test]
fn a_text_that_gets_shorter_does_not_break_a_selection() {
    let mut t = Test::new(String::from("é long text"), |s: &mut String, ui| {
        ui.selectable(|ui| {
            ui.text("One");
            if !s.is_empty() {
                ui.text(s);
            }
        });
    });
    t.key(Key::Tab, NONE);
    t.key(Key::Char('a'), CTRL);
    t.state = "ééé".into();
    t.draw();
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.clipboard(), "One\nééé");
    t.state.clear();
    t.draw();
    t.key(Key::Right, SHIFT);
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.clipboard(), "One");
}

#[test]
fn a_right_click_copies_what_is_selected() {
    let mut t = Test::new(0, |s: &mut u32, ui| {
        ui.selectable(|ui| *s += u32::from(ui.text_with_links("See https://a.example now").is_some()));
        ui.button("After");
    });
    // Nothing is selected yet. This is on the link.
    t.right_click("https://a.example");
    assert!(!t.enabled("Copy") && !t.has("Paste"));
    assert!(t.shortcut("Copy").ends_with('C'));
    t.click("Select all");
    t.right_click("https://a.example");
    t.click("Copy");
    assert_eq!(t.clipboard(), "See https://a.example now");
    // It is still selected, and a menu that closes leaves it so.
    t.set_clipboard("");
    t.right_click("https://a.example");
    t.key(Key::Escape, NONE);
    t.right_click("https://a.example");
    t.move_to(700.0, 500.0);
    t.press();
    t.right_click("https://a.example");
    assert!(t.enabled("Copy"));
    t.key(Key::Down, NONE);
    t.key(Key::Enter, NONE);
    assert_eq!((t.clipboard().len(), t.state), (25, 0));
}

#[test]
fn a_field_has_a_menu_to_cut_copy_and_paste() {
    let mut t = Test::new((String::from("peach"), 0), |s: &mut (String, u32), ui| {
        s.1 += u32::from(ui.text_field("Name", &mut s.0));
        ui.button("After");
    });
    t.right_click("Name");
    assert!(!t.enabled("Cut") && !t.enabled("Copy") && t.enabled("Paste"));
    t.click("Select all");
    t.right_click("Name");
    t.click("Copy");
    assert_eq!((t.clipboard().as_str(), t.state.0.as_str()), ("peach", "peach"));
    t.right_click("Name");
    t.click("Cut");
    assert_eq!((t.state.0.as_str(), t.state.1, t.focus().as_str()), ("", 1, "Name"));
    t.key(Key::Menu, NONE);
    t.click("Paste");
    assert_eq!((t.state.0.as_str(), t.state.1), ("peach", 2));
    // It is a step like any other.
    t.key(Key::Char('z'), CTRL);
    assert_eq!(t.state.0, "");
    // The last one on the page has it too, and the button after it does not.
    t.right_click("After");
    assert!(!t.has("Paste"));
}

#[test]
fn a_hidden_password_is_not_copied_from_its_menu() {
    let mut t = Test::new(String::from("secret"), |s: &mut String, ui| _ = ui.password("Password", s));
    t.right_click("Password");
    t.click("Select all");
    t.right_click("Password");
    assert!(!t.enabled("Cut") && !t.enabled("Copy"));
    t.key(Key::Escape, NONE);
    t.click("Show");
    t.right_click("Password");
    t.click("Select all");
    t.right_click("Password");
    t.click("Copy");
    assert_eq!(t.clipboard(), "secret");
}

#[test]
fn the_app_adds_to_the_menu_of_a_field() {
    type S = (String, String, Option<Image>);
    let mut t = Test::new(S::default(), |s: &mut S, ui| {
        ui.search("Find", &mut s.0);
        ui.context_menu(|ui| {
            if ui.button("Clear all") {
                s.0.clear();
            }
        });
        ui.dialog("New", |ui| {
            ui.text_field("Title", &mut s.1);
        });
        if ui.button("Picture") || ui.pressed("Ctrl+V") {
            s.2 = ui.paste_image();
        }
    });
    t.set_clipboard("fig");
    t.right_click("Title");
    t.click("Paste");
    assert_eq!(t.state.1, "fig");

    let mut t = Test::new(S::default(), |s: &mut S, ui| {
        ui.search("Find", &mut s.0);
        ui.context_menu(|ui| {
            if ui.button("Clear all") {
                s.0.clear();
            }
        });
        if ui.button("Picture") {
            ui.copy_image(&Image::from_rgba(1, 1, &[1, 2, 3, 255]).unwrap());
        }
        if ui.pressed("Ctrl+V") {
            s.2 = ui.paste_image();
        }
    });
    t.set_clipboard("fig");
    t.right_click("Find");
    assert!(t.has("Cut") && t.has("Clear all"));
    t.click("Paste");
    assert_eq!(t.state.0, "fig");
    t.right_click("Find");
    t.click("Clear all");
    assert_eq!(t.state.0, "");
    // A picture is for the app, also from the menu.
    t.click("Picture");
    t.right_click("Find");
    t.click("Paste");
    assert!(t.state.2.is_some());
}

// ---- Links ---------------------------------------------------------------

#[test]
fn links_in_a_text_give_their_address() {
    let text = "Maps are on https://example.com/map, and ask mailto:ana@example.com.";
    let mut t = Test::new(Vec::new(), move |s: &mut Vec<String>, ui| {
        s.extend(ui.text_with_links(text));
        s.extend(ui.link("The guide", "https://example.com/guide").map(str::to_owned));
        // This one is only text.
        s.extend(ui.link("Run me", "file:///bin/sh").map(str::to_owned));
    });
    assert!(t.has(text));
    t.click("https://example.com/map");
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "mailto:ana@example.com");
    t.key(Key::Enter, NONE);
    t.click("The guide");
    assert_eq!(t.value("The guide"), "https://example.com/guide");
    let r = t.place("The guide");
    t.move_to(r.x + 5.0, r.bottom() + 24.0);
    t.press();
    assert_eq!(t.state, ["https://example.com/map", "mailto:ana@example.com", "https://example.com/guide"]);
    assert!(t.has("Run me"));
}

#[test]
fn a_link_works_inside_a_text_that_can_be_selected() {
    let mut t = Test::new(0, |s: &mut u32, ui| {
        ui.selectable(|ui| *s += u32::from(ui.text_with_links("See https://a.example now").is_some()));
    });
    t.click("https://a.example");
    assert_eq!(t.state, 1);
    t.key(Key::Tab, SHIFT);
    t.key(Key::Char('a'), CTRL);
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.clipboard(), "See https://a.example now");
}

// ---- Toasts --------------------------------------------------------------

fn names() -> Test<Vec<&'static str>> {
    let mut old = None;
    Test::new(vec!["Ana", "Budi"], move |s: &mut Vec<&str>, ui| {
        if ui.button("Save") {
            ui.toast("Saved.");
        }
        if ui.button("Remove") {
            old = s.pop();
            ui.toast_with("Removed.", "Undo");
        }
        if ui.toast_pressed("Undo") {
            s.extend(old.take());
        }
    })
}

#[test]
fn a_toast_comes_and_goes() {
    let mut t = names();
    t.click("Save");
    assert!(t.has("Saved."));
    assert_eq!(t.next_draw(), Some(4 * SEC));
    t.wait(4 * SEC);
    assert!(!t.has("Saved."));
    assert_eq!(t.next_draw(), None);
}

#[test]
fn a_toast_with_a_button_waits_for_the_pointer_and_the_keys() {
    let mut t = names();
    t.click("Remove");
    assert_eq!(t.state.len(), 1);
    t.click("Undo");
    assert_eq!(t.state, ["Ana", "Budi"]);
    assert!(!t.has("Removed."));
    // The pointer holds it.
    t.click("Remove");
    let r = t.place("Undo");
    t.move_to(r.x + 3.0, r.y + 3.0);
    for _ in 0..12 {
        t.wait(SEC);
    }
    assert!(t.has("Removed."));
    t.move_to(0.0, 0.0);
    t.wait(3 * SEC);
    assert!(!t.has("Removed."));
    // With the keyboard it is the last stop.
    t.click("Remove");
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Undo");
    t.key(Key::Enter, NONE);
    assert_eq!(t.state, ["Ana"]);
}

#[test]
fn a_toast_is_also_spoken_over_a_dialog() {
    let mut t = Test::new((), |(), ui| {
        ui.dialog("Names", |ui| {
            if ui.button("Copy") {
                ui.toast("Copied.");
            }
        });
    });
    t.click("Copy");
    assert!(t.has("Copied."));
}

// ---- Tabs, sliders and folding -------------------------------------------

#[test]
fn tabs_in_the_page_by_mouse_and_keyboard() {
    let mut t = Test::new((0, 0), |s: &mut (usize, u32), ui| {
        s.1 += u32::from(ui.tabs("Tree", &mut s.0, &["Fruit", "Water", "Soil"]));
        ui.text(["Ripe", "Dry", "Heavy"][s.0]);
    });
    assert!(t.is_on("Fruit") && t.has("Ripe"));
    t.click("Water");
    assert!(t.is_on("Water") && !t.is_on("Fruit") && t.has("Dry"));
    t.key(Key::Right, NONE);
    t.key(Key::Right, NONE);
    assert_eq!(t.state, (2, 2));
    t.key(Key::Home, NONE);
    assert_eq!((t.state, t.focus().as_str()), ((0, 3), "Tree"));
    // In a narrow window the chosen one is in view.
    t.key(Key::End, NONE);
    t.resize(150.0, 300.0, 1.0);
    let r = t.place("Soil");
    assert!(r.w > 20.0 && r.right() <= 150.0, "{r:?}");
}

#[test]
fn a_slider_by_mouse_and_keyboard() {
    let mut t = Test::new((50, 1.0f32), |s: &mut (u8, f32), ui| {
        ui.slider("Volume", &mut s.0, 0..=100);
        ui.step(0.25).slider("Zoom", &mut s.1, 0.5..=3.0);
    });
    assert_eq!(t.value("Zoom"), "1.00");
    let r = t.place("Volume");
    let y = r.bottom() - 12.0;
    t.move_to(r.x + 8.0 + (r.w - 16.0) * 0.25, y);
    t.hold();
    assert_eq!(t.state.0, 25);
    // It follows the pointer also when that leaves it.
    t.move_to(r.right() + 300.0, y + 200.0);
    assert_eq!(t.state.0, 100);
    t.release();
    t.move_to(r.x, y);
    assert_eq!(t.state.0, 100);
    for (key, v) in
        [(Key::Left, 99), (Key::PageDown, 89), (Key::Home, 0), (Key::Down, 0), (Key::Up, 1), (Key::End, 100)]
    {
        t.key(key, NONE);
        assert_eq!(t.state.0, v, "{key:?}");
    }
    t.key(Key::Tab, NONE);
    t.key(Key::Right, NONE);
    assert_eq!(t.state.1, 1.25);
    t.key(Key::End, NONE);
    assert_eq!((t.state.1, t.value("Zoom").as_str()), (3.0, "3.00"));
}

#[test]
#[allow(clippy::reversed_empty_ranges)]
fn a_slider_with_strange_limits_does_not_break() {
    let mut t = Test::new((5, 0.5f64), |s: &mut (i32, f64), ui| {
        ui.slider("Same", &mut s.0, 5..=5);
        ui.slider("Wrong", &mut s.1, 1.0..=0.0);
    });
    for name in ["Same", "Wrong"] {
        t.click(name);
        for key in [Key::Left, Key::Right, Key::Home, Key::End] {
            t.key(key, NONE);
        }
    }
    assert!(t.state.0 == 5 && t.state.1.is_finite());
}

#[test]
fn a_part_folds_and_what_is_in_it_goes_away() {
    let mut t = Test::new((false, false), |s: &mut (bool, bool), ui| {
        ui.fold("More", &mut s.0, |ui| _ = ui.switch("Frost", &mut s.1));
        ui.button("After");
    });
    let y = t.place("After").y;
    assert!(!t.has("Frost"));
    t.click("More");
    assert!(t.has("Frost") && t.place("After").y > y);
    t.click("Frost");
    t.key(Key::Tab, SHIFT);
    t.key(Key::Space, NONE);
    assert_eq!(t.state, (false, true));
    assert!(!t.has("Frost"));
}

#[test]
fn a_spinner_rests_when_nobody_sees_it_or_wants_it() {
    let mut t = Test::new((), |(), ui| {
        ui.spinner("Reading");
        ui.space(2000.0);
        ui.button("Far below");
    });
    // A test is still, like a system with less motion.
    assert_eq!(t.next_draw(), None);
    t.animate(true);
    assert_eq!(t.next_draw(), Some(Duration::from_millis(100)));
    let before = t.pixels().2.to_vec();
    t.wait(Duration::from_millis(100));
    assert!(before != t.pixels().2);
    t.move_to(300.0, 300.0);
    t.scroll(1500.0);
    t.wait(SEC);
    t.wait(SEC);
    assert_eq!(t.next_draw(), None);
}

// ---- The window ----------------------------------------------------------

#[test]
fn a_window_hides_instead_of_closing() {
    let (send, clicks) = std::sync::mpsc::channel::<()>();
    let mut t = Test::new((), move |(), ui| {
        if ui.closing() {
            ui.keep_open();
            ui.hide();
        }
        if clicks.try_recv().is_ok() {
            ui.show();
        }
    });
    t.close();
    assert!(t.hidden() && !t.closed());
    send.send(()).unwrap();
    t.draw();
    assert!(!t.hidden());
}

#[test]
fn a_window_knows_its_place() {
    let place: Place = "500 400 30 40".parse().unwrap();
    let mut t = Test::window(Window::new("Notes").place(place), 1.0, String::new(), |s, ui| {
        *s = ui.place().to_string();
    });
    assert_eq!(t.state, "500 400 30 40");
    t.resize(600.0, 300.0, 2.0);
    assert_eq!(t.state, "600 300 30 40");
}

// ---- The clipboard -------------------------------------------------------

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
    t.key(Key::Char('v'), CTRL);
    let image = t.state.0.take().expect("a picture");
    assert_eq!((image.size(), image.to_rgba()), ((2, 1), vec![255, 0, 0, 255, 0, 255, 0, 255]));
    t.click("Files");
    t.key(Key::Char('v'), CTRL);
    assert_eq!(t.state.1.len(), 2);
    // With text in it the field takes it.
    t.set_clipboard("words");
    t.click("Text");
    t.key(Key::Char('v'), CTRL);
    assert_eq!(t.state.2, "words");
    assert_eq!(t.state.1.len(), 2);
}
