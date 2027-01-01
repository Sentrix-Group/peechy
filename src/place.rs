//! Where the window is, to open it there again.

use crate::{Ui, Window};
use std::{fmt, str::FromStr, time::Duration};

/// The size and place of a window, for the next time. As text it is one line,
/// so an app can keep it in a file of its own:
///
/// ```no_run
/// use peechy::Window;
/// let old = std::fs::read_to_string("window.txt").unwrap_or_default();
/// Window::new("Notes").place(old.parse().ok()).run(|ui| {
///     if ui.closing() {
///         _ = std::fs::write("window.txt", ui.place().to_string());
///     }
/// })
/// .unwrap();
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Width in points, when it is not maximised.
    pub w: f32,
    /// Height in points, when it is not maximised.
    pub h: f32,
    /// The left top corner in pixels of the screen. None on Wayland, which
    /// does not tell it and chooses the place itself.
    pub at: Option<(i32, i32)>,
    /// As large as the screen.
    pub maximized: bool,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.w, self.h)?;
        if let Some((x, y)) = self.at {
            write!(f, " {x} {y}")?;
        }
        f.write_str(if self.maximized { " max" } else { "" })
    }
}

impl FromStr for Place {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let text = text.trim();
        let (numbers, maximized) = match text.strip_suffix("max") {
            Some(rest) => (rest, true),
            None => (text, false),
        };
        let parts: Vec<&str> = numbers.split_whitespace().collect();
        let size = |t: &str| t.parse().ok().filter(|v: &f32| (1.0..=50_000.0).contains(v)).ok_or(());
        let side = |t: &str| t.parse::<i32>().map_err(|_| ());
        let at = match parts[..] {
            [_, _] => None,
            [_, _, x, y] => Some((side(x)?, side(y)?)),
            _ => return Err(()),
        };
        Ok(Self { w: size(parts[0])?, h: size(parts[1])?, at, maximized })
    }
}

impl Window {
    /// Opens it where it was, see [`Place`]. A place that is on no screen any
    /// more is not used, and a size that does not fit becomes smaller.
    pub fn place(self, place: impl Into<Option<Place>>) -> Self {
        Self { place: place.into(), ..self }
    }
}

/// A screen in pixels, and its pixels in a point.
#[derive(Clone, Copy)]
pub(crate) struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub scale: f64,
}

/// Room for a task bar, in points. winit only knows the whole screen. It is
/// 48 high on Windows 11, and a Mac has a menu and the Dock. The tests count
/// with the same number everywhere.
const BAR: f64 = if cfg!(all(target_os = "macos", not(test))) { 110.0 } else { 56.0 };
/// So much of the title bar has to be on a screen, to move the window.
const HOLD: (f64, f64) = (100.0, 24.0);

/// Brings a window onto the screens, of which the first is the main one.
/// `new` is for one that opens for the first time: it gets a place when
/// `middle` is true, and stays clear of the task bar.
pub(crate) fn fit(
    old: Place,
    min: (f32, f32),
    new: bool,
    screens: &[Screen],
    middle: bool,
) -> (Place, Option<Screen>) {
    let holds = |s: &&Screen| {
        let Some((x, y)) = old.at else { return false };
        let part = |from: i32, size: f64, start: i32, all: u32| {
            let (from, start) = (f64::from(from), f64::from(start));
            (from + size).min(start + f64::from(all)) - from.max(start)
        };
        part(x, f64::from(old.w) * s.scale, s.x, s.w) >= HOLD.0 * s.scale
            && part(y, HOLD.0 * s.scale, s.y, s.h) >= HOLD.1 * s.scale
            && y >= s.y - (8.0 * s.scale) as i32
    };
    let found = screens.iter().find(holds);
    let Some(s) = found.or(screens.first()) else { return (old, None) };
    let new = new || found.is_none();
    let (wide, high) = (f64::from(s.w) / s.scale, f64::from(s.h) / s.scale);
    let (most_w, most_h) = if new { (wide - 16.0, high - BAR - 8.0) } else { (wide, high) };
    let (w, h) = (old.w.min(most_w as f32).max(min.0), old.h.min(most_h as f32).max(min.1));
    let at = match found {
        Some(_) => old.at,
        None if middle => {
            // In the middle, and higher when it would be behind the bar.
            let x = ((wide - f64::from(w)) / 2.0).max(0.0);
            let y = ((high - f64::from(h)) / 2.0).min(high - BAR - f64::from(h)).max(0.0);
            Some((s.x + (x * s.scale).round() as i32, s.y + (y * s.scale).round() as i32))
        }
        None => None,
    };
    (Place { w, h, at, ..old }, Some(*s))
}

/// A window that is made as large as the screen moves before it says so.
const SETTLE: Duration = Duration::from_millis(500);

impl Ui {
    /// Where the window is now, for [`Window::place`] the next time.
    pub fn place(&self) -> Place {
        let free = self.moving.filter(|_| !self.maximized).map_or(self.normal, |m| m.0);
        Place { maximized: self.maximized, ..free }
    }

