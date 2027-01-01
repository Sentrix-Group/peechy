//! The real window: winit for the window, softbuffer for the pixels.

use crate::clipboard::Clipboard;
use crate::ui::{Command, Edge, Pointer, STEP};
use crate::{
    Event, Image, Place, Theme, Ui, Waker, Words,
    place::{Screen, fit},
    test::{Key, Mods},
};
use std::time::{Duration, Instant};
use std::{fmt, num::NonZeroU32, rc::Rc};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition},
    event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy, OwnedDisplayHandle},
    keyboard::{Key as WinitKey, ModifiersState, NamedKey, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement,
    raw_window_handle::{self as raw, HasDisplayHandle, HasWindowHandle},
    window::{CursorIcon, ResizeDirection, WindowId},
};

/// Pictures asked for by other threads come at most this often.
const PACE: Duration = Duration::from_millis(16);

/// What reaches the window from other threads.
enum Outside {
    Access(accesskit_winit::Event),
    Wake,
    /// The user changed the look of the system.
    Look(Look),
}

impl From<accesskit_winit::Event> for Outside {
    fn from(e: accesskit_winit::Event) -> Self {
        Self::Access(e)
    }
}

/// What the system says about its look.
#[derive(Clone, Copy, Default)]
struct Look {
    dark: bool,
    still: bool,
}

impl From<mundy::Preferences> for Look {
    fn from(p: mundy::Preferences) -> Self {
        Self { dark: p.color_scheme.is_dark(), still: p.reduced_motion.is_reduce() }
    }
}

/// How long to wait for the system to say it, before the window opens.
/// Without an answer the window is light, and changes when one comes.
const ANSWER: Duration = Duration::from_millis(150);

/// What [`run`] gives, so that `main` can return it.
pub type Result = std::result::Result<(), Error>;

/// The window could not be opened or drawn.
#[derive(Debug)]
pub struct Error(pub(crate) String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn error(e: impl fmt::Display) -> Error {
    Error(e.to_string())
}

/// The window as the system knows it. Crates that open a dialog of the system
/// want it, so that the dialog stays in front. With [rfd](https://docs.rs/rfd)
/// and a [`Task`](crate::Task), so that the window goes on:
///
/// ```ignore
/// if ui.button("Open...") {
///     let dialog = rfd::FileDialog::new().set_parent(&ui.window_handle());
///     opening = Some(ui.task(move |_| dialog.pick_file()));
/// }
/// if let Some(file) = opening.as_mut().and_then(|t| t.result()) {
///     opening = None;
///     // `file` is None when nothing was chosen.
/// }
/// ```
///
/// It has the traits of `raw-window-handle` 0.6. In a test there is no window,
/// and then they give an error.
#[derive(Clone)]
pub struct WindowHandle(Option<Rc<winit::window::Window>>);

impl HasWindowHandle for WindowHandle {
    fn window_handle(&self) -> std::result::Result<raw::WindowHandle<'_>, raw::HandleError> {
        self.0.as_ref().ok_or(raw::HandleError::Unavailable)?.window_handle()
    }
}

impl HasDisplayHandle for WindowHandle {
    fn display_handle(&self) -> std::result::Result<raw::DisplayHandle<'_>, raw::HandleError> {
        self.0.as_ref().ok_or(raw::HandleError::Unavailable)?.display_handle()
    }
}

impl Ui {
    /// For crates that need the window, such as one that opens files. See
    /// [`WindowHandle`].
    pub fn window_handle(&self) -> WindowHandle {
        WindowHandle(self.real.clone())
    }
}

/// How the window starts. Sizes are in points.
///
/// ```no_run
/// use peechy::{Theme, Window};
/// let mut on = false;
/// Window::new("Lamp")
///     .size(420.0, 300.0)
///     .theme(Theme::pixel())
///     .run(move |ui| _ = ui.switch("Light", &mut on))
///     .unwrap();
/// ```
pub struct Window {
    pub(crate) name: String,
    pub(crate) size: (f32, f32),
    pub(crate) min_size: (f32, f32),
    pub(crate) theme: Option<Theme>,
    pub(crate) themes: Box<(Theme, Theme)>,
    pub(crate) icon: Option<Image>,
    pub(crate) words: Words,
    pub(crate) place: Option<Place>,
}

