//! Forms, menus and shortcuts, used by mouse and by keyboard alone.

use peechy::test::{Key, Mods, Test};
use peechy::{Icon, Item, Ui, Window};

const NONE: Mods = Mods::NONE;
const CTRL: Mods = Mods::CTRL;
const MAC: bool = cfg!(target_os = "macos");

const CITIES: [&str; 6] = ["Ambon", "Bandung", "Bogor", "Medan", "Solo", "Surabaya"];

#[test]
fn a_field_takes_only_so_many_characters() {
    let mut t = Test::new((String::new(), String::from("Surabaya")), |s: &mut (String, String), ui| {
        ui.max_length(5).text_field("City", &mut s.0);
        // The app gave this one more, and that stays.
        ui.max_length(5).text_area("Old", &mut s.1);
    });
    t.click("City");
    t.write("Ambon city");
    assert_eq!(t.state.0, "Ambon");
    t.key(Key::Char('a'), CTRL);
    t.set_clipboard("Sol\u{1f351}\u{1f351}\u{1f351}");
    t.key(Key::Char('v'), CTRL);
    assert_eq!(t.state.0, "Sol\u{1f351}\u{1f351}");
    t.click("Old");
    t.key(Key::End, CTRL);
    t.write("x");
    assert_eq!(t.state.1, "Surabaya");
    for _ in 0..4 {
        t.key(Key::Backspace, NONE);
    }
    t.write("xyz");
    assert_eq!(t.state.1, "Surax");
}

// ---- Boxes and circles ---------------------------------------------------

#[test]
fn a_box_is_ticked_by_mouse_and_by_space() {
    let mut t = Test::new((false, true), |s: &mut (bool, bool), ui| {
        ui.checkbox("Cold", &mut s.0);
        ui.note("Only at night").checkbox("Wet", &mut s.1);
    });
    assert!(!t.is_on("Cold") && t.is_on("Wet"));
    t.click("Cold");
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Wet");
    t.key(Key::Space, NONE);
    assert_eq!(t.state, (true, false));
    assert_eq!(t.value("Wet"), "Only at night");
}

#[test]
fn arrows_go_through_a_group_and_tab_leaves_it() {
    let mut t = Test::new(1, |s: &mut usize, ui| {
        ui.button("Before");
        ui.radio("Paper", s, &["A4", "A5", "Letter"]);
        ui.button("After");
    });
    t.key(Key::Tab, NONE);
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "A5");
    t.key(Key::Down, NONE);
    assert_eq!((t.state, t.focus().as_str()), (2, "Letter"));
    t.key(Key::Down, NONE);
    assert_eq!((t.state, t.focus().as_str()), (0, "A4"));
    t.key(Key::Up, NONE);
    assert!(t.is_on("Letter") && !t.is_on("A4"));
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "After");
    t.click("A5");
    assert_eq!((t.state, t.focus().as_str()), (1, "A5"));
}

#[test]
fn a_group_without_a_choice_can_be_reached() {
    let mut t = Test::new(9, |s: &mut usize, ui| _ = ui.radio("Paper", s, &["A4", "A5"]));
    t.key(Key::Tab, NONE);
    assert_eq!((t.state, t.focus().as_str()), (9, "A4"));
    t.key(Key::Space, NONE);
    assert_eq!(t.state, 0);
    let none: [&str; 0] = [];
    Test::new(0, move |s: &mut usize, ui| _ = ui.radio("Empty", s, &none)).key(Key::Tab, NONE);
}

// ---- Dropdown ------------------------------------------------------------

fn city(s: &mut usize, ui: &mut Ui) {
    ui.dropdown("City", s, &CITIES);
    ui.button("After");
}

#[test]
fn a_dropdown_by_mouse() {
    let mut t = Test::new(0, city);
    assert_eq!(t.value("City"), "Ambon");
    t.click("City");
    assert!(t.is_on("Ambon") && !t.is_on("Medan"));
    // Behind it nothing can be used.
    assert!(!t.has("After"));
    t.click("Medan");
    assert_eq!(t.state, 3);
    assert!(t.has("After") && !t.has("Solo"));
    assert_eq!((t.value("City").as_str(), t.focus().as_str()), ("Medan", "City"));
    // A click beside it only closes it.
    t.click("City");
    t.move_to(600.0, 400.0);
    t.press();
    assert!(t.has("After") && t.state == 3);
}

