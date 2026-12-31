//! Text of several lines, pictures, codes, context menus and tooltips.

mod common;

use accesskit::{Action, ActionData, NodeId, Role, TextPosition, TextSelection};
use common::*;
use peechy::{Command, Event, Image, Item, Key, MenuItem, Mods, Theme, Ui};
use std::time::Duration;

// ---- Text of several lines -----------------------------------------------

fn area(s: &mut String, ui: &mut Ui) {
    ui.text_area("Text", s, "Write here", 120.0);
    ui.button("After");
}

fn writing() -> Test<String> {
    let mut t = Test::new(400.0, 300.0, String::new(), area);
    t.key(Key::Tab, NONE);
    t
}

/// Writes with Enter for every line break.
fn write(t: &mut Test<String>, text: &str) {
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            t.key(Key::Enter, NONE);
        }
        t.write(line);
    }
}

/// The text runs in the tree: their id, text, and top and bottom.
fn runs<S>(t: &Test<S>) -> Vec<(NodeId, String, f64, f64)> {
    let nodes = t.ui.tree().nodes.into_iter().filter(|n| n.1.role() == Role::TextRun);
    nodes
        .map(|(id, n)| {
            let b = n.bounds().unwrap();
            (id, n.value().unwrap().to_owned(), b.y0, b.y1)
        })
        .collect()
}

/// Line and letter of the cursor.
fn cursor<S>(t: &Test<S>) -> (usize, usize) {
    let at = t.node("Text").text_selection().unwrap().focus;
    (runs(t).iter().position(|r| r.0 == at.node).unwrap(), at.character_index)
}

#[test]
fn enter_makes_lines_and_arrows_go_through_them() {
    let mut t = writing();
    write(&mut t, "first line\nab\nthe third");
    assert_eq!(t.s, "first line\nab\nthe third");
    assert_eq!(cursor(&t), (2, 9));
    t.key(Key::Up, NONE);
    assert_eq!(cursor(&t), (1, 2));
    // The place in the line comes back after a short one.
    t.key(Key::Up, NONE);
    assert_eq!(cursor(&t), (0, 9));
    t.key(Key::Home, NONE);
    assert_eq!(cursor(&t), (0, 0));
    t.key(Key::End, NONE);
    assert_eq!(cursor(&t), (0, 10));
    t.key(Key::Right, NONE);
    assert_eq!(cursor(&t), (1, 0));
    t.key(Key::Down, SHIFT);
    t.key(Key::End, SHIFT);
    t.key(Key::Backspace, NONE);
    assert_eq!(t.s, "first line\n");
    assert_eq!(cursor(&t), (1, 0));
    t.key(Key::Backspace, NONE);
    assert_eq!(t.s, "first line");
    t.key(Key::Home, CTRL);
    t.key(Key::Enter, NONE);
    assert_eq!(t.s, "\nfirst line");
    // An app can use Ctrl+Enter, for example to send.
    t.key(Key::Enter, CTRL);
    assert_eq!(t.s, "\nfirst line");
}

#[test]
fn long_lines_wrap_and_a_link_too() {
    let link = format!("https://example.org/{}", "a1b2".repeat(60));
    let text = format!("{}\n{link}", "some words ".repeat(20));
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut t = Test::new(400.0, 300.0, text.clone(), area);
        t.ui.resize(400.0, 300.0, scale);
        t.draw();
        let all = runs(&t);
        assert!(all.len() > 9, "{}", all.len());
        assert_eq!(all.iter().map(|r| r.1.as_str()).collect::<String>(), text);
        for (_, n) in t.ui.tree().nodes.iter().filter(|n| n.1.role() == Role::TextRun) {
            let (x, w) = (n.character_positions().unwrap(), n.character_widths().unwrap());
            let last = n.value().unwrap().trim_end().chars().count() - 1;
            assert!(x[last] + w[last] <= 372.5, "{} at {scale}", x[last] + w[last]);
        }
        accesskit_consumer::Tree::new(t.ui.tree(), true);
    }
}

