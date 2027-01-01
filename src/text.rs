//! Shaping with parley, and glyph pictures made from the font outlines.

use crate::Theme;
use parley::{
    FontContext, FontFamily, FontFamilyName, FontVariation, FontWeight, GenericFamily, Layout, LayoutContext,
    LineHeight, StyleProperty, setting::Tag,
};
use skrifa::{
    GlyphId, MetadataProvider,
    instance::{LocationRef, NormalizedCoord, Size},
    outline::{DrawSettings, HintingInstance, OutlinePen, SmoothMode, Target},
};
use std::{collections::HashMap, ops::Range, rc::Rc};
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Pixmap, Transform};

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
    /// Every digit is equally wide, so a number that changes stands still.
    pub tabular: bool,
}

impl Style {
    /// Normal weight, at the left.
    pub fn new(size: f32, color: crate::Color) -> Self {
        Self { size, weight: 400.0, color, align: Align::Left, tabular: false }
    }

    /// 400 is normal, 700 bold, 800 extra bold.
    pub fn weight(self, weight: f32) -> Self {
        Self { weight, ..self }
    }

    /// Left, in the middle or right.
    pub fn align(self, align: Align) -> Self {
        Self { align, ..self }
    }

    /// With digits that are all equally wide, for a number that changes.
    pub fn tabular(self) -> Self {
        Self { tabular: true, ..self }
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

/// Some fonts have other shapes for small text than for titles, with more room
/// between the letters. They do not choose by themselves. The font of a Mac is
/// one, and it would show the shapes for titles everywhere.
pub(crate) fn optical(size: f32) -> [FontVariation; 1] {
    [FontVariation::new(Tag::new(b"opsz"), size)]
}

/// A glyph with colours of its own, and where it goes.
pub(crate) struct Picture {
    pub x: i32,
    pub y: i32,
    pub pixels: Pixmap,
}

pub(crate) enum Glyph {
    Ink(Coverage),
    Picture(Picture),
}

type LayoutKey = (String, u32, u32, u32, u32, bool);
/// Font, place in the font file, glyph, size, part of a pixel to the right,
/// the axes of a variable font, and the colour when the glyph may need it.
type GlyphKey = (u64, u32, u32, u32, u8, Vec<NormalizedCoord>, Option<[u8; 3]>);

/// For a font, its size and its axes: a bold letter has other hints.
type Hints = HashMap<(u64, u32, u32, Vec<NormalizedCoord>), Option<HintingInstance>>;

pub(crate) struct Text {
    pub fonts: FontContext,
    pub layouts: LayoutContext<()>,
    family: FontFamily<'static>,
    /// More room between lines than the font asks for.
    airy: bool,
    /// Height of a capital letter, for a font size of 1.
    caps: HashMap<(u64, u32), f32>,
    ready: HashMap<LayoutKey, Rc<Layout<()>>>,
    glyphs: HashMap<GlyphKey, Option<Rc<Glyph>>>,
    /// Fonts that have glyphs with colours.
    colours: HashMap<(u64, u32), bool>,
    hints: Hints,
}

/// Glyphs are placed on a quarter of a pixel.
const STEPS: f32 = 4.0;

impl Text {
    pub fn new(theme: &Theme) -> Self {
        let mut fonts = FontContext::new();
        // First the family, and then what else comes with the theme.
        let mut names: Vec<FontFamilyName> = vec![match theme.family {
            Some(name) => FontFamilyName::named(name),
            None => GenericFamily::SystemUi.into(),
        }];
        for data in theme.fonts {
            let coloured = skrifa::FontRef::new(data).is_ok_and(|f| crate::emoji::has_colours(&f));
            for (id, _) in fonts.collection.register_fonts(data.to_vec().into(), None) {
                if coloured {
                    // Before the one of the system.
                    let others: Vec<_> = fonts.collection.generic_families(GenericFamily::Emoji).collect();
                    let all = [id].into_iter().chain(others);
                    fonts.collection.set_generic_families(GenericFamily::Emoji, all);
                }
                let name = fonts.collection.family_name(id).unwrap_or_default().to_owned();
                if !names.iter().any(|n| matches!(n, FontFamilyName::Named(n) if *n == name)) {
                    names.push(FontFamilyName::Named(name.into()));
                }
            }
        }
        Self {
            fonts,
            layouts: LayoutContext::new(),
            family: FontFamily::List(names.into()),
            airy: !theme.pixel,
            caps: HashMap::new(),
            ready: HashMap::new(),
            glyphs: HashMap::new(),
            colours: HashMap::new(),
            hints: HashMap::new(),
        }
    }

    pub fn family(&self) -> FontFamily<'static> {
        self.family.clone()
    }

    /// Large text needs less room between its lines.
    pub fn line_height(&self, size: f32) -> StyleProperty<'static, ()> {
        StyleProperty::LineHeight(match self.airy {
            true => LineHeight::FontSizeRelative(if size > 16.0 { 1.3 } else { 1.45 }),
            false => LineHeight::default(),
        })
    }

