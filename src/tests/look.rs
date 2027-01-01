//! Colours, motion, the theme of the system, and edges that have to be sharp.

use super::*;
use crate::frame::Buttons;
use crate::{Color, Item};

fn pixel<S>(t: &Test<S>, x: f64, y: f64) -> [u8; 3] {
    let (w, _, data) = t.ui.pixels();
    data[(y as usize * w as usize + x as usize) * 4..][..3].try_into().unwrap()
}

/// Wait until nothing moves any more. Gives the number of pictures.
fn settle<S>(t: &mut Test<S>) -> u32 {
    let mut n = 0;
    while let Some(wait) = t.ui.next_draw() {
        t.ui.wait(wait);
        t.draw();
        n += 1;
        assert!(n < 100, "it never rests");
    }
    n
}

// ---- Colours -------------------------------------------------------------

fn check(t: &Theme, name: &str) {
    let least = |what: &str, a: Color, on: &[(&str, Color)], least: f32| {
        for (place, b) in on {
            let c = a.contrast(*b);
            assert!(c >= least, "{name}: {what} on {place} has {c:.2}, and needs {least}");
        }
    };
    let ground = [("back", t.back), ("panel", t.panel), ("card", t.card), ("float", t.float)];
    let all: Vec<_> = ground.into_iter().chain([("tint", t.tint)]).collect();
    for (what, c) in [("text", t.text), ("soft", t.soft), ("dim", t.dim)] {
        least(what, c, &all, 4.5);
    }
    for (place, back) in all {
        least("a link", t.link_on(back), &[(place, back)], 4.5);
    }
    least("selected text", t.text, &[("selection", t.selection)], 4.5);
    least("danger", t.danger, &ground, 4.5);
    let pressed = t.card.with(t.danger, 0.13);
    least("danger", t.danger, &[("a pressed button", pressed)], 4.5);
    for (what, c) in [("border", t.border), ("off", t.off), ("focus", t.focus), ("accent", t.accent)] {
        least(what, c, &ground, 3.0);
    }
    least("accent", t.accent, &[("tint", t.tint), ("empty", t.empty)], 3.0);
    let buttons = [("accent", t.accent), ("hover", t.accent_hover), ("pressed", t.accent_pressed)];
    least("its text", t.on_accent, &buttons, 4.5);
    assert!(t.accent != t.accent_hover && t.accent_hover != t.accent_pressed, "{name}");
}

#[test]
fn everything_can_be_read_in_every_theme() {
    for (name, t) in [("light", Theme::light()), ("dark", Theme::dark()), ("pixel", Theme::pixel())] {
        check(&t, name);
        // Any colour of the app, also a very light or a very dark one.
        for r in [0u32, 60, 128, 200, 255] {
            for g in [0u32, 60, 128, 200, 255] {
                for b in [0u32, 60, 128, 200, 255] {
                    let c = r << 16 | g << 8 | b;
                    check(&t.clone().accent(Color::hex(c)), &format!("{name} with {c:06x}"));
                }
            }
        }
    }
}

#[test]
fn a_good_accent_stays_as_it_is() {
    for c in [0xd23f63, 0x2e7d4f, 0x2f6fdb] {
        assert_eq!(Theme::light().accent(Color::hex(c)).accent, Color::hex(c));
    }
    // A strong yellow gets darker on white, and stays a yellow.
    let [r, g, b] = Theme::light().accent(Color::hex(0xffe000)).accent.0;
    assert!(r > g && g > 2 * b, "{r} {g} {b}");
}

// ---- Motion --------------------------------------------------------------

fn lamp(on: &mut bool, ui: &mut Ui) {
    ui.switch("Lamp", on);
    ui.primary("Press");
}

#[test]
fn the_last_theme_of_the_window_counts() {
    let pixel = |w: Window| Headless::new(w, 1.0).ui.theme().pixel;
    let window = || Window::new("App").theme(Theme::pixel());
    assert!(pixel(window()));
    assert!(!pixel(window().themes(Theme::light(), Theme::dark())));
}

fn moving(theme: Theme) -> Test<bool> {
    let mut t = Test::themed(300.0, 200.0, theme, false, lamp);
    t.ui.ui.still = false;
    t.draw();
    t
}

#[test]
fn a_switch_glides_and_then_rests() {
    let mut t = moving(Theme::light());
    assert_eq!(t.ui.next_draw(), None);
    t.click("Lamp");
    t.event(Event::Leave);
    let first = t.ui.pixels().2.to_vec();
    let n = settle(&mut t);
    assert!((5..15).contains(&n), "{n}");
    assert!(first != t.ui.pixels().2);
    // It ends exactly where a window without motion is at once.
    let still = Test::themed(300.0, 200.0, Theme::light(), true, lamp);
    assert!(t.ui.pixels().2 == still.ui.pixels().2);
}

