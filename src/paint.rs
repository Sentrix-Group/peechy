use crate::text::{Coverage, Text};
use crate::{Align, Color, Rect, Style, Theme};
use parley::Layout;
use std::cell::RefCell;
use tiny_skia::{ColorU8, PathBuilder, Pixmap, PremultipliedColorU8, Stroke};

/// A picture. The app reads and decodes the file.
pub struct Image {
    pixels: Pixmap,
    /// Sizes it was drawn in lately. None for a picture with hard pixels.
    sizes: Option<RefCell<Vec<Pixmap>>>,
}

/// So many sizes of a picture are kept.
const SIZES: usize = 3;

impl Image {
    /// A small drawing. It keeps its hard pixels in every size.
    pub fn from_png(data: &[u8]) -> Option<Self> {
        Pixmap::decode_png(data).ok().map(|pixels| Self { pixels, sizes: None })
    }

    /// A photo of `w` by `h` pixels, with 4 bytes for each: red, green, blue
    /// and alpha. It is made smaller smoothly, once for every size. A photo of
    /// many megapixels is better made smaller by the app, in a thread.
    pub fn from_rgba(w: u32, h: u32, data: &[u8]) -> Option<Self> {
        let mut pixels = Pixmap::new(w, h)?;
        if data.len() != pixels.data().len() {
            return None;
        }
        for (to, c) in pixels.pixels_mut().iter_mut().zip(data.as_chunks::<4>().0) {
            *to = ColorU8::from_rgba(c[0], c[1], c[2], c[3]).premultiply();
        }
        Some(Self { pixels, sizes: Some(RefCell::default()) })
    }

    /// Width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.pixels.width(), self.pixels.height())
    }

    /// The largest place in the middle of `r` with the same shape.
    pub(crate) fn fit(&self, r: Rect) -> Rect {
        let (w, h) = (self.pixels.width() as f32, self.pixels.height() as f32);
        let k = (r.w / w).min(r.h / h).max(0.0);
        Rect::new(r.x + (r.w - w * k) / 2.0, r.y + (r.h - h * k) / 2.0, w * k, h * k)
    }
}

/// Every new pixel is the average of the part it covers. First the rows and
/// then the columns, so that a large picture costs little.
fn shrink(from: &Pixmap, w: u32, h: u32) -> Option<Pixmap> {
    let mut new = Pixmap::new(w, h)?;
    let (old_w, old_h) = (from.width() as usize, from.height() as usize);
    let (w, h) = (w as usize, h as usize);
    // Which old pixels are in a new one, and how much of each.
    let parts = |i: usize, old: usize, new: usize| {
        let step = old as f32 / new as f32;
        let (a, b) = (i as f32 * step, ((i + 1) as f32 * step).min(old as f32));
        (a as usize..(b.ceil() as usize).min(old))
            .map(move |j| (j, (b.min(j as f32 + 1.0) - a.max(j as f32)).max(0.0) / (b - a)))
    };
    let columns: Vec<Vec<_>> = (0..w).map(|x| parts(x, old_w, w).collect()).collect();
    let mut row = vec![[0f32; 4]; w];
    let mut sums = vec![[0f32; 4]; w];
    let mut done = usize::MAX;
    for (y, to) in new.data_mut().chunks_exact_mut(w * 4).enumerate() {
        sums.fill([0.0; 4]);
        for (j, part) in parts(y, old_h, h) {
            // Two new rows can share an old one.
            if done != j {
                let line = &from.data()[j * old_w * 4..][..old_w * 4];
                for (to, column) in row.iter_mut().zip(&columns) {
                    *to = [0.0; 4];
                    for &(i, k) in column {
                        for (t, c) in to.iter_mut().zip(&line[i * 4..]) {
                            *t += f32::from(*c) * k;
                        }
                    }
                }
                done = j;
            }
            for (s, r) in sums.iter_mut().zip(&row) {
                for (s, r) in s.iter_mut().zip(r) {
                    *s += r * part;
                }
            }
        }
        for (to, s) in to.iter_mut().zip(sums.iter().flatten()) {
            *to = (s + 0.5) as u8;
        }
    }
    Some(new)
}

/// A picture that lies over the screen, for a dialog.
struct Layer {
    /// While it is drawn on, what is below it is kept here.
    pixels: Pixmap,
    r: Rect,
    radius: f32,
    room: Rect,
    shade: f32,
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
    layers: Vec<Layer>,
}

