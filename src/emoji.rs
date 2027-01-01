//! Glyphs with colours of their own, as emoji have. Fonts keep them as layers
//! of shapes (COLR) or as small PNG pictures (CBDT and sbix).

use crate::Color;
use crate::paint::shrink;
use crate::text::{Pen, Picture};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    bitmap::{BitmapData, BitmapFormat, BitmapStrikes, Origin},
    color::{Brush, ColorPainter, ColorStop, CompositeMode, Extend, Transform as Move},
    instance::{LocationRef, Size},
    metrics::BoundingBox,
    outline::{DrawSettings, OutlineGlyphCollection},
    raw::TableProvider,
};
use tiny_skia::{
    BlendMode, FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Point, RadialGradient, Rect, Shader, SpreadMode, SweepGradient, Transform,
};

/// The font has glyphs with colours.
pub(crate) fn has_colours(font: &FontRef) -> bool {
    font.colr().is_ok() || font.sbix().is_ok() || font.cbdt().is_ok()
}

/// None when this glyph has no colours. `ink` is the colour of the text, which
/// some of them use for a part.
pub(crate) fn draw(font: &FontRef, id: GlyphId, size: f32, at: LocationRef, ink: Color) -> Option<Picture> {
    layers(font, id, size, at, ink).or_else(|| bitmap(font, id, size))
}

fn bitmap(font: &FontRef, id: GlyphId, size: f32) -> Option<Picture> {
    // EBDT has no colours, and its fonts also have outlines.
    let found = [BitmapFormat::Sbix, BitmapFormat::Cbdt]
        .into_iter()
        .filter_map(|f| BitmapStrikes::with_format(font, f))
        .find_map(|s| s.glyph_for_size(Size::new(size), id))?;
    let from = match found.data {
        BitmapData::Png(data) => Pixmap::decode_png(data).ok()?,
        BitmapData::Bgra(data) => {
            let mut p = Pixmap::new(found.width, found.height)?;
            if p.data().len() != data.len() {
                return None;
            }
            for (to, c) in p.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(data.as_chunks::<4>().0) {
                *to = [c[2], c[1], c[0], c[3]];
            }
            p
        }
        BitmapData::Mask(_) => return None,
    };
    let k = size / found.ppem_y.max(1.0);
    let (w, h) = (from.width() as f32 * k, from.height() as f32 * k);
    let unit = size / f32::from(font.head().ok()?.units_per_em().max(1));
    let x = found.bearing_x * unit + found.inner_bearing_x * k;
    let y = -found.bearing_y * unit - found.inner_bearing_y * k;
    let top = if found.placement_origin == Origin::BottomLeft { y - h } else { y };
    let pixels = shrink(&from, w.round().max(1.0) as u32, h.round().max(1.0) as u32)?;
    Some(Picture { x: x.round() as i32, y: top.round() as i32, pixels })
}

fn layers(font: &FontRef, id: GlyphId, size: f32, at: LocationRef, ink: Color) -> Option<Picture> {
    let glyph = font.color_glyphs().get(id)?;
    let unit = size / f32::from(font.head().ok()?.units_per_em().max(1));
    // Room around the letter, because not every font says how large it is.
    let (x, y) = ((-0.3 * size).floor(), (-1.4 * size).floor());
    let pixels = Pixmap::new((2.3 * size).ceil() as u32, (2.1 * size).ceil() as u32)?;
    let palettes = font.color_palettes();
    let palette = palettes.get(0);
    let colors = palette.iter().flat_map(|p| p.colors()).map(|c| [c.red, c.green, c.blue, c.alpha]).collect();
    let mut painter = Layers {
        outlines: font.outline_glyphs(),
        at,
        colors,
        ink,
        moves: vec![Transform::from_row(unit, 0.0, 0.0, -unit, -x, -y)],
        clips: Vec::new(),
        below: Vec::new(),
        pixels,
    };
    glyph.paint(at, &mut painter).ok()?;
    Some(Picture { x: x as i32, y: y as i32, pixels: painter.pixels })
}