#[test]
fn a_dropdown_by_keyboard() {
    let mut t = Test::new(0, city);
    t.key(Key::Tab, NONE);
    for open in [Key::Enter, Key::Space, Key::Down, Key::Up] {
        t.key(open, NONE);
        assert!(t.has("Solo"), "{open:?}");
        t.key(Key::Escape, NONE);
        assert!(!t.has("Solo") && t.focus() == "City");
    }
    t.key(Key::Down, NONE);
    t.key(Key::Down, NONE);
    t.key(Key::Enter, NONE);
    assert_eq!(t.state, 1);
    // A letter opens it at the next that begins with it, and goes on.
    t.write("s");
    t.key(Key::Enter, NONE);
    assert_eq!(CITIES[t.state], "Solo");
    t.write("su");
    t.key(Key::Enter, NONE);
    assert_eq!(CITIES[t.state], "Surabaya");
    t.key(Key::Enter, NONE);
    t.write("bb");
    t.key(Key::Enter, NONE);
    assert_eq!(CITIES[t.state], "Bogor");
    t.key(Key::Enter, NONE);
    t.key(Key::Home, NONE);
    t.key(Key::Tab, NONE);
    assert_eq!(CITIES[t.state], "Bogor", "Tab leaves it as it was");
}

#[test]
fn a_long_dropdown_scrolls_and_stays_in_the_window() {
    let all: Vec<String> = (1..=300).map(|i| format!("Row {i}")).collect();
    for (space, up) in [(0.0, false), (380.0, true)] {
        let all = all.clone();
        let mut t =
            Test::window(Window::new("Long").size(400.0, 500.0), 1.0, 149, move |s: &mut usize, ui| {
                ui.space(space);
                ui.dropdown("Row", s, &all);
            });
        let field = t.place("Row");
        t.click("Row");
        let (list, line) = (t.place("Row"), t.place("Row 150"));
        assert_eq!(list.y < field.y, up);
        assert!(
            list.y >= 8.0 && list.bottom() <= 492.0 && list.x >= 8.0 && list.right() <= 392.0,
            "{list:?}"
        );
        assert!(line.y >= list.y && line.bottom() <= list.bottom(), "the chosen one is in view");
        t.key(Key::End, NONE);
        let line = t.place("Row 300");
        assert!(line.y >= list.y && line.bottom() <= list.bottom(), "{line:?} in {list:?}");
        t.scroll(-400.0);
        t.key(Key::Enter, NONE);
        assert_eq!(t.state, 299);
    }
}

#[test]
fn a_dropdown_as_a_row_and_one_that_is_off() {
    let mut t = Test::new(0, |s: &mut usize, ui| {
        ui.note("For the weather").dropdown_row("City", s, &CITIES);
        ui.enabled(false, |ui| ui.dropdown("Other", s, &CITIES));
    });
    assert!(!t.enabled("Other"));
    t.click("Other");
    assert!(!t.has("Solo"));
    t.click("City");
    t.click("Bogor");
    assert_eq!((t.state, t.value("City").as_str()), (2, "Bogor"));
}

// ---- Numbers -------------------------------------------------------------

#[test]
fn a_number_is_typed_with_its_half_ready_states() {
    let mut t = Test::new(5, |s: &mut i32, ui| {
        ui.number("Copies", s, -20..=99);
        ui.button("After");
    });
    t.key(Key::Tab, NONE);
    t.write("-");
    assert_eq!((t.state, t.value("Copies").as_str()), (5, "-"));
    t.write("12");
    assert_eq!(t.state, -12);
    t.key(Key::Char('a'), CTRL);
    t.write("12x50");
    assert_eq!((t.state, t.value("Copies").as_str()), (99, "1250"), "no letters, and not above the limit");
    t.key(Key::Tab, NONE);
    assert_eq!(t.value("Copies"), "99");
    t.click("Copies");
    t.key(Key::Char('a'), CTRL);
    t.key(Key::Backspace, NONE);
    assert_eq!((t.state, t.value("Copies").as_str()), (99, ""));
    t.click("After");
    assert_eq!(t.value("Copies"), "99");
}

