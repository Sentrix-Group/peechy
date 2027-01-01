use crate::text::{Coverage, Glyph, Text};
use crate::{Align, Color, Icon, Rect, Style, Theme};
use parley::Layout;
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use tiny_skia::{ColorU8, PathBuilder, Pixmap, PremultipliedColorU8, Stroke};

/// A picture. The app reads and decodes the file.
pub struct Image {
    pixels: Pixmap,
    /// Sizes it was drawn in lately. None for a picture with hard pixels.
    sizes: Option<RefCell<Vec<Pixmap>>>,
}

/// The largest icon of a window. Windows says so, and X11 can refuse more.
const ICON: u32 = 256;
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

    /// Four bytes for each pixel: red, green, blue and alpha. To save or send
    /// a picture that came from [`Ui::paste_image`](crate::Ui::paste_image).
    pub fn to_rgba(&self) -> Vec<u8> {
        let bytes = |p: &PremultipliedColorU8| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        };
        self.pixels.pixels().iter().flat_map(bytes).collect()
    }

    /// For the task bar: a square, with its width and four bytes for each
    /// pixel. A small drawing gets larger with hard pixels, because a system
    /// would make it soft.
    pub(crate) fn square(&self) -> Option<(u32, Vec<u8>)> {
        let (w, h) = self.size();
        let most = w.max(h);
        let small = (most > ICON).then(|| {
            let size = |v: u32| (v * ICON / most).max(1);
            shrink(&self.pixels, size(w), size(h))
        });
        let from = small.flatten();
        let from = from.as_ref().unwrap_or(&self.pixels);
        let k = if self.is_photo() { 1 } else { (64 / most).max(1) };
        let (w, h) = (from.width() * k, from.height() * k);
        let n = w.max(h);
        let (left, top) = ((n - w) / 2, (n - h) / 2);
        let pixel = |i: u32| {
            let (x, y) = ((i % n).checked_sub(left)?, (i / n).checked_sub(top)?);
            let c = from.pixel(x / k, y / k)?.demultiply();
            Some([c.red(), c.green(), c.blue(), c.alpha()])
        };
        Some((n, (0..n * n).flat_map(|i| pixel(i).unwrap_or_default()).collect()))
    }

    /// Not a small drawing with hard pixels.
    pub(crate) fn is_photo(&self) -> bool {
        self.sizes.is_some()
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
pub(crate) fn shrink(from: &Pixmap, w: u32, h: u32) -> Option<Pixmap> {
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
    look: Over,
}

/// How a layer goes over the rest.
#[derive(Clone, Copy, Default)]
pub(crate) struct Over {
    /// Only this part of it counts.
    pub r: Rect,
    pub radius: f32,
    /// This gets darker.
    pub room: Rect,
    pub shade: f32,
    /// The size of the soft shadow below it, from 0 to 1. Something small
    /// floats less high.
    pub shadow: f32,
    /// From 0 to 1. While it comes in, it also moves up a little.
    pub open: f32,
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
    /// How much of each pixel a round corner covers, by its radius and its
    /// width in pixels.
    corners: HashMap<(u32, u32), Rc<[u8]>>,
    /// By size and width of the line, in pixels.
    icons: HashMap<(Icon, i32, i32), Option<Rc<Coverage>>>,
    /// Icons without round ends.
    pub(crate) hard: bool,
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
            corners: HashMap::new(),
            icons: HashMap::new(),
            hard: theme.pixel,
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
            self.layers.push(Layer { pixels, look: Over::default() });
        }
        self.layers.len()
    }

    pub(crate) fn end_layer(&mut self, layer: usize, look: Over) {
        if self.on
            && let Some(l) = layer.checked_sub(1).and_then(|i| self.layers.get_mut(i))
        {
            std::mem::swap(&mut l.pixels, &mut self.pixels);
            l.look = look;
        }
    }

    pub(crate) fn flatten(&mut self) {
        for l in std::mem::take(&mut self.layers) {
            let Over { r, radius, room, shade, shadow, open } = l.look;
            self.shade(room, Color::hex(0), shade * open);
            let down = ((1.0 - open) * 8.0 * self.scale).round();
            if shadow > 0.0 {
                self.shadow(Rect { y: r.y + down / self.scale, ..r }, shadow, open);
            }
            let from = l.pixels.pixels();
            let w = l.pixels.width() as i32;
            let [left, top, right, bottom] = self.edges(r);
            let (down, strength) = (down as i32, (open * 255.0).round() as u32);
            self.rounded([left, top + down, right, bottom + down], radius, None, |p, x, y, part| {
                let Some(new) = from.get(((top + y) * w + left + x) as usize) else { return };
                let color = Color([new.red(), new.green(), new.blue()]);
                *p = mix(*p, color, part * strength / 255);
            });
        }
    }

    /// The soft shadow of something that floats: a wide one from above and a
    /// close one that shows the edge.
    pub(crate) fn shadow(&mut self, r: Rect, far: f32, strength: f32) {
        // The small one starts further inside, or its corners would show
        // beside round ones.
        for (size, down, inside, dark) in [(28.0 * far, 9.0 * far, 0.0, 0.20), (7.0, 3.0, 3.0, 0.18)] {
            let e = self.edges(Rect { y: r.y + down, ..r }.inset(inside));
            let blur = (size * self.scale).round().max(1.0);
            // A blurred box is the same curve from every edge.
            let curve = |from: i32, to: i32| -> Vec<f32> {
                let side = |d: f32| {
                    let v = (d / blur).clamp(-1.0, 1.0);
                    0.5 + v * (0.9375 - v * v * (0.625 - 0.1875 * v * v))
                };
                let (from, to) = (from as f32, to as f32);
                let all = (from - blur) as i32..(to + blur) as i32;
                all.map(|i| i as f32 + 0.5).map(|i| side(i - from).min(side(to - i))).collect()
            };
            let (xs, ys) = (curve(e[0], e[2]), curve(e[1], e[3]));
            let b = blur as i32;
            let dark = dark * strength * 255.0;
            self.each([e[0] - b, e[1] - b, e[2] + b, e[3] + b], |p, x, y| {
                let s = dark * xs[x as usize] * ys[y as usize];
                *p = mix(*p, Color([0; 3]), s as u32);
            });
        }
    }

    /// Fills a box.
    pub fn fill(&mut self, r: Rect, color: Color) {
        self.fill_pixels(self.edges(r), color);
    }

    fn fill_pixels(&mut self, [l, t, r, b]: [i32; 4], color: Color) {
        let [cl, ct, cr, cb] = self.clip;
        let (l, r) = (l.max(cl), r.min(cr));
        if !self.on || l >= r {
            return;
        }
        let (w, new) = (self.pixels.width() as usize, solid(color));
        let pixels = self.pixels.pixels_mut();
        for y in t.max(ct)..b.min(cb) {
            pixels[y as usize * w..][l as usize..r as usize].fill(new);
        }
    }

    /// A border inside `r`, at least one pixel wide.
    pub fn frame(&mut self, r: Rect, width: f32, color: Color) {
        let [l, t, right, b] = self.edges(r);
        let n = self.thick(width);
        for side in [
            [l, t, right, t + n],
            [l, b - n, right, b],
            [l, t + n, l + n, b - n],
            [right - n, t + n, right, b - n],
        ] {
            self.fill_pixels(side, color);
        }
    }

    /// A border has whole pixels, and at least one.
    fn thick(&self, width: f32) -> i32 {
        ((width * self.scale + 0.01).floor() as i32).max(1)
    }

    /// The width of a fine line, in points. On a sharp screen it is finer
    /// than a point.
    pub(crate) fn hair(&self) -> f32 {
        self.thick(0.7) as f32 / self.scale
    }

    /// A box with round corners. With `width` only its border.
    pub fn round(&mut self, r: Rect, radius: f32, width: Option<f32>, color: Color) {
        if radius <= 0.0 {
            return match width {
                Some(w) => self.frame(r, w, color),
                None => self.fill(r, color),
            };
        }
        let e = self.edges(r);
        let [l, t, right, b] = e;
        let n = (radius * self.scale).ceil() as i32;
        if width.is_none() && b - t > 2 * n && right - l > 2 * n {
            // Only the four corners have to be mixed.
            self.fill_pixels([l, t + n, right, b - n], color);
            self.fill_pixels([l + n, t, right - n, t + n], color);
            self.fill_pixels([l + n, b - n, right - n, b], color);
            let all = self.clip;
            for (x, y) in [(l, t), (right - n, t), (l, b - n), (right - n, b - n)] {
                self.clip = [all[0].max(x), all[1].max(y), all[2].min(x + n), all[3].min(y + n)];
                self.rounded(e, radius, None, |p, _, _, part| *p = mix(*p, color, part));
            }
            self.clip = all;
            return;
        }
        self.rounded(e, radius, width.map(|w| self.thick(w)), |p, _, _, part| *p = mix(*p, color, part));
    }

    /// Calls `f` for every pixel of a box with round corners, with how much
    /// of it is covered, up to 255. With `width` only for its border. The
    /// box is on whole pixels, so its edges are sharp.
    fn rounded(
        &mut self,
        [l, t, r, b]: [i32; 4],
        radius: f32,
        width: Option<i32>,
        mut f: impl FnMut(&mut PremultipliedColorU8, i32, i32, u32),
    ) {
        let (w, h) = (r - l, b - t);
        let c = (radius * self.scale).min(w.min(h) as f32 / 2.0).max(0.0);
        if !self.on || w <= 0 || h <= 0 {
            return;
        }
        let corner = self.corner(c, width);
        let n = c.ceil() as i32;
        let line = width.unwrap_or(i32::MAX);
        let from_side = |x: i32, w: i32| x.min(w - 1 - x);
        let mut part = |p: &mut PremultipliedColorU8, x: i32, y: i32| {
            let (dx, dy) = (from_side(x, w), from_side(y, h));
            let part = match () {
                () if dx < n && dy < n => u32::from(corner[(dy * n + dx) as usize]),
                () if dx.min(dy) < line => 255,
                () => 0,
            };
            if part > 0 {
                f(p, x, y, part);
            }
        };
        let [cl, ct, cr, cb] = self.clip;
        let all = self.clip;
        match width {
            None => self.each([l, t, r, b], part),
            // Nothing in the middle, so it is not looked at.
            Some(k) => {
                let k = k.max(n);
                for y in [t..(t + k).min(b), (b - k).max(t + k)..b] {
                    self.clip = [cl, ct.max(y.start), cr, cb.min(y.end)];
                    self.each([l, t, r, b], &mut part);
                }
                for x in [l..l + k, r - k..r] {
                    self.clip = [cl.max(x.start), ct.max(t + k), cr.min(x.end), cb.min(b - k)];
                    self.each([l, t, r, b], &mut part);
                }
                self.clip = all;
            }
        }
    }

    /// The left top corner, row after row.
    fn corner(&mut self, radius: f32, width: Option<i32>) -> Rc<[u8]> {
        let key = (radius.to_bits(), width.unwrap_or(0) as u32);
        if self.corners.len() > 200 {
            self.corners.clear();
        }
        let make = || {
            let n = radius.ceil() as i32;
            // Counts 8 by 8 points in every pixel.
            let inside = |x: f32, y: f32| {
                let d = (radius - x).max(0.0).hypot((radius - y).max(0.0));
                d <= radius && width.is_none_or(|w| d > radius - w as f32 || x.min(y) < w as f32)
            };
            let part = |i: i32| {
                let (x, y) = ((i % n) as f32, (i / n) as f32);
                let hits = (0..64)
                    .filter(|k| inside(x + ((k % 8) as f32 + 0.5) / 8.0, y + ((k / 8) as f32 + 0.5) / 8.0));
                (hits.count() * 255 / 64) as u8
            };
            (0..n * n).map(part).collect()
        };
        self.corners.entry(key).or_insert_with(make).clone()
    }

    /// A line through `points`.
    pub fn line(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        let mut p = PathBuilder::new();
        for (i, (x, y)) in points.iter().map(|(x, y)| (x * self.scale, y * self.scale)).enumerate() {
            if i == 0 { p.move_to(x, y) } else { p.line_to(x, y) }
        }
        self.path(p, Some(width), color);
    }

    /// A small disc that does not have to be on whole pixels, or a square in
    /// a theme with hard edges.
    pub(crate) fn dot(&mut self, r: Rect, color: Color) {
        if self.hard {
            return self.fill(r, color);
        }
        let s = self.scale;
        let mut p = PathBuilder::new();
        p.push_circle((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s, r.w / 2.0 * s);
        self.path(p, None, color);
    }

    pub(crate) fn clear_icons(&mut self) {
        self.icons.clear();
    }

    /// An icon in the middle of `r`, as large as fits. 16 points is the size
    /// beside text.
    pub fn icon(&mut self, icon: Icon, r: Rect, color: Color) {
        if !self.on {
            return;
        }
        let side = r.w.min(r.h) * self.scale;
        let width = ((side * 0.08).round() as i32).max(1);
        let size = side.round() as i32;
        let size = size + (size - width).rem_euclid(2);
        let hard = self.hard;
        let made = self
            .icons
            .entry((icon, size, width))
            .or_insert_with(|| icon.draw(size, width, hard).map(Rc::new));
        if let Some(c) = made.clone() {
            let start = |from: f32, all: f32| ((from + all / 2.0) * self.scale - size as f32 / 2.0).round();
            self.cover(&c, start(r.x, r.w) as i32, start(r.y, r.h) as i32, color);
        }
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
        self.blend(&sizes[made], place[0], place[1]);
    }

    /// Puts pixels with alpha over what is there. `x` and `y` are in pixels.
    fn blend(&mut self, new: &Pixmap, x: i32, y: i32) {
        let (from, w) = (new.pixels(), new.width());
        self.each([x, y, x + w as i32, y + new.height() as i32], |p, x, y| {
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
        self.some_corners(r, radius, color, true);
    }

    /// Without `top` only the two at the bottom.
    pub(crate) fn some_corners(&mut self, r: Rect, radius: f32, color: Color, top: bool) {
        let [l, t, right, b] = self.edges(r);
        let c = (radius * self.scale).min((right - l).min(b - t) as f32 / 2.0);
        if c <= 0.0 {
            return;
        }
        let (corner, n) = (self.corner(c, None), c.ceil() as i32);
        let all = [(l, b - n), (right - n, b - n), (l, t), (right - n, t)];
        for &(x, y) in &all[..if top { 4 } else { 2 }] {
            self.each([x, y, x + n, y + n], |p, dx, dy| {
                let dx = if x == l { dx } else { n - 1 - dx };
                let dy = if y == t { dy } else { n - 1 - dy };
                *p = mix(*p, color, 255 - u32::from(corner[(dy * n + dx) as usize]));
            });
        }
    }

    /// Mixes a box with round corners with a colour, from 0 to 1.
    pub(crate) fn wash(&mut self, r: Rect, radius: f32, color: Color, strength: f32) {
        let strength = (strength * 255.0) as u32;
        let e = self.edges(r);
        self.rounded(e, radius, None, |p, _, _, part| *p = mix(*p, color, part * strength / 255));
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
        let y = (r.y + r.h / 2.0) * s - self.text.middle(&l);
        self.layout(&l, text, x, y, style.color);
    }

    /// Text over several lines. Gives its height, also while nothing is drawn.
    pub fn paragraph(&mut self, text: &str, x: f32, y: f32, w: f32, style: Style) -> f32 {
        let l = self.text.layout(text, &style, self.scale, Some(w.max(1.0)));
        self.layout(&l, text, x * self.scale, y * self.scale, style.color);
        l.height() / self.scale
    }

    /// `x` and `y` are in pixels.
    pub(crate) fn layout(&mut self, layout: &Layout<()>, text: &str, x: f32, y: f32, color: Color) {
        self.marked(layout, text, x, y, color, &[]);
    }

    /// The same, with other colours in some places.
    pub(crate) fn marked(
        &mut self,
        layout: &Layout<()>,
        text: &str,
        x: f32,
        y: f32,
        color: Color,
        marks: &[(Rect, Color)],
    ) {
        if !self.on {
            return;
        }
        let mut all = Vec::new();
        let rows = self.clip[1] as f32..self.clip[3] as f32;
        let columns = self.clip[0] as f32..self.clip[2] as f32;
        self.text.glyphs(layout, text, (x, y), (rows, columns), color, |c, x, y| all.push((c, x, y)));
        for (c, x, y) in all {
            match &*c {
                Glyph::Ink(c) => {
                    let (gx, gy) = ((x + 1) as f32 / self.scale, y as f32 / self.scale);
                    let mark = marks.iter().find(|m| m.0.contains((gx, gy)));
                    self.cover(c, x, y, mark.map_or(color, |m| m.1));
                }
                Glyph::Picture(p) => self.blend(&p.pixels, x + p.x, y + p.y),
            }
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