impl Window {
    /// A window of 760 by 560 points, with this name in its title bar.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            size: (760.0, 560.0),
            min_size: (320.0, 240.0),
            theme: None,
            themes: Box::new((Theme::light(), Theme::dark())),
            icon: None,
            words: Words::default(),
            place: None,
        }
    }

    /// The size it opens with, or smaller when the screen is.
    pub fn size(self, w: f32, h: f32) -> Self {
        Self { size: (w, h), ..self }
    }

    /// The user cannot make it smaller than this.
    pub fn min_size(self, w: f32, h: f32) -> Self {
        Self { min_size: (w, h), ..self }
    }

    /// Always this theme. Without it the window is light or dark, as the
    /// system says.
    ///
    /// On a Mac the theme from here also says who draws the frame: the system,
    /// or the pixel theme itself. That stays while the window is open.
    pub fn theme(self, theme: Theme) -> Self {
        Self { theme: Some(theme), ..self }
    }

    /// Other themes for a light and for a dark system, for example with a
    /// colour of your own:
    ///
    /// ```
    /// use peechy::{Color, Theme, Window};
    /// let green = Color::hex(0x2e7d4f);
    /// Window::new("Leaf").themes(Theme::light().accent(green), Theme::dark().accent(green));
    /// ```
    pub fn themes(self, light: Theme, dark: Theme) -> Self {
        Self { themes: Box::new((light, dark)), ..self }
    }

    /// A small picture before the name in the title bar, and for the task bar
    /// of Windows and of Linux with X11. Best is a square of 64 pixels or more.
    /// A Mac and Wayland take the one of the app, which its installer sets.
    pub fn icon(self, icon: Image) -> Self {
        Self { icon: Some(icon), ..self }
    }

    /// The words of the library in another language.
    pub fn words(self, words: Words) -> Self {
        Self { words, ..self }
    }

    /// Opens the window and returns when it is closed. `screen` is called for
    /// every event and every picture.
    pub fn run(self, screen: impl FnMut(&mut Ui)) -> Result {
        open(self, screen)
    }
}

/// Opens a window with this name and returns when it is closed. `screen` is
/// called for every event and every picture, so it has to be quick. For more
/// than a name there is [`Window`].
pub fn run(name: &str, screen: impl FnMut(&mut Ui)) -> Result {
    Window::new(name).run(screen)
}

fn open(window: Window, screen: impl FnMut(&mut Ui)) -> Result {
    let events = EventLoop::<Outside>::with_user_event().build().map_err(error)?;
    let clipboard = match arboard::Clipboard::new() {
        Ok(c) => Clipboard::System(c),
        // Then copy and paste only work inside this window.
        Err(_) => Clipboard::Memory(Default::default()),
    };
    let proxy = events.create_proxy();
    // Fails after the window closed. Then there is nothing to wake.
    let waker = Waker::new(move || _ = proxy.send_event(Outside::Wake));
    let asked = mundy::Interest::ColorScheme | mundy::Interest::ReducedMotion;
    let look = mundy::Preferences::once_blocking(asked, ANSWER).map(Look::from).unwrap_or_default();
    let tell = events.create_proxy();
    // Stops when it is dropped.
    let _changes = mundy::Preferences::subscribe(asked, move |p| {
        _ = tell.send_event(Outside::Look(p.into()));
    });
    let mut app = App {
        name: window.name.clone(),
        place: window.place,
        sizes: (window.size, window.min_size),
        ui: Ui::new(window, clipboard, waker),
        screen,
        proxy: events.create_proxy(),
        open: None,
        mods: ModifiersState::empty(),
        start: Instant::now(),
        last_press: None,
        ime: false,
        covered: false,
        error: None,
    };
    (app.ui.dark, app.ui.still) = (look.dark, look.still);
    events.run_app(&mut app).map_err(error)?;
    app.error.map_or(Ok(()), Err)
}

