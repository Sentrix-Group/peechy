//! The real window: winit for the window, softbuffer for the pixels.

use crate::ui::{Clipboard, Command, Edge, Pointer, STEP};
use crate::{
    Event, Image, Theme, Ui, Waker, Words,
    test::{Key, Mods},
};
use std::time::{Duration, Instant};
use std::{fmt, num::NonZeroU32, rc::Rc};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy, OwnedDisplayHandle},
    keyboard::{Key as WinitKey, ModifiersState, NamedKey, PhysicalKey},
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
    min_size: (f32, f32),
    pub(crate) theme: Option<Theme>,
    pub(crate) themes: Box<(Theme, Theme)>,
    pub(crate) icon: Option<Image>,
    pub(crate) words: Words,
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
        }
    }

    /// The size it opens with.
    pub fn size(self, w: f32, h: f32) -> Self {
        Self { size: (w, h), ..self }
    }

    /// The user cannot make it smaller than this.
    pub fn min_size(self, w: f32, h: f32) -> Self {
        Self { min_size: (w, h), ..self }
    }

    /// Always this theme. Without it the window is light or dark, as the
    /// system says.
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

    /// A small picture before the name in the title bar.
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
        Err(_) => Clipboard::Memory(String::new()),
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
        sizes: (window.size, window.min_size),
        ui: Ui::new(window, clipboard, waker),
        screen,
        proxy: events.create_proxy(),
        open: None,
        mods: ModifiersState::empty(),
        start: Instant::now(),
        last_press: None,
        ime: false,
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
    screen: F,
    proxy: EventLoopProxy<Outside>,
    open: Option<Open>,
    mods: ModifiersState,
    start: Instant,
    /// When and where, and how many clicks in a row.
    last_press: Option<(Instant, (f32, f32), u8)>,
    ime: bool,
    error: Option<Error>,
}

impl<F: FnMut(&mut Ui)> App<F> {
    fn open(&mut self, events: &ActiveEventLoop) -> Result {
        let ((w, h), (min_w, min_h)) = self.sizes;
        // Not visible yet: accesskit needs that, and it avoids a white flash.
        let look = winit::window::Window::default_attributes()
            .with_title(&self.name)
            .with_inner_size(LogicalSize::new(w, h))
            .with_min_inner_size(LogicalSize::new(min_w, min_h))
            .with_decorations(false)
            .with_visible(false);
        #[cfg(windows)]
        let look = winit::platform::windows::WindowAttributesExtWindows::with_undecorated_shadow(look, true);
        let window = Rc::new(events.create_window(look).map_err(error)?);
        let access = accesskit_winit::Adapter::with_event_loop_proxy(events, &window, self.proxy.clone());
        let context = softbuffer::Context::new(events.owned_display_handle()).map_err(error)?;
        let surface = softbuffer::Surface::new(&context, window.clone()).map_err(error)?;
        self.open = Some(Open { surface, access, window: window.clone() });
        self.ui.real = Some(window.clone());
        self.draw()?;
        window.set_visible(true);
        window.request_redraw();
        Ok(())
    }

    fn draw(&mut self) -> Result {
        let Some(o) = &mut self.open else { return Ok(()) };
        let size = o.window.inner_size();
        // A minimised window can have no size at all.
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        // A Mac changes the frame for a moment to find this out, and then the
        // release of a click gets lost. There we only remember what we did.
        if !cfg!(target_os = "macos") {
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

    fn event(&mut self, events: &ActiveEventLoop, event: Event) {
        let shape = self.ui.pointer_shape();
        self.ui.time = self.start.elapsed();
        let draw = self.ui.event(event, &mut self.screen);
        let commands = std::mem::take(&mut self.ui.commands);
        let Some(o) = &self.open else { return };
        if draw || shape != self.ui.pointer_shape() {
            o.window.request_redraw();
        }
        for c in commands {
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
                Command::Show => {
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
        if let Some(key) = if menu { Some(Key::Menu) } else { key(e) } {
            let mods = Mods { shift: m.shift_key(), command, word, alt: m.alt_key() };
            self.event(events, Event::Key { key, mods, repeat: e.repeat });
        }
        let types = if cfg!(target_os = "macos") {
            !m.super_key() && !m.control_key()
        } else {
            // AltGr can count as Ctrl and Alt together, and types letters.
            m.control_key() == m.alt_key() && !m.super_key()
        };
        if let Some(text) = e.text.as_ref().filter(|t| types && !t.chars().any(char::is_control)) {
            self.event(events, Event::Text(text.to_string()));
        }
    }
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

fn key(e: &KeyEvent) -> Option<Key> {
    let named = match &e.logical_key {
        WinitKey::Named(n) => n,
        WinitKey::Character(c) => {
            let c = c.chars().next()?.to_ascii_lowercase();
            // Ctrl+C also has to work on a keyboard with other letters.
            return Some(Key::Char(if c.is_ascii() { c } else { by_place(e.physical_key)? }));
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

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(o)) = (cause, &self.open) {
            // Once. The next picture asks again if it needs to.
            self.ui.wake = None;
            o.window.request_redraw();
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
            } else if let Some(o) = &self.open {
                o.window.request_redraw();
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
        let Some(o) = &mut self.open else { return };
        o.access.process_event(&o.window, &event);
        let scale = o.window.scale_factor();
        match event {
            WindowEvent::CloseRequested => self.event(events, Event::Close),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    self.error = Some(e);
                    events.exit();
                }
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
