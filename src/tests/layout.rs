//! The title bar, the page, gaps, rows, columns, sides and layers.

use super::*;
use crate::{Color, Item};
use std::cell::Cell;

fn top<S>(t: &Test<S>, name: &str) -> f64 {
    t.node(name).bounds().unwrap().y0
}

fn bottom<S>(t: &Test<S>, name: &str) -> f64 {
    t.node(name).bounds().unwrap().y1
}

fn pixel<S>(t: &Test<S>, x: usize, y: usize) -> [u8; 3] {
    let (w, _, data) = t.ui.pixels();
    data[(y * w as usize + x) * 4..][..3].try_into().unwrap()
}

#[test]
fn gaps_come_by_themselves() {
    let t = Test::new(400.0, 900.0, (false, String::new()), |s, ui| {
        ui.heading("A");
        ui.switch("One", &mut s.0);
        ui.switch("Two", &mut s.0);
        ui.text_area("Text", &mut s.1);
        ui.button("Next");
        ui.heading("B");
        ui.button("Third");
        ui.space(0.0);
        ui.button("Tight");
        ui.space(30.0);
        ui.button("Wide");
        ui.title("C");
    });
    assert_eq!((top(&t, "A"), bottom(&t, "A")), (0.0, top(&t, "One")));
    assert_eq!(bottom(&t, "One"), top(&t, "Two"));
    assert_eq!(top(&t, "Next") - bottom(&t, "Text"), 12.0);
    assert_eq!(top(&t, "B") - bottom(&t, "Next"), 18.0);
    assert_eq!(top(&t, "Third") - bottom(&t, "B"), 4.0);
    assert_eq!(top(&t, "Tight"), bottom(&t, "Third"));
    assert_eq!(top(&t, "Wide") - bottom(&t, "Tight"), 30.0);
    assert_eq!(top(&t, "C") - bottom(&t, "Wide"), 18.0);
    assert_eq!((t.node("C").level(), t.node("A").level()), (Some(1), Some(2)));
}

#[test]
fn what_is_said_in_front_is_for_one_widget() {
    let mut t = Test::new(400.0, 600.0, (false, String::new()), |s, ui| {
        // A button has no hint. It does not go to the next widget.
        ui.hint("Lost").button("Button");
        ui.text_field("Field", &mut s.1);
        ui.note("Said").switch("On", &mut s.0);
        ui.switch("Off", &mut s.0);
        ui.note("More").open_row("Row", "Value");
        ui.height(77.0).hint("Here").text_area("Area", &mut s.1);
    });
    t.draw();
    assert_eq!(t.node("Field").placeholder(), None);
    assert_eq!((t.node("On").description(), t.node("Off").description()), (Some("Said"), None));
    assert_eq!(t.node("Row").description(), Some("Value. More"));
    assert_eq!(t.node("Area").placeholder(), Some("Here"));
    assert_eq!(bottom(&t, "Area") - top(&t, "Area"), 77.0);
}

#[test]
fn a_row_takes_all_kinds_of_widgets() {
    fn screen(s: &mut String, ui: &mut Ui) {
        ui.row(|ui| {
            ui.button("One");
            ui.text("Text");
            ui.button("Two");
        });
        ui.row(|ui| {
            ui.text_field("Folder", s);
            ui.button("Browse");
            ui.button("Go");
        });
        ui.button("Below");
    }
    let place = |t: &Test<_>, n: &str| t.node(n).bounds().unwrap();
    let mut t = Test::new(600.0, 300.0, String::new(), screen);
    let text =
        t.ui.tree().nodes.into_iter().find(|n| n.1.value() == Some("Text")).unwrap().1.bounds().unwrap();
    // The text is in the middle of the button.
    assert!((text.y0 + text.y1 - 48.0).abs() < 2.0 && text.x0 == place(&t, "One").x1 + 12.0, "{text:?}");
    assert_eq!(place(&t, "Two").x0, text.x1 + 12.0);
    // The field leaves room for the buttons, and they stand beside it.
    let (field, browse, go) = (place(&t, "Folder"), place(&t, "Browse"), place(&t, "Go"));
    assert_eq!((field.x0, field.x1 + 12.0, browse.x1 + 12.0, go.x1), (0.0, browse.x0, go.x0, 600.0));
    assert_eq!((browse.y0, browse.y1), (field.y0, field.y1));
    assert_eq!(place(&t, "Below").y0, field.y1 + 12.0);
    t.draw();
    assert_eq!(place(&t, "Folder"), field);
    // No room beside it, so they go below.
    let t = Test::new(260.0, 400.0, String::new(), screen);
    assert_eq!((place(&t, "Folder").x0, place(&t, "Folder").x1), (0.0, 260.0));
    assert!(place(&t, "Browse").y0 > place(&t, "Folder").y1);
}