struct Open {
    // Fields go away in this order, so the window is last.
    surface: softbuffer::Surface<OwnedDisplayHandle, Rc<winit::window::Window>>,
    access: accesskit_winit::Adapter,
    window: Rc<winit::window::Window>,
}

struct App<F> {
    ui: Ui,
    name: String,
    /// At the start, and at least.
    sizes: ((f32, f32), (f32, f32)),
    /// From the last time.
    place: Option<Place>,
    screen: F,
    proxy: EventLoopProxy<Outside>,
    open: Option<Open>,
    mods: ModifiersState,
    start: Instant,
    /// When and where, and how many clicks in a row.
    last_press: Option<(Instant, (f32, f32), u8)>,
    ime: bool,
    /// Other windows are over all of it, or it is minimised.
    covered: bool,
    error: Option<Error>,
}

/// On a Mac the system draws round corners, a shadow and the real buttons over
/// our title bar. The pixel theme has a frame of its own. With `false` here
/// every theme has that, with buttons that we draw.
fn native(theme: &Theme) -> bool {
    cfg!(target_os = "macos") && !theme.pixel
}

impl<F: FnMut(&mut Ui)> App<F> {
    fn open(&mut self, events: &ActiveEventLoop) -> Result {
        let ((w, h), (min_w, min_h)) = self.sizes;
        let first = self.place.is_none();
        let old = self.place.unwrap_or(Place { w, h, at: None, maximized: false });
        // Only Windows puts a large window half outside of the screen.
        let (place, _) = fit(old, (min_w, min_h), first, &screens(events), cfg!(windows));
        let icon = self.ui.icon.as_ref().and_then(crate::Image::square);
        let icon = icon.and_then(|(n, data)| winit::window::Icon::from_rgba(data, n, n).ok());
        self.ui.native = native(self.ui.theme());
        // Not visible yet: accesskit needs that, and it avoids a white flash.
        let look = winit::window::Window::default_attributes()
            .with_title(&self.name)
            .with_inner_size(LogicalSize::new(place.w, place.h))
            .with_min_inner_size(LogicalSize::new(min_w, min_h))
            .with_decorations(self.ui.native)
            .with_maximized(place.maximized)
            .with_window_icon(icon.clone())
            .with_visible(false);
        let look = match place.at {
            Some((x, y)) => look.with_position(PhysicalPosition::new(x, y)),
            None => look,
        };
        #[cfg(windows)]
        let look = {
            use winit::platform::windows::WindowAttributesExtWindows;
            look.with_undecorated_shadow(true).with_taskbar_icon(icon)
        };
        #[cfg(target_os = "macos")]
        let look = {
            use winit::platform::macos::WindowAttributesExtMacOS;
            let on = self.ui.native;
            look.with_titlebar_transparent(on).with_title_hidden(on).with_fullsize_content_view(on)
        };
        let window = Rc::new(events.create_window(look).map_err(error)?);
        let access = accesskit_winit::Adapter::with_event_loop_proxy(events, &window, self.proxy.clone());
        let context = softbuffer::Context::new(events.owned_display_handle()).map_err(error)?;
        let surface = softbuffer::Surface::new(&context, window.clone()).map_err(error)?;
        self.open = Some(Open { surface, access, window: window.clone() });
        self.ui.real = Some(window.clone());
        (self.ui.normal, self.ui.maximized) = (Place { maximized: false, ..place }, place.maximized);
        self.ui.hidden = true;
        self.draw()?;
        // The app can start hidden.
        let hide = self.ui.commands.contains(&Command::Hide) && !self.wayland();
        self.ui.commands.retain(|c| *c != Command::Hide || !hide);
        if !hide {
            self.appear();
        }
        self.commands(events);
        Ok(())
    }

    /// Shows a window that is hidden and has its picture.
    fn appear(&mut self) {
        self.ui.hidden = false;
        self.covered = false;
        let Some(o) = &self.open else { return };
        o.window.set_visible(true);
        if cfg!(target_os = "linux") {
            // X11 forgets these for a hidden window.
            match self.ui.normal.at {
                _ if self.ui.maximized => o.window.set_maximized(true),
                Some((x, y)) => o.window.set_outer_position(PhysicalPosition::new(x, y)),
                None => {}
            }
        }
        o.window.request_redraw();
    }