#[test]
fn nothing_glides_when_nobody_wants_it() {
    let mut calm = Theme::light();
    calm.motion = false;
    let mut less = moving(Theme::light());
    less.ui.ui.still = true;
    for mut t in [moving(calm), moving(Theme::pixel()), less] {
        t.click("Lamp");
        assert_eq!((t.s, t.ui.next_draw()), (true, None));
        t.key(Key::Tab, NONE);
        t.key(Key::Enter, NONE);
        assert_eq!(t.ui.next_draw(), None);
    }
}

#[test]
fn a_press_shows_with_the_pointer_and_with_a_key() {
    let mut t = moving(Theme::light());
    let b = t.node("Press").bounds().unwrap();
    let color = |t: &Test<bool>| pixel(t, b.x0 + 8.0, b.y0 + 8.0);
    let light = Theme::light();
    assert_eq!(color(&t), light.accent.0);
    let (x, y) = t.middle("Press");
    t.event(Event::Move(x, y));
    settle(&mut t);
    assert_eq!(color(&t), light.accent_hover.0);
    t.event(Event::Press { clicks: 1 });
    settle(&mut t);
    assert_eq!(color(&t), light.accent_pressed.0);
    // Also a little smaller.
    assert_eq!(pixel(&t, b.x0 + 16.0, b.y0), light.back.0);
    t.event(Event::Release);
    t.event(Event::Leave);
    settle(&mut t);
    assert_eq!(color(&t), light.accent.0);
    t.key(Key::Enter, NONE);
    assert_ne!(color(&t), light.accent.0);
    settle(&mut t);
    assert_eq!(color(&t), light.accent.0);
}

#[test]
fn a_dialog_comes_in_and_is_gone_at_once() {
    fn screen(open: &mut bool, ui: &mut Ui) {
        if *open && ui.ask("Sure?", "Really?", "Yes", "No").is_some() {
            *open = false;
        }
    }
    let mut t = Test::themed(600.0, 400.0, Theme::light(), false, screen);
    t.ui.ui.still = false;
    let empty = t.ui.pixels().2.to_vec();
    for _ in 0..2 {
        t.s = true;
        t.draw();
        // It can be used before it stands still.
        assert!(t.ui.next_draw().is_some() && t.focus() == "Yes");
        settle(&mut t);
        assert_eq!(pixel(&t, 300.0, 150.0), Theme::light().float.0);
        t.key(Key::Escape, NONE);
        assert!(t.ui.next_draw().is_none() && t.ui.pixels().2 == empty);
    }
}

// ---- Light and dark ------------------------------------------------------

#[test]
fn the_window_follows_the_system_until_the_app_chooses() {
    fn screen(look: &mut Option<Theme>, ui: &mut Ui) {
        ui.set_theme(look.clone());
        ui.text_field("Name", &mut "One".to_owned());
    }
    let mut t = Test { ui: Headless::new(Window::new("App").size(300.0, 200.0), 1.0), s: None, screen };
    let back = |t: &Test<_>| pixel(t, 150.0, 190.0);
    t.draw();
    assert_eq!(back(&t), Theme::light().back.0);
    t.ui.ui.dark = true;
    t.draw();
    assert_eq!(back(&t), Theme::dark().back.0);
    // Another font too, in the same picture.
    t.s = Some(Theme::pixel());
    t.draw();
    assert_eq!(back(&t), Theme::pixel().back.0);
    let pixels = t.ui.pixels().2.to_vec();
    t.draw();
    assert!(t.ui.pixels().2 == pixels);
    t.s = None;
    t.draw();
    assert_eq!(back(&t), Theme::dark().back.0);

    let window = Window::new("App").size(300.0, 200.0).theme(Theme::light());
    let mut t = Test { ui: Headless::new(window, 1.0), s: (), screen: |_, _| {} };
    t.ui.ui.dark = true;
    t.draw();
    assert_eq!(back_of(&t), Theme::light().back.0);
}

fn back_of<S>(t: &Test<S>) -> [u8; 3] {
    pixel(t, 150.0, 190.0)
}

// ---- Edges ---------------------------------------------------------------

