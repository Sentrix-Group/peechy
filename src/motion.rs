//! Values that glide to where they have to be after a person did something.
//! At rest there are none that move, and nothing is drawn.

use crate::Ui;
use crate::ui::Id;
use std::time::Duration;

/// Between two pictures.
const FRAME: Duration = Duration::from_millis(16);

/// What of a widget moves.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Hover,
    Press,
    On,
    Focus,
    Open,
    X,
    Width,
}

pub(crate) struct Glide {
    from: f32,
    to: f32,
    start: Duration,
    length: Duration,
    /// Drawn in this picture. The others are forgotten.
    pub seen: bool,
}

impl Glide {
    /// Where it is, and whether it still moves. Quick first and slow at the
    /// end.
    fn at(&self, now: Duration) -> (f32, bool) {
        let part = now.saturating_sub(self.start).as_secs_f32() / self.length.as_secs_f32();
        if part >= 1.0 || self.from == self.to {
            return (self.to, false);
        }
        (self.to + (self.from - self.to) * (1.0 - part).powi(3), true)
    }
}

impl Ui {
    fn moves(&self) -> bool {
        self.theme.motion && !self.still
    }

    /// Goes to `to` in `ms`. The first time it is there at once.
    pub(crate) fn glide(&mut self, id: Id, part: Part, to: f32, ms: u64) -> f32 {
        self.glide_from(id, part, to, to, ms)
    }

    /// The same, but the first time it comes from `first`.
    pub(crate) fn glide_from(&mut self, id: Id, part: Part, first: f32, to: f32, ms: u64) -> f32 {
        if !self.moves() {
            self.glides.remove(&(id, part));
            return to;
        }
        // Only an event is handled, so nobody sees this.
        if !self.paint.on {
            return to;
        }
        // The first picture already shows a step.
        let start = self.time.saturating_sub(FRAME);
        let length = Duration::from_millis(ms);
        let g = self.glides.entry((id, part)).or_insert(Glide { from: first, to, start, length, seen: true });
        g.seen = true;
        if g.to != to {
            *g = Glide { from: g.at(self.time).0, to, start, length, seen: true };
        }
        let (value, moving) = g.at(self.time);
        if moving {
            self.redraw_after(FRAME);
        }
        value
    }

    /// How much the pointer is on a widget, and how much it is pressed.
    pub(crate) fn touch(&mut self, id: Id) -> (f32, f32) {
        let on = |yes: bool| if yes { 1.0 } else { 0.0 };
        let hover = !self.disabled && self.hover == Some(id);
        // Down at once, and slower up again.
        let press = on(hover && self.pressed == Some(id));
        (self.glide(id, Part::Hover, on(hover), 120), self.glide(id, Part::Press, press, 90))
    }

    /// A key pressed it, so it goes down for a moment too.
    pub(crate) fn tap(&mut self, id: Id) {
        if self.moves() {
            let g = Glide {
                from: 1.0,
                to: 0.0,
                start: self.time,
                length: Duration::from_millis(180),
                seen: true,
            };
            self.glides.insert((id, Part::Press), g);
        }
    }
}