    fn draw(&mut self) -> Result {
        let Some(o) = &mut self.open else { return Ok(()) };
        let size = o.window.inner_size();
        // A minimised window can have no size at all.
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        // A Mac changes the frame for a moment to find this out, and then the
        // release of a click gets lost. There we only remember what we did, and
        // `zoomed` what the system did.
        if !cfg!(target_os = "macos") && !self.ui.hidden {
            self.ui.maximized = o.window.is_maximized();
        }
        self.ui.time = self.start.elapsed();
        self.ui.resize(size.width, size.height, o.window.scale_factor() as f32);
        self.ui.waker().done();
        self.ui.draw(&mut self.screen);
        let ui = &self.ui;

        o.surface.resize(w, h).map_err(error)?;
        let mut to = o.surface.buffer_mut().map_err(error)?;
        for (to, p) in to.iter_mut().zip(ui.paint.pixels.pixels()) {
            *to = u32::from_be_bytes([0, p.red(), p.green(), p.blue()]);
        }
        o.window.pre_present_notify();
        to.present().map_err(error)?;

        o.access.update_if_active(|| ui.tree());
        if self.ime != ui.ime.is_some() {
            self.ime = ui.ime.is_some();
            o.window.set_ime_allowed(self.ime);
        }
        if let Some(r) = ui.ime {
            o.window.set_ime_cursor_area(LogicalPosition::new(r.x, r.y), LogicalSize::new(r.w, r.h));
        }
        o.window.set_cursor(match ui.pointer_shape() {
            Pointer::Arrow => CursorIcon::Default,
            Pointer::Hand => CursorIcon::Pointer,
            Pointer::Text => CursorIcon::Text,
            Pointer::Edge(e) => direction(e).into(),
        });
        Ok(())
    }

    /// With the frame of a Mac the system also makes the window large. Full
    /// screen counts, so that the place from before is remembered.
    fn zoomed(&mut self) {
        if let Some(o) = self.open.as_ref().filter(|_| self.ui.native) {
            self.ui.maximized = o.window.fullscreen().is_some() || o.window.is_maximized();
        }
    }

    /// A new picture, when somebody can see it.
    fn again(&mut self, events: &ActiveEventLoop) {
        // winit does not say when it is minimised.
        let small = |o: &Open| !cfg!(target_os = "macos") && o.window.is_minimized() == Some(true);
        if self.ui.hidden || self.covered || self.open.as_ref().is_some_and(small) {
            self.think(events);
        } else if let Some(o) = &self.open {
            o.window.request_redraw();
        }
    }

    fn event(&mut self, events: &ActiveEventLoop, event: Event) {
        let shape = self.ui.pointer_shape();
        self.ui.time = self.start.elapsed();
        let draw = self.ui.event(event, &mut self.screen);
        if let Some(o) = &self.open
            && (draw || shape != self.ui.pointer_shape())
        {
            o.window.request_redraw();
        }
        self.commands(events);
    }

    /// For a screen that cannot be seen now: only calls it, so that the app
    /// can go on.
    fn think(&mut self, events: &ActiveEventLoop) {
        self.ui.time = self.start.elapsed();
        self.ui.waker().done();
        self.ui.think(&mut self.screen);
        self.commands(events);
    }

    fn wayland(&self) -> bool {
        let handle = self.open.as_ref().and_then(|o| o.window.display_handle().ok());
        handle.is_some_and(|h| matches!(h.as_raw(), raw::RawDisplayHandle::Wayland(_)))
    }