#[test]
fn rows_make_one_box_with_sharp_edges() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for theme in [Theme::light(), Theme::dark()] {
            let mut t = Test::themed(301.0, 260.0, theme.clone(), [true; 3], |s, ui| {
                ui.space(20.0);
                ui.switch("One", &mut s[0]);
                ui.note("More").switch("Two", &mut s[1]);
                ui.switch("Three", &mut s[2]);
                ui.button("Next");
            });
            t.ui.resize(301.0, 260.0, scale);
            t.draw();
            let place = |n: &str| t.node(n).bounds().unwrap();
            let s = f64::from(scale);
            let (top, bottom) = ((place("One").y0 * s).round(), (place("Three").y1 * s).round());
            // The left edge goes on over all three, without a gap.
            let mut y = top + 12.0 * s;
            while y < bottom - 12.0 * s {
                assert_eq!(pixel(&t, 0.0, y), theme.line.0, "{y} at {scale}");
                assert_eq!(pixel(&t, 150.0 * s, top), theme.line.0);
                y += 1.0;
            }
            // Round outside, and straight where two rows meet.
            assert_eq!(pixel(&t, 0.0, top), theme.back.0);
            assert_eq!(pixel(&t, 0.0, bottom - 1.0), theme.back.0);
            let meet = (place("Two").y0 * s).round();
            assert_eq!(pixel(&t, 3.0 * s, meet - 2.0), theme.card.0);
            assert_eq!(pixel(&t, 3.0 * s, meet), theme.line.0);
            // Something else does not belong to the box.
            assert_eq!(place("Next").y0 - place("Three").y1, f64::from(theme.gap));
        }
    }
}

#[test]
fn a_menu_stays_free_of_the_edges() {
    fn screen(_: &mut (), ui: &mut Ui) {
        ui.height(f32::INFINITY).list("Files", 30, &mut None, |i| Item::new(format!("File {i}")));
        ui.context_menu(|ui| {
            for name in ["Open", "Rename", "Move", "Remove"] {
                ui.button(name);
            }
        });
    }
    for theme in [Theme::light(), Theme::pixel()] {
        let window = Window::new("App").size(500.0, 400.0).theme(theme);
        let mut t = Test { ui: Headless::new(window, 1.0), s: (), screen };
        t.draw();
        t.draw();
        let list = t.node("Files").bounds().unwrap();
        for (x, y) in [(list.x0, list.y0), (list.x1 - 20.0, list.y1), (list.x0, list.y1)] {
            t.event(Event::Move(x as f32 + 1.0, y as f32 - if y > 200.0 { 2.0 } else { -2.0 }));
            t.event(Event::Menu);
            let menu = t.ui.tree().nodes.into_iter().find(|n| n.1.role() == Role::Menu).expect("a menu").1;
            let b = menu.bounds().unwrap();
            assert!(b.x0 >= 8.0 && b.x1 <= 492.0 && b.y1 <= 392.0, "{b:?}");
            t.key(Key::Escape, NONE);
        }
    }
}

#[test]
fn the_buttons_of_the_window_are_where_the_system_has_them() {
    fn screen(tab: &mut usize, ui: &mut Ui) {
        ui.title_tabs(&["One", "Two"], tab);
    }
    let make = |buttons, theme| {
        let window = Window::new("App").size(500.0, 300.0).theme(theme);
        let mut t = Test { ui: Headless::new(window, 1.0), s: 0, screen };
        t.ui.ui.buttons = buttons;
        t.draw();
        t
    };
    let x = |t: &Test<_>, n: &str| t.node(n).bounds().unwrap().x0;
    let mut mac = make(Buttons::Mac, Theme::light());
    assert!(x(&mac, "Close") < x(&mac, "Minimize") && x(&mac, "Minimize") < x(&mac, "Maximize"));
    let tab = mac.ui.tree().nodes.iter().find(|n| n.1.role() == Role::Tab).unwrap().1.bounds().unwrap().x0;
    assert!(x(&mac, "Maximize") < 80.0 && tab > 80.0);
    for (buttons, end) in [(Buttons::Windows, 500.0), (Buttons::Linux, 493.0)] {
        let t = make(buttons, Theme::light());
        assert_eq!(t.node("Close").bounds().unwrap().x1, end);
        assert!(x(&t, "Minimize") < x(&t, "Maximize") && x(&t, "Maximize") < x(&t, "Close"));
    }
    // The pixel theme looks the same everywhere.
    assert_eq!(x(&make(Buttons::Mac, Theme::pixel()), "Close"), 454.0);
    mac.click("Two");
    assert_eq!(mac.s, 1);
    // With the real ones there are none of ours, and their place is free.
    let mut real = make(Buttons::Mac, Theme::light());
    real.ui.ui.native = true;
    real.draw();
    assert!(!real.ui.tree().nodes.iter().any(|n| n.1.label() == Some("Close")));
    let first = |t: &Test<_>| t.ui.tree().nodes.iter().find(|n| n.1.role() == Role::Tab).unwrap().1.bounds();
    assert_eq!(first(&real), first(&mac));
    for (clicks, commands) in [(1, [crate::ui::Command::Drag]), (2, [crate::ui::Command::Maximize])] {
        real.event(Event::Move(480.0, 14.0));
        real.event(Event::Press { clicks });
        assert_eq!(real.ui.commands(), commands);
        // The system sizes the window.
        real.event(Event::Move(1.0, 150.0));
        real.event(Event::Press { clicks: 1 });
        assert_eq!(real.ui.commands(), []);
    }
    mac.click("Close");
    assert_eq!(mac.ui.commands(), [crate::ui::Command::Close]);
}
