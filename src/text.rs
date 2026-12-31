//! Shaping with parley, and glyph pictures made from the font outlines.

use crate::Theme;
use parley::{FontContext, FontFamily, FontWeight, GenericFamily, Layout, LayoutContext, StyleProperty};
use skrifa::{
    GlyphId, MetadataProvider,
    instance::{LocationRef, NormalizedCoord, Size},
    outline::{DrawSettings, HintingInstance, OutlinePen, SmoothMode, Target},
};
use std::{collections::HashMap, ops::Range, rc::Rc};
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Transform};

/// Where text stands in its place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    /// At the left edge.
    #[default]
    Left,
    /// In the middle.
    Center,
    /// At the right edge.
    Right,
}

/// How a piece of text looks. Start with [`Style::new`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Style {
    /// In points.
    pub size: f32,
    /// 400 is normal, 700 bold, 800 extra bold.
    pub weight: f32,
    /// Colour of the letters.
    pub color: crate::Color,
    /// Left, in the middle or right.
    pub align: Align,
}

impl Style {
    /// Normal weight, at the left.
    pub fn new(size: f32, color: crate::Color) -> Self {
        Self { size, weight: 400.0, color, align: Align::Left }
    }

    /// 400 is normal, 700 bold, 800 extra bold.
    pub fn weight(self, weight: f32) -> Self {
        Self { weight, ..self }
    }

    /// Left, in the middle or right.
    pub fn align(self, align: Align) -> Self {
        Self { align, ..self }
    }
}

/// How much of each pixel a shape covers.
pub(crate) struct Coverage {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub data: Vec<u8>,
}

impl Coverage {
    /// `path` is in pixels.
    pub fn new(path: &Path) -> Option<Self> {
        let b = path.bounds();
        let (x, y) = (b.left().floor() as i32 - 1, b.top().floor() as i32 - 1);
        let (w, h) = (b.right().ceil() as i32 + 1 - x, b.bottom().ceil() as i32 + 1 - y);
        let mut mask = Mask::new(w.try_into().ok()?, h.try_into().ok()?)?;
        let move_to_zero = Transform::from_translate(-x as f32, -y as f32);
        mask.fill_path(path, FillRule::Winding, true, move_to_zero);
        Some(Self { x, y, w, data: mask.take() })
    }
}

type LayoutKey = (String, u32, u32, u32, u32);
/// Font, place in the font file, glyph, size, part of a pixel to the right,
/// and the axes of a variable font.
type GlyphKey = (u64, u32, u32, u32, u8, Vec<NormalizedCoord>);

pub(crate) struct Text {
    pub fonts: FontContext,
    pub layouts: LayoutContext<()>,
    family: Option<&'static str>,
    ready: HashMap<LayoutKey, Rc<Layout<()>>>,
    glyphs: HashMap<GlyphKey, Option<Rc<Coverage>>>,
    hints: HashMap<(u64, u32, u32), Option<HintingInstance>>,
}

/// Glyphs are placed on a quarter of a pixel.
const STEPS: f32 = 4.0;

impl Text {
    pub fn new(theme: &Theme) -> Self {
        let mut fonts = FontContext::new();
        for data in theme.fonts {
            fonts.collection.register_fonts(data.to_vec().into(), None);
        }
        Self {
            fonts,
            layouts: LayoutContext::new(),
            family: theme.family,
            ready: HashMap::new(),
            glyphs: HashMap::new(),
            hints: HashMap::new(),
        }
    }