    /// Does what the screen asked of its window.
    fn commands(&mut self, events: &ActiveEventLoop) {
        for c in std::mem::take(&mut self.ui.commands) {
            let hidden = self.ui.hidden;
            if c == Command::Show && hidden {
                // First the picture, so that no old one is seen.
                _ = self.draw();
                self.appear();
            }
            let wayland = self.wayland();
            let Some(o) = &self.open else { return };
            // A system that cannot do one of these ignores it.
            match c {
                Command::Drag => _ = o.window.drag_window(),
                Command::Resize(e) => _ = o.window.drag_resize_window(direction(e)),
                Command::Minimize => o.window.set_minimized(true),
                Command::Maximize => {
                    self.ui.maximized = !self.ui.maximized;
                    o.window.set_maximized(self.ui.maximized);
                }
                Command::Menu => {
                    let (x, y) = self.ui.pointer.unwrap_or_default();
                    o.window.show_window_menu(LogicalPosition::new(x, y));
                }
                Command::Hide if wayland => o.window.set_minimized(true),
                Command::Hide => {
                    self.ui.hidden = true;
                    o.window.set_visible(false);
                }
                Command::Show => {
                    self.covered = false;
                    if o.window.is_minimized() == Some(true) {
                        o.window.set_minimized(false);
                    }
                    if !o.window.has_focus() {
                        o.window.focus_window();
                    }
                }
                Command::Close => events.exit(),
            }
        }
    }

    fn clicks(&mut self) -> u8 {
        let now = Instant::now();
        let at = self.ui.pointer.unwrap_or_default();
        let clicks = match self.last_press {
            Some((when, (x, y), n))
                if now.duration_since(when).as_millis() < 500
                    && (x - at.0).abs() < 4.0
                    && (y - at.1).abs() < 4.0 =>
            {
                n % 3 + 1
            }
            _ => 1,
        };
        self.last_press = Some((now, at, clicks));
        clicks
    }

    fn key(&mut self, events: &ActiveEventLoop, e: &KeyEvent) {
        let m = self.mods;
        let (command, word) = if cfg!(target_os = "macos") {
            (m.super_key(), m.alt_key())
        } else {
            (m.control_key(), m.control_key())
        };
        let menu = m.shift_key() && e.logical_key == WinitKey::Named(NamedKey::F10);
        let both = m.control_key() && m.alt_key() && !cfg!(target_os = "macos");
        let plain = e.key_without_modifiers();
        let (logical, types) = match both {
            true => ctrl_alt(&e.logical_key, &plain, cfg!(windows)),
            false if cfg!(target_os = "macos") => (Some(&e.logical_key), !m.super_key() && !m.control_key()),
            false => (Some(&e.logical_key), !m.control_key() && !m.alt_key() && !m.super_key()),
        };
        if let Some(key) = if menu { Some(Key::Menu) } else { logical.and_then(|l| key(l, e.physical_key)) } {
            let mods = Mods { shift: m.shift_key(), command, word, alt: m.alt_key() };
            self.event(events, Event::Key { key, mods, repeat: e.repeat });
        }
        if let Some(text) = e.text.as_ref().filter(|t| types && !t.chars().any(char::is_control)) {
            self.event(events, Event::Text(text.to_string()));
        }
    }
}

/// The main one first.
fn screens(events: &ActiveEventLoop) -> Vec<Screen> {
    let main = events.primary_monitor();
    let others = events.available_monitors().filter(|m| Some(m) != main.as_ref());
    main.clone()
        .into_iter()
        .chain(others)
        .map(|m| {
            let (at, size) = (m.position(), m.size());
            Screen { x: at.x, y: at.y, w: size.width, h: size.height, scale: m.scale_factor() }
        })
        .filter(|s| s.w > 0 && s.h > 0 && s.scale > 0.0)
        .collect()
}

fn direction(e: Edge) -> ResizeDirection {
    match e {
        Edge::Top => ResizeDirection::North,
        Edge::Bottom => ResizeDirection::South,
        Edge::Left => ResizeDirection::West,
        Edge::Right => ResizeDirection::East,
        Edge::TopLeft => ResizeDirection::NorthWest,
        Edge::TopRight => ResizeDirection::NorthEast,
        Edge::BottomLeft => ResizeDirection::SouthWest,
        Edge::BottomRight => ResizeDirection::SouthEast,
    }
}