#[test]
fn the_cursor_stays_in_view_and_the_wheel_is_free() {
    let mut t = writing();
    let text = (1..=30).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
    write(&mut t, &text);
    let y = |t: &Test<_>| t.node("Text").scroll_y().unwrap();
    let seen = |t: &Test<_>| {
        let b = t.node("Text").bounds().unwrap();
        let r = &runs(t)[cursor(t).0];
        r.2 >= b.y0 && r.3 <= b.y1
    };
    assert_eq!(Some(y(&t)), t.node("Text").scroll_y_max());
    assert!(seen(&t));
    for (key, line) in [(Key::PageUp, 25), (Key::PageUp, 21), (Key::PageDown, 25)] {
        t.key(key, NONE);
        assert!((cursor(&t).0 as i32 - line).abs() <= 1, "{:?}", cursor(&t));
        assert!(seen(&t));
    }
    t.key(Key::Home, CTRL);
    assert_eq!((cursor(&t), y(&t)), ((0, 0), 0.0));
    // The wheel moves the text and leaves the cursor.
    t.event(Event::Move(100.0, 80.0));
    t.event(Event::Wheel(100.0));
    t.draw();
    assert_eq!((cursor(&t), y(&t)), ((0, 0), 100.0));
    assert!(!seen(&t));
    t.write("x");
    assert!(seen(&t) && t.s.starts_with("xline 1"));
    // A shorter text from the app leaves no empty space.
    t.key(Key::End, CTRL);
    t.s = "short".into();
    t.draw();
    assert_eq!(y(&t), 0.0);
}

#[test]
fn the_mouse_selects_over_lines() {
    let mut t = Test::new(400.0, 300.0, "one two\nthree four\nfive".into(), area);
    let line = |t: &Test<_>, i: usize| ((runs(t)[i].2 + runs(t)[i].3) / 2.0) as f32;
    t.click_at((390.0, line(&t, 1)));
    assert_eq!(cursor(&t), (1, 10));
    t.event(Event::Press { clicks: 2 });
    t.event(Event::Release);
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.ui.clipboard(), "four");
    t.event(Event::Press { clicks: 3 });
    t.event(Event::Release);
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.ui.clipboard().trim_end(), "three four");
    t.event(Event::Move(14.0, line(&t, 0)));
    t.event(Event::Press { clicks: 1 });
    t.event(Event::Move(390.0, line(&t, 1)));
    t.event(Event::Release);
    t.key(Key::Char('x'), CTRL);
    assert_eq!((t.ui.clipboard().as_str(), t.s.as_str()), ("one two\nthree four", "\nfive"));
}

#[test]
fn pasting_keeps_line_breaks() {
    let mut t = writing();
    t.ui.set_clipboard("a\r\nb\rc\n\td\u{7}\n");
    t.key(Key::Char('v'), CTRL);
    assert_eq!(t.s, "a\nb\nc\n\td\n");
    assert_eq!(cursor(&t), (4, 0));
    t.key(Key::Char('z'), CTRL);
    assert_eq!(t.s, "");
}

#[test]
fn a_tab_is_an_empty_place() {
    let pixels = |s: &str| Test::new(200.0, 160.0, s.to_owned(), area).ui.pixels().2.to_vec();
    assert!(pixels("a\tb") == pixels("a b"));
    assert!(pixels("a\u{e123}b") != pixels("a b"));
}

#[test]
fn undo_goes_over_lines_by_word() {
    let mut t = writing();
    write(&mut t, "one two\nthree");
    for text in ["one two\n", "one ", ""] {
        t.key(Key::Char('z'), CTRL);
        assert_eq!(t.s, text);
    }
    for _ in 0..3 {
        t.key(Key::Char('y'), CTRL);
    }
    assert_eq!((t.s.as_str(), cursor(&t)), ("one two\nthree", (1, 5)));
}

#[test]
fn an_input_method_writes_in_the_second_line() {
    let mut t = writing();
    write(&mut t, "a\n");
    t.event(Event::Preedit("にほ".into(), Some((6, 6))));
    assert_eq!((t.s.as_str(), runs(&t)[1].1.as_str()), ("a\n", "にほ"));
    // Not finished, so Enter and the arrows are not for the text.
    t.event(Event::Preedit(String::new(), None));
    t.event(Event::Text("日本".into()));
    assert_eq!((t.s.as_str(), cursor(&t)), ("a\n日本", (1, 2)));
}