    /// How far below the top of a line its middle is: half way a capital
    /// letter. Fonts have very different room above and below.
    pub fn middle(&mut self, layout: &Layout<()>) -> f32 {
        let Some(line) = layout.lines().next() else { return 0.0 };
        let cap = line.runs().next().map_or(0.0, |run| {
            let (font, size) = (run.font(), run.font_size());
            let cap = self.caps.entry((font.data.id(), font.index)).or_insert_with(|| {
                skrifa::FontRef::from_index(font.data.as_ref(), font.index)
                    .ok()
                    .and_then(|f| f.metrics(Size::new(1.0), LocationRef::default()).cap_height)
                    .filter(|h| (0.4..1.0).contains(h))
                    .unwrap_or(0.7)
            });
            *cap * size
        });
        line.metrics().baseline - cap / 2.0
    }

    /// The text in pixels. Kept for the next picture.
    pub fn layout(&mut self, text: &str, style: &Style, scale: f32, w: Option<f32>) -> Rc<Layout<()>> {
        let key = (
            text.to_owned(),
            style.size.to_bits(),
            style.weight.to_bits(),
            scale.to_bits(),
            w.unwrap_or(-1.0).to_bits(),
            style.tabular,
        );
        if let Some(l) = self.ready.get(&key) {
            return l.clone();
        }
        let (family, height) = (self.family(), self.line_height(style.size));
        let mut b = self.layouts.ranged_builder(&mut self.fonts, text, scale, true);
        b.push_default(family);
        b.push_default(StyleProperty::FontSize(style.size));
        b.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        b.push_default(height);
        b.push_default(StyleProperty::FontVariations((&optical(style.size)).into()));
        if style.tabular {
            b.push_default(parley::FontFeatures::from("\"tnum\""));
        }
        // Many fonts have a heart or a sun too, without colours.
        for part in emoji(text) {
            let mut names = vec![FontFamilyName::from(GenericFamily::Emoji)];
            if let FontFamily::List(all) = &self.family {
                names.extend(all.iter().cloned());
            }
            b.push(FontFamily::List(names.into()), part);
        }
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
        (x, y): (f32, f32),
        rows: Range<f32>,
        color: crate::Color,
        mut put: impl FnMut(Rc<Glyph>, i32, i32),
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
                let (font, size) = (run.font(), run.font_size());
                let file = (font.data.id(), font.index);
                let colours = *self.colours.entry(file).or_insert_with(|| {
                    skrifa::FontRef::from_index(font.data.as_ref(), font.index)
                        .is_ok_and(|f| crate::emoji::has_colours(&f))
                });
                let ink = colours.then_some(color);
                for g in glyphs.positioned_glyphs() {
                    if g.id == 0 && tabs.iter().any(|t| (t - g.x).abs() < 0.5) {
                        continue;
                    }
                    let left = ((x + g.x) * STEPS).round();
                    let part = left.rem_euclid(STEPS);
                    let ink_key = ink.map(|c| c.0);
                    let key = (file.0, file.1, g.id, size.to_bits(), part as u8, coords.clone(), ink_key);
                    let hints = &mut self.hints;
                    let made = self.glyphs.entry(key).or_insert_with(|| {
                        glyph(hints, font, g.id, size, &coords, part / STEPS, ink).map(Rc::new)
                    });
                    if let Some(c) = made {
                        put(c.clone(), (left / STEPS).floor() as i32, (y + g.y).round() as i32);
                    }
                }
            }
        }
    }
}