/// What a key means while Ctrl and Alt are both down: the key for a shortcut,
/// and whether it types.
///
/// Windows also takes this for AltGr. There a key that gives another letter
/// than without them only types, such as the euro on E. A key without such a
/// letter has no name at all there, so its name without them counts. On Linux
/// AltGr is a key of its own, so this is always a shortcut.
fn ctrl_alt<'a>(logical: &'a WinitKey, plain: &'a WinitKey, windows: bool) -> (Option<&'a WinitKey>, bool) {
    match (logical, plain) {
        _ if !windows => (Some(logical), false),
        (WinitKey::Character(a), WinitKey::Character(b)) if a.to_lowercase() != b.to_lowercase() => {
            (None, true)
        }
        // An accent that waits for its letter.
        (WinitKey::Dead(_), _) => (None, true),
        _ => (Some(plain), false),
    }
}

fn key(logical: &WinitKey, place: PhysicalKey) -> Option<Key> {
    let named = match logical {
        WinitKey::Named(n) => n,
        WinitKey::Character(c) => {
            let c = c.chars().next()?.to_ascii_lowercase();
            // Ctrl+C also has to work on a keyboard with other letters.
            return Some(Key::Char(if c.is_ascii() { c } else { by_place(place)? }));
        }
        _ => return None,
    };
    Some(match named {
        NamedKey::Tab => Key::Tab,
        NamedKey::Enter => Key::Enter,
        NamedKey::Space => Key::Space,
        NamedKey::Escape => Key::Escape,
        NamedKey::ArrowLeft => Key::Left,
        NamedKey::ArrowRight => Key::Right,
        NamedKey::ArrowUp => Key::Up,
        NamedKey::ArrowDown => Key::Down,
        NamedKey::Home => Key::Home,
        NamedKey::End => Key::End,
        NamedKey::PageUp => Key::PageUp,
        NamedKey::PageDown => Key::PageDown,
        NamedKey::Backspace => Key::Backspace,
        NamedKey::Delete => Key::Delete,
        NamedKey::ContextMenu => Key::Menu,
        // F1 to F24.
        other => Key::F(format!("{other:?}").strip_prefix('F')?.parse().ok()?),
    })
}

/// The letter that is there on a keyboard for English.
fn by_place(key: PhysicalKey) -> Option<char> {
    let PhysicalKey::Code(code) = key else { return None };
    let name = format!("{code:?}");
    let letter = name.strip_prefix("Key").or(name.strip_prefix("Digit"))?;
    letter.chars().next().map(|c| c.to_ascii_lowercase())
}