#[test]
fn a_number_goes_in_steps() {
    let mut t = Test::new((1.3, 3u8), |s: &mut (f64, u8), ui| {
        ui.step(0.25).number("Hours", &mut s.0, 0.0..=2.0);
        ui.number("Small", &mut s.1, 0..=4);
    });
    assert_eq!(t.value("Hours"), "1.30");
    t.key(Key::Tab, NONE);
    t.key(Key::Up, NONE);
    assert_eq!((t.state.0, t.value("Hours").as_str()), (1.5, "1.50"));
    t.key(Key::PageUp, NONE);
    assert_eq!(t.state.0, 2.0);
    t.key(Key::Down, NONE);
    assert_eq!(t.state.0, 1.75);
    // Typed with a comma, as many people do.
    t.key(Key::Char('a'), CTRL);
    t.write("0,5");
    assert_eq!(t.state.0, 0.5);

    // The wheel only works with the focus.
    let r = t.place("Small");
    t.move_to(r.x + 9.0, r.y + 9.0);
    t.scroll(48.0);
    assert_eq!(t.state.1, 3);
    t.click("Small");
    t.scroll(20.0);
    t.scroll(28.0);
    assert_eq!(t.state.1, 2);
    t.scroll(480.0);
    assert_eq!(t.state.1, 0);
    // Both have these buttons, and the last one counts.
    assert!(!t.enabled("Less") && t.enabled("More"));
    t.click("More");
    assert_eq!((t.state.1, t.focus().as_str()), (1, "Small"));
}

#[test]
fn the_decimal_sign_is_a_word_of_the_app() {
    let mut words = peechy::Words::default();
    words.decimal = ',';
    let window = Window::new("Angka").words(words);
    let t = Test::window(window, 1.0, 2.5, |s: &mut f32, ui| _ = ui.number("Jarak", s, 0.0..=9.0));
    assert_eq!(t.value("Jarak"), "2,5");
}

// ---- Password and search -------------------------------------------------

#[test]
fn a_password_stays_secret() {
    let mut t = Test::new(String::new(), |s: &mut String, ui| _ = ui.password("Password", s));
    t.set_clipboard("old");
    t.key(Key::Tab, NONE);
    t.write("satu duaé");
    assert_eq!(t.state, "satu duaé");
    let dots = "\u{2022}".repeat(9);
    assert_eq!(t.value("Password"), dots);
    for c in ['c', 'x'] {
        t.key(Key::Char('a'), CTRL);
        t.key(Key::Char(c), CTRL);
    }
    assert_eq!((t.clipboard().as_str(), t.state.as_str()), ("old", "satu duaé"));
    // By word would tell where words begin.
    t.key(Key::End, NONE);
    t.key(Key::Left, CTRL);
    t.write("x");
    assert_eq!(t.state, "xsatu duaé");
    // A click goes between two dots.
    let r = t.place("Password");
    t.move_to(r.x + 11.0 + 41.0, r.y + r.h / 2.0);
    t.press();
    t.write("-");
    assert_eq!(t.state, "xsat-u duaé");

    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Show");
    t.key(Key::Space, NONE);
    assert!(t.has("Hide") && !t.has("Show") && t.focus() == "Hide");
    assert_eq!(t.value("Password"), "\u{2022}".repeat(11), "also not to a screen reader");
    t.key(Key::Tab, NONE);
    t.key(Key::Char('a'), CTRL);
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.clipboard(), "xsat-u duaé");
}

#[test]
fn hidden_and_shown_look_different() {
    let pixels = |text: &str, show: bool| {
        let mut t = Test::new(text.to_owned(), |s: &mut String, ui| _ = ui.password("Password", s));
        if show {
            t.click("Show");
        }
        t.move_to(5.0, 300.0);
        t.pixels().2.to_vec()
    };
    assert!(pixels("aaaa", false) == pixels("wwww", false));
    assert!(pixels("aaaa", true) != pixels("wwww", true));
}

#[test]
fn escape_empties_a_search_first() {
    let mut t = Test::new((true, String::new()), |s: &mut (bool, String), ui| {
        if s.0 && ui.dialog("Find", |ui| _ = ui.search("Search names", &mut s.1)) {
            s.0 = false;
        }
    });
    assert!(!t.has("Clear"));
    t.write("red");
    t.key(Key::Escape, NONE);
    assert_eq!(t.state, (true, String::new()));
    t.write("blue");
    t.click("Clear");
    assert_eq!((t.state.1.as_str(), t.focus().as_str()), ("", "Search names"));
    t.key(Key::Escape, NONE);
    assert!(!t.state.0);
}