#[test]
fn tab_leaves_the_field_and_comes_back_without_selecting() {
    let mut t = writing();
    write(&mut t, "a\nb");
    t.key(Key::Tab, NONE);
    assert_eq!((t.focus().as_str(), t.s.as_str()), ("After", "a\nb"));
    t.key(Key::Tab, SHIFT);
    t.write("c");
    assert_eq!(t.s, "a\nbc");
}

#[test]
fn a_screen_reader_reads_and_changes_lines() {
    let mut t = Test::new(400.0, 300.0, "one\ntwo\n".into(), area);
    let node = t.node("Text");
    assert_eq!((node.role(), node.placeholder()), (Role::MultilineTextInput, Some("Write here")));
    assert_eq!(runs(&t).iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["one\n", "two\n", ""]);
    let (id, _) = t.find("Text").unwrap();
    t.ask(id, Action::Focus, None);
    let at = |line: usize, character_index| TextPosition { node: runs(&t)[line].0, character_index };
    let select = TextSelection { anchor: at(0, 2), focus: at(1, 1) };
    t.ask(id, Action::SetTextSelection, Some(ActionData::SetTextSelection(select)));
    assert_eq!(*t.node("Text").text_selection().unwrap(), select);
    t.ask(id, Action::ReplaceSelectedText, Some(ActionData::Value("X\nY".into())));
    assert_eq!(t.s, "onX\nYwo\n");
    let reader = accesskit_consumer::Tree::new(t.ui.tree(), true);
    let node = reader.state().focus().unwrap();
    assert!(node.supports_text_ranges());
    assert_eq!(node.document_range().text(), "onX\nYwo\n");
}

#[test]
fn a_text_area_can_be_disabled_and_tiny() {
    fn off(s: &mut String, ui: &mut Ui) {
        ui.enabled(false, |ui| ui.text_area("Text", s, "", 60.0));
    }
    let mut t = Test::new(300.0, 100.0, "a\nb\nc\nd\ne\nf\ng".into(), off);
    t.click("Text");
    t.write("x");
    assert!(t.node("Text").is_disabled() && !t.s.contains('x'));
    for (w, h) in [(1.0, 1.0), (20.0, 20.0), (60.0, 200.0)] {
        let mut t = Test::new(w, h, "some long words\n\nmore".into(), area);
        t.key(Key::Tab, NONE);
        t.write("x");
        t.key(Key::PageUp, SHIFT);
        assert!(t.s.ends_with('x'));
    }
}

// ---- Pictures ------------------------------------------------------------

/// Black and white squares of one pixel, half of them see-through.
fn dots(w: u32, h: u32, alpha: u8) -> Image {
    let dot =
        |i: u32| if (i % w + i / w).is_multiple_of(2) { [0, 0, 0, 255] } else { [255, 255, 255, alpha] };
    Image::from_rgba(w, h, &(0..w * h).flat_map(dot).collect::<Vec<u8>>()).unwrap()
}

fn pixel<S>(t: &Test<S>, x: u32, y: u32) -> [u8; 3] {
    let (w, _, data) = t.ui.pixels();
    let i = ((y * w + x) * 4) as usize;
    [data[i], data[i + 1], data[i + 2]]
}

