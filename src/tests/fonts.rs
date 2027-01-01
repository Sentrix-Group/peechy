//! Fonts of all kinds: other shapes for small text, emoji with colours, and
//! letters from right to left.

use super::*;
use crate::{Color, Style};

const PEACH: &str = "\u{1f351}";

macro_rules! font {
    ($name:literal) => {
        include_bytes!(concat!("../../tests/fonts/", $name)) as &'static [u8]
    };
}

/// A theme with its own fonts. The first is the family.
fn theme(family: &'static str, fonts: &'static [&'static [u8]]) -> Theme {
    Theme { family: Some(family), fonts, ..Theme::light() }
}

fn screen(theme: Theme, s: &'static str) -> Test<&'static str> {
    Test::themed(400.0, 120.0, theme, s, |s, ui| ui.text(s))
}

/// Pixels that are clearly of a colour, and the box they are in.
fn coloured<S>(t: &Test<S>) -> (usize, [u32; 4]) {
    let (w, _, data) = t.ui.pixels();
    let (mut n, mut b) = (0, [u32::MAX, u32::MAX, 0, 0]);
    for (i, p) in data.as_chunks::<4>().0.iter().enumerate() {
        if p[..3].iter().max().unwrap() - p[..3].iter().min().unwrap() > 60 {
            let (x, y) = (i as u32 % w, i as u32 / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            n += 1;
        }
    }
    (n, b)
}

#[test]
fn small_text_has_the_shapes_for_small_text() {
    let mut t = screen(theme("Peechy Optical", &[font!("optical.ttf")]), "");
    let mut wide = |size: f32| {
        let text = "Dry until 12.4 kg";
        t.ui.ui.paint.text_width(text, Style::new(size, Color::hex(0))) / size
    };
    // The axis goes from 14 to 32 points, and larger text stands closer.
    let (small, middle, large, huge) = (wide(14.0), wide(22.0), wide(32.0), wide(60.0));
    assert!(small > middle * 1.01 && middle > large * 1.01, "{small} {middle} {large}");
    assert!((large - huge).abs() < 0.01);
    // A sharp screen has more pixels, and the same shapes.
    t.ui.resize(400.0, 120.0, 2.0);
    let sharp = t.ui.ui.paint.text_width("Dry until 12.4 kg", Style::new(14.0, Color::hex(0))) / 14.0;
    assert!((sharp - small).abs() < 0.05, "{sharp} {small}");
}

#[test]
fn emoji_have_their_colours_in_every_kind_of_font() {
    for (name, font) in [
        ("Peechy Colr0", font!("emoji-colr0.ttf")),
        ("Peechy Colr1", font!("emoji-colr1.ttf")),
        ("Peechy Cbdt", font!("emoji-cbdt.ttf")),
        ("Peechy Sbix", font!("emoji-sbix.ttf")),
    ] {
        // As a family of its own, and for what the family does not have.
        let text = screen(theme(name, Box::leak(Box::new([font]))), PEACH);
        let (n, [l, top, r, b]) = coloured(&text);
        let (w, h) = (r - l, b - top);
        assert!(n > 60, "{name}: {n} pixels");
        assert!((9..=20).contains(&w) && (9..=20).contains(&h), "{name}: {w} by {h}");
        // In its line, which is 20 high.
        assert!(b < 24, "{name}: {top} to {b}");
    }
}

#[test]
fn emoji_come_from_another_font_of_the_theme() {
    let fonts: &[&[u8]] = &[font!("optical.ttf"), font!("emoji-colr1.ttf")];
    let mut t = screen(theme("Peechy Optical", fonts), "Dry \u{1f351} 12");
    let one = coloured(&t).0;
    assert!(one > 60);
    // A colour of the skin belongs to the hand, so this is one picture.
    let wide = |t: &mut Test<_>, s: &str| t.ui.ui.paint.text_width(s, Style::new(14.0, Color::hex(0)));
    let hand = wide(&mut t, "\u{1f44d}");
    assert_eq!(wide(&mut t, "\u{1f44d}\u{1f3fd}"), hand);
}

#[test]
fn a_sign_that_asks_for_colours_gets_them() {
    let fonts: &[&[u8]] = &[font!("emoji-colr0.ttf"), font!("emoji-colr1.ttf")];
    let t = screen(theme("Peechy Colr0", fonts), PEACH);
    // The last one with colours is in front, and its peach is not only red and green.
    let (w, _, data) = t.ui.pixels();
    let [l, top, r, b] = coloured(&t).1;
    let (x, y) = ((l + r) / 2, (top + b) / 2);
    let p = &data[((y * w + x) * 4) as usize..][..3];
    assert!(p[1] > 60, "{p:?}");
}

#[test]
fn other_letters_and_directions() {
    let fonts: &[&[u8]] = &[font!("optical.ttf"), font!("arabic.ttf"), font!("hebrew.ttf"), font!("han.otf")];
    let mut t = screen(theme("Peechy Optical", fonts), "");
    let style = Style::new(14.0, Color::hex(0));
    for text in ["سلام دنيا", "שלום עולם", "桃の日", "Dry 桃 שלום 12.4 سلام"] {
        let l = t.ui.ui.paint.text.layout(text, &style, 1.0, None);
        let glyphs: Vec<u32> = l
            .lines()
            .flat_map(|l| l.runs())
            .flat_map(|r| {
                r.clusters().flat_map(|c| c.glyphs().map(|g| g.id).collect::<Vec<_>>()).collect::<Vec<_>>()
            })
            .collect();
        assert!(!glyphs.is_empty() && !glyphs.contains(&0), "{text}: {glyphs:?}");
    }
    // Right to left: the first letter is at the right.
    for text in ["سلام", "שלום"] {
        let l = t.ui.ui.paint.text.layout(text, &style, 1.0, None);
        let first = parley::Cluster::from_byte_index(&l, 0).unwrap();
        assert!(first.is_rtl() && first.visual_offset().unwrap() > l.full_width() / 2.0, "{text}");
    }
    // Arabic letters join, so a word is narrower than its letters alone.
    let p = &mut t.ui.ui.paint;
    let alone: f32 = "سلام".chars().map(|c| p.text_width(&c.to_string(), style)).sum();
    assert!(p.text_width("سلام", style) < alone * 0.9);
}

#[test]
fn a_field_with_letters_from_right_to_left() {
    let fonts: &[&[u8]] = &[font!("optical.ttf"), font!("hebrew.ttf"), font!("emoji-colr1.ttf")];
    let mut t =
        Test::themed(400.0, 120.0, theme("Peechy Optical", fonts), String::from("שלום"), |s, ui| {
            _ = ui.text_field("Name", s)
        });
    t.click("Name");
    t.key(Key::End, NONE);
    // The end of the word is at the left, so Left goes on.
    t.write("12");
    assert_eq!(t.s, "שלום12");
    t.key(Key::Backspace, NONE);
    t.key(Key::Backspace, NONE);
    t.key(Key::Right, NONE);
    t.key(Key::Backspace, NONE);
    assert_eq!(t.s.chars().count(), 3);
    t.event(Event::Text(PEACH.into()));
    assert!(t.s.contains(PEACH));
    t.key(Key::Backspace, NONE);
    assert_eq!(t.s.chars().count(), 3);
}