/// Where a text has emoji that want to be in colour.
fn emoji(text: &str) -> Vec<Range<usize>> {
    let mut all: Vec<Range<usize>> = Vec::new();
    if text.is_ascii() {
        return all;
    }
    let (mut joined, mut letters) = (false, text.char_indices().peekable());
    while let Some((start, c)) = letters.next() {
        let end = start + c.len_utf8();
        // This one asks for colours, also for what is usually a letter.
        let asks = letters.peek().is_some_and(|n| n.1 == '\u{fe0f}');
        let goes_on = joined || matches!(c, '\u{fe0f}' | '\u{200d}' | '\u{20e3}');
        match all.last_mut().filter(|l| l.end == start) {
            Some(last) if goes_on || asks || is_emoji(c) => last.end = end,
            _ if asks || is_emoji(c) => all.push(start..end),
            _ => {}
        }
        joined = c == '\u{200d}';
    }
    all
}

fn is_emoji(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}' | '\u{1f300}'..='\u{1f64f}' | '\u{1f680}'..='\u{1f6ff}'
        | '\u{1f7e0}'..='\u{1f7eb}' | '\u{1f90c}'..='\u{1f9ff}' | '\u{1fa70}'..='\u{1faff}')
}

fn glyph(
    hints: &mut Hints,
    font: &parley::FontData,
    id: u32,
    size: f32,
    coords: &[NormalizedCoord],
    part: f32,
    ink: Option<crate::Color>,
) -> Option<Glyph> {
    let file = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    if let Some(ink) = ink
        && let Some(p) = crate::emoji::draw(&file, GlyphId::new(id), size, LocationRef::new(coords), ink)
    {
        return Some(Glyph::Picture(p));
    }
    let outlines = file.outline_glyphs();
    let mut pen = Pen(PathBuilder::new(), part);
    if let Some(outline) = outlines.get(GlyphId::new(id)) {
        let at = LocationRef::new(coords);
        let hint =
            hints.entry((font.data.id(), font.index, size.to_bits(), coords.to_vec())).or_insert_with(|| {
                // Sharp from top to bottom, without changing the width of letters.
                let target = Target::Smooth {
                    mode: SmoothMode::Light,
                    symmetric_rendering: true,
                    preserve_linear_metrics: true,
                };
                HintingInstance::new(&outlines, Size::new(size), at, target).ok()
            });
        let hinted =
            hint.as_ref().is_some_and(|h| outline.draw(DrawSettings::hinted(h, false), &mut pen).is_ok());
        if !hinted {
            pen.0 = PathBuilder::new();
            outline.draw(DrawSettings::unhinted(Size::new(size), at), &mut pen).ok()?;
        }
    } else {
        // Nothing we can draw. Show a box, so it is not lost.
        let r = tiny_skia::Rect::from_xywh(size * 0.1, -size * 0.75, size * 0.8, size * 0.8)?;
        let stroke = tiny_skia::Stroke { width: (size / 14.0).max(1.0), ..Default::default() };
        return Coverage::new(&PathBuilder::from_rect(r).stroke(&stroke, 1.0)?).map(Glyph::Ink);
    }
    Coverage::new(&pen.0.finish()?).map(Glyph::Ink)
}

pub(crate) struct Pen(pub PathBuilder, pub f32);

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
