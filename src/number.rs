//! A field for a number.

use crate::field::Sort;
use crate::ui::STEP;
use crate::{Event, Icon, Rect, Ui, test::Key};
use accesskit::{Action, ActionData};
use std::ops::RangeInclusive;

mod sealed {
    pub trait Sealed {}
}

/// A number that [`Ui::number`] can change: all whole numbers of Rust up to 64
/// bits, `f32` and `f64`. Whole numbers above 2^53 are not exact.
pub trait Number: Copy + sealed::Sealed {
    #[doc(hidden)]
    const WHOLE: bool;
    #[doc(hidden)]
    fn to_number(self) -> f64;
    #[doc(hidden)]
    fn from_number(v: f64) -> Self;
}

macro_rules! numbers {
    ($whole:literal: $($t:ty)*) => {$(
        impl sealed::Sealed for $t {}
        impl Number for $t {
            const WHOLE: bool = $whole;
            fn to_number(self) -> f64 {
                self as f64
            }
            fn from_number(v: f64) -> Self {
                v as Self
            }
        }
    )*};
}
numbers!(true: u8 u16 u32 u64 usize i8 i16 i32 i64 isize);
numbers!(false: f32 f64);

impl Ui {
    /// A number between two limits, to type or to change with the arrows, Page
    /// Up and Page Down, its buttons, or the wheel while it has the focus.
    /// Changes `value` itself, and is true when it was just changed.
    ///
    /// ```no_run
    /// # let (mut copies, mut margin) = (1, 2.5);
    /// # peechy::run("Number", move |ui| {
    /// ui.number("Copies", &mut copies, 1..=99);
    /// ui.step(0.5).number("Margin in cm", &mut margin, 0.0..=10.0);
    /// # }).unwrap();
    /// ```
    ///
    /// A step is 1, or 0.1 when the number has decimals; [`Ui::step`] sets
    /// another one. What is not a number yet, such as `-`, can stand in the
    /// field and leaves `value` as it was. Outside the limits `value` is the
    /// nearest one, and the field shows that when the focus leaves.
    pub fn number<N: Number>(&mut self, name: &str, value: &mut N, limits: RangeInclusive<N>) -> bool {
        let step = self.next.step.take().filter(|s| *s > 0.0);
        let step = step.unwrap_or(if N::WHOLE { 1.0 } else { 0.1 });
        let digits = if N::WHOLE { 0 } else { decimals(step) };
        let (low, high) = (limits.start().to_number(), limits.end().to_number());
        let point = self.words.decimal;
        let before = value.to_number();
        let show = |v: f64| format!("{v:.digits$}").replace('.', &point.to_string());
        let set = |value: &mut N, v: f64| {
            let k = 10f64.powi(digits as i32);
            let v = (v * k).round() / k;
            // Not `clamp`, which panics when the limits are the wrong way.
            *value = N::from_number(v.min(high).max(low));
        };

        // What is being typed stays, until the app has another number.
        let id = self.peek_id("field", name);
        let old = self.drafts.remove(&id).filter(|d| self.takes_keys(id) && d.1 == before);
        let mut text = old.map_or_else(|| show(before), |d| d.0);
        let (typed, r) = self.any_field(name, &mut text, Sort::Number);
        if typed && let Some(v) = read(&text, digits > 0) {
            set(value, v);
        }

        let mut steps = 0.0;
        if self.takes_keys(id) {
            steps = match self.event {
                Some(Event::Key { key, mods, .. }) if !mods.command && !mods.alt => match key {
                    Key::Up => 1.0,
                    Key::Down => -1.0,
                    Key::PageUp => 10.0,
                    Key::PageDown => -10.0,
                    _ => 0.0,
                },
                Some(Event::Wheel(d)) if self.pointer.is_some_and(|p| r.contains(p)) => {
                    // A touchpad sends many small ones.
                    self.event = None;
                    self.wheel += d;
                    let whole = (self.wheel / STEP).trunc();
                    self.wheel -= whole * STEP;
                    f64::from(-whole)
                }
                _ => 0.0,
            };
            if steps != 0.0 {
                self.event = None;
            }
        }
        for (action, by) in [(Action::Increment, 1.0), (Action::Decrement, -1.0)] {
            if self.live() && self.asked(id, action).is_some() {
                (steps, self.event) = (by, None);
            }
        }
        if self.live()
            && let Some(Some(ActionData::NumericValue(v))) = self.asked(id, Action::SetValue)
        {
            let v = *v;
            self.event = None;
            set(value, v);
            text = show(value.to_number());
        }
        if let Some((_, node)) = self.nodes.last_mut() {
            node.set_numeric_value(value.to_number());
            node.set_min_numeric_value(low);
            node.set_max_numeric_value(high);
            node.set_numeric_value_step(step);
            if !node.is_disabled() {
                node.add_action(Action::Increment);
                node.add_action(Action::Decrement);
            }
        }
        // The buttons are at the right, apart from the text.
        let (less, more) = (self.words.less.clone(), self.words.more.clone());
        let w = if self.theme.pixel { 36.0 } else { 28.0 };
        for (i, (name, icon, by)) in [(less, Icon::MINUS, -1.0), (more, Icon::PLUS, 1.0)].iter().enumerate() {
            let place = Rect::new(r.right() - 2.0 - w * (2 - i) as f32, r.y, w, r.h);
            let end = if *by < 0.0 { value.to_number() <= low } else { value.to_number() >= high };
            if self.enabled(!end, |ui| ui.inner_button((id, i), name, *icon, place, false)) {
                steps = *by;
            }
        }
        if steps != 0.0 {
            // First to a whole step, so that 1.3 becomes 1.5 and not 1.8.
            let at = value.to_number() / step;
            let near = at.round();
            let on = (at - near).abs() < 1e-6;
            let to = match steps > 0.0 {
                _ if on => near + steps,
                true => at.floor() + steps,
                false => at.ceil() + steps,
            };
            set(value, to * step);
            text = show(value.to_number());
        }
        self.drafts.insert(id, (text, value.to_number()));
        value.to_number() != before
    }
}