// ---- Menus and shortcuts -------------------------------------------------

#[derive(Default)]
struct Notes {
    done: Vec<&'static str>,
    text: String,
    grid: bool,
    asking: bool,
}

fn notes(s: &mut Notes, ui: &mut Ui) {
    ui.icon_only(Icon::MORE).menu_button("More", |ui| {
        if ui.icon(Icon::PLUS).shortcut("Ctrl+N").button("New") {
            s.done.push("new");
        }
        ui.separator();
        ui.checkbox("Grid", &mut s.grid);
        ui.menu_button("Share", |ui| {
            if ui.shortcut("Ctrl+Shift+C").button("Copy a link") {
                s.done.push("link");
            }
            ui.menu_button("Send to", |ui| {
                if ui.button("Sari") {
                    s.done.push("sari");
                }
            });
        });
        if ui.enabled(false, |ui| ui.shortcut("Ctrl+P").button("Print")) {
            s.done.push("print");
        }
    });
    ui.text_area("Text", &mut s.text);
    if ui.shortcut("Ctrl+S").button("Save") {
        s.done.push("save");
    }
    if ui.shortcut("Delete").button("Remove") {
        s.asking = true;
    }
    if s.asking
        && let Some(yes) = ui.ask_danger("Remove?", "It is gone then.", "Remove", "Keep")
    {
        s.asking = false;
        s.done.push(if yes { "removed" } else { "kept" });
    }
}

#[test]
fn a_menu_by_keyboard() {
    let mut t = Test::new(Notes::default(), notes);
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "More");
    t.key(Key::Down, NONE);
    assert!(t.has("New") && !t.has("Copy a link") && !t.enabled("Print"));
    t.key(Key::Down, NONE);
    t.key(Key::Space, NONE);
    assert!(t.state.grid && !t.has("New"));
    t.key(Key::Enter, NONE);
    assert!(t.is_on("Grid"));
    t.key(Key::Down, NONE);
    t.key(Key::Down, NONE);
    t.key(Key::Right, NONE);
    assert!(t.has("Copy a link") && t.has("New"));
    t.key(Key::Left, NONE);
    assert!(!t.has("Copy a link") && t.has("New"));
    t.key(Key::Right, NONE);
    t.write("s");
    t.key(Key::Enter, NONE);
    t.key(Key::Enter, NONE);
    assert_eq!(t.state.done, ["sari"]);
    assert_eq!(t.focus(), "More");
}

#[test]
fn a_menu_by_mouse() {
    let mut t = Test::new(Notes::default(), notes);
    t.click("More");
    t.click("Print");
    assert!(t.has("Print"), "a line that is off does nothing");
    t.click("Share");
    assert!(t.has("Copy a link"));
    // Straight to a line at the end, over other lines of the first menu.
    let (from, to) = (t.place("Share"), t.place("Send to"));
    let (x, y) = (from.right() - 20.0, from.y + 15.0);
    t.move_to(x, y);
    t.move_to(x + 12.0, y + (to.y + 15.0 - y) * 0.4);
    assert!(t.has("Send to"));
    t.click("Send to");
    t.click("Sari");
    assert_eq!(t.state.done, ["sari"]);
}

#[test]
fn shortcuts_work_from_anywhere_but_not_behind_a_dialog() {
    let mut t = Test::new(Notes::default(), notes);
    let shift = {
        let mut m = CTRL;
        m.shift = true;
        m
    };
    t.key(Key::Char('s'), CTRL);
    t.key(Key::Char('n'), CTRL);
    t.key(Key::Char('c'), shift);
    t.key(Key::Char('p'), CTRL);
    assert_eq!(t.state.done, ["save", "new", "link"]);

    // In a text the same keys are for the text.
    t.click("Text");
    t.write("ab");
    t.key(Key::Home, NONE);
    t.key(Key::Delete, NONE);
    assert_eq!((t.state.text.as_str(), t.state.asking), ("b", false));
    t.key(Key::Char('s'), CTRL);
    assert_eq!(t.state.done.len(), 4);

    t.click("Save");
    t.key(Key::Delete, NONE);
    assert!(t.state.asking);
    let n = t.state.done.len();
    t.key(Key::Char('s'), CTRL);
    t.key(Key::Char('n'), CTRL);
    assert_eq!(t.state.done.len(), n);
    // What removes something is never one Enter away.
    assert_eq!(t.focus(), "Keep");
    t.key(Key::Enter, NONE);
    assert_eq!(t.state.done.last(), Some(&"kept"));
}