#[test]
fn a_picture_gets_smaller_smoothly() {
    fn screen(s: &mut Image, ui: &mut Ui) {
        ui.image(s, "Dots", 50.0);
    }
    let t = Test::new(300.0, 200.0, dots(400, 200, 255), screen);
    let b = t.node("Dots").bounds().unwrap();
    assert_eq!((b.width(), b.height()), (100.0, 50.0));
    assert_eq!(t.node("Dots").role(), Role::Image);
    // Every new pixel has as much black as white.
    for (x, y) in [(0, 0), (50, 25), (99, 49)] {
        assert_eq!(pixel(&t, x, y), [128; 3]);
    }
    let back = Theme::pixel().back as u8;
    assert_eq!(pixel(&t, 100, 10), [back; 3]);
    // White that is not there lets the back through.
    let t = Test::new(300.0, 200.0, dots(400, 200, 0), screen);
    assert_eq!(pixel(&t, 50, 25), [back / 2; 3]);
    // It does not become larger than it is, and never too wide.
    let t = Test::new(300.0, 200.0, dots(20, 10, 255), screen);
    assert_eq!(t.node("Dots").bounds().unwrap().width(), 20.0);
    let t = Test::new(60.0, 200.0, dots(400, 200, 255), screen);
    assert!((t.node("Dots").bounds().unwrap().height() - 30.0).abs() < 0.01);
}

#[test]
fn a_picture_needs_the_right_number_of_bytes() {
    assert!(Image::from_rgba(2, 2, &[0; 15]).is_none());
    assert!(Image::from_rgba(0, 0, &[]).is_none());
    assert!(Image::from_rgba(2, 2, &[0; 16]).is_some());
}

#[test]
fn pictures_in_a_list_stay_the_same_while_it_scrolls() {
    fn screen(s: &mut Image, ui: &mut Ui) {
        let line = |i: usize| Item { text: "Line", image: (i != 1).then_some(&*s), ..Default::default() };
        ui.list("List", 200.0, &(0..100).map(line).collect::<Vec<_>>(), &mut None);
    }
    let grey = Image::from_rgba(80, 80, &[128, 128, 128, 255].repeat(6400)).unwrap();
    let mut t = Test::new(300.0, 200.0, grey, screen);
    t.ui.resize(300.0, 200.0, 1.25);
    t.event(Event::Move(100.0, 100.0));
    for _ in 0..20 {
        // 34 points are 42.5 pixels, and still every picture is 43.
        let column: Vec<_> = (0..250).map(|y| pixel(&t, 30, y)).collect();
        let parts: Vec<_> = column.chunk_by(|a, b| a == b).map(|c| (c[0], c.len())).collect();
        // The first can be cut off, and the last fades.
        let whole: Vec<_> = parts[1..].iter().filter(|p| p.0 == [128; 3] && p.1 > 41).map(|p| p.1).collect();
        assert!(!whole.is_empty() && whole.iter().all(|n| *n == 43), "{whole:?}");
        t.event(Event::Wheel(7.3));
        t.draw();
    }
}

// ---- Codes ---------------------------------------------------------------

#[test]
fn a_code_has_sharp_squares_and_an_even_border() {
    // Not a real code. The corners are dark, to find the edges.
    const SIDE: usize = 21;
    fn cell(x: usize, y: usize) -> bool {
        (x * 7 + y * 5).is_multiple_of(3) || (x.is_multiple_of(20) && y.is_multiple_of(20))
    }
    fn screen(_: &mut (), ui: &mut Ui) {
        let cells: Vec<bool> = (0..SIDE * SIDE).map(|i| cell(i % SIDE, i / SIDE)).collect();
        ui.space(3.3);
        ui.code(&cells, "A code", 200.0);
        // Not a square, so there is nothing to draw.
        ui.code(&cells[1..], "Broken", 200.0);
    }
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
        let mut t = Test::new(300.0, 300.0, (), screen);
        t.ui.resize(300.0, 300.0, scale);
        t.draw();
        assert_eq!(t.node("A code").role(), Role::Image);
        assert!(t.find("Broken").is_none());
        let (w, h, _) = t.ui.pixels();
        let back = pixel(&t, w - 1, h - 1);
        let light: Vec<_> =
            (0..w * h).map(|i| (i % w, i / w)).filter(|p| pixel(&t, p.0, p.1) != back).collect();
        let (x0, y0) = light[0];
        let (x1, y1) = *light.last().unwrap();
        let all = x1 + 1 - x0;
        assert_eq!((all, all % 29), (y1 + 1 - y0, 0), "at {scale}");
        let one = all / 29;
        assert_eq!(one, (200.0 * scale) as u32 / 29);
        for (x, y) in light {
            let (cx, cy) = (((x - x0) / one) as usize, ((y - y0) / one) as usize);
            let inside = (4..25).contains(&cx) && (4..25).contains(&cy);
            let dark = inside && cell(cx - 4, cy - 4);
            assert_eq!(pixel(&t, x, y), if dark { [0; 3] } else { [255; 3] }, "{x} {y} at {scale}");
        }
    }
}