#[test]
fn columns_are_equally_wide_and_a_scope_is_one() {
    fn screen(s: &mut String, ui: &mut Ui) {
        ui.columns(2, |ui| {
            ui.scope("left", |ui| {
                ui.button("A");
                ui.button("B");
            });
            ui.text_field("Right", s);
            ui.button("Third");
        });
        ui.button("Below");
    }
    let place = |t: &Test<_>, n: &str| t.node(n).bounds().unwrap();
    let t = Test::new(612.0, 400.0, String::new(), screen);
    let (a, b, right, third) = (place(&t, "A"), place(&t, "B"), place(&t, "Right"), place(&t, "Third"));
    assert_eq!((a.x0, b.x0, b.y0 - a.y1), (0.0, 0.0, 12.0));
    assert_eq!((right.x0, right.x1), (312.0, 612.0));
    // The next line starts below the highest one.
    assert_eq!((third.x0, third.x1, third.y0), (0.0, 300.0, b.y1 + 12.0));
    assert_eq!(place(&t, "Below").y0, third.y1 + 12.0);
    // Too narrow for two fields.
    let t = Test::new(200.0, 500.0, String::new(), screen);
    assert_eq!((place(&t, "Right").x0, place(&t, "Right").x1), (0.0, 200.0));
}

#[test]
fn a_list_fills_the_window() {
    fn screen(lines: &mut usize, ui: &mut Ui) {
        ui.title("Names");
        ui.list("List", *lines, &mut None, |i| Item::new(format!("{i}")));
        ui.button("Below");
    }
    let mut t = Test::framed(600.0, 700.0, 500, screen);
    assert_eq!(t.page().scroll_y_max(), Some(0.0));
    // Only the padding is left below the button.
    assert!((bottom(&t, "Below") - 676.0).abs() < 1.0, "{}", bottom(&t, "Below"));
    let height = |t: &Test<_>| bottom(t, "List") - top(t, "List");
    let high = height(&t);
    for _ in 0..3 {
        t.draw();
        assert_eq!(height(&t), high);
    }
    t.ui.resize(600.0, 500.0, 1.0);
    t.draw();
    assert!((height(&t) - high + 200.0).abs() < 1.0);
    // At least four lines, and then the page scrolls.
    t.ui.resize(600.0, 200.0, 1.0);
    t.draw();
    assert_eq!(height(&t), 184.0);
    assert!(t.page().scroll_y_max().unwrap() > 100.0);
}

#[test]
fn a_list_asks_only_for_lines_in_view() {
    let mut t = Test::framed(600.0, 500.0, (Cell::new(0), Some(900_000)), |s, ui| {
        s.0.set(0);
        ui.list("List", 1_000_000, &mut s.1, |i| {
            s.0.set(s.0.get() + 1);
            Item::new(format!("{i}"))
        });
    });
    assert!((5..15).contains(&t.s.0.get()), "{}", t.s.0.get());
    t.key(Key::Tab, NONE);
    t.key(Key::End, NONE);
    assert_eq!((t.s.1, t.find("999999").is_some()), (Some(999_999), true));
    assert!(t.s.0.get() < 15);
}

fn notes(s: &mut (Option<usize>, u32), ui: &mut Ui) {
    if s.1 > 100 {
        ui.button("Above");
    }
    ui.side(200.0, |ui| {
        ui.list("Notes", 40, &mut s.0, |i| Item::new(format!("Note {i}")));
        ui.button("New");
    });
    let Some(i) = s.0 else { return ui.text("Choose") };
    ui.title(&format!("Title {i}"));
    for n in 0..30 {
        s.1 += u32::from(ui.key(n).button(&format!("Button {n}")));
    }
}

#[test]
fn a_side_and_the_rest_scroll_apart() {
    let mut t = Test::framed(700.0, 500.0, (None, 0), notes);
    let list = t.node("Notes").bounds().unwrap();
    // The list leaves room for the button, down to the edge.
    assert!((bottom(&t, "New") - 488.0).abs() < 1.0 && list.x0 == 12.0 && list.x1 < 200.0, "{list:?}");
    t.click("Note 2");
    assert_eq!(t.s.0, Some(2));
    assert!(t.node("Title 2").bounds().unwrap().x0 > 200.0);
    let at = t.middle("Title 2");
    t.event(Event::Move(at.0, at.1));
    t.event(Event::Wheel(300.0));
    assert_eq!((t.node("Notes").scroll_y(), t.page().scroll_y()), (Some(0.0), Some(300.0)));
    let at = t.middle("Notes");
    t.event(Event::Move(at.0, at.1));
    t.event(Event::Wheel(100.0));
    assert_eq!((t.node("Notes").scroll_y(), t.page().scroll_y()), (Some(100.0), Some(300.0)));
    // Tab goes from the side into the rest.
    for name in ["Notes", "New", "Button 0"] {
        assert_eq!(t.focus(), name);
        t.key(Key::Tab, NONE);
    }
    accesskit_consumer::Tree::new(t.ui.tree(), true);
}