#[test]
fn a_tooltip_has_the_shortcut_as_the_system_writes_it() {
    let mut t = Test::new((), |_, ui| _ = ui.icon_only(Icon::SAVE).shortcut("Ctrl+Shift+S").button("Save"));
    let mut words = peechy::Words::default();
    words.keys = vec![("Ctrl".into(), "Strg".into())];
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Save");
    let shown = if MAC { "⇧⌘S" } else { "Ctrl+Shift+S" };
    assert_eq!(t.shortcut("Save"), shown);
    let window = Window::new("Notizen").words(words);
    let t = Test::window(window, 1.0, (), |_, ui| _ = ui.shortcut("Ctrl++").button("Gross"));
    assert_eq!(t.shortcut("Gross"), if MAC { "⌘+" } else { "Strg++" });
}

#[test]
fn a_shortcut_can_go_to_a_field_and_an_app_can_ask_for_keys() {
    let mut t = Test::new((String::new(), 0), |s: &mut (String, i32), ui| {
        ui.button("First");
        ui.shortcut("Ctrl+F").search("Search", &mut s.0);
        if ui.pressed("F5") {
            s.1 += 1;
        }
    });
    t.key(Key::Char('f'), CTRL);
    assert_eq!(t.focus(), "Search");
    t.write("f");
    t.key(Key::F(5), NONE);
    assert_eq!(t.state, ("f".to_owned(), 1));
}

#[test]
#[should_panic(expected = "is not a shortcut")]
#[cfg(debug_assertions)]
fn a_wrong_shortcut_says_so() {
    Test::new((), |_, ui| _ = ui.shortcut("Ctrl-S").button("Save"));
}

// ---- The rest ------------------------------------------------------------

#[test]
fn icons_do_not_change_what_a_widget_is() {
    const TREE: Icon = Icon::line("M12 22v-8M12 2 5 14h14z");
    for theme in [peechy::Theme::light(), peechy::Theme::pixel()] {
        let window = Window::new("Icons").theme(theme);
        let mut t = Test::window(window, 1.5, (0, Some(0)), |s: &mut (i32, Option<usize>), ui| {
            ui.row(|ui| {
                s.0 += i32::from(ui.icon(TREE).primary("Plant"));
                s.0 += i32::from(ui.icon_only(Icon::TRASH).danger("Cut down"));
            });
            ui.icon(Icon::LOCK).open_row("Gate", "Closed");
            ui.list("Trees", 2, &mut s.1, |i| Item::new(["Oak", "Ash"][i]).icon(TREE));
        });
        t.click("Plant");
        t.click("Cut down");
        t.click("Ash");
        assert_eq!(t.state, (2, Some(1)));
    }
}

#[test]
fn a_test_has_no_window_for_a_file_dialog() {
    use winit::raw_window_handle::HasWindowHandle;
    Test::new((), |_, ui| assert!(ui.window_handle().window_handle().is_err()));
}

#[test]
fn a_number_button_goes_on_while_it_is_held() {
    use std::time::Duration;
    let ms = Duration::from_millis;
    let mut t = Test::new(5, |s: &mut i32, ui| _ = ui.number("Copies", s, 1..=9));
    let r = t.place("More");
    t.move_to(r.x + 5.0, r.y + 5.0);
    t.hold();
    assert_eq!(t.state, 6);
    assert_eq!(t.next_draw(), Some(ms(400)));
    t.wait(ms(390));
    assert_eq!(t.state, 6);
    t.wait(ms(10));
    t.wait(ms(50));
    assert_eq!(t.state, 8);
    // Beside the button it waits, and comes back.
    t.move_to(5.0, 5.0);
    t.wait(ms(50));
    assert_eq!(t.state, 8);
    t.move_to(r.x + 5.0, r.y + 5.0);
    t.wait(ms(50));
    assert_eq!(t.state, 9);
    // At the limit, and after it is let go, the window rests.
    t.wait(ms(50));
    assert_eq!((t.state, t.next_draw()), (9, None));
    t.release();
    assert_eq!((t.state, t.next_draw()), (9, None));
    t.click("Less");
    t.wait(ms(900));
    assert_eq!((t.state, t.next_draw()), (8, None));
}