// ---- Context menus -------------------------------------------------------

struct Files {
    names: Vec<String>,
    chosen: Option<usize>,
    done: Vec<(usize, Option<usize>)>,
    clicks: u32,
    dialog: bool,
}

fn files(s: &mut Files, ui: &mut Ui) {
    let items: Vec<Item> = s.names.iter().map(|n| Item { text: n, ..Default::default() }).collect();
    ui.list("Files", 200.0, &items, &mut s.chosen);
    let line = |text, enabled| MenuItem { text, enabled };
    let menu = [line("Open", false), line("Copy", true), line("Print", false), line("Remove", true)];
    if let Some(i) = ui.context_menu(&menu) {
        s.done.push((i, s.chosen));
        s.dialog = i == 3;
    }
    s.clicks += u32::from(ui.button("Other"));
    if s.dialog {
        s.dialog = !ui.dialog("Remove?", "", |ui| _ = ui.primary("Yes"));
    }
}

fn menu_test(w: f32, h: f32) -> Test<Files> {
    let names = (0..20).map(|i| format!("File {i}")).collect();
    Test::new(w, h, Files { names, chosen: None, done: vec![], clicks: 0, dialog: false }, files)
}

fn right_click<S>(t: &mut Test<S>, (x, y): (f32, f32)) {
    t.event(Event::Move(x, y));
    t.event(Event::Menu);
}

/// The line of the open menu that Enter would take.
fn active<S>(t: &Test<S>) -> Option<String> {
    let tree = t.ui.tree();
    let menu = tree.nodes.iter().find(|n| n.1.role() == Role::Menu).expect("a menu");
    assert_eq!(tree.focus, menu.0);
    let id = menu.1.active_descendant()?;
    tree.nodes.iter().find(|n| n.0 == id).unwrap().1.label().map(str::to_owned)
}

#[test]
fn a_right_click_opens_a_menu_for_that_line() {
    let mut t = menu_test(500.0, 400.0);
    let at = t.middle("File 2");
    right_click(&mut t, at);
    assert_eq!((t.s.chosen, active(&t)), (Some(2), None));
    // Only the menu is left for a screen reader.
    assert!(t.find("File 2").is_none() && t.find("Other").is_none());
    let open = t.node("Open");
    assert_eq!((open.role(), open.is_disabled()), (Role::MenuItem, true));
    assert_eq!((open.position_in_set(), open.size_of_set()), (Some(1), Some(4)));
    accesskit_consumer::Tree::new(t.ui.tree(), true);

    // A disabled line does nothing, and the menu stays.
    t.click("Open");
    assert!(t.s.done.is_empty() && t.find("Open").is_some());
    t.click("Copy");
    assert_eq!((t.s.done.as_slice(), t.focus().as_str()), (&[(1, Some(2))][..], "Files"));
    assert!(t.find("Copy").is_none());
}