#[test]
fn what_is_before_a_side_stays_above_it() {
    let mut t = Test::framed(700.0, 500.0, (Some(1), 101), notes);
    let above = bottom(&t, "Above");
    assert!(top(&t, "Notes") > above && top(&t, "Title 1") > above);
    assert!((bottom(&t, "New") - 488.0).abs() < 1.0);
    let at = t.middle("Title 1");
    t.event(Event::Move(at.0, at.1));
    t.event(Event::Wheel(1e6));
    assert_eq!(bottom(&t, "Above"), above);
    t.draw();
    t.click("Above");
    assert_eq!(t.focus(), "Above");
    for (w, h) in [(1.0, 1.0), (60.0, 60.0), (200.0, 120.0), (320.0, 90.0)] {
        t.ui.resize(w, h, 1.0);
        t.draw();
        t.key(Key::Tab, NONE);
        t.click_at((w / 2.0, h / 2.0));
        accesskit_consumer::Tree::new(t.ui.tree(), true);
    }
}

#[test]
fn every_tab_has_its_own_place() {
    let mut t = Test::framed(700.0, 300.0, 0, |tab, ui| {
        ui.title_tabs(&["One", "Two"], tab);
        ui.button(&format!("On {tab}"));
        ui.space(900.0);
    });
    let at = |t: &Test<_>| t.page().scroll_y().unwrap();
    t.event(Event::Move(100.0, 200.0));
    t.event(Event::Wheel(200.0));
    t.draw();
    assert_eq!((at(&t), t.page().label().unwrap().to_owned()), (200.0, "One".to_owned()));
    t.click("Two");
    assert_eq!((at(&t), t.find("On 1").is_some()), (0.0, true));
    accesskit_consumer::Tree::new(t.ui.tree(), true);
}

#[test]
fn a_scope_keeps_the_focus_when_a_line_goes() {
    let mut t = Test::framed(500.0, 600.0, vec![3, 5, 8], |s: &mut Vec<i32>, ui| {
        let mut gone = None;
        for i in s.iter() {
            ui.scope(i, |ui| {
                ui.row(|ui| {
                    ui.text(&format!("Line {i}"));
                    if ui.button("Remove") {
                        gone = Some(*i);
                    }
                });
            });
        }
        s.retain(|i| Some(*i) != gone);
    });
    t.key(Key::Tab, NONE);
    t.key(Key::Tab, NONE);
    let focus = t.ui.tree().focus;
    // The app removes the first, and the second keeps the focus.
    t.s.remove(0);
    t.draw();
    assert_eq!(t.ui.tree().focus, focus);
    t.key(Key::Enter, NONE);
    assert_eq!(t.s, [8]);
}

#[test]
fn a_dialog_lies_over_what_comes_later() {
    for (theme, scale) in [(Theme::pixel(), 1.0), (Theme::light(), 1.0), (Theme::light(), 1.5)] {
        let red = Color::hex(0xff0000);
        let mut t = Test::themed(400.0, 300.0, theme.clone(), true, |open, ui| {
            if *open {
                ui.dialog("First", |ui| {
                    ui.dialog("Second", |ui| ui.text("Text"));
                    ui.canvas("Late", 40.0, |p, r| p.fill(r, Color::hex(0xff0000)));
                });
            }
            ui.space(0.0);
            ui.canvas("Behind", 300.0, |p, r| p.fill(r, Color::hex(0xff0000)));
        });
        t.ui.resize(400.0, 300.0, scale);
        t.draw();
        let second = t.node("Second").bounds().unwrap();
        let at = |v: f64| (v * f64::from(scale)) as usize;
        let inside = |x: f64, y: f64| pixel(&t, at(x), at(y));
        assert_eq!(inside(second.x0 + 10.0, second.y0 + 10.0), theme.panel.0);
        // Darker twice, and nowhere the red as it was.
        assert!(inside(2.0, 2.0)[0] < 150 && inside(2.0, 2.0)[1] == 0);
        assert!(!t.ui.pixels().2.chunks(4).any(|p| p[..3] == red.0));
        t.s = false;
        t.draw();
        assert_eq!(pixel(&t, 5, 5), red.0);
    }
}

#[test]
fn a_status_speaks_and_a_text_does_not() {
    let t = Test::new(300.0, 200.0, (), |_, ui| {
        ui.text("Quiet");
        ui.status("Spoken");
    });
    let live = |v: &str| t.ui.tree().nodes.into_iter().find(|n| n.1.value() == Some(v)).unwrap().1.live();
    assert_eq!((live("Quiet"), live("Spoken")), (None, Some(accesskit::Live::Polite)));
}

#[test]
fn another_accent_can_be_read() {
    for c in [0xffe000, 0x003080, 0x0a7d4f, 0xffffff, 0x000000] {
        let t = Theme::light().accent(Color::hex(c));
        let bright = |c: Color| c.0.iter().map(|v| i32::from(*v)).sum::<i32>();
        assert!((bright(t.accent) - bright(t.on_accent)).abs() > 200, "{c:x}");
        assert_eq!(t.back, Theme::light().back);
    }
}
