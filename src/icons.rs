//! Icons are paths in the notation of SVG, on a grid of 24 by 24. They are
//! moved to whole pixels a little, as a font does with its letters.

use crate::text::Coverage;
use tiny_skia::{LineCap, LineJoin, PathBuilder, Stroke};

/// A small sign of one colour. There are some for common things, and an app
/// can bring its own:
///
/// ```
/// use peechy::Icon;
/// const TREE: Icon = Icon::line("M12 22v-8M12 2 5 14h14z");
/// # peechy::test::Test::new((), |_, ui| {
/// ui.icon(TREE).button("Plant");
/// ui.icon(Icon::SEARCH).button("Search");
/// # });
/// ```
///
/// The path is what stands in `d="..."` of an SVG file. It has to be made for
/// a picture of 24 by 24, as those of Lucide, Feather, Tabler and Material
/// are. Of several paths, put the texts behind each other with `;` between.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Icon {
    path: &'static str,
    solid: bool,
}

impl Icon {
    /// Drawn with a line along this path.
    pub const fn line(path: &'static str) -> Self {
        Self { path, solid: false }
    }

    /// The inside of this path.
    pub const fn solid(path: &'static str) -> Self {
        Self { path, solid: true }
    }

    /// `size` and `width` are in pixels, and both even or both odd. Then the
    /// middle of the icon is also the middle of a line. `hard` is for a theme
    /// without round corners.
    pub(crate) fn draw(self, size: i32, width: i32, hard: bool) -> Option<Coverage> {
        let k = size as f32 / 24.0;
        let Some(mut steps) = parse(self.path) else {
            debug_assert!(false, "peechy: this is not a path for an icon: {:?}", self.path);
            return None;
        };
        for p in steps.iter_mut().flat_map(|s| &mut s.p) {
            *p = (p.0 * k, p.1 * k);
        }
        let half = if !self.solid && width % 2 == 1 { 0.5 } else { 0.0 };
        sharpen(&mut steps, |v| (v - half).round() + half);

        let mut path = PathBuilder::new();
        for s in steps {
            let [a, b, c] = s.p;
            match s.kind {
                Kind::Move => path.move_to(c.0, c.1),
                Kind::Line => path.line_to(c.0, c.1),
                Kind::Curve => path.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1),
                Kind::Close => path.close(),
            }
        }
        let path = path.finish()?;
        if self.solid {
            return Coverage::new(&path);
        }
        let (line_cap, line_join) = match hard {
            true => (LineCap::Square, LineJoin::Miter),
            false => (LineCap::Round, LineJoin::Round),
        };
        let stroke = Stroke { width: width as f32, line_cap, line_join, ..Default::default() };
        Coverage::new(&path.stroke(&stroke, 1.0)?)
    }
}

type Point = (f32, f32);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Move,
    Line,
    Curve,
    Close,
}

/// A step of a path. It ends at the last point; the others pull a curve.
#[derive(Clone, Copy)]
struct Step {
    kind: Kind,
    p: [Point; 3],
}

/// Moves upright and level parts to whole pixels. Slanted ones stay.
fn sharpen(steps: &mut [Step], snap: impl Fn(f32) -> f32) {
    // Which ends have such a part beside them.
    let mut ends: Vec<(Point, bool, bool)> = Vec::new();
    let mut from = (0.0, 0.0);
    for s in &*steps {
        let [a, b, to] = s.p;
        let sides = match s.kind {
            Kind::Line => vec![(from, to), (to, from)],
            Kind::Curve => vec![(from, a), (to, b)],
            _ => vec![],
        };
        for (end, pull) in sides {
            let (x, y) = ((end.0 - pull.0).abs(), (end.1 - pull.1).abs());
            let long = x.max(y) > 0.05;
            ends.push((end, long && x < y * 0.02, long && y < x * 0.02));
        }
        from = to;
    }
    let moved = |p: Point| {
        let here = || ends.iter().filter(|e| (e.0.0 - p.0).hypot(e.0.1 - p.1) < 0.02);
        let x = if here().any(|e| e.1) { snap(p.0) - p.0 } else { 0.0 };
        let y = if here().any(|e| e.2) { snap(p.1) - p.1 } else { 0.0 };
        (x, y)
    };
    let mut from = (0.0, 0.0);
    for s in &mut *steps {
        let to = s.p[2];
        let (first, last) = (moved(from), moved(to));
        // What pulls a curve goes along with the end it belongs to.
        for (p, by) in s.p.iter_mut().zip([first, last, last]) {
            *p = (p.0 + by.0, p.1 + by.1);
        }
        from = to;
    }
}