impl<F: FnMut(&mut Ui)> ApplicationHandler<Outside> for App<F> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.open.is_none()
            && let Err(e) = self.open(events)
        {
            self.error = Some(e);
            events.exit();
        }
    }

    fn new_events(&mut self, events: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            // Once. The next picture asks again if it needs to.
            self.ui.wake = None;
            self.again(events);
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        events.set_control_flow(match self.ui.wake {
            Some(at) => ControlFlow::WaitUntil(self.start + at),
            None => ControlFlow::Wait,
        });
    }

    fn user_event(&mut self, events: &ActiveEventLoop, event: Outside) {
        if let Outside::Look(look) = event {
            if (look.dark, look.still) != (self.ui.dark, self.ui.still) {
                (self.ui.dark, self.ui.still) = (look.dark, look.still);
                if let Some(o) = &self.open {
                    o.window.request_redraw();
                }
            }
            return;
        }
        let Outside::Access(event) = event else {
            // Not at once when the last picture is very new.
            let next = self.ui.time + PACE;
            if self.start.elapsed() < next {
                self.ui.wake = Some(self.ui.wake.map_or(next, |w| w.min(next)));
            } else {
                self.again(events);
            }
            return;
        };
        match event.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                if let Some(o) = &mut self.open {
                    let ui = &self.ui;
                    o.access.update_if_active(|| ui.tree());
                }
            }
            accesskit_winit::WindowEvent::ActionRequested(r) => self.event(events, Event::Access(r)),
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::Resized(_) | WindowEvent::Moved(_) | WindowEvent::CloseRequested) {
            self.zoomed();
        }
        let Some(o) = &mut self.open else { return };
        o.access.process_event(&o.window, &event);
        let scale = o.window.scale_factor();
        // Somebody uses it, so it is in view.
        if matches!(event, WindowEvent::CursorMoved { .. } | WindowEvent::KeyboardInput { .. }) {
            self.covered = false;
        }
        match event {
            WindowEvent::CloseRequested => self.event(events, Event::Close),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    self.error = Some(e);
                    events.exit();
                }
                self.commands(events);
            }
            WindowEvent::Occluded(yes) => {
                self.covered = yes;
                o.window.request_redraw();
            }
            // Windows puts a minimised window far away.
            WindowEvent::Moved(p) if p.x > -30_000 => {
                self.ui.time = self.start.elapsed();
                self.ui.moved(Some((p.x, p.y)), None);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => o.window.request_redraw(),
            WindowEvent::Focused(active) => self.event(events, Event::Active(active)),
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(scale);
                self.event(events, Event::Move(p.x, p.y));
            }
            WindowEvent::CursorLeft { .. } => self.event(events, Event::Leave),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let event = match state {
                    // A Mac with one button.
                    ElementState::Pressed if cfg!(target_os = "macos") && self.mods.control_key() => {
                        Event::Menu
                    }
                    ElementState::Pressed => Event::Press { clicks: self.clicks() },
                    ElementState::Released => Event::Release,
                };
                self.event(events, event);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                self.event(events, Event::Menu);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let d = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y * STEP,
                    MouseScrollDelta::PixelDelta(p) => -p.to_logical::<f32>(scale).y,
                };
                self.event(events, Event::Wheel(d));
            }
            // Keys that were already down when the window became active.
            WindowEvent::KeyboardInput { is_synthetic: true, .. } => {}
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(events, &event);
            }
            WindowEvent::Ime(Ime::Preedit(text, at)) => self.event(events, Event::Preedit(text, at)),
            WindowEvent::Ime(Ime::Commit(text)) => self.event(events, Event::Text(text)),
            WindowEvent::Ime(Ime::Disabled) => self.event(events, Event::Preedit(String::new(), None)),
            WindowEvent::HoveredFile(_) => self.event(events, Event::FilesOver(true)),
            WindowEvent::HoveredFileCancelled => self.event(events, Event::FilesOver(false)),
            WindowEvent::DroppedFile(path) => self.event(events, Event::File(path)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::{KeyCode, NativeKey};

    #[test]
    fn ctrl_and_alt_are_a_shortcut_or_a_letter() {
        let letter = |c: &str| WinitKey::Character(c.into());
        let none = WinitKey::Unidentified(NativeKey::Windows(83));
        let (e, s) = (letter("e"), letter("s"));
        // AltGr makes a letter of its own.
        assert_eq!(ctrl_alt(&letter("\u{20ac}"), &e, true), (None, true));
        assert_eq!(ctrl_alt(&letter("@"), &letter("q"), true), (None, true));
        assert_eq!(ctrl_alt(&WinitKey::Dead(Some('~')), &letter("+"), true), (None, true));
        // It does not, so this is Ctrl+Alt+S.
        assert_eq!(ctrl_alt(&none, &s, true), (Some(&s), false));
        assert_eq!(ctrl_alt(&letter("S"), &s, true), (Some(&s), false));
        let enter = WinitKey::Named(NamedKey::Enter);
        assert_eq!(ctrl_alt(&enter, &enter, true), (Some(&enter), false));
        // With Shift a digit is another sign, and that is not AltGr.
        let sign = letter("!");
        assert_eq!(ctrl_alt(&sign, &letter("1"), false), (Some(&sign), false));

        let place = PhysicalKey::Code(KeyCode::KeyE);
        assert_eq!(key(&letter("E"), place), Some(Key::Char('e')));
        // A keyboard with other letters.
        assert_eq!(key(&letter("\u{0443}"), place), Some(Key::Char('e')));
    }
}