struct Layers<'a> {
    outlines: OutlineGlyphCollection<'a>,
    at: LocationRef<'a>,
    colors: Vec<[u8; 4]>,
    ink: Color,
    moves: Vec<Transform>,
    clips: Vec<Option<Mask>>,
    below: Vec<Pixmap>,
    pixels: Pixmap,
}

impl Layers<'_> {
    fn now(&self) -> Transform {
        self.moves.last().copied().unwrap_or_default()
    }

    fn path(&self, id: GlyphId) -> Option<Path> {
        // The pen turns y around, and here the font's own direction stays.
        let mut pen = Pen(PathBuilder::new(), 0.0);
        let settings = DrawSettings::unhinted(Size::unscaled(), self.at);
        self.outlines.get(id)?.draw(settings, &mut pen).ok()?;
        pen.0.finish()?.transform(Transform::from_scale(1.0, -1.0))
    }

    fn clip(&mut self, path: Option<Path>) {
        let (w, h) = (self.pixels.width(), self.pixels.height());
        let mask = match (path, self.clips.last().cloned().flatten()) {
            (Some(path), Some(mut mask)) => {
                mask.intersect_path(&path, FillRule::Winding, true, self.now());
                Some(mask)
            }
            (Some(path), None) => Mask::new(w, h).map(|mut mask| {
                mask.fill_path(&path, FillRule::Winding, true, self.now());
                mask
            }),
            // A shape without an inside, so nothing is left.
            (None, _) => Mask::new(w, h),
        };
        self.clips.push(mask);
    }

    fn color(&self, index: u16, alpha: f32) -> tiny_skia::Color {
        let Color([r, g, b]) = self.ink;
        let c = match index {
            0xffff => [r, g, b, 255],
            i => self.colors.get(usize::from(i)).copied().unwrap_or([r, g, b, 255]),
        };
        let mut color = tiny_skia::Color::from_rgba8(c[0], c[1], c[2], c[3]);
        color.apply_opacity(alpha.clamp(0.0, 1.0));
        color
    }

    fn shader(&self, brush: &Brush, t: Transform) -> Shader<'static> {
        let stops = |s: &[ColorStop]| -> Vec<GradientStop> {
            s.iter().map(|s| GradientStop::new(s.offset, self.color(s.palette_index, s.alpha))).collect()
        };
        let mode = |e: &Extend| match e {
            Extend::Repeat => SpreadMode::Repeat,
            Extend::Reflect => SpreadMode::Reflect,
            _ => SpreadMode::Pad,
        };
        let (made, all) = match brush {
            Brush::Solid { palette_index, alpha } => {
                return Shader::SolidColor(self.color(*palette_index, *alpha));
            }
            Brush::LinearGradient { p0, p1, color_stops, extend } => {
                let (a, b) = (Point::from_xy(p0.x, p0.y), Point::from_xy(p1.x, p1.y));
                (LinearGradient::new(a, b, stops(color_stops), mode(extend), t), color_stops)
            }
            Brush::RadialGradient { c0, r0, c1, r1, color_stops, extend } => {
                let (a, b) = (Point::from_xy(c0.x, c0.y), Point::from_xy(c1.x, c1.y));
                let (r0, r1) = (r0.max(0.0), r1.max(0.0));
                (RadialGradient::new(a, r0, b, r1, stops(color_stops), mode(extend), t), color_stops)
            }
            Brush::SweepGradient { c0, start_angle, end_angle, color_stops, extend } => {
                let c = Point::from_xy(c0.x, c0.y);
                let s = stops(color_stops);
                (SweepGradient::new(c, *start_angle, *end_angle, s, mode(extend), t), color_stops)
            }
        };
        // One without a length has the colour of its end.
        made.unwrap_or_else(|| {
            let last = all.last().copied().unwrap_or_default();
            Shader::SolidColor(self.color(last.palette_index, last.alpha))
        })
    }
}

fn matrix(t: Move) -> Transform {
    Transform::from_row(t.xx, t.yx, t.xy, t.yy, t.dx, t.dy)
}

