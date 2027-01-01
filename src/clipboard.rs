//! The clipboard of the system, or one in memory for tests.

#[cfg(feature = "clipboard-images")]
use crate::Image;
use std::path::PathBuf;

/// What is on a clipboard that only this window knows.
#[derive(Default)]
pub(crate) struct Memory {
    text: String,
    #[cfg(feature = "clipboard-images")]
    image: Option<(u32, u32, Vec<u8>)>,
    files: Vec<PathBuf>,
}

/// When another program holds it there is nothing useful to do, so then it is
/// empty or stays as it is.
pub(crate) enum Clipboard {
    Memory(Memory),
    System(arboard::Clipboard),
}

impl Clipboard {
    pub fn get(&mut self) -> String {
        match self {
            Self::Memory(m) => m.text.clone(),
            Self::System(c) => c.get_text().unwrap_or_default(),
        }
    }

    pub fn set(&mut self, text: &str) {
        match self {
            Self::Memory(m) => *m = Memory { text: text.to_owned(), ..Memory::default() },
            // Other programs on Windows expect their own line breaks.
            Self::System(c) if cfg!(windows) => _ = c.set_text(text.replace('\n', "\r\n")),
            Self::System(c) => _ = c.set_text(text),
        }
    }

    #[cfg(feature = "clipboard-images")]
    pub fn image(&mut self) -> Option<Image> {
        match self {
            Self::Memory(m) => m.image.as_ref().and_then(|(w, h, data)| Image::from_rgba(*w, *h, data)),
            Self::System(c) => {
                let i = c.get_image().ok()?;
                Image::from_rgba(i.width.try_into().ok()?, i.height.try_into().ok()?, &i.bytes)
            }
        }
    }

    #[cfg(feature = "clipboard-images")]
    pub fn set_image(&mut self, w: u32, h: u32, data: Vec<u8>) {
        match self {
            Self::Memory(m) => *m = Memory { image: Some((w, h, data)), ..Memory::default() },
            Self::System(c) => {
                let image = arboard::ImageData { width: w as usize, height: h as usize, bytes: data.into() };
                _ = c.set_image(image);
            }
        }
    }

    pub fn files(&mut self) -> Vec<PathBuf> {
        match self {
            Self::Memory(m) => m.files.clone(),
            Self::System(c) => c.get().file_list().unwrap_or_default(),
        }
    }

    pub fn set_files(&mut self, files: Vec<PathBuf>) {
        match self {
            Self::Memory(m) => *m = Memory { files, ..Memory::default() },
            Self::System(c) => _ = c.set().file_list(&files),
        }
    }
}