impl Painter {
    pub(crate) fn new(theme: &Theme) -> Self {
        Self {
            pixels: Pixmap::new(1, 1).expect("one pixel"),
            scale: 1.0,
            text: Text::new(theme),
            on: false,
            clip: [0; 4],
            layers: Vec::new(),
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

    /// Pixels in a point. Something that has to end on whole pixels can use
    /// it.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Draws on something new until `end_layer`, to lay over the rest later.
    pub(crate) fn begin_layer(&mut self) -> usize {
        if self.on
            && let Some(new) = Pixmap::new(self.pixels.width(), self.pixels.height())
        {
            let pixels = std::mem::replace(&mut self.pixels, new);
            let none = Rect::default();
            self.layers.push(Layer { pixels, r: none, radius: 0.0, room: none, shade: 0.0 });
        }
        self.layers.len()
    }

    /// Only `r` of the layer counts, and `room` below it gets darker.
    pub(crate) fn end_layer(&mut self, layer: usize, r: Rect, radius: f32, room: Rect, shade: f32) {
        if self.on
            && let Some(l) = layer.checked_sub(1).and_then(|i| self.layers.get_mut(i))
        {
            std::mem::swap(&mut l.pixels, &mut self.pixels);
            (l.r, l.radius, l.room, l.shade) = (r, radius, room, shade);
        }
    }

    pub(crate) fn flatten(&mut self) {
        for l in std::mem::take(&mut self.layers) {
            self.shade(l.room, Color::hex(0), l.shade);
            let from = l.pixels.pixels();
            let w = l.pixels.width() as i32;
            if l.radius <= 0.0 {
                let e = self.edges(l.r);
                self.each(e, |p, x, y| *p = from[((e[1] + y) * w + e[0] + x) as usize]);
                continue;
            }
            let shape = self.outline(l.r, l.radius).finish().and_then(|p| Coverage::new(&p));
            let Some(c) = shape else { continue };
            let h = c.data.len() as i32 / c.w;
            self.each([c.x, c.y, c.x + c.w, c.y + h], |p, x, y| {
                let new = from[((c.y + y) * w + c.x + x) as usize];
                let color = Color([new.red(), new.green(), new.blue()]);
                *p = mix(*p, color, u32::from(c.data[(y * c.w + x) as usize]));
            });
        }
    }

    /// Fills a box.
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
        let p = self.outline(r.inset(half), radius - half);
        self.path(p, width, color);
    }

    fn outline(&self, r: Rect, radius: f32) -> PathBuilder {
        let s = self.scale;
        let [x, y, w, h] = [r.x, r.y, r.w, r.h].map(|v| v * s);
        let c = (radius * s).min(w / 2.0).min(h / 2.0).max(0.0);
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
        p
    }

    /// A line through `points`.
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

    /// A picture that fills `r`.
    pub fn image(&mut self, image: &Image, r: Rect) {
        let e = self.edges(r);
        if let Some(sizes) = &image.sizes {
            // The same size at every place, also when points are not whole
            // pixels. Else scrolling would make it again and again.
            let [w, h] = [r.w, r.h].map(|v| (v * self.scale).round().max(1.0));
            let place = [e[0], e[1], e[0] + w as i32, e[1] + h as i32];
            let [l, t, right, b] = self.clip;
            let seen = place[0] < right && place[2] > l && place[1] < b && place[3] > t;
            if self.on && seen {
                self.photo(image, sizes, place);
            }
            return;
        }
        let (w, h) = (e[2] - e[0], e[3] - e[1]);
        let from = image.pixels.as_ref();
        self.each(e, |p, x, y| {
            let x = x as u32 * from.width() / w as u32;
            let y = y as u32 * from.height() / h as u32;
            if let Some(new) = from.pixel(x, y).filter(|c| c.alpha() > 127) {
                let c = new.demultiply();
                *p = solid(Color([c.red(), c.green(), c.blue()]));
            }
        });
    }

    fn photo(&mut self, image: &Image, sizes: &RefCell<Vec<Pixmap>>, place: [i32; 4]) {
        let (w, h) = ((place[2] - place[0]) as u32, (place[3] - place[1]) as u32);
        let mut sizes = sizes.borrow_mut();
        let made = match sizes.iter().position(|p| (p.width(), p.height()) == (w, h)) {
            Some(i) => i,
            None => {
                let Some(new) = shrink(&image.pixels, w, h) else { return };
                if sizes.len() == SIZES {
                    sizes.remove(0);
                }
                sizes.push(new);
                sizes.len() - 1
            }
        };
        let from = sizes[made].pixels();
        self.each(place, |p, x, y| {
            let new = from[(y as u32 * w + x as u32) as usize];
            let rest = 255 - u32::from(new.alpha());
            let part = |new: u8, old: u8| new.saturating_add(((u32::from(old) * rest + 127) / 255) as u8);
            let (r, g, b) =
                (part(new.red(), p.red()), part(new.green(), p.green()), part(new.blue(), p.blue()));
            *p = PremultipliedColorU8::from_rgba(r, g, b, 255).expect("solid colour");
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

    pub(crate) fn text_height(&mut self, text: &str, w: f32, style: Style) -> f32 {
        self.text.layout(text, &style, self.scale, Some(w.max(1.0))).height() / self.scale
    }

    /// How wide the text is in one line.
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
        self.layout(&l, text, x, (r.y + r.h / 2.0) * s - l.height() / 2.0, style.color);
    }

    /// Text over several lines. Gives its height, also while nothing is drawn.
    pub fn paragraph(&mut self, text: &str, x: f32, y: f32, w: f32, style: Style) -> f32 {
        let l = self.text.layout(text, &style, self.scale, Some(w.max(1.0)));
        self.layout(&l, text, x * self.scale, y * self.scale, style.color);
        l.height() / self.scale
    }

    /// `x` and `y` are in pixels.
    pub(crate) fn layout(&mut self, layout: &Layout<()>, text: &str, x: f32, y: f32, color: Color) {
        if !self.on {
            return;
        }
        let mut all = Vec::new();
        let rows = self.clip[1] as f32..self.clip[3] as f32;
        self.text.glyphs(layout, text, x, y, rows, |c, x, y| all.push((c, x, y)));
        for (c, x, y) in all {
            self.cover(&c, x, y, color);
        }
    }
}

fn solid(color: Color) -> PremultipliedColorU8 {
    let Color([r, g, b]) = color;
    PremultipliedColorU8::from_rgba(r, g, b, 255).expect("solid colour")
}

/// `strength` goes from 0 to 255. What is below is always solid.
fn mix(old: PremultipliedColorU8, color: Color, strength: u32) -> PremultipliedColorU8 {
    let Color([r, g, b]) = color;
    let part = |new: u8, old: u8| {
        ((u32::from(new) * strength + u32::from(old) * (255 - strength) + 127) / 255) as u8
    };
    PremultipliedColorU8::from_rgba(part(r, old.red()), part(g, old.green()), part(b, old.blue()), 255)
        .expect("solid colour")
}