    pub fn family(&self) -> FontFamily<'static> {
        match self.family {
            Some(name) => FontFamily::named(name),
            None => GenericFamily::SystemUi.into(),
        }
    }

    /// The text in pixels. Kept for the next picture.
    pub fn layout(&mut self, text: &str, style: &Style, scale: f32, w: Option<f32>) -> Rc<Layout<()>> {
        let key = (
            text.to_owned(),
            style.size.to_bits(),
            style.weight.to_bits(),
            scale.to_bits(),
            w.unwrap_or(-1.0).to_bits(),
        );
        if let Some(l) = self.ready.get(&key) {
            return l.clone();
        }
        let family = self.family();
        let mut b = self.layouts.ranged_builder(&mut self.fonts, text, scale, true);
        b.push_default(family);
        b.push_default(StyleProperty::FontSize(style.size));
        b.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        let mut l = b.build(text);
        l.break_all_lines(w.map(|w| w * scale));
        if self.ready.len() > 1000 {
            self.ready.clear();
        }
        let l = Rc::new(l);
        self.ready.insert(key, l.clone());
        l
    }

    /// Calls `put` with every glyph and the pixel it belongs at. Lines
    /// outside of `rows` are left out.
    pub fn glyphs(
        &mut self,
        layout: &Layout<()>,
        text: &str,
        x: f32,
        y: f32,
        rows: Range<f32>,
        mut put: impl FnMut(Rc<Coverage>, i32, i32),
    ) {
        if self.glyphs.len() > 5000 {
            self.glyphs.clear();
        }
        for line in layout.lines() {
            // Accents can be higher than their line.
            let m = line.metrics();
            let room = m.line_height;
            if y + m.block_max_coord + room < rows.start || y + m.block_min_coord - room > rows.end {
                continue;
            }
            // Fonts have no picture of a tab, and would show a box.
            let tabs: Vec<f32> = line
                .runs()
                .filter(|r| text.get(r.text_range()).is_some_and(|t| t.contains('\t')))
                .flat_map(|r| r.clusters())
                .filter(|c| text.get(c.text_range()) == Some("\t"))
                .filter_map(|c| c.visual_offset())
                .collect();
            for item in line.items() {
                let parley::PositionedLayoutItem::GlyphRun(glyphs) = item else { continue };
                let run = glyphs.run();
                let coords: Vec<_> =
                    run.normalized_coords().iter().map(|c| NormalizedCoord::from_bits(c.to_bits())).collect();
                for g in glyphs.positioned_glyphs() {
                    if g.id == 0 && tabs.iter().any(|t| (t - g.x).abs() < 0.5) {
                        continue;
                    }
                    let left = ((x + g.x) * STEPS).round();
                    let part = left.rem_euclid(STEPS);
                    let font = run.font();
                    let size = run.font_size();
                    let key = (font.data.id(), font.index, g.id, size.to_bits(), part as u8, coords.clone());
                    let hints = &mut self.hints;
                    let made = self.glyphs.entry(key).or_insert_with(|| {
                        glyph(hints, font, g.id, size, &coords, part / STEPS).map(Rc::new)
                    });
                    if let Some(c) = made {
                        put(c.clone(), (left / STEPS).floor() as i32, (y + g.y).round() as i32);
                    }
                }
            }
        }
    }
}

fn glyph(
    hints: &mut HashMap<(u64, u32, u32), Option<HintingInstance>>,
    font: &parley::FontData,
    id: u32,
    size: f32,
    coords: &[NormalizedCoord],
    part: f32,
) -> Option<Coverage> {
    let file = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let outlines = file.outline_glyphs();
    let mut pen = Pen(PathBuilder::new(), part);
    if let Some(outline) = outlines.get(GlyphId::new(id)) {
        let at = LocationRef::new(coords);
        let hint = hints.entry((font.data.id(), font.index, size.to_bits())).or_insert_with(|| {
            // Sharp from top to bottom, without changing the width of letters.
            let target = Target::Smooth {
                mode: SmoothMode::Light,
                symmetric_rendering: true,
                preserve_linear_metrics: true,
            };
            HintingInstance::new(&outlines, Size::new(size), at, target).ok()
        });
        let hinted = hint
            .as_ref()
            .filter(|_| coords.is_empty())
            .is_some_and(|h| outline.draw(DrawSettings::hinted(h, false), &mut pen).is_ok());
        if !hinted {
            pen.0 = PathBuilder::new();
            outline.draw(DrawSettings::unhinted(Size::new(size), at), &mut pen).ok()?;
        }
    } else {
        // A colour picture without an outline. Show a box, so it is not lost.
        let r = tiny_skia::Rect::from_xywh(size * 0.1, -size * 0.75, size * 0.8, size * 0.8)?;
        let stroke = tiny_skia::Stroke { width: (size / 14.0).max(1.0), ..Default::default() };
        return Coverage::new(&PathBuilder::from_rect(r).stroke(&stroke, 1.0)?);
    }
    Coverage::new(&pen.0.finish()?)
}

struct Pen(PathBuilder, f32);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x + self.1, -y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x + self.1, -y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(cx + self.1, -cy, x + self.1, -y);
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.cubic_to(ax + self.1, -ay, bx + self.1, -by, x + self.1, -y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}