    /// The window moved or has another size.
    pub(crate) fn moved(&mut self, at: Option<(i32, i32)>, size: Option<(f32, f32)>) {
        // Where it stayed for a while counts, and not its way to being large.
        let settled = |m: &mut (Place, Duration)| self.time.saturating_sub(m.1) > SETTLE;
        if let Some((old, _)) = self.moving.take_if(settled) {
            self.normal = old;
        }
        if self.maximized {
            self.moving = None;
            return;
        }
        let now = self.place();
        let (w, h) = size.unwrap_or((now.w, now.h));
        let new = Place { w, h, at: at.or(now.at), ..now };
        if new == now {
            return;
        }
        self.moving = Some((new, self.time));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;

    const MAIN: Screen = Screen { x: 0, y: 0, w: 1024, h: 768, scale: 1.0 };
    const SHARP: Screen = Screen { x: 1024, y: -200, w: 3840, h: 2160, scale: 2.0 };
    const MIN: (f32, f32) = (320.0, 240.0);

    fn place(w: f32, h: f32, at: Option<(i32, i32)>) -> Place {
        Place { w, h, at, maximized: false }
    }

    #[test]
    fn a_place_is_one_line_of_text() {
        for (p, text) in [
            (place(920.0, 640.5, Some((-12, 80))), "920 640.5 -12 80"),
            (place(300.0, 200.0, None), "300 200"),
            (Place { maximized: true, ..place(300.0, 200.0, None) }, "300 200 max"),
        ] {
            assert_eq!(p.to_string(), text);
            assert_eq!(format!(" {text}\n").parse(), Ok(p));
        }
        for bad in ["", "max", "3", "a b", "NaN 200", "0 0", "-5 20", "200 200 5", "1 2 3 4 5", "9e9 20"] {
            assert_eq!(bad.parse::<Place>(), Err(()), "{bad}");
        }
    }

    #[test]
    fn a_large_window_remembers_its_own_place() {
        let mut ui = Headless::new(Window::new("App").size(600.0, 400.0), 1.0).ui;
        let ms = Duration::from_millis;
        ui.moved(Some((200, 150)), None);
        ui.time = ms(1000);
        ui.moved(Some((300, 220)), None);
        // It moves before it says that it is large, or after that.
        for first in [true, false] {
            ui.time += ms(1000);
            if first {
                ui.moved(Some((0, 0)), None);
                ui.moved(None, Some((1280.0, 900.0)));
            }
            ui.maximized = true;
            ui.moved(Some((0, 0)), Some((1280.0, 900.0)));
            let large = Place { maximized: true, ..place(600.0, 400.0, Some((300, 220))) };
            assert_eq!(ui.place(), large, "{first}");
            ui.maximized = false;
            ui.moved(Some((300, 220)), Some((600.0, 400.0)));
            assert_eq!(ui.place(), Place { maximized: false, ..large });
        }
    }

    #[test]
    fn a_new_window_is_wholly_on_the_screen() {
        let new = |w, h, s: Screen| fit(place(w, h, None), MIN, true, &[s], true).0;
        // The gallery on the screen of the CI, above a task bar of 48.
        assert_eq!(new(920.0, 640.0, MAIN), place(920.0, 640.0, Some((52, 64))));
        // Just too high for the middle.
        assert_eq!(new(920.0, 700.0, MAIN).at, Some((52, 12)));
        // Smaller when it does not fit, but not below the least.
        assert_eq!(new(1400.0, 900.0, MAIN), place(1008.0, 704.0, Some((8, 8))));
        let small = Screen { w: 300, h: 200, ..MAIN };
        assert_eq!(new(1400.0, 900.0, small), place(320.0, 240.0, Some((0, 0))));
        assert_eq!(new(920.0, 640.0, SHARP).at, Some((1024 + 1000, -200 + 440)));
        // Elsewhere the system chooses.
        assert_eq!(fit(place(1400.0, 300.0, None), MIN, true, &[MAIN], false).0, place(1008.0, 300.0, None));
        assert_eq!(fit(place(920.0, 640.0, None), MIN, true, &[], true).0, place(920.0, 640.0, None));
    }

    #[test]
    fn a_place_on_no_screen_is_corrected() {
        let all = [MAIN, SHARP];
        let open = |p| fit(p, MIN, false, &all, true).0;
        for at in [(40, 30), (-500, 30), (900, 100), (1500, -200), (0, 700)] {
            let p = place(800.0, 600.0, Some(at));
            assert_eq!(open(p), p, "{at:?}");
        }
        // That screen is gone, or only an edge would be in view.
        for at in [(-3000, 0), (-790, 30), (-650, 760), (400, -300), (i32::MAX, i32::MIN)] {
            assert_eq!(open(place(800.0, 600.0, Some(at))).at, Some((112, 84)), "{at:?}");
        }
        // As large as the screen is fine when it was so before.
        let full = place(1024.0, 768.0, Some((0, 0)));
        assert_eq!(open(full), full);
        assert_eq!(open(place(5000.0, 768.0, Some((0, 0)))).w, 1024.0);
    }
}
