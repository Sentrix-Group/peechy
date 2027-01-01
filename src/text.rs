//! Shaping with parley, and glyph pictures made from the font outlines.

use crate::Theme;
use crate::field::{Line, lines_of};
use parley::{
    Affinity, BoundingBox, Cursor, FontContext, FontFamily, FontFamilyName, FontVariation, FontWeight,
    GenericFamily, Layout, LayoutContext, LineHeight, OverflowWrap, Selection, StyleProperty, TextWrapMode,
    setting::Tag,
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

/// Every link in a text, with a box for each of its lines.
pub(crate) type Links = Rc<[(Range<usize>, Vec<BoundingBox>)]>;

/// Something that was found in a layout.
type Kept<T> = HashMap<*const Layout<()>, (Rc<Layout<()>>, T)>;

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
    /// The links in a layout, by where it is in memory. It stays there, because
    /// this keeps it too.
    links: Kept<Links>,
    /// The same for its letters, when a screen reader needs them.
    lines: Kept<Rc<Vec<Line>>>,
    glyphs: HashMap<GlyphKey, Option<Rc<Glyph>>>,
    /// Fonts that have glyphs with colours.
    colours: HashMap<(u64, u32), bool>,
    hints: Hints,
}

/// So many signs without a width are drawn on top of each other.
const HEAP: u32 = 50;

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
            links: HashMap::new(),
            lines: HashMap::new(),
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
        let l = self.make(text, style, scale, w.map(|w| w * scale));
        if self.ready.len() > 1000 {
            self.ready.clear();
            self.links.clear();
            self.lines.clear();
        }
        let l = Rc::new(l);
        self.ready.insert(key, l.clone());
        l
    }

    /// The addresses in a text and their places in the layout, in pixels. Kept
    /// for the next picture.
    pub fn links(&mut self, layout: &Rc<Layout<()>>, text: &str) -> Links {
        let new = || {
            let find = |link: Range<usize>| (link.clone(), parts(layout, link));
            (layout.clone(), crate::prose::find_links(text).into_iter().map(find).collect())
        };
        self.links.entry(Rc::as_ptr(layout)).or_insert_with(new).1.clone()
    }

    /// The lines and letters in a layout. Kept for the next picture.
    pub fn lines(&mut self, layout: &Rc<Layout<()>>) -> Rc<Vec<Line>> {
        let new = || (layout.clone(), Rc::new(lines_of(layout)));
        self.lines.entry(Rc::as_ptr(layout)).or_insert_with(new).1.clone()
    }

    /// The same, not kept and with `w` in pixels.
    pub fn make(&mut self, text: &str, style: &Style, scale: f32, w: Option<f32>) -> Layout<()> {
        let l = self.build(text, style, scale, w);
        match without_heaps(text, &l) {
            Some(text) => self.build(&text, style, scale, w),
            None => l,
        }
    }

    fn build(&mut self, text: &str, style: &Style, scale: f32, w: Option<f32>) -> Layout<()> {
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
        // A long word goes on in the next line, and an address does not end
        // one right after `https://`.
        b.push_default(StyleProperty::OverflowWrap(OverflowWrap::BreakWord));
        if w.is_some() {
            for link in crate::prose::find_links(text) {
                let scheme = text[link.clone()].find("//").map_or(0, |i| i + 2);
                b.push(StyleProperty::TextWrapMode(TextWrapMode::NoWrap), link.start..link.start + scheme);
            }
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
        l.break_all_lines(w);
        l
    }

    /// Calls `put` with every glyph and the pixel it belongs at. What is
    /// outside of `rows` and `columns` is left out.
    pub fn glyphs(
        &mut self,
        layout: &Layout<()>,
        text: &str,
        (x, y): (f32, f32),
        (rows, columns): (Range<f32>, Range<f32>),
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
                // Accents on accents, thousands of them, are not for reading.
                let mut heap = 0;
                for g in glyphs.positioned_glyphs() {
                    heap = if g.advance == 0.0 { heap + 1 } else { 0 };
                    if heap > HEAP {
                        continue;
                    }
                    // A letter can be wider than its place.
                    let room = g.advance.abs() + 2.0 * size;
                    if x + g.x + room < columns.start || x + g.x - room > columns.end {
                        continue;
                    }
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

/// The places of a part of a text, one for each line.
pub(crate) fn parts(layout: &Layout<()>, part: Range<usize>) -> Vec<BoundingBox> {
    if part.is_empty() {
        return Vec::new();
    }
    let end = |i, side| Cursor::from_byte_index(layout, i, side);
    let all = Selection::new(end(part.start, Affinity::Downstream), end(part.end, Affinity::Upstream));
    all.geometry(layout).into_iter().map(|b| b.0).collect()
}

/// Looks for so many groups of emoji in a text. parley cannot have more than
/// 65535 changes of style, and gets slow long before that.
const EMOJI: usize = 1000;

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
        if all.len() > EMOJI {
            break;
        }
    }
    all
}

/// A letter with so many bytes of accents is not for reading.
const ACCENTS: usize = 200;

/// The text without the accents that are too many, when there are. parley gets
/// very slow with thousands on one letter. Signs that nobody sees take their
/// place, as long as they were, so every letter stays at its index.
fn without_heaps(text: &str, layout: &Layout<()>) -> Option<String> {
    if text.len() <= ACCENTS || text.is_ascii() {
        return None;
    }
    let letters = layout.lines().flat_map(|l| l.runs()).flat_map(|r| r.clusters()).map(|c| c.text_range());
    let mut heaps: Vec<Range<usize>> = letters.filter(|r| r.len() > ACCENTS).collect();
    heaps.sort_by_key(|r| r.start);
    let (mut new, mut done) = (String::new(), 0);
    for heap in heaps {
        for (i, c) in text[heap.clone()].char_indices().filter(|(i, _)| *i >= ACCENTS) {
            let same = match c.len_utf8() {
                2 => '\u{ad}',
                3 => '\u{2060}',
                4 => '\u{1bca0}',
                _ => c,
            };
            new.push_str(&text[done..heap.start + i]);
            new.push(same);
            done = heap.start + i + c.len_utf8();
        }
    }
    (done > 0).then(|| new + &text[done..])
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