impl ColorPainter for Layers<'_> {
    fn push_transform(&mut self, t: Move) {
        self.moves.push(self.now().pre_concat(matrix(t)));
    }

    fn pop_transform(&mut self) {
        self.moves.pop();
    }

    fn push_clip_glyph(&mut self, id: GlyphId) {
        self.clip(self.path(id));
    }

    fn push_clip_box(&mut self, b: BoundingBox) {
        self.clip(Rect::from_ltrb(b.x_min, b.y_min, b.x_max, b.y_max).map(PathBuilder::from_rect));
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let paint = Paint { shader: self.shader(&brush, self.now()), ..Default::default() };
        let all = Rect::from_xywh(0.0, 0.0, self.pixels.width() as f32, self.pixels.height() as f32);
        let mask = self.clips.last().and_then(Option::as_ref);
        if let Some(all) = all {
            self.pixels.fill_rect(all, &paint, Transform::identity(), mask);
        }
    }

    fn fill_glyph(&mut self, id: GlyphId, t: Option<Move>, brush: Brush<'_>) {
        let Some(path) = self.path(id) else { return };
        let t = t.map(matrix).unwrap_or_default();
        let paint = Paint { shader: self.shader(&brush, t), ..Default::default() };
        let mask = self.clips.last().and_then(Option::as_ref);
        self.pixels.fill_path(&path, &paint, FillRule::Winding, self.now(), mask);
    }

    fn push_layer(&mut self, _: CompositeMode) {
        if let Some(new) = Pixmap::new(self.pixels.width(), self.pixels.height()) {
            self.below.push(std::mem::replace(&mut self.pixels, new));
        }
    }

    fn pop_layer_with_mode(&mut self, mode: CompositeMode) {
        let Some(below) = self.below.pop() else { return };
        let layer = std::mem::replace(&mut self.pixels, below);
        let paint = PixmapPaint { blend_mode: blend(mode), ..Default::default() };
        let mask = self.clips.last().and_then(Option::as_ref);
        self.pixels.draw_pixmap(0, 0, layer.as_ref(), &paint, Transform::identity(), mask);
    }
}

fn blend(mode: CompositeMode) -> BlendMode {
    match mode {
        CompositeMode::Clear => BlendMode::Clear,
        CompositeMode::Src => BlendMode::Source,
        CompositeMode::Dest => BlendMode::Destination,
        CompositeMode::DestOver => BlendMode::DestinationOver,
        CompositeMode::SrcIn => BlendMode::SourceIn,
        CompositeMode::DestIn => BlendMode::DestinationIn,
        CompositeMode::SrcOut => BlendMode::SourceOut,
        CompositeMode::DestOut => BlendMode::DestinationOut,
        CompositeMode::SrcAtop => BlendMode::SourceAtop,
        CompositeMode::DestAtop => BlendMode::DestinationAtop,
        CompositeMode::Xor => BlendMode::Xor,
        CompositeMode::Plus => BlendMode::Plus,
        CompositeMode::Screen => BlendMode::Screen,
        CompositeMode::Overlay => BlendMode::Overlay,
        CompositeMode::Darken => BlendMode::Darken,
        CompositeMode::Lighten => BlendMode::Lighten,
        CompositeMode::ColorDodge => BlendMode::ColorDodge,
        CompositeMode::ColorBurn => BlendMode::ColorBurn,
        CompositeMode::HardLight => BlendMode::HardLight,
        CompositeMode::SoftLight => BlendMode::SoftLight,
        CompositeMode::Difference => BlendMode::Difference,
        CompositeMode::Exclusion => BlendMode::Exclusion,
        CompositeMode::Multiply => BlendMode::Multiply,
        CompositeMode::HslHue => BlendMode::Hue,
        CompositeMode::HslSaturation => BlendMode::Saturation,
        CompositeMode::HslColor => BlendMode::Color,
        CompositeMode::HslLuminosity => BlendMode::Luminosity,
        _ => BlendMode::SourceOver,
    }
}
