/// A solid colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub(crate) [u8; 3]);

const WHITE: Color = Color([255; 3]);
/// Dark enough for text on any light colour, and not hard black.
const INK: Color = Color([0x1b, 0x12, 0x15]);

impl Color {
    /// From a number such as `0xd4b483`: red, green and blue.
    pub const fn hex(rgb: u32) -> Self {
        let [_, r, g, b] = rgb.to_be_bytes();
        Self([r, g, b])
    }

    /// This colour with a part of `other` in it, from 0 to 1.
    pub(crate) fn with(self, other: Self, part: f32) -> Self {
        let mix = |i: usize| f32::from(self.0[i]) * (1.0 - part) + f32::from(other.0[i]) * part;
        Self([0, 1, 2].map(|i| mix(i).round() as u8))
    }

    /// How much light it gives, from 0 to 1.
    pub(crate) fn light(self) -> f32 {
        let [r, g, b] = self.linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// Contrast as WCAG counts it, from 1 to 21. Text needs 4.5, and borders
    /// and signs need 3.
    pub(crate) fn contrast(self, other: Self) -> f32 {
        let (a, b) = (self.light(), other.light());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn linear(self) -> [f32; 3] {
        self.0.map(|v| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        })
    }

    /// Lightness, strength and hue in OKLCH. Equal steps in it look equal,
    /// also between a yellow and a blue.
    fn lch(self) -> [f32; 3] {
        let [r, g, b] = self.linear();
        let l = (0.41222146 * r + 0.53633255 * g + 0.051445995 * b).cbrt();
        let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
        let s = (0.08830246 * r + 0.28171885 * g + 0.6299787 * b).cbrt();
        let light = 0.21045426 * l + 0.7936178 * m - 0.004072047 * s;
        let a = 1.9779985 * l - 2.4285922 * m + 0.4505937 * s;
        let b = 0.025904037 * l + 0.78277177 * m - 0.80867577 * s;
        [light, a.hypot(b), b.atan2(a)]
    }

    /// The nearest colour a screen can show. The hue stays.
    fn from_lch([light, strength, hue]: [f32; 3]) -> Self {
        let light = light.clamp(0.0, 1.0);
        let make = |c: f32| {
            let (a, b) = (c * hue.cos(), c * hue.sin());
            let l = (light + 0.39633778 * a + 0.21580376 * b).powi(3);
            let m = (light - 0.105561346 * a - 0.06385417 * b).powi(3);
            let s = (light - 0.08948418 * a - 1.2914855 * b).powi(3);
            [
                4.0767417 * l - 3.3077116 * m + 0.23096994 * s,
                -1.268438 * l + 2.6097574 * m - 0.34131938 * s,
                -0.0041960863 * l - 0.7034186 * m + 1.7076147 * s,
            ]
        };
        let fits = |c: &[f32; 3]| c.iter().all(|v| (-0.0005..=1.0005).contains(v));
        let steps = (0..=20).map(|i| make(strength * (1.0 - i as f32 / 20.0)));
        let rgb = steps.into_iter().find(fits).unwrap_or(make(0.0));
        Self(rgb.map(|v| {
            let v = v.clamp(0.0, 1.0);
            let v = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
            (v * 255.0).round() as u8
        }))
    }

    fn lighter(self, by: f32) -> Self {
        let [l, c, h] = self.lch();
        Self::from_lch([l + by, c, h])
    }
}

/// All of the style. Widgets take every colour and size from here. Start with
/// one that is ready and change what you like:
///
/// ```
/// use peechy::{Color, Theme};
/// let mut theme = Theme::light().accent(Color::hex(0x2e7d4f));
/// theme.text_size = 15.0;
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Theme {
    /// Font family, or `None` for the font of the system.
    pub family: Option<&'static str>,
    /// Font files that come with the theme. What the family does not have,
    /// such as emoji or other letters, comes from the others in here first,
    /// and then from the fonts of the system.
    pub fonts: &'static [&'static [u8]],
    /// Size of a title, in points.
    pub title_size: f32,
    /// Size of normal text and headings.
    pub text_size: f32,
    /// Size of notes and details.
    pub small_size: f32,

