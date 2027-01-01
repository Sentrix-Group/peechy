//! Light or dark and less motion, as the system has it.

use winit::{event_loop::ActiveEventLoop, window::Theme};

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Look {
    pub dark: bool,
    pub still: bool,
}

/// What a Mac or Windows says now. winit does not know it on Linux, there
/// [`watch`] does.
pub(crate) fn look(events: &ActiveEventLoop, new: Option<Theme>) -> Option<Look> {
    let theme = new.or_else(|| events.system_theme())?;
    Some(Look { dark: theme == Theme::Dark, still: still() })
}

#[cfg(windows)]
fn still() -> bool {
    use windows::UI::ViewManagement::UISettings;
    UISettings::new().and_then(|s| s.AnimationsEnabled()).is_ok_and(|moves| !moves)
}

#[cfg(target_os = "macos")]
fn still() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn still() -> bool {
    false
}

/// What Linux says now, and `tell` gets every change until the second value
/// is dropped.
#[cfg(all(target_os = "linux", feature = "dbus"))]
pub(crate) fn watch(tell: impl Fn(Look) + Send + Sync + 'static) -> (Look, impl Sized) {
    use mundy::{Interest, Preferences};
    // How long to wait for the answer, before the window opens. Without one
    // the window is light, and changes when it comes.
    const ANSWER: std::time::Duration = std::time::Duration::from_millis(150);
    let look = |p: Preferences| Look { dark: p.color_scheme.is_dark(), still: p.reduced_motion.is_reduce() };
    let asked = Interest::ColorScheme | Interest::ReducedMotion;
    let now = Preferences::once_blocking(asked, ANSWER).map(look).unwrap_or_default();
    (now, Preferences::subscribe(asked, move |p| tell(look(p))))
}

#[cfg(not(all(target_os = "linux", feature = "dbus")))]
pub(crate) fn watch(_tell: impl Fn(Look) + Send + Sync + 'static) -> (Look, impl Sized) {
    (Look::default(), ())
}

#[cfg(test)]
mod tests {
    /// Every system has its own code for it, so at least it has to run there.
    #[test]
    fn the_system_answers() {
        super::still();
    }
}
