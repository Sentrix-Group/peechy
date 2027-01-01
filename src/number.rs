//! A field for a number, and a slider.

use crate::field::{Sort, inner_id};
use crate::layout::Gap;
use crate::motion::Part;
use crate::ui::STEP;
use crate::ui::{Kind, Pointer};
use crate::{Align, Event, Icon, Rect, Style, Ui, test::Key};
use accesskit::{Action, ActionData, Role};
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
        let set = |value: &mut N, v: f64| *value = N::from_number(near(v, digits, low, high));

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
            let pressed = self.enabled(!end, |ui| {
                // Held, it goes on as an arrow key does.
                let held = ui.held(inner_id(id, i));
                ui.inner_button((id, i), name, *icon, place, false) || held
            });
            if pressed {
                steps = *by;
            }
        }
        if steps != 0.0 {
            set(value, stepped(value.to_number(), step, steps));
            text = show(value.to_number());
        }
        self.drafts.insert(id, (text, value.to_number()));
        value.to_number() != before
    }

    /// A number between two limits to drag, for when about right is enough,
    /// such as how loud or how large. Arrows, Page Up and Page Down, Home and
    /// End change it too. Changes `value` itself, and is true when it was just
    /// changed.
    ///
    /// ```no_run
    /// # let (mut loud, mut zoom) = (70, 1.0);
    /// # peechy::run("Slider", move |ui| {
    /// ui.slider("Volume", &mut loud, 0..=100);
    /// ui.step(0.25).slider("Zoom", &mut zoom, 0.5..=3.0);
    /// # }).unwrap();
    /// ```
    ///
    /// A step is 1, or about a hundredth of the whole when the number has
    /// decimals; [`Ui::step`] sets another one.
    pub fn slider<N: Number>(&mut self, name: &str, value: &mut N, limits: RangeInclusive<N>) -> bool {
        let (low, high) = (limits.start().to_number(), limits.end().to_number());
        let usual = || if N::WHOLE { 1.0 } else { 10f64.powf(((high - low) / 100.0).log10().floor()) };
        let step = self.next.step.filter(|s| *s > 0.0).unwrap_or_else(usual);
        // Limits that are the same or the wrong way have no such step.
        let step = if step.is_finite() && step > 0.0 { step } else { 1.0 };
        self.begin(Gap::Block, None);
        let digits = if N::WHOLE { 0 } else { decimals(step) };
        let t = self.theme.clone();
        let before = value.to_number();
        let id = self.id("slider", name);
        let r = self.take(46.0);
        let bar = Rect::new(r.x, r.y + 22.0, r.w, 24.0);
        self.focusable(id, r, Kind::Other);
        self.spot(id, bar, Some(id), Pointer::Hand);
        self.shortcut_focus(id);
        let knob = if t.pixel { 14.0 } else { 16.0 };
        let way = (bar.w - knob).max(1.0);

        let mut new = before;
        let dragged = self.live() && self.pressed == Some(id);
        match &self.event {
            Some(Event::Press { .. } | Event::Move(..)) if dragged => {
                let part = (self.pointer.unwrap_or_default().0 - bar.x - knob / 2.0) / way;
                let v = low + f64::from(part.clamp(0.0, 1.0)) * (high - low);
                // The end counts also when no whole step is there.
                new = if part >= 1.0 { high } else { (((v - low) / step).round() * step + low).min(high) };
                self.event = None;
            }
            Some(Event::Key { key, mods, .. }) if self.takes_keys(id) && !mods.command && !mods.alt => {
                let to = match key {
                    Key::Up | Key::Right => Some(stepped(before, step, 1.0)),
                    Key::Down | Key::Left => Some(stepped(before, step, -1.0)),
                    Key::PageUp => Some(stepped(before, step, 10.0)),
                    Key::PageDown => Some(stepped(before, step, -10.0)),
                    Key::Home => Some(low),
                    Key::End => Some(high),
                    _ => None,
                };
                if let Some(to) = to {
                    (new, self.event) = (to, None);
                }
            }
            Some(Event::Access(a)) if self.live() && a.target_node == id => {
                let to = match (a.action, &a.data) {
                    (Action::Increment, _) => Some(stepped(before, step, 1.0)),
                    (Action::Decrement, _) => Some(stepped(before, step, -1.0)),
                    (Action::SetValue, Some(ActionData::NumericValue(v))) => Some(*v),
                    _ => None,
                };
                if let Some(to) = to {
                    (new, self.event) = (to, None);
                }
            }
            _ => {}
        }
        if new != before {
            *value = N::from_number(near(new, digits, low, high));
        }
        let now = value.to_number();
        let text = format!("{now:.digits$}").replace('.', &self.words.decimal.to_string());

        let words = Rect { h: 20.0, ..r };
        let number = Style::new(t.small_size, t.dim).align(Align::Right).tabular();
        self.paint.text(&text, words, number);
        let wide = self.paint.text_width(&text, number).ceil() + 12.0;
        self.paint.text(name, Rect { w: r.w - wide, ..words }, Style::new(t.text_size, t.text));
        let part = if high > low { ((now - low) / (high - low)).clamp(0.0, 1.0) as f32 } else { 0.0 };
        // Under the pointer it is at once where the pointer is.
        let part = self.glide(id, Part::X, part, if dragged { 1 } else { 120 });
        let (hover, press) = self.touch(id);
        let (x, y) = (bar.x + way * part, bar.y + (bar.h - knob) / 2.0);
        let high_line = if t.pixel { 6.0 } else { 4.0 };
        let line = Rect::new(bar.x, bar.y + (bar.h - high_line) / 2.0, bar.w, high_line);
        let radius = t.radius.min(high_line / 2.0);
        self.paint.round(line, radius, None, t.empty);
        self.paint.round(Rect { w: x - bar.x + knob / 2.0, ..line }, radius, None, t.accent);
        let k = Rect::new(x, y, knob, knob);
        if t.pixel {
            self.paint.fill(k, if self.hover == Some(id) { t.accent_hover } else { t.accent });
        } else {
            // A free edge around it, so it stands apart from its line.
            self.paint.round(k.inset(-2.0), knob / 2.0 + 2.0, None, self.behind);
            let grow = (hover - press).max(0.0);
            let color = t.accent.with(t.accent_hover, hover).with(t.accent_pressed, press);
            self.paint.round(k.inset(0.5 - 0.5 * grow), knob / 2.0, None, color);
        }
        if self.shows_focus(id) {
            let radius = if t.pixel { 0.0 } else { knob / 2.0 + 4.0 };
            self.paint.round(k.inset(-4.0), radius, Some(2.0), t.focus);
        }
        let mut node = self.widget(Role::Slider, name, r, &[Action::Focus, Action::SetValue]);
        node.set_numeric_value(now);
        node.set_value(text);
        node.set_min_numeric_value(low);
        node.set_max_numeric_value(high);
        node.set_numeric_value_step(step);
        if !node.is_disabled() {
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
        }
        self.add_node(id, node);
        now != before
    }
}

/// The nearest number that is allowed.
fn near(v: f64, digits: usize, low: f64, high: f64) -> f64 {
    let k = 10f64.powi(digits as i32);
    // Not `clamp`, which panics when the limits are the wrong way.
    ((v * k).round() / k).min(high).max(low)
}

/// First to a whole step, so that 1.3 becomes 1.5 and not 1.8.
fn stepped(v: f64, step: f64, steps: f64) -> f64 {
    let at = v / step;
    let near = at.round();
    let on = (at - near).abs() < 1e-6;
    let to = match steps > 0.0 {
        _ if on => near + steps,
        true => at.floor() + steps,
        false => at.ceil() + steps,
    };
    to * step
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