    /// Behind everything, and behind the title bar.
    pub back: Color,
    /// Behind a side.
    pub panel: Color,
    /// Behind rows, lists, text fields and plain buttons.
    pub card: Color,
    /// Behind what floats: dialogs, menus and tooltips.
    pub float: Color,
    /// Names and titles.
    pub text: Color,
    /// Longer texts.
    pub soft: Color,
    /// Notes, details and hints.
    pub dim: Color,
    /// Between rows and around groups. Only decoration.
    pub line: Color,
    /// Border of plain buttons and text fields.
    pub border: Color,
    /// The one colour that stands out: the main button, and what is on.
    pub accent: Color,
    /// The same under the pointer.
    pub accent_hover: Color,
    /// The same while it is pressed.
    pub accent_pressed: Color,
    /// Text and signs on the accent.
    pub on_accent: Color,
    /// A quiet relative of the accent, behind what is chosen and around the
    /// text field with the focus.
    pub tint: Color,
    /// Behind selected text.
    pub selection: Color,
    /// Around the widget with the focus, for the keyboard.
    pub focus: Color,
    /// Switch that is off, and the scroll bar.
    pub off: Color,
    /// The part of a progress bar that is still to come.
    pub empty: Color,
    /// A button that stops or removes something.
    pub danger: Color,
    /// How dark the window is behind a dialog, from 0 to 1.
    pub shade: f32,

    /// Round corners of buttons and text fields. 0 for none.
    pub radius: f32,
    /// Round corners of groups, lists, dialogs and menus.
    pub large_radius: f32,
    /// Round corners of small parts, such as a picture in a list.
    pub small_radius: f32,
    /// Height of the title bar.
    pub title_height: f32,
    /// Height of a switch or an open row.
    pub row_height: f32,
    /// Height of buttons and text fields.
    pub button_height: f32,
    /// Height of a line in a list.
    pub list_row_height: f32,
    /// Between two widgets.
    pub gap: f32,
    /// Before a title or heading.
    pub section_gap: f32,
    /// Between the edge of the window and the widgets.
    pub padding: f32,
    /// In a wider window the content stays in the middle.
    pub max_width: f32,
    /// Colours and switches glide for a moment when they change. They never
    /// do when the system asks for less motion.
    pub motion: bool,

    /// Hard edges, outlines and lines over the whole width.
    pub(crate) pixel: bool,
    /// The hard shadow of the main button, and how far it sticks out.
    pub(crate) shadow: (Color, f32),
}

impl Theme {
    /// Bright and calm, with one colour: the red side of a peach. With the
    /// font of the system.
    pub fn light() -> Self {
        Self {
            family: None,
            fonts: &[],
            title_size: 22.0,
            text_size: 14.0,
            small_size: 12.5,
            back: Color::hex(0xfcfbfb),
            panel: Color::hex(0xf5f2f2),
            card: Color::hex(0xffffff),
            float: Color::hex(0xffffff),
            text: Color::hex(0x231f21),
            soft: Color::hex(0x4b4548),
            dim: Color::hex(0x6b6468),
            line: Color::hex(0xe9e4e5),
            border: Color::hex(0x91898d),
            accent: Color::hex(0xd23f63),
            accent_hover: Color::hex(0xc03156),
            accent_pressed: Color::hex(0xa72347),
            on_accent: Color::hex(0xffffff),
            tint: Color::hex(0xffe8de),
            selection: Color::hex(0xffd0c2),
            focus: Color::hex(0xd23f63),
            off: Color::hex(0x8d8589),
            empty: Color::hex(0xece6e7),
            danger: Color::hex(0xb4281e),
            shade: 0.28,
            radius: 6.0,
            large_radius: 10.0,
            small_radius: 4.0,
            title_height: 44.0,
            row_height: 44.0,
            button_height: 32.0,
            list_row_height: 36.0,
            gap: 16.0,
            section_gap: 28.0,
            padding: 24.0,
            max_width: 760.0,
            motion: true,
            pixel: false,
            shadow: (Color::hex(0), 0.0),
        }
    }

    /// The same for the evening: dark grey and never black.
    pub fn dark() -> Self {
        Self {
            back: Color::hex(0x1b1a1c),
            panel: Color::hex(0x232124),
            card: Color::hex(0x252326),
            float: Color::hex(0x2b292d),
            text: Color::hex(0xf1edef),
            soft: Color::hex(0xcbc4c8),
            dim: Color::hex(0xa59da1),
            line: Color::hex(0x38353a),
            border: Color::hex(0x7e767b),
            accent: Color::hex(0xf0708c),
            accent_hover: Color::hex(0xff839c),
            accent_pressed: Color::hex(0xffa3b4),
            on_accent: Color::hex(0x2a0b13),
            tint: Color::hex(0x46302c),
            selection: Color::hex(0x6b3f3a),
            focus: Color::hex(0xf0708c),
            off: Color::hex(0x857d82),
            empty: Color::hex(0x3d393f),
            danger: Color::hex(0xff8e7d),
            shade: 0.42,
            ..Self::light()
        }
    }

