use crate::text::{Coverage, Text};
use crate::{Align, Color, Rect, Style, Theme};
use parley::Layout;
use tiny_skia::{PathBuilder, Pixmap, PremultipliedColorU8, Stroke};

/// A picture from a PNG file. Drawn with hard pixels.
pub struct Image(Pixmap);

impl Image {
    pub fn from_png(data: &[u8]) -> Option<Self> {
        Pixmap::decode_png(data).ok().map(Self)
    }
}

/// Draws in points. Edges are moved to whole pixels, so they stay sharp.
pub struct Painter {
    pub(crate) pixels: Pixmap,
    pub(crate) scale: f32,
    pub(crate) text: Text,
    /// Off while an event is handled: then nothing has to be drawn.
    pub(crate) on: bool,
    /// Left, top, right, bottom in pixels.
    clip: [i32; 4],
}

impl Painter {
    pub(crate) fn new(theme: &Theme) -> Self {
        Self {
            pixels: Pixmap::new(1, 1).expect("one pixel"),
            scale: 1.0,
            text: Text::new(theme),
            on: false,
            clip: [0; 4],
        }
    }

    /// `w` and `h` are in pixels.
    pub(crate) fn resize(&mut self, w: u32, h: u32, scale: f32) {
        self.scale = scale;
        let (w, h) = (w.max(1), h.max(1));
        if (self.pixels.width(), self.pixels.height()) != (w, h)
            && let Some(p) = Pixmap::new(w, h)
        {
            self.pixels = p;
        }
    }

    fn edges(&self, r: Rect) -> [i32; 4] {
        [r.x, r.y, r.right(), r.bottom()].map(|v| (v * self.scale).round() as i32)
    }

    pub(crate) fn set_clip(&mut self, r: Rect) {
        let [l, t, r, b] = self.edges(r);
        let (w, h) = (self.pixels.width() as i32, self.pixels.height() as i32);
        self.clip = [l.max(0), t.max(0), r.min(w), b.min(h)];
    }

    /// Calls `f` with every pixel of a box and its place in the box.
    fn each(&mut self, [l, t, r, b]: [i32; 4], mut f: impl FnMut(&mut PremultipliedColorU8, i32, i32)) {
        let [cl, ct, cr, cb] = self.clip;
        let w = self.pixels.width() as usize;
        let (x0, x1) = (l.max(cl), r.min(cr));
        if !self.on || x0 >= x1 {
            return;
        }
        let pixels = self.pixels.pixels_mut();
        for y in t.max(ct)..b.min(cb) {
            let row = y as usize * w;
            for (p, x) in pixels[row + x0 as usize..row + x1 as usize].iter_mut().zip(x0..) {
                f(p, x - l, y - t);
            }
        }
    }

    pub fn fill(&mut self, r: Rect, color: Color) {
        let new = solid(color);
        self.each(self.edges(r), |p, _, _| *p = new);
    }

    /// A border inside `r`, at least one pixel wide.
    pub fn frame(&mut self, r: Rect, width: f32, color: Color) {
        let [l, t, right, b] = self.edges(r);
        let n = ((width * self.scale).round() as i32).max(1);
        let new = solid(color);
        for side in [
            [l, t, right, t + n],
            [l, b - n, right, b],
            [l, t + n, l + n, b - n],
            [right - n, t + n, right, b - n],
        ] {
            self.each(side, |p, _, _| *p = new);
        }
    }

    /// A box with round corners. With `width` only its border.
    pub fn round(&mut self, r: Rect, radius: f32, width: Option<f32>, color: Color) {
        if radius <= 0.0 {
            return match width {
                Some(w) => self.frame(r, w, color),
                None => self.fill(r, color),
            };
        }
        let half = width.map_or(0.0, |w| w / 2.0);
        let r = r.inset(half);
        let s = self.scale;
        let [x, y, w, h] = [r.x, r.y, r.w, r.h].map(|v| v * s);
        let c = ((radius - half) * s).min(w / 2.0).min(h / 2.0).max(0.0);
        // Close to a quarter of a circle.
        let k = c * 0.4477;
        let (right, bottom) = (x + w, y + h);
        let mut p = PathBuilder::new();
        p.move_to(x + c, y);
        p.line_to(right - c, y);
        p.cubic_to(right - k, y, right, y + k, right, y + c);
        p.line_to(right, bottom - c);
        p.cubic_to(right, bottom - k, right - k, bottom, right - c, bottom);
        p.line_to(x + c, bottom);
        p.cubic_to(x + k, bottom, x, bottom - k, x, bottom - c);
        p.line_to(x, y + c);
        p.cubic_to(x, y + k, x + k, y, x + c, y);
        p.close();
        self.path(p, width, color);
    }

    pub fn line(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        let mut p = PathBuilder::new();
        for (i, (x, y)) in points.iter().map(|(x, y)| (x * self.scale, y * self.scale)).enumerate() {
            if i == 0 { p.move_to(x, y) } else { p.line_to(x, y) }
        }
        self.path(p, Some(width), color);
    }

    fn path(&mut self, path: PathBuilder, width: Option<f32>, color: Color) {
        if !self.on {
            return;
        }
        let path = path.finish().and_then(|p| match width {
            Some(w) => p.stroke(&Stroke { width: w * self.scale, ..Default::default() }, 1.0),
            None => Some(p),
        });
        if let Some(c) = path.and_then(|p| Coverage::new(&p)) {
            self.cover(&c, 0, 0, color);
        }
    }

