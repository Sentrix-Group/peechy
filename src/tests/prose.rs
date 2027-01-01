//! Text from strangers, what a screen reader hears of it, and where a toast
//! goes.

use super::*;
use std::time::{Duration, Instant};

#[allow(clippy::ptr_arg)]
fn links(s: &mut String, ui: &mut Ui) {
    ui.selectable(|ui| _ = ui.text_with_links(s));
}

/// A mistake here costs minutes and not seconds, so the limit can be wide.
#[test]
fn a_hostile_text_does_not_stop_the_window() {
    let texts = [
        "https://a.example/".to_owned() + &")".repeat(100_000),
        "http://-".repeat(50_000),
        "http://a.b ".repeat(20_000),
        "x".repeat(300_000),
        "e".to_owned() + &"\u{301}".repeat(100_000),
        "\u{e01}".to_owned() + &"\u{e49}".repeat(100_000),
        "\u{202e}a\u{202c}b".repeat(20_000),
        "\u{202e}".repeat(100_000),
        // parley panics with more than 65535 styles.
        "\u{1f351}a".repeat(70_000),
    ];
    for text in texts {
        let start = Instant::now();
        let name: String = text.chars().take(20).collect();
        let mut t = Test::themed(400.0, 300.0, Theme::light(), text, links);
        for x in 0..5 {
            t.event(Event::Move(x as f32, 20.0));
        }
        t.key(Key::Tab, NONE);
        t.key(Key::Char('a'), CTRL);
        t.key(Key::Char('c'), CTRL);
        assert!(t.ui.clipboard() == t.s, "{name:?} is not copied whole");
        assert!(start.elapsed() < Duration::from_secs(20), "{name:?} took {:?}", start.elapsed());
    }
}

fn area(s: &mut String, ui: &mut Ui) {
    ui.text_area("Notes", s);
}

/// Pasted, and then changed at both ends.
#[test]
fn a_hostile_text_does_not_stop_a_field() {
    let notes = "Picked the lower rows before noon.\n\nThe ladder needs a new step.\n".repeat(15_000);
    let texts = [
        notes,
        "x".repeat(900_000),
        "\n".repeat(300_000),
        "e".to_owned() + &"\u{301}".repeat(200_000),
        "\u{1f351}a".repeat(70_000),
        "\u{202e}a".repeat(100_000),
        "سلام الخوخ ".repeat(10_000),
    ];
    for text in texts {
        for line in [false, true] {
            let start = Instant::now();
            let name: String = text.chars().take(10).collect();
            let screen =
                if line { |s: &mut String, ui: &mut Ui| _ = ui.text_field("Notes", s) } else { area };
            let mut t = Test::themed(400.0, 300.0, Theme::light(), String::new(), screen);
            t.key(Key::Tab, NONE);
            t.ui.set_clipboard(&text);
            t.key(Key::Char('v'), CTRL);
            let most = if line { 4096 } else { 1_000_000 };
            let whole = if line { text.trim_end_matches('\n') } else { &text };
            assert_eq!(t.s.chars().count(), whole.chars().count().min(most));
            let pasted = t.s.clone();
            t.key(Key::Backspace, NONE);
            t.event(Event::Text("a".into()));
            t.key(Key::Home, CTRL);
            t.event(Event::Text("b".into()));
            for key in [Key::PageDown, Key::Up, Key::End, Key::Right, Key::Delete, Key::Enter] {
                t.key(key, NONE);
            }
            for _ in 0..12 {
                t.key(Key::Char('z'), CTRL);
            }
            assert!(t.s.is_empty(), "{name:?} {line}");
            for _ in 0..12 {
                t.key(Key::Char('y'), CTRL);
            }
            assert!(t.s.len() + 20 > pasted.len());
            assert!(start.elapsed() < Duration::from_secs(40), "{name:?} {line} took {:?}", start.elapsed());
        }
    }
}

#[test]
fn a_screen_reader_follows_the_cursor_in_a_long_text() {
    let mut t = Test::themed(400.0, 300.0, Theme::light(), "Dry until Friday.\n".repeat(10_000), area);
    t.key(Key::Tab, NONE);
    for (key, mods) in [(Key::Home, CTRL), (Key::Down, NONE), (Key::End, CTRL), (Key::Up, NONE)] {
        t.key(key, mods);
        t.key(Key::Home, NONE);
        t.key(Key::End, SHIFT);
        assert_eq!(heard(&t), if (key, mods) == (Key::End, CTRL) { "" } else { "Dry until Friday." });
        // Only what is near.
        assert!(t.ui.tree().nodes.len() < 1000);
    }
    t.key(Key::Home, CTRL);
    t.key(Key::End, Mods { shift: true, ..CTRL });
    // It hears both ends, and the value of the field has all of it.
    assert!(heard(&t).starts_with("Dry until"));
    assert_eq!(t.node("Notes").value(), Some(t.s.as_str()));
}

