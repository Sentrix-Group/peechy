/// A solid colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub(crate) [u8; 3]);

impl Color {
    /// From a number such as `0xd4b483`: red, green and blue.
    pub const fn hex(rgb: u32) -> Self {
        let [_, r, g, b] = rgb.to_be_bytes();
        Self([r, g, b])
    }

    /// This colour with a part of `other` in it, from 0 to 1.
    fn with(self, other: Self, part: f32) -> Self {
        let mix = |i: usize| f32::from(self.0[i]) * (1.0 - part) + f32::from(other.0[i]) * part;
        Self([0, 1, 2].map(|i| mix(i).round() as u8))
    }

    /// How bright it looks, from 0 to 1.
    fn light(self) -> f32 {
        let [r, g, b] = self.0.map(|v| (f32::from(v) / 255.0).powf(2.2));
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

/// All of the style. Widgets take every colour and size from here. Start with
/// one that is ready and change what you like:
///
/// ```
/// use peechy::{Color, Theme};
/// let mut theme = Theme::light().accent(Color::hex(0x0a7d4f));
/// theme.text_size = 15.0;
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Theme {
    /// Font family, or `None` for the font of the system.
    pub family: Option<&'static str>,
    /// Font files that come with the theme.
    pub fonts: &'static [&'static [u8]],
    /// Size of normal text, in points.
    pub text_size: f32,
    /// Size of notes, details and headings.
    pub small_size: f32,

    /// Behind everything.
    pub back: Color,
    /// Behind the title bar.
    pub panel: Color,
    /// Names and titles.
    pub text: Color,
    /// Longer texts.
    pub soft: Color,
    /// Notes, details and hints.
    pub dim: Color,
    /// Between rows.
    pub line: Color,
    /// Border of plain buttons and text fields.
    pub border: Color,
    /// The one colour that stands out: the main button, and what is on or chosen.
    pub accent: Color,
    /// The same under the pointer.
    pub accent_hover: Color,
    /// Text on the main button.
    pub on_accent: Color,
    /// The hard shadow of the main button.
    pub shadow: Color,
    /// Row under the pointer, or the chosen one.
    pub hover: Color,
    /// Switch that is off.
    pub off: Color,
    /// The part of a progress bar that is still to come.
    pub empty: Color,
    /// Behind selected text, and the scroll bar.
    pub selection: Color,
    /// Around the widget with the focus, for the keyboard.
    pub focus: Color,
    /// A button that stops or removes something.
    pub danger: Color,
    /// How dark the window is behind a dialog, from 0 to 1.
    pub shade: f32,

    /// Round corners. 0 for none.
    pub radius: f32,
    /// How far the shadow of the main button sticks out.
    pub button_shadow: f32,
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
}

impl Theme {
    /// Dark, square and gold.
    pub fn pixel() -> Self {
        Self {
            family: Some("JetBrains Mono"),
            fonts: &[
                include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
                include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
                include_bytes!("../assets/fonts/JetBrainsMono-ExtraBold.ttf"),
            ],
            text_size: 14.0,
            small_size: 13.0,
            back: Color::hex(0x0b0b0b),
            panel: Color::hex(0x0e0e0e),
            text: Color::hex(0xf5f5f5),
            soft: Color::hex(0xc9c9ce),
            dim: Color::hex(0xa6aeb8),
            line: Color::hex(0x2f2f32),
            border: Color::hex(0xf5f5f5),
            accent: Color::hex(0xd4b483),
            accent_hover: Color::hex(0xe8d6b8),
            on_accent: Color::hex(0x141414),
            shadow: Color::hex(0x806136),
            hover: Color::hex(0x17140f),
            off: Color::hex(0x7d858f),
            empty: Color::hex(0x3f3f44),
            selection: Color::hex(0x6b5a3e),
            focus: Color::hex(0xffffff),
            danger: Color::hex(0xf0883e),
            shade: 0.72,
            radius: 0.0,
            button_shadow: 4.0,
            title_height: 48.0,
            row_height: 54.0,
            button_height: 48.0,
            list_row_height: 46.0,
            gap: 12.0,
            section_gap: 18.0,
            padding: 24.0,
            max_width: 1000.0,
        }
    }

    /// Light and round, with the font of the system.
    pub fn light() -> Self {
        Self {
            family: None,
            fonts: &[],
            text_size: 14.0,
            small_size: 12.5,
            back: Color::hex(0xfafafa),
            panel: Color::hex(0xf0f0f2),
            text: Color::hex(0x1b1b1f),
            soft: Color::hex(0x3f3f46),
            dim: Color::hex(0x5f6068),
            line: Color::hex(0xdedee3),
            border: Color::hex(0xa0a0aa),
            accent: Color::hex(0x2563c9),
            accent_hover: Color::hex(0x1d4fa3),
            on_accent: Color::hex(0xffffff),
            shadow: Color::hex(0xfafafa),
            hover: Color::hex(0xe6edf9),
            off: Color::hex(0x85858f),
            empty: Color::hex(0xd3d3da),
            selection: Color::hex(0xb7d0f5),
            focus: Color::hex(0x1b1b1f),
            danger: Color::hex(0xb3401b),
            shade: 0.4,
            radius: 6.0,
            button_shadow: 0.0,
            title_height: 44.0,
            row_height: 48.0,
            button_height: 36.0,
            list_row_height: 38.0,
            gap: 12.0,
            section_gap: 18.0,
            padding: 24.0,
            max_width: 1000.0,
        }
    }

    /// The same theme with another colour that stands out. What belongs to it
    /// follows.
    pub fn accent(mut self, color: Color) -> Self {
        self.accent = color;
        self.accent_hover = color.with(self.text, 0.25);
        self.on_accent = Color::hex(if color.light() > 0.18 { 0x141414 } else { 0xffffff });
        self.shadow = color.with(self.back, 0.4);
        self.hover = self.back.with(color, 0.1);
        self.selection = self.back.with(color, 0.4);
        self
    }
}

impl Default for Theme {
    /// [`Theme::light`].
    fn default() -> Self {
        Self::light()
    }
}