    fn cover(&mut self, c: &Coverage, x: i32, y: i32, color: Color) {
        let (l, t) = (c.x + x, c.y + y);
        let h = c.data.len() as i32 / c.w;
        self.each([l, t, l + c.w, t + h], |p, x, y| {
            *p = mix(*p, color, u32::from(c.data[(y * c.w + x) as usize]));
        });
    }

    pub fn image(&mut self, image: &Image, r: Rect) {
        let e = self.edges(r);
        let (w, h) = (e[2] - e[0], e[3] - e[1]);
        let from = image.0.as_ref();
        self.each(e, |p, x, y| {
            let x = x as u32 * from.width() / w as u32;
            let y = y as u32 * from.height() / h as u32;
            if let Some(new) = from.pixel(x, y).filter(|c| c.alpha() > 127) {
                let c = new.demultiply();
                *p = solid(u32::from_be_bytes([0, c.red(), c.green(), c.blue()]));
            }
        });
    }

    /// Mixes everything in `r` with a colour, from 0 to 1.
    pub fn shade(&mut self, r: Rect, color: Color, strength: f32) {
        let strength = (strength.clamp(0.0, 1.0) * 255.0) as u32;
        self.each(self.edges(r), |p, _, _| *p = mix(*p, color, strength));
    }

    /// Covers what is outside the round corners of `r`.
    pub(crate) fn corners(&mut self, r: Rect, radius: f32, color: Color) {
        let c = radius * self.scale;
        if c <= 0.0 {
            return;
        }
        let [l, t, right, b] = self.edges(r).map(|v| v as f32);
        let k = c * 0.4477;
        for (x, y, dx, dy) in
            [(l, t, 1.0, 1.0), (right, t, -1.0, 1.0), (right, b, -1.0, -1.0), (l, b, 1.0, -1.0)]
        {
            let mut p = PathBuilder::new();
            p.move_to(x, y);
            p.line_to(x + c * dx, y);
            p.cubic_to(x + k * dx, y, x, y + k * dy, x, y + c * dy);
            p.close();
            self.path(p, None, color);
        }
    }

    /// Lets the content of `r` fade into `color` at the bottom.
    pub(crate) fn fade(&mut self, r: Rect, color: Color) {
        let e = self.edges(r);
        let h = (e[3] - e[1]).max(1) as u32;
        self.each(e, |p, _, y| *p = mix(*p, color, y as u32 * 221 / h));
    }

    pub fn text_width(&mut self, text: &str, style: Style) -> f32 {
        self.text.layout(text, &style, self.scale, None).full_width() / self.scale
    }

    /// One line, in the middle of `r` from top to bottom. Text that does not
    /// fit ends with dots.
    pub fn text(&mut self, text: &str, r: Rect, style: Style) {
        if !self.on || r.w <= 0.0 {
            return;
        }
        let s = self.scale;
        let mut l = self.text.layout(text, &style, s, None);
        if l.full_width() > r.w * s + 0.5 {
            let room = r.w * s - self.text.layout("…", &style, s, None).full_width();
            let mut end = 0;
            let mut used = 0.0;
            let clusters = l.lines().flat_map(|l| l.runs()).flat_map(|r| r.clusters());
            for c in clusters {
                used += c.advance();
                if used > room {
                    break;
                }
                end = c.text_range().end;
            }
            l = self.text.layout(&format!("{}…", text[..end].trim_end()), &style, s, None);
        }
        let free = r.w * s - l.full_width();
        let x = r.x * s
            + match style.align {
                Align::Left => 0.0,
                Align::Center => free / 2.0,
                Align::Right => free,
            };
        self.layout(&l, x, (r.y + r.h / 2.0) * s - l.height() / 2.0, style.color);
    }

    /// Text over several lines. Gives its height, also while nothing is drawn.
    pub fn paragraph(&mut self, text: &str, x: f32, y: f32, w: f32, style: Style) -> f32 {
        let l = self.text.layout(text, &style, self.scale, Some(w.max(1.0)));
        self.layout(&l, x * self.scale, y * self.scale, style.color);
        l.height() / self.scale
    }

    /// `x` and `y` are in pixels.
    pub(crate) fn layout(&mut self, layout: &Layout<()>, x: f32, y: f32, color: Color) {
        if !self.on {
            return;
        }
        let mut all = Vec::new();
        self.text.glyphs(layout, x, y, |c, x, y| all.push((c, x, y)));
        for (c, x, y) in all {
            self.cover(&c, x, y, color);
        }
    }
}

fn solid(color: Color) -> PremultipliedColorU8 {
    let [_, r, g, b] = color.to_be_bytes();
    PremultipliedColorU8::from_rgba(r, g, b, 255).expect("solid colour")
}

/// `strength` goes from 0 to 255. What is below is always solid.
fn mix(old: PremultipliedColorU8, color: Color, strength: u32) -> PremultipliedColorU8 {
    let [_, r, g, b] = color.to_be_bytes();
    let part = |new: u8, old: u8| {
        ((u32::from(new) * strength + u32::from(old) * (255 - strength) + 127) / 255) as u8
    };
    PremultipliedColorU8::from_rgba(part(r, old.red()), part(g, old.green()), part(b, old.blue()), 255)
        .expect("solid colour")
}