    /// Dark, square and gold.
    pub fn pixel() -> Self {
        Self {
            family: Some("JetBrains Mono"),
            fonts: &[
                include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
                include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
                include_bytes!("../assets/fonts/JetBrainsMono-ExtraBold.ttf"),
            ],
            title_size: 20.0,
            text_size: 14.0,
            small_size: 13.0,
            back: Color::hex(0x0b0b0b),
            panel: Color::hex(0x0e0e0e),
            card: Color::hex(0x0b0b0b),
            float: Color::hex(0x0e0e0e),
            text: Color::hex(0xf5f5f5),
            soft: Color::hex(0xc9c9ce),
            dim: Color::hex(0xa6aeb8),
            line: Color::hex(0x2f2f32),
            border: Color::hex(0xf5f5f5),
            accent: Color::hex(0xd4b483),
            accent_hover: Color::hex(0xe8d6b8),
            accent_pressed: Color::hex(0xc9a56e),
            on_accent: Color::hex(0x141414),
            tint: Color::hex(0x17140f),
            selection: Color::hex(0x6b5a3e),
            focus: Color::hex(0xffffff),
            off: Color::hex(0x7d858f),
            empty: Color::hex(0x3f3f44),
            danger: Color::hex(0xf0883e),
            shade: 0.72,
            radius: 0.0,
            large_radius: 0.0,
            small_radius: 0.0,
            title_height: 48.0,
            row_height: 54.0,
            button_height: 48.0,
            list_row_height: 46.0,
            gap: 12.0,
            section_gap: 18.0,
            padding: 24.0,
            max_width: 1000.0,
            motion: false,
            pixel: true,
            shadow: (Color::hex(0x806136), 4.0),
        }
    }

    /// The same theme with another colour that stands out. What belongs to it
    /// follows. A colour that would be hard to see on this theme becomes a
    /// little darker or lighter.
    pub fn accent(mut self, color: Color) -> Self {
        let dark = self.is_dark();
        let away = if dark { 0.01 } else { -0.01 };
        // White text when it can be read. Between white and dark there are
        // a few colours where neither can, so those move too.
        let words = |c: Color| [WHITE, INK].into_iter().find(|w| w.contrast(c) >= 4.5);
        let quiet = |c: Color, light, part: f32, most: f32| {
            let [_, strength, hue] = c.lch();
            Color::from_lch([light, (strength * part).min(most), hue])
        };
        let tint = |c| if dark { quiet(c, 0.32, 0.3, 0.05) } else { quiet(c, 0.95, 0.2, 0.035) };
        let seen = |c: Color| {
            let places = [self.back, self.panel, self.card, self.float, self.empty, tint(c)];
            places.iter().all(|b| b.contrast(c) >= 3.0)
        };
        let mut c = color;
        for i in 1..100 {
            if seen(c) && words(c).is_some() {
                break;
            }
            c = color.lighter(i as f32 * away);
        }
        self.accent = c;
        self.on_accent = words(c).unwrap_or(INK);
        // Away from its text, so that this stays easy to read, unless there
        // is no room on that side.
        let light = c.lch()[0];
        let up = (self.on_accent != WHITE && light < 0.9) || light < 0.2;
        let step = if up { 0.045 } else { -0.045 };
        // Near black a step that small cannot be seen.
        let start = if up { (0.12 - light).max(0.0) } else { 0.0 };
        self.accent_hover = c.lighter(start + step);
        self.accent_pressed = c.lighter(start + 2.2 * step);

        self.tint = tint(c);
        self.selection = if dark { quiet(c, 0.41, 0.5, 0.09) } else { quiet(c, 0.89, 0.35, 0.065) };
        if !self.pixel {
            self.focus = c;
        }
        self.shadow.0 = c.with(self.back, 0.4);
        self
    }

    /// The accent for text on `back`, darker or lighter when it has to be.
    pub(crate) fn link_on(&self, back: Color) -> Color {
        let away = if back.light() < 0.18 { 0.015 } else { -0.015 };
        let all = (0..60).map(|i| if i == 0 { self.accent } else { self.accent.lighter(i as f32 * away) });
        all.into_iter().find(|c| c.contrast(back) >= 4.5).unwrap_or(self.text)
    }

    pub(crate) fn is_dark(&self) -> bool {
        self.back.light() < 0.18
    }

    /// Without reading all bytes of the fonts.
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.same_font(other) && Self { fonts: &[], ..self.clone() } == Self { fonts: &[], ..other.clone() }
    }

    pub(crate) fn same_font(&self, other: &Self) -> bool {
        self.family == other.family
            && self.fonts.as_ptr() == other.fonts.as_ptr()
            && self.pixel == other.pixel
    }
}

impl Default for Theme {
    /// [`Theme::light`].
    fn default() -> Self {
        Self::light()
    }
}