/// Reads the numbers of a path. They can stand against each other: `1-.5.5`.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn skip(&mut self) {
        while let [b' ' | b',' | b'\n' | b'\t' | b'\r', rest @ ..] = self.0 {
            self.0 = rest;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let (c, rest) = self.0.split_first().filter(|(c, _)| c.is_ascii_alphabetic())?;
        self.0 = rest;
        Some(*c)
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let (mut n, mut dot) = (0, false);
        for (i, c) in self.0.iter().enumerate() {
            match c {
                b'-' | b'+' if i == 0 => {}
                b'.' if !dot => dot = true,
                b'0'..=b'9' => {}
                _ => break,
            }
            n = i + 1;
        }
        let (text, rest) = self.0.split_at(n);
        self.0 = rest;
        std::str::from_utf8(text).ok()?.parse().ok()
    }

    /// 0 or 1, also without a space after it.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let (c, rest) = self.0.split_first().filter(|(c, _)| matches!(c, b'0' | b'1'))?;
        self.0 = rest;
        Some(*c == b'1')
    }
}

fn parse(text: &str) -> Option<Vec<Step>> {
    let mut r = Reader(text.as_bytes());
    let mut steps: Vec<Step> = Vec::new();
    let (mut at, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let mut last = None;
    loop {
        r.skip();
        if r.0.is_empty() {
            return Some(steps);
        }
        // The next path starts again at the corner.
        if let [b';', rest @ ..] = r.0 {
            (r.0, at, last) = (rest, (0.0, 0.0), None);
            continue;
        }
        // Without a new letter the last one goes on, and after a move it is
        // a line.
        let c = r.command().or(last.map(|c| match c {
            b'm' => b'l',
            b'M' => b'L',
            c => c,
        }))?;
        // Curves mirror what pulled the one before.
        let before = steps.last().filter(|s| s.kind == Kind::Curve).map_or(at, |s| s.p[1]);
        let mirror = (2.0 * at.0 - before.0, 2.0 * at.1 - before.1);
        let from = if c.is_ascii_lowercase() { at } else { (0.0, 0.0) };
        let point = |r: &mut Reader| Some((from.0 + r.number()?, from.1 + r.number()?));
        let (kind, p) = match c.to_ascii_uppercase() {
            b'M' => (Kind::Move, [at, at, point(&mut r)?]),
            b'L' => (Kind::Line, [at, at, point(&mut r)?]),
            b'H' => (Kind::Line, [at, at, (from.0 + r.number()?, at.1)]),
            b'V' => (Kind::Line, [at, at, (at.0, from.1 + r.number()?)]),
            b'C' => (Kind::Curve, [point(&mut r)?, point(&mut r)?, point(&mut r)?]),
            b'S' => (Kind::Curve, [mirror, point(&mut r)?, point(&mut r)?]),
            b'Q' => {
                let (q, to) = (point(&mut r)?, point(&mut r)?);
                let third = |p: Point| (p.0 + (q.0 - p.0) / 1.5, p.1 + (q.1 - p.1) / 1.5);
                (Kind::Curve, [third(at), third(to), to])
            }
            b'A' => {
                let (radii, turn) = ((r.number()?, r.number()?), r.number()?);
                let (large, sweep) = (r.flag()?, r.flag()?);
                let to = point(&mut r)?;
                arc(&mut steps, at, to, radii, turn.to_radians(), large, sweep);
                (at, last) = (to, Some(c));
                continue;
            }
            b'Z' => (Kind::Close, [start; 3]),
            _ => return None,
        };
        if kind == Kind::Move {
            start = p[2];
        }
        at = p[2];
        last = (kind != Kind::Close).then_some(c);
        steps.push(Step { kind, p });
    }
}

/// A part of an ellipse, as curves of at most a quarter.
fn arc(steps: &mut Vec<Step>, from: Point, to: Point, radii: Point, turn: f32, large: bool, sweep: bool) {
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    if rx == 0.0 || ry == 0.0 || from == to {
        return steps.push(Step { kind: Kind::Line, p: [from, from, to] });
    }
    let (sin, cos) = turn.sin_cos();
    // As if the ellipse is a circle of size 1 around the middle.
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
    let far = (x / rx).hypot(y / ry).max(1.0);
    (rx, ry) = (rx * far, ry * far);
    let (x, y) = (x / rx, y / ry);
    let d = x * x + y * y;
    let off = ((1.0 - d) / d).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (off * y, -off * x);
    let first = (y - cy).atan2(x - cx);
    let mut all = (-y - cy).atan2(-x - cx) - first;
    let round = std::f32::consts::TAU;
    if sweep && all < 0.0 {
        all += round;
    } else if !sweep && all > 0.0 {
        all -= round;
    }
    let n = (all.abs() / (round / 4.0) - 0.001).ceil().max(1.0);
    let part = all / n;
    let pull = 4.0 / 3.0 * (part / 4.0).tan();
    let place = |x: f32, y: f32| {
        let (x, y) = ((x + cx) * rx, (y + cy) * ry);
        ((from.0 + to.0) / 2.0 + cos * x - sin * y, (from.1 + to.1) / 2.0 + sin * x + cos * y)
    };
    for i in 0..n as usize {
        let (a, b) = (first + part * i as f32, first + part * (i + 1) as f32);
        let ((sa, ca), (sb, cb)) = (a.sin_cos(), b.sin_cos());
        let end = if i + 1 == n as usize { to } else { place(cb, sb) };
        let p = [place(ca - pull * sa, sa + pull * ca), place(cb + pull * sb, sb - pull * cb), end];
        steps.push(Step { kind: Kind::Curve, p });
    }
}

/// From [Lucide](https://lucide.dev), see `assets/icons/LICENSE`.
#[rustfmt::skip]
impl Icon {
    /// A magnifier.
    pub const SEARCH: Self = Self::line("m21 21-4.34-4.34;M3 11a8 8 0 1 1 16 0a8 8 0 1 1 -16 0z");
    /// A cross.
    pub const CLOSE: Self = Self::line("M18 6 6 18;m6 6 12 12");
    /// A tick.
    pub const CHECK: Self = Self::line("M20 6 9 17l-5-5");
    /// Adds something.
    pub const PLUS: Self = Self::line("M5 12h14;M12 5v14");
    /// Takes something away.
    pub const MINUS: Self = Self::line("M5 12h14");
    /// Three dots, for a menu.
    pub const MORE: Self = Self::solid("M3 12a2 2 0 1 1 4 0a2 2 0 1 1-4 0zM10 12a2 2 0 1 1 4 0a2 2 0 1 1-4 0zM17 12a2 2 0 1 1 4 0a2 2 0 1 1-4 0z");
    /// Three lines, for the main menu.
    pub const MENU: Self = Self::line("M4 5h16;M4 12h16;M4 19h16");
    /// A gear.
    pub const SETTINGS: Self = Self::line("M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915;M9 12a3 3 0 1 1 6 0a3 3 0 1 1 -6 0z");
    /// A house.
    pub const HOME: Self = Self::line("M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8;M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z");
    /// A small arrow up.
    pub const UP: Self = Self::line("m18 15-6-6-6 6");
    /// A small arrow down.
    pub const DOWN: Self = Self::line("m6 9 6 6 6-6");
    /// A small arrow left.
    pub const LEFT: Self = Self::line("m15 18-6-6 6-6");
    /// A small arrow right.
    pub const RIGHT: Self = Self::line("m9 18 6-6-6-6");
    /// An arrow left.
    pub const BACK: Self = Self::line("m12 19-7-7 7-7;M19 12H5");
    /// An arrow right.
    pub const FORWARD: Self = Self::line("M5 12h14;m12 5 7 7-7 7");
    /// An arrow into a tray.
    pub const DOWNLOAD: Self = Self::line("M12 15V3;M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4;m7 10 5 5 5-5");
    /// An arrow out of a tray.
    pub const UPLOAD: Self = Self::line("M12 3v12;m17 8-5-5-5 5;M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4");
    /// Two arrows in a circle.
    pub const REFRESH: Self = Self::line("M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8;M21 3v5h-5;M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16;M8 16H3v5");
    /// An arrow that turns back.
    pub const UNDO: Self = Self::line("M9 14 4 9l5-5;M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11");
    /// An arrow that turns forward.
    pub const REDO: Self = Self::line("m15 14 5-5-5-5;M20 9H9.5A5.5 5.5 0 0 0 4 14.5 5.5 5.5 0 0 0 9.5 20H13");
    /// A folder.
    pub const FOLDER: Self = Self::line("M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z");
    /// A sheet of paper.
    pub const FILE: Self = Self::line("M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z;M14 2v5a1 1 0 0 0 1 1h5");
    /// A picture.
    pub const IMAGE: Self = Self::line("M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2z;M7 9a2 2 0 1 1 4 0a2 2 0 1 1 -4 0z;m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21");
    /// A calendar.
    pub const CALENDAR: Self = Self::line("M8 2v3;M16 2v3;M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2z;M3 9h18");
    /// A disk.
    pub const SAVE: Self = Self::line("M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z;M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7;M7 3v4a1 1 0 0 0 1 1h7");
    /// A paper plane.
    pub const SEND: Self = Self::line("M10.03 15.76a3 3 0 0 0-1.8-1.8l-5.71-2.08a1 1 0 0 1 .1-1.8l17-7a1 1 0 0 1 1.3 1.3l-7 17a1 1 0 0 1-1.86-.04z;M20.7 3.3 9.34 14.66");
    /// Two sheets.
    pub const COPY: Self = Self::line("M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-10a2 2 0 0 1 2 -2z;M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2");
    /// Scissors.
    pub const CUT: Self = Self::line("M3 6a3 3 0 1 1 6 0a3 3 0 1 1 -6 0z;M8.12 8.12 12 12;M20 4 8.12 15.88;M3 18a3 3 0 1 1 6 0a3 3 0 1 1 -6 0z;M14.8 14.8 20 20");
    /// A clipboard.
    pub const PASTE: Self = Self::line("M12 14h8;M16 4h2a2 2 0 0 1 2 2v2.37;m17 17 3-3-3-3;M8 4H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-.37;M9 2h6a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-6a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1z");
    /// A pencil.
    pub const EDIT: Self = Self::line("M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z;m15 5 4 4");
    /// A bin.
    pub const TRASH: Self = Self::line("M10 11v6;M14 11v6;M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6;M3 6h18;M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2");
    /// Two links of a chain.
    pub const LINK: Self = Self::line("m11 6 1.5-1.5a5 5 0 0 1 8.415 3.51A5 5 0 0 1 19.5 11.5L18 13;m13 18-1.5 1.5a5 5 0 0 1-8.415-3.51A5 5 0 0 1 4.5 12.5L6 11;m9 15 6-6");
    /// An arrow out of a box.
    pub const OPEN: Self = Self::line("M15 3h6v6;M10 14 21 3;M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6");
    /// An eye.
    pub const EYE: Self = Self::line("M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0;M9 12a3 3 0 1 1 6 0a3 3 0 1 1 -6 0z");
    /// An eye with a line through it.
    pub const EYE_OFF: Self = Self::line("M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.8 10.8 0 0 1-1.444 2.49;M14.084 14.158a3 3 0 0 1-4.242-4.242;M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143;m2 2 20 20");
    /// A closed lock.
    pub const LOCK: Self = Self::line("M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2z;M7 11V7a5 5 0 0 1 10 0v4");
    /// A person.
    pub const USER: Self = Self::line("M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2;M8 7a4 4 0 1 1 8 0a4 4 0 1 1 -8 0z");
    /// A star.
    pub const STAR: Self = Self::line("M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.12 2.12 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.12 2.12 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.12 2.12 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.12 2.12 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.12 2.12 0 0 0 1.597-1.16z");
    /// A bell.
    pub const BELL: Self = Self::line("M10.268 21a2 2 0 0 0 3.464 0;M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326");
    /// The letter i in a circle.
    pub const INFO: Self = Self::line("M2 12a10 10 0 1 1 20 0a10 10 0 1 1 -20 0z;M12 16v-4;M12 8h.01");
    /// A triangle with an exclamation mark.
    pub const WARNING: Self = Self::line("m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3;M12 9v4;M12 17h.01");
    /// A triangle to the right.
    pub const PLAY: Self = Self::line("M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z");
    /// Two bars.
    pub const PAUSE: Self = Self::line("M15 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-16a1 1 0 0 1 1 -1z;M6 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-16a1 1 0 0 1 1 -1z");
}