#[test]
fn an_address_does_not_end_a_line_after_its_slashes() {
    let text = "Our new stand is on https://example.com/harbour-hall for now";
    let mut t = Test::themed(300.0, 200.0, Theme::light(), text.to_owned(), links);
    let style = crate::Style::new(14.0, crate::Color::hex(0));
    let scheme = text.find("//").unwrap() + 2;
    for w in 60..400 {
        let l = t.ui.ui.paint.text.layout(text, &style, 1.0, Some(w as f32));
        assert!(l.lines().all(|l| l.text_range().end != scheme), "{w} points");
    }
    // A long word goes on below, and not out of the window.
    let l = t.ui.ui.paint.text.layout(&"x".repeat(500), &style, 1.0, Some(200.0));
    assert!(l.len() > 5 && l.width() <= 200.0);
}

/// What a screen reader says about the text with the focus.
fn heard<S>(t: &Test<S>) -> String {
    let reader = accesskit_consumer::Tree::new(t.ui.tree(), true);
    let node = reader.state().focus().expect("a focus");
    node.text_selection().map(|s| s.text()).unwrap_or_default()
}

#[test]
fn a_screen_reader_hears_what_is_selected() {
    let text = "Dry \u{1f351} until\nFriday. سلام".to_owned();
    let mut t = Test::themed(400.0, 300.0, Theme::light(), text, |s, ui| {
        ui.selectable(|ui| {
            ui.heading("Ana");
            ui.text(s);
            ui.text("End");
        });
    });
    t.key(Key::Tab, NONE);
    assert_eq!(heard(&t), "");
    t.key(Key::Char('a'), CTRL);
    assert_eq!(heard(&t), format!("Ana\n{}\nEnd", t.s));
    t.key(Key::Char('c'), CTRL);
    assert_eq!(heard(&t), t.ui.clipboard());
    for _ in 0..5 {
        t.key(Key::Left, SHIFT);
    }
    t.key(Key::Char('c'), CTRL);
    assert_eq!(heard(&t), t.ui.clipboard());
    assert!(heard(&t).starts_with("Ana\nDry"));
    // Accents that do not fit in a letter of the tree.
    t.s = "e".to_owned() + &"\u{301}".repeat(400);
    t.draw();
    t.key(Key::Char('a'), CTRL);
    assert!(heard(&t).ends_with("End"));
}

#[test]
fn a_toast_leaves_the_widget_with_the_focus_free() {
    let over = |t: &Test<f32>, name: &str| {
        let tree = t.ui.tree();
        let toast = tree.nodes.iter().find(|n| n.1.value() == Some("Saved.")).expect("a toast");
        let (a, b) = (toast.1.bounds().unwrap(), t.node(name).bounds().unwrap());
        assert!(a.y0 >= 0.0 && a.y1 <= 300.0, "{a:?}");
        (a.y0 < b.y1 && b.y0 < a.y1 && a.x0 < b.x1 && b.x0 < a.x1, a.y0)
    };
    for theme in [Theme::light(), Theme::pixel()] {
        // Where the button is, from the top to the bottom.
        for y in [0.0, 100.0, 200.0, 230.0, 250.0] {
            let mut t = Test::themed(300.0, 300.0, theme.clone(), y, |y, ui| {
                ui.space(*y);
                if ui.button("Save") {
                    ui.toast("Saved.");
                }
            });
            t.click("Save");
            assert!(!over(&t, "Save").0, "{y}");
        }
    }
    // With room at the bottom it goes there.
    let mut t = Test::themed(300.0, 300.0, Theme::light(), 0.0, |_, ui| {
        if ui.button("Save") {
            ui.toast("Saved.");
        }
    });
    t.click("Save");
    assert!(over(&t, "Save").1 > 200.0);
}

#[test]
fn a_status_moves_nothing_when_it_speaks() {
    let screen = |s: &mut String, ui: &mut Ui| {
        ui.row(|ui| {
            ui.button("Save");
            ui.status(s);
        });
        ui.button("Below");
        ui.status(s);
        ui.button("Last");
    };
    let mut t = Test::themed(400.0, 300.0, Theme::light(), String::new(), screen);
    let places = |t: &Test<String>| ["Save", "Below", "Last"].map(|n| t.middle(n));
    let before = places(&t);
    // In a row it has no line of its own.
    assert!(before[1].1 - before[0].1 < 50.0, "{before:?}");
    t.s = "Saved.".into();
    t.draw();
    assert_eq!(places(&t), before);
}

#[test]
fn an_icon_for_the_task_bar_is_a_square() {
    // Two hard pixels get larger, and stay hard.
    let mut p = tiny_skia::Pixmap::new(2, 1).unwrap();
    p.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
    let small = crate::Image::from_png(&p.encode_png().unwrap()).unwrap();
    let (n, data) = small.square().unwrap();
    let at = |x: u32, y: u32| &data[((y * n + x) * 4) as usize..][..4];
    assert_eq!((n, data.len()), (64, 64 * 64 * 4));
    assert_eq!(
        (at(0, 0), at(0, 32), at(63, 47)),
        (&[0; 4][..], &[255, 0, 0, 255][..], &[255, 0, 0, 255][..])
    );
    // X11 refuses very large ones.
    let photo = crate::Image::from_rgba(1000, 500, &[200; 1000 * 500 * 4]).unwrap();
    let (n, data) = photo.square().unwrap();
    assert_eq!((n, data.len()), (256, 256 * 256 * 4));
}
