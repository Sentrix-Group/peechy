/// 0xRRGGBB.
pub type Color = u32;

/// All of the style. Widgets take every colour and size from here.
#[derive(Clone, Debug)]
pub struct Theme {
    /// Font family, or `None` for the font of the system.
    pub family: Option<&'static str>,
    /// Font files that come with the theme.
    pub fonts: &'static [&'static [u8]],
    pub text_size: f32,
    pub small_size: f32,

    pub back: Color,
    /// Behind the title bar.
    pub panel: Color,
    pub text: Color,
    pub soft: Color,
    pub dim: Color,
    pub line: Color,
    /// Border of plain buttons and text fields.
    pub border: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub on_accent: Color,
    pub shadow: Color,
    /// Row under the pointer, or the chosen one.
    pub hover: Color,
    /// Switch that is off.
    pub off: Color,
    /// The part of a progress bar that is still to come.
    pub empty: Color,
    pub selection: Color,
    pub focus: Color,
    /// A button that stops or removes something.
    pub danger: Color,
    /// How dark the window is behind a dialog, from 0 to 1.
    pub shade: f32,

    /// Round corners. 0 for the pixel theme.
    pub radius: f32,
    /// Hard shadow of the main button.
    pub button_shadow: f32,
    pub title_height: f32,
    pub row_height: f32,
    pub button_height: f32,
    pub list_row_height: f32,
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
            back: 0x0b0b0b,
            panel: 0x0e0e0e,
            text: 0xf5f5f5,
            soft: 0xc9c9ce,
            dim: 0xa6aeb8,
            line: 0x2f2f32,
            border: 0xf5f5f5,
            accent: 0xd4b483,
            accent_hover: 0xe8d6b8,
            on_accent: 0x141414,
            shadow: 0x806136,
            hover: 0x17140f,
            off: 0x7d858f,
            empty: 0x3f3f44,
            selection: 0x6b5a3e,
            focus: 0xffffff,
            danger: 0xf0883e,
            shade: 0.72,
            radius: 0.0,
            button_shadow: 4.0,
            title_height: 48.0,
            row_height: 54.0,
            button_height: 48.0,
            list_row_height: 46.0,
            padding: 24.0,
            max_width: 1000.0,
        }
    }

    /// Light and round, with the font of the system.
    pub fn plain() -> Self {
        Self {
            family: None,
            fonts: &[],
            text_size: 14.0,
            small_size: 12.5,
            back: 0xfafafa,
            panel: 0xf0f0f2,
            text: 0x1b1b1f,
            soft: 0x3f3f46,
            dim: 0x5f6068,
            line: 0xdedee3,
            border: 0xa0a0aa,
            accent: 0x2563c9,
            accent_hover: 0x1d4fa3,
            on_accent: 0xffffff,
            shadow: 0xfafafa,
            hover: 0xe6edf9,
            off: 0x85858f,
            empty: 0xd3d3da,
            selection: 0xb7d0f5,
            focus: 0x1b1b1f,
            danger: 0xb3401b,
            shade: 0.4,
            radius: 6.0,
            button_shadow: 0.0,
            title_height: 44.0,
            row_height: 48.0,
            button_height: 36.0,
            list_row_height: 38.0,
            padding: 24.0,
            max_width: 1000.0,
        }
    }
}