/// How many digits after the point a step like this needs.
fn decimals(step: f64) -> usize {
    (0..9).find(|d| (step * 10f64.powi(*d) - (step * 10f64.powi(*d)).round()).abs() < 1e-6).unwrap_or(9)
        as usize
}

/// Reads `1250`, `1.250,5` and `1,250.5`. None when it is not ready.
fn read(text: &str, decimals: bool) -> Option<f64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let signs: Vec<(usize, char)> = text.char_indices().filter(|(_, c)| matches!(c, '.' | ',')).collect();
    let last = signs.last().copied();
    // The last one is before the decimals, unless it is there twice. Without
    // decimals it can also be for thousands.
    let point = last.filter(|(i, c)| {
        let twice = signs.iter().filter(|s| s.1 == *c).count() > 1;
        let thousands = !decimals && text.len() - i == 4;
        !twice && !thousands
    });
    let mut plain = String::new();
    for (i, c) in text.char_indices() {
        match c {
            '.' | ',' if point.is_some_and(|p| p.0 == i) => plain.push('.'),
            '.' | ',' => {}
            c => plain.push(c),
        }
    }
    plain.parse().ok().filter(|v: &f64| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_people_write_them() {
        for (text, whole, v) in [
            ("1250", true, Some(1250.0)),
            ("1.250", true, Some(1250.0)),
            ("1.250", false, Some(1.25)),
            ("1.250,5", false, Some(1250.5)),
            ("1,250.5", false, Some(1250.5)),
            ("1.250.000", false, Some(1_250_000.0)),
            ("-3,5", false, Some(-3.5)),
            ("1.", true, Some(1.0)),
            (",5", false, Some(0.5)),
            ("-", true, None),
            ("", true, None),
            ("3-4", true, None),
        ] {
            assert_eq!(read(text, !whole), v, "{text}");
        }
        assert_eq!([1.0, 0.5, 0.25, 0.1, 10.0].map(decimals), [0, 1, 2, 1, 0]);
    }
}