#[test]
fn the_keyboard_opens_and_uses_a_menu() {
    let mut t = menu_test(500.0, 400.0);
    t.key(Key::Menu, NONE);
    assert!(t.find("Copy").is_none());
    t.key(Key::Tab, NONE);
    t.key(Key::Down, NONE);
    t.key(Key::Down, NONE);
    t.key(Key::Menu, NONE);
    // It starts at the first line that can be used, and skips the others.
    for (key, name) in [
        (None, "Copy"),
        (Some(Key::Down), "Remove"),
        (Some(Key::Down), "Copy"),
        (Some(Key::Up), "Remove"),
        (Some(Key::Home), "Copy"),
        (Some(Key::End), "Remove"),
    ] {
        if let Some(key) = key {
            t.key(key, NONE);
        }
        assert_eq!(active(&t).as_deref(), Some(name));
    }
    // The list did not move, and Escape gives the focus back.
    t.key(Key::Escape, NONE);
    assert_eq!((t.s.chosen, t.focus().as_str(), t.s.done.len()), (Some(1), "Files", 0));
    t.key(Key::Menu, NONE);
    t.key(Key::Enter, NONE);
    assert_eq!((t.s.done.as_slice(), t.s.dialog), (&[(1, Some(1))][..], false));

    // A choice can open a dialog, and later the focus is back in the list.
    t.key(Key::Menu, NONE);
    t.key(Key::End, NONE);
    t.key(Key::Enter, NONE);
    assert_eq!(t.focus(), "Yes");
    t.key(Key::Escape, NONE);
    assert_eq!(t.focus(), "Files");
}

#[test]
fn a_click_beside_a_menu_only_closes_it() {
    let mut t = menu_test(500.0, 400.0);
    let (at, other) = (t.middle("File 0"), t.middle("Other"));
    right_click(&mut t, at);
    let b = t.find("Copy").map(|_| t.ui.tree()).unwrap();
    let menu = b.nodes.iter().find(|n| n.1.role() == Role::Menu).unwrap().1.bounds().unwrap();
    assert!(!menu.contains(accesskit::Point::new(other.0.into(), other.1.into())), "{menu:?} {other:?}");
    t.click_at(other);
    assert_eq!((t.s.clicks, t.find("Copy").is_none()), (0, true));
    t.click_at(other);
    assert_eq!(t.s.clicks, 1);
    // A right click beside it opens it there.
    let second = t.middle("File 3");
    right_click(&mut t, at);
    t.event(Event::Move(20.0, second.1));
    t.event(Event::Menu);
    assert_eq!((t.s.chosen, active(&t)), (Some(3), None));
    // Another program becomes active.
    t.event(Event::Active(false));
    assert!(t.find("Copy").is_none());
    assert!(!t.ui.commands().contains(&Command::Menu));
}

#[test]
fn a_menu_stays_inside_the_window() {
    for (w, h) in [(500.0f32, 400.0f32), (300.0, 210.0), (120.0, 90.0), (30.0, 20.0)] {
        for at in [(2.0, 2.0), (w - 20.0, 2.0), (2.0, h.min(190.0) - 3.0), (w - 20.0, h.min(190.0) - 3.0)] {
            let mut t = menu_test(w, h);
            right_click(&mut t, at);
            let tree = t.ui.tree();
            let b = tree.nodes.iter().find(|n| n.1.role() == Role::Menu).unwrap().1.bounds().unwrap();
            assert!(b.x0 >= 0.0 && b.y0 >= 0.0 && b.x1 <= w.into() && b.y1 <= h.into(), "{w} {h} {b:?}");
            // The last line can be reached, also when it has to scroll.
            t.key(Key::End, NONE);
            let last = t.node("Remove").bounds().unwrap();
            if h > 60.0 {
                assert!(last.y0 >= b.y0 && last.y1 <= b.y1, "{w} {h} {last:?} in {b:?}");
            }
            t.key(Key::Enter, NONE);
            assert_eq!(t.s.done.len(), 1);
        }
    }
}

#[test]
fn a_screen_reader_can_open_a_menu() {
    let mut t = menu_test(500.0, 400.0);
    let (id, node) = t.find("Files").unwrap();
    assert!(node.supports_action(Action::ShowContextMenu));
    t.ask(id, Action::ShowContextMenu, None);
    let copy = t.find("Copy").unwrap().0;
    t.ask(copy, Action::Click, None);
    assert_eq!(t.s.done, [(1, None)]);
}

#[test]
fn a_menu_goes_away_with_its_widget() {
    fn screen(s: &mut bool, ui: &mut Ui) {
        if *s {
            ui.button("Here");
            ui.context_menu(&[MenuItem { text: "Copy", enabled: true }]);
        }
        ui.button("Other");
    }
    let mut t = Test::new(300.0, 200.0, true, screen);
    let at = t.middle("Here");
    right_click(&mut t, at);
    assert!(t.find("Copy").is_some());
    t.s = false;
    t.draw();
    assert!(t.find("Copy").is_none());
    t.click("Other");
    assert_eq!(t.focus(), "Other");
}

// ---- Tooltips ------------------------------------------------------------

fn tips(off: &mut bool, ui: &mut Ui) {
    ui.button("First");
    ui.tooltip("Explains the first");
    ui.space(60.0);
    ui.enabled(!*off, |ui| ui.button("Second"));
    ui.tooltip("Explains the second");
    ui.space(60.0);
    ui.choice("Third", "Value");
    ui.tooltip("Explains the third");
}

/// Something is drawn beside the widgets.
fn shows(t: &mut Test<bool>) -> bool {
    let now = t.ui.pixels().2.to_vec();
    let mut plain = Test::new(400.0, 400.0, t.s, |off, ui| {
        ui.button("First");
        ui.space(60.0);
        ui.enabled(!*off, |ui| ui.button("Second"));
        ui.space(60.0);
        ui.choice("Third", "Value");
    });
    plain.draw();
    // Below the first and the second button.
    let part = |d: &[u8]| [55 * 1600..100 * 1600, 163 * 1600..208 * 1600].map(|r| d[r].to_vec());
    part(&now) != part(plain.ui.pixels().2)
}

const PAUSE: Duration = Duration::from_millis(600);

#[test]
fn a_tooltip_comes_after_a_pause_and_only_draws_once() {
    let mut t = Test::new(400.0, 400.0, false, tips);
    assert_eq!(t.ui.next_draw(), None);
    let first = t.middle("First");
    t.event(Event::Move(first.0, first.1));
    assert!(!shows(&mut t));
    assert_eq!(t.ui.next_draw(), Some(PAUSE));
    t.ui.wait(PAUSE / 2);
    t.draw();
    assert_eq!((shows(&mut t), t.ui.next_draw()), (false, Some(PAUSE / 2)));
    t.ui.wait(PAUSE / 2);
    t.draw();
    // Then it rests.
    assert_eq!((shows(&mut t), t.ui.next_draw()), (true, None));
    t.event(Event::Move(first.0, 80.0));
    assert_eq!((shows(&mut t), t.ui.next_draw()), (false, None));
}

#[test]
fn a_tooltip_goes_away_with_a_click_or_a_key() {
    let mut t = Test::new(400.0, 400.0, false, tips);
    let first = t.middle("First");
    for e in
        [Event::Press { clicks: 1 }, Event::Key { key: Key::Escape, mods: Mods::default(), repeat: false }]
    {
        t.event(Event::Leave);
        t.event(Event::Move(first.0, first.1));
        t.ui.wait(PAUSE);
        t.draw();
        assert!(shows(&mut t));
        t.event(e);
        t.event(Event::Release);
        assert!(!shows(&mut t));
        // And it does not come back while the pointer stays.
        t.ui.wait(PAUSE * 2);
        t.draw();
        assert_eq!((shows(&mut t), t.ui.next_draw()), (false, None));
    }
}

#[test]
fn a_tooltip_follows_the_keyboard() {
    let mut t = Test::new(400.0, 400.0, false, tips);
    for _ in 0..2 {
        t.key(Key::Tab, NONE);
        assert_eq!((shows(&mut t), t.ui.next_draw()), (false, Some(PAUSE)));
        t.ui.wait(PAUSE);
        t.draw();
        assert!(shows(&mut t));
    }
}

#[test]
fn a_disabled_button_can_explain_itself() {
    let mut t = Test::new(400.0, 400.0, true, tips);
    let second = t.middle("Second");
    t.event(Event::Move(second.0, second.1));
    t.ui.wait(PAUSE);
    t.draw();
    assert!(shows(&mut t));
}

#[test]
fn a_tooltip_is_the_description() {
    let t = Test::new(400.0, 400.0, false, tips);
    assert_eq!(t.node("First").description(), Some("Explains the first"));
    assert_eq!(t.node("Third").description(), Some("Value. Explains the third"));
}
