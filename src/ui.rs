//! What happens around the widgets: events, focus, scrolling and the tree for
//! screen readers. The widgets are in `widgets.rs` and `field.rs`.

use crate::clipboard::Clipboard;
use crate::field::Field;
use crate::frame::Buttons;
use crate::layout::{Extra, Flow, Gap, Page, hash};
use crate::menu::{Editing, Lines, Menu};
use crate::motion::{Glide, Part};
use crate::overlay::{Tip, TipText};
use crate::prose::{Block, Selected};
use crate::toast::Toast;
use crate::{
    Color, Event, Image, Painter, Place, Rect, Theme, Waker, Window, Words,
    test::{Key, Mods},
};
use accesskit::{Action, ActionData, Affine, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// A widget, known by its kind, its name and what it is in.
pub(crate) type Id = NodeId;

pub(crate) const ROOT: Id = NodeId(1);
/// How far arrow keys and one step of the wheel move, in points.
pub(crate) const STEP: f32 = 48.0;
/// Height at the bottom of a scrolling part where its content fades.
pub(crate) const FADE: f32 = 44.0;
/// A button that is held waits this long, and then does it at this pace.
const HOLD: Duration = Duration::from_millis(400);
const AGAIN: Duration = Duration::from_millis(50);
/// The edge of the window that changes its size.
const EDGE: f32 = 5.0;

/// 0 and 1 are not for widgets.
fn same_name(id: u64, n: u32) -> Id {
    NodeId(hash((id, n)).max(2))
}

/// What a screen asks of its window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Command {
    Drag,
    Resize(Edge),
    Minimize,
    Maximize,
    Menu,
    /// To the front, also when it was hidden.
    Show,
    Hide,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Edge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Pointer {
    Arrow,
    Hand,
    Text,
    Edge(Edge),
}

/// A place that reacts to the pointer.
pub(crate) struct Spot {
    pub id: Id,
    pub rect: Rect,
    /// The dialog it is in.
    pub inside: Option<Id>,
    /// What gets the focus on a click.
    focus: Option<Id>,
    pointer: Pointer,
}

/// A place that scrolls.
pub(crate) struct Region {
    pub id: Id,
    pub view: Rect,
    pub content: f32,
    pub parent: Option<usize>,
    /// Not behind a dialog and not disabled.
    pub live: bool,
    /// What comes into view stays this far from the bottom, and without
    /// `FADE` also from the top.
    pub edge: f32,
    /// A part of the window, so a widget in it can take what is left.
    pub fills: bool,
    /// The widget that does, and its height this time.
    pub filled: Option<(Id, f32)>,
}

/// Tells where the focus starts in a dialog.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Button,
    Main,
    Other,
}

/// A stop for Tab.
pub(crate) struct Stop {
    pub id: Id,
    pub rect: Rect,
    region: Option<usize>,
    pub kind: Kind,
}

/// What the screen of the app gets. Every call adds a widget below the last
/// one, and says at once what the user did with it.
///
/// It keeps only what belongs to the picture: focus, pointer, scrolling and
/// the cursor in text. The rest is the app's.
pub struct Ui {
    pub(crate) theme: Theme,
    /// For a light and for a dark system.
    themes: Box<(Theme, Theme)>,
    /// Used instead of both.
    fixed: Option<Theme>,
    /// The theme changed, so what was drawn is out of date.
    restyled: bool,
    /// The system is dark.
    pub(crate) dark: bool,
    /// Nothing glides, because the system or a test wants that.
    pub(crate) still: bool,
    pub(crate) glides: HashMap<(Id, Part), Glide>,
    pub(crate) buttons: Buttons,
    pub(crate) paint: Painter,
    pub(crate) name: String,
    pub(crate) icon: Option<Image>,
    pub(crate) words: Words,
    /// With the title bar and the page. Our own tests can go without.
    pub(crate) frame: bool,
    size: (f32, f32),
    pub(crate) maximized: bool,
    /// The system draws the corners and the buttons of the window, over our
    /// title bar. It also handles a double click there and the edges.
    pub(crate) native: bool,
    /// Nobody can see it until the app shows it again.
    pub(crate) hidden: bool,
    /// Where it is when it is not maximised, and where it went just now.
    pub(crate) normal: Place,
    pub(crate) moving: Option<(Place, Duration)>,
    pub(crate) active: bool,
    pub(crate) time: Duration,
    pub(crate) clipboard: Clipboard,

    // Kept between pictures.
    pub(crate) focus: Option<Id>,
    /// Show the focus. Only after the keyboard was used.
    keyboard: bool,
    /// The focus came here with Tab, so a text field selects all.
    pub(crate) entered: bool,
    focus_place: usize,
    pub(crate) pointer: Option<(f32, f32)>,
    pub(crate) hover: Option<Id>,
    pub(crate) pressed: Option<Id>,
    files_over: bool,
    scroll: HashMap<Id, f32>,
    /// Where in the scroll bar the pointer holds it.
    pub(crate) grab: Option<f32>,
    /// Heights of dialogs and of what fills the window, known after they were
    /// drawn once.
    pub(crate) heights: HashMap<Id, f32>,
    /// The dialog that is open. Only what is inside it can be used.
    pub(crate) modal: Option<Id>,
    /// Open dialogs, and the focus from before each of them.
    before: Vec<(Id, Option<Id>, usize)>,
    /// A dialog just opened, so the focus has to go into it.
    fresh: bool,
    pub(crate) fields: HashMap<Id, Field>,
    pub(crate) menu: Option<Menu>,
    pub(crate) tip: Option<Tip>,
    pub(crate) toast: Option<Toast>,
    /// How many there were.
    pub(crate) toasts: u64,
    /// Its button that was pressed, until the screen saw it.
    pub(crate) toast_hit: Option<String>,
    pub(crate) selected: Option<Selected>,
    /// What was chosen in the menu of a text: Ctrl with this letter.
    pub(crate) edit: Option<(Id, char)>,
    /// The pointer was used last, and not the keyboard.
    pub(crate) pointing: bool,

    // Made again for every picture and every event.
    pub(crate) event: Option<Event>,
    pub(crate) area: Rect,
    pub(crate) clip: Rect,
    pub(crate) flow: Option<Flow>,
    pub(crate) prev: Gap,
    /// The row above this one in its group, and its colour.
    pub(crate) row: Option<(Rect, Color)>,
    pub(crate) page: Option<Page>,
    /// The name is in the title bar.
    pub(crate) named: bool,
    pub(crate) scope: u64,
    /// Width of what is beside a wide widget in a row, last time and now.
    pub(crate) after: HashMap<Id, f32>,
    pub(crate) after_now: HashMap<Id, f32>,
    /// Said in front of the next widget, and of this one.
    pub(crate) next: Extra,
    pub(crate) now: Extra,
    pub(crate) lines: Option<Lines>,
    /// The texts that can be selected together.
    pub(crate) block: Option<Block>,
    pub(crate) editing: Option<Editing>,
    /// A key that no widget wanted, for the shortcuts.
    pub(crate) hotkey: Option<(Key, Mods)>,
    /// A list here is a menu of the window, without a box around it.
    pub(crate) in_side: bool,
    /// The width of a side that goes up beside the title bar.
    pub(crate) side_title: Option<f32>,
    pub(crate) disabled: bool,
    /// The dialog that widgets are added to now.
    pub(crate) inside: Option<Id>,
    pub(crate) dialogs: Vec<Id>,
    /// The colour behind the widgets.
    pub(crate) behind: Color,
    closing: bool,
    keep_open: bool,
    /// The close button was pressed.
    pub(crate) ask_close: bool,
    pub(crate) spots: Vec<Spot>,
    pub(crate) order: Vec<Stop>,
    pub(crate) regions: Vec<Region>,
    pub(crate) region: Option<usize>,
    pub(crate) nodes: Vec<(Id, Node)>,
    pub(crate) open: Vec<(Id, Node)>,
    /// How many widgets have the same name, and that name.
    seen: HashMap<u64, (u32, Name)>,
    seen_before: HashMap<u64, (u32, Name)>,
    /// What was said about it.
    pub(crate) said: Vec<String>,
    /// What a number field shows while it has the focus, and its number.
    pub(crate) drafts: HashMap<Id, (String, f64)>,
    /// The button that is held, and when it does it again.
    hold: Option<(Id, Duration)>,
    /// What is left of the wheel, when it was less than a step.
    pub(crate) wheel: f32,
    files: Vec<PathBuf>,
    pub(crate) tip_text: Option<TipText>,
    /// What has to come into view, and the region it is in.
    pub(crate) show: Option<(Rect, usize)>,
    pub(crate) title: Option<Rect>,

    // For the window.
    pub(crate) real: Option<Rc<winit::window::Window>>,
    waker: Waker,
    pub(crate) commands: Vec<Command>,
    /// When to draw again, on the clock of `time`.
    pub(crate) wake: Option<Duration>,
    pub(crate) ime: Option<Rect>,
}

/// Only known in a debug build.
type Name = Option<String>;

pub(crate) type Screen<'a> = &'a mut dyn FnMut(&mut Ui);

pub(crate) fn bounds(r: Rect) -> accesskit::Rect {
    accesskit::Rect { x0: r.x.into(), y0: r.y.into(), x1: r.right().into(), y1: r.bottom().into() }
}

impl Ui {
    pub(crate) fn new(window: Window, clipboard: Clipboard, waker: Waker) -> Self {
        let Window { name, size: (w, h), theme: fixed, themes, icon, words, place, .. } = window;
        let theme = fixed.clone().unwrap_or_else(|| themes.0.clone());
        Self {
            paint: Painter::new(&theme),
            behind: theme.back,
            real: None,
            waker,
            theme,
            themes,
            fixed,
            restyled: false,
            dark: false,
            still: false,
            glides: HashMap::new(),
            buttons: Buttons::of_system(),
            native: false,
            name,
            icon,
            words,
            frame: true,
            size: (0.0, 0.0),
            maximized: false,
            hidden: false,
            normal: place.unwrap_or(Place { w, h, at: None, maximized: false }),
            moving: None,
            active: true,
            time: Duration::ZERO,
            clipboard,
            focus: None,
            keyboard: false,
            entered: false,
            focus_place: 0,
            pointer: None,
            hover: None,
            pressed: None,
            files_over: false,
            scroll: HashMap::new(),
            grab: None,
            heights: HashMap::new(),
            modal: None,
            before: Vec::new(),
            fresh: false,
            fields: HashMap::new(),
            menu: None,
            tip: None,
            toast: None,
            toasts: 0,
            toast_hit: None,
            selected: None,
            edit: None,
            editing: None,
            block: None,
            pointing: true,
            event: None,
            area: Rect::default(),
            clip: Rect::default(),
            flow: None,
            prev: Gap::Start,
            row: None,
            page: None,
            named: false,
            scope: 0,
            after: HashMap::new(),
            after_now: HashMap::new(),
            next: Extra::default(),
            now: Extra::default(),
            lines: None,
            hotkey: None,
            in_side: false,
            side_title: None,
            disabled: false,
            inside: None,
            dialogs: Vec::new(),
            closing: false,
            keep_open: false,
            ask_close: false,
            spots: Vec::new(),
            order: Vec::new(),
            regions: Vec::new(),
            region: None,
            nodes: Vec::new(),
            open: Vec::new(),
            seen: HashMap::new(),
            seen_before: HashMap::new(),
            said: Vec::new(),
            drafts: HashMap::new(),
            hold: None,
            wheel: 0.0,
            files: Vec::new(),
            tip_text: None,
            show: None,
            title: None,
            commands: Vec::new(),
            wake: None,
            ime: None,
        }
    }

    /// `w` and `h` are in pixels.
    pub(crate) fn resize(&mut self, w: u32, h: u32, scale: f32) {
        self.paint.resize(w, h, scale);
        self.size = (w as f32 / scale, h as f32 / scale);
        self.moved(None, Some(self.size));
    }

    // ---- For the app -----------------------------------------------------

    /// The colours and sizes, for what the app draws itself.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Changes the theme while the window is open. `None` goes back to the
    /// themes of the window, which are light or dark like the system. It can
    /// be called every time:
    ///
    /// ```no_run
    /// use peechy::Theme;
    /// let mut dark = false;
    /// peechy::run("Lamp", move |ui| {
    ///     ui.switch("Dark", &mut dark);
    ///     ui.set_theme(if dark { Theme::dark() } else { Theme::light() });
    /// })
    /// .unwrap();
    /// ```
    pub fn set_theme(&mut self, theme: impl Into<Option<Theme>>) {
        self.fixed = theme.into();
        self.restyled |= !self.wanted().same(&self.theme);
    }

    fn wanted(&self) -> &Theme {
        self.fixed.as_ref().unwrap_or(if self.dark { &self.themes.1 } else { &self.themes.0 })
    }

    /// The whole window.
    pub fn window(&self) -> Rect {
        Rect::new(0.0, 0.0, self.size.0, self.size.1)
    }

    /// Width that is left for the next widget.
    pub fn width(&self) -> f32 {
        self.flow.as_ref().map_or(self.area.w, |f| f.width)
    }

    /// Time since the start.
    pub fn time(&self) -> Duration {
        self.time
    }

    /// Asks for a new picture after `wait`. For things that move.
    pub fn redraw_after(&mut self, wait: Duration) {
        let at = self.time + wait;
        self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
    }

    /// A handle to ask for a new picture from another thread.
    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    /// Hides the window, for an app that goes on in the tray. Then nothing is
    /// drawn, but the screen is still called when a [`Waker`] asks for it, so
    /// that it can call [`Ui::show`]. Called in the first picture, the window
    /// starts hidden. Wayland cannot hide a window, so there it is minimised.
    ///
    /// ```no_run
    /// # let (_send, clicks) = std::sync::mpsc::channel::<()>();
    /// # peechy::run("Tray", move |ui| {
    /// if ui.closing() {
    ///     ui.keep_open();
    ///     ui.hide();
    /// }
    /// if clicks.try_recv().is_ok() {
    ///     ui.show();
    /// }
    /// # }).unwrap();
    /// ```
    pub fn hide(&mut self) {
        self.commands.push(Command::Hide);
    }

    /// Brings the window to the front, also when it was hidden or minimised.
    /// Some systems let only the user choose the front window, and then mark
    /// it in the task bar.
    pub fn show(&mut self) {
        self.commands.push(Command::Show);
    }

    /// Closes the window, without asking.
    pub fn close(&mut self) {
        self.commands.push(Command::Close);
    }

    /// The user wants to close the window, with its button, with keys or
    /// through the system. It closes after this, unless the screen calls
    /// [`Ui::keep_open`].
    pub fn closing(&self) -> bool {
        self.closing
    }

    /// Says no to [`Ui::closing`], for example to ask a question first.
    pub fn keep_open(&mut self) {
        self.keep_open = true;
    }

    /// Widgets in `body` can only be used when `yes` is true.
    pub fn enabled<R>(&mut self, yes: bool, body: impl FnOnce(&mut Ui) -> R) -> R {
        let outside = self.disabled;
        self.disabled |= !yes;
        let result = body(self);
        self.disabled = outside;
        result
    }

    /// Puts text on the clipboard.
    pub fn copy(&mut self, text: &str) {
        self.clipboard.set(text);
    }

    /// The text on the clipboard. Empty when there is none.
    pub fn paste(&mut self) -> String {
        self.clipboard.get()
    }

    /// Puts a picture on the clipboard.
    pub fn copy_image(&mut self, image: &Image) {
        let (w, h) = image.size();
        self.clipboard.set_image(w, h, image.to_rgba());
    }

    /// The picture on the clipboard. None when there is none. In a text field
    /// Ctrl+V is for text, and without text it comes here:
    ///
    /// ```no_run
    /// # let mut photo = None;
    /// # peechy::run("Photo", move |ui| {
    /// if ui.pressed("Ctrl+V") {
    ///     photo = ui.paste_image();
    /// }
    /// # }).unwrap();
    /// ```
    pub fn paste_image(&mut self) -> Option<Image> {
        self.clipboard.image()
    }

    /// Puts files on the clipboard, for a file manager to copy. They have to
    /// exist.
    pub fn copy_files(&mut self, files: &[impl AsRef<Path>]) {
        self.clipboard.set_files(files.iter().map(|f| f.as_ref().to_owned()).collect());
    }

    /// The files on the clipboard, after somebody copied them in a file
    /// manager. Empty when there are none.
    pub fn paste_files(&mut self) -> Vec<PathBuf> {
        self.clipboard.files()
    }

    /// Files that were just dropped on the window. On Wayland this does not
    /// work yet.
    pub fn dropped_files(&self) -> Vec<PathBuf> {
        self.files.clone()
    }

    /// Files are held over the window.
    pub fn files_over(&self) -> bool {
        self.files_over
    }

    /// To draw freely, for example over everything at the end of a screen.
    /// Dialogs, menus and tooltips still come above it.
    pub fn painter(&mut self) -> &mut Painter {
        &mut self.paint
    }

    // ---- For widgets -----------------------------------------------------

    fn name_hash(&self, kind: &str, name: &str, key: Option<u64>) -> u64 {
        let name = if key.is_some() { "" } else { name };
        hash((self.open.last().map(|(id, _)| id.0), self.scope, kind, key, name))
    }

    /// What `id` will give to the next widget.
    pub(crate) fn peek_id(&self, kind: &str, name: &str) -> Id {
        let id = self.name_hash(kind, name, self.next.key);
        same_name(id, self.seen.get(&id).map_or(0, |s| s.0) + 1)
    }

    pub(crate) fn id(&mut self, kind: &str, name: &str) -> Id {
        let key = self.now.key.take();
        let id = self.name_hash(kind, name, key);
        let n = self
            .seen
            .entry(id)
            .or_insert_with(|| (0, cfg!(debug_assertions).then(|| format!("{kind} {name:?}"))));
        n.0 += 1;
        same_name(id, n.0)
    }

    /// Widgets with the same name are counted. When one goes away, the next
    /// one is taken for it. Nothing can know which one it was, so a debug
    /// build says it when the focus was there.
    fn check_names(&mut self) {
        for (id, (was, name)) in &self.seen_before {
            let is = self.seen.get(id).map_or(0, |s| s.0);
            let Some(name) = name.as_ref().filter(|_| is != *was && is > 0 && is.max(*was) > 1) else {
                continue;
            };
            if (1..=*was).any(|n| self.focus == Some(same_name(*id, n))) && !self.said.contains(name) {
                eprintln!(
                    "peechy: there were {was} widgets called {name} in one place and now there are {is}. \
                     The focus may be on the wrong one. Put each in its own ui.scope(key, ..), \
                     with a key that stays with it."
                );
                self.said.push(name.clone());
            }
        }
    }

    /// False behind a dialog, and for what is disabled.
    pub(crate) fn live(&self) -> bool {
        !self.disabled && self.inside == self.modal
    }

    /// Like `node`, for what can be used. Shows it when it is disabled.
    pub(crate) fn widget(&mut self, role: Role, name: &str, r: Rect, actions: &[Action]) -> Node {
        let mut n = self.node(role, name, r);
        if self.disabled {
            n.set_disabled();
            match self.theme.pixel {
                true => self.paint.shade(r, self.behind, 0.6),
                // Not over the border of the group.
                false if role == Role::Switch || self.row.is_some_and(|row| row.0 == r) => {
                    self.paint.wash(r.inset(2.0), self.theme.radius, self.theme.card, 0.62);
                }
                false => {
                    let radius = if role == Role::ListBoxOption { 0.0 } else { self.theme.radius };
                    self.paint.wash(r, radius, self.behind, 0.55);
                }
            }
        } else {
            actions.iter().for_each(|a| n.add_action(*a));
        }
        if let Some(s) = self.now.shortcut.take() {
            n.set_keyboard_shortcut(self.shown(Some(s)));
        }
        n
    }

    pub(crate) fn node(&self, role: Role, name: &str, r: Rect) -> Node {
        let mut n = Node::new(role);
        n.set_bounds(bounds(r));
        if !name.is_empty() {
            n.set_label(name);
        }
        n
    }

    pub(crate) fn add_node(&mut self, id: Id, node: Node) {
        if let Some((_, parent)) = self.open.last_mut() {
            parent.push_child(id);
        }
        self.nodes.push((id, node));
    }

    /// Nodes until `close_node` go inside this one.
    pub(crate) fn open_node(&mut self, id: Id, node: Node) {
        self.open.push((id, node));
    }

    pub(crate) fn edit_node(&mut self, edit: impl FnOnce(&mut Node)) {
        if let Some((_, node)) = self.open.last_mut() {
            edit(node);
        }
    }

    pub(crate) fn close_node(&mut self) {
        if let Some((id, node)) = self.open.pop() {
            self.add_node(id, node);
        }
    }

    pub(crate) fn spot(&mut self, id: Id, rect: Rect, focus: Option<Id>, pointer: Pointer) {
        if self.live() {
            self.always_spot(id, rect, focus, pointer);
        }
    }

    /// Also works behind a dialog, for the buttons of the window.
    pub(crate) fn always_spot(&mut self, id: Id, rect: Rect, focus: Option<Id>, pointer: Pointer) {
        self.spots.push(Spot { id, rect: rect.intersect(self.clip), inside: self.inside, focus, pointer });
    }

    /// Puts the widget in the Tab order.
    pub(crate) fn focusable(&mut self, id: Id, rect: Rect, kind: Kind) {
        if self.live() {
            self.order.push(Stop { id, rect, region: self.region, kind });
        }
    }

    /// Keys are for this widget now.
    pub(crate) fn takes_keys(&self, id: Id) -> bool {
        self.live() && self.focus == Some(id)
    }

    /// The widget was clicked, or Enter or Space was pressed on it, or a
    /// screen reader asked for it.
    pub(crate) fn activated(&mut self, id: Id) -> bool {
        let yes = self.live() && self.always_activated(id);
        if !yes && self.shortcut_hit() {
            self.tap(id);
            return true;
        }
        yes
    }

    /// Also works behind a dialog, for the buttons of the window.
    pub(crate) fn always_activated(&mut self, id: Id) -> bool {
        let yes = match &self.event {
            Some(Event::Release) => self.pressed == Some(id) && self.hover == Some(id),
            Some(Event::Key { key: Key::Enter | Key::Space, repeat: false, mods }) => {
                self.focus == Some(id) && !mods.command && !mods.alt
            }
            _ => self.asked(id, Action::Click).is_some(),
        };
        if yes {
            if matches!(self.event, Some(Event::Key { .. })) {
                self.tap(id);
            }
            self.event = None;
        }
        yes
    }

    /// For a button that works while it is held: true when it goes down, and
    /// then again and again, as with a key.
    pub(crate) fn held(&mut self, id: Id) -> bool {
        if !self.live() || self.pressed != Some(id) {
            return false;
        }
        let wait = match self.event {
            Some(Event::Press { .. }) => HOLD,
            Some(Event::Again) => AGAIN,
            // It is done.
            Some(Event::Release) => {
                self.event = None;
                return false;
            }
            _ => return false,
        };
        self.event = None;
        self.hold = Some((id, self.time + wait));
        self.hover == Some(id)
    }

    /// A request from a screen reader for this widget.
    pub(crate) fn asked(&self, id: Id, action: Action) -> Option<&Option<ActionData>> {
        match &self.event {
            Some(Event::Access(r)) if r.target_node == id && r.action == action => Some(&r.data),
            _ => None,
        }
    }

    pub(crate) fn has_focus(&self, id: Id) -> bool {
        self.active && self.focus == Some(id)
    }

    /// Shows the focus around `r`, if it is on this widget.
    pub(crate) fn ring(&mut self, id: Id, r: Rect) {
        if self.shows_focus(id) {
            let radius = self.theme.radius;
            let radius = if radius > 0.0 { radius + 4.0 } else { 0.0 };
            self.paint.round(r.inset(-4.0), radius, Some(2.0), self.theme.focus);
        }
    }

    pub(crate) fn shows_focus(&self, id: Id) -> bool {
        self.keyboard && self.has_focus(id)
    }

    pub(crate) fn set_clip(&mut self, clip: Rect) {
        self.clip = clip;
        self.paint.set_clip(clip);
    }

    pub(crate) fn scroll_of(&self, id: Id) -> f32 {
        self.scroll.get(&id).copied().unwrap_or(0.0)
    }

    pub(crate) fn scroll_to(&mut self, id: Id, y: f32) {
        self.scroll.insert(id, y.max(0.0));
    }

    /// Scrolls a region and says whether it moved.
    fn scroll_by(&mut self, region: usize, d: f32) -> bool {
        let r = &self.regions[region];
        let id = r.id;
        let old = self.scroll_of(id);
        let new = (old + d).clamp(0.0, (r.content - r.view.h).max(0.0));
        self.scroll.insert(id, new);
        (new - old).abs() > 0.01
    }

    /// Scrolls so that `r` is in view, also when lists are in each other.
    fn reveal(&mut self, mut r: Rect, mut region: Option<usize>) {
        while let Some(i) = region {
            let Region { id, view, edge, .. } = self.regions[i];
            let before = self.scroll_of(id);
            let over = r.y - view.y - if edge == FADE { 8.0 } else { edge };
            let under = r.bottom() - view.bottom() + edge.min(view.h / 3.0);
            if over < 0.0 {
                self.scroll_by(i, over);
            } else if under > 0.0 {
                self.scroll_by(i, under.min(over));
            }
            r.y -= self.scroll_of(id) - before;
            region = self.regions[i].parent;
        }
    }

    /// Scrolls a widget into view, or a line of a list.
    pub(crate) fn bring(&mut self, id: Id) {
        if let Some(&Stop { rect, region, .. }) = self.order.iter().find(|o| o.id == id) {
            self.reveal(rect, region);
        }
    }

    // ---- For the window and tests ----------------------------------------

    /// Handles one event. Says whether a new picture is needed.
    pub(crate) fn event(&mut self, event: Event, screen: Screen) -> bool {
        match &event {
            Event::Move(..) | Event::Leave => {
                let old_pointer = self.pointer;
                self.pointer = match event {
                    Event::Move(x, y) => Some((x, y)),
                    _ => None,
                };
                let old = self.hover;
                self.hover = self.spot_at_pointer().map(|s| s.id);
                // Nothing to do, unless a selection is being dragged.
                let first = !std::mem::replace(&mut self.pointing, true);
                if let Some(m) = &mut self.menu {
                    m.came_from = old_pointer;
                }
                if self.hover != old
                    && let Some(m) = &mut self.menu
                {
                    m.point_at(self.hover, self.pointer);
                }
                if self.pressed.is_none() {
                    return self.hover != old || first;
                }
            }
            Event::Press { clicks } => {
                self.keyboard = false;
                self.entered = false;
                self.pointing = true;
                if let Some(m) = &self.menu
                    && !self.pointer.is_some_and(|p| m.covers(p))
                {
                    // Only closes the menu.
                    self.menu = None;
                    self.pressed = None;
                    return true;
                }
                if let Some(edge) = self.edge() {
                    self.commands.push(Command::Resize(edge));
                    return false;
                }
                let spot = self.spot_at_pointer().map(|s| (s.id, s.focus));
                self.pressed = spot.map(|s| s.0);
                match spot {
                    None if self.in_title() => {
                        match *clicks < 2 {
                            true => self.commands.push(Command::Drag),
                            false if self.native => {}
                            false => self.commands.push(Command::Maximize),
                        }
                        return false;
                    }
                    // The buttons of the window leave the focus alone.
                    Some((_, None)) => {}
                    // A click beside a dialog leaves the focus in it.
                    None if self.modal.is_some() => {}
                    _ => self.focus = spot.and_then(|s| s.1),
                }
            }
            Event::Menu => {
                if self.menu.take().is_some() {
                    // What was behind it can be used again.
                    self.paint.on = false;
                    self.pass(None, screen);
                    self.hover = self.spot_at_pointer().map(|s| s.id);
                }
                if self.in_title() {
                    self.commands.push(Command::Menu);
                    return true;
                }
                self.keyboard = false;
                if let Some(id) = self.spot_at_pointer().and_then(|s| s.focus) {
                    self.focus = Some(id);
                }
            }
            Event::Key { .. } => (self.keyboard, self.pointing) = (true, false),
            Event::FilesOver(over) => self.files_over = *over,
            Event::File(path) => {
                self.files_over = false;
                self.files.push(path.clone());
            }
            Event::Active(active) => {
                self.active = *active;
                if !active {
                    self.pressed = None;
                    self.menu = None;
                }
            }
            Event::Access(r)
                if r.action == Action::Focus && self.order.iter().any(|o| o.id == r.target_node) =>
            {
                self.focus = Some(r.target_node);
            }
            _ => {}
        }
        if matches!(event, Event::Press { .. } | Event::Key { .. } | Event::Menu)
            && let Some(tip) = &mut self.tip
        {
            tip.hidden = true;
        }
        let released = matches!(event, Event::Release);
        let close = matches!(event, Event::Close);
        self.paint.on = false;
        self.pass(Some(event), screen);
        let left = self.event.take();
        if let Some(Event::Key { key, mods, repeat: false }) = left {
            self.hotkey = Some((key, mods));
            self.pass(None, screen);
            if self.hotkey.take().is_none() {
                return true;
            }
        }
        if self.pressed.is_none() || released {
            self.hold = None;
        }
        if released {
            self.pressed = None;
            self.grab = None;
        }
        if let Some((id, c)) = self.edit.take() {
            self.focus = Some(id);
            let used = (self.keyboard, self.pointing);
            self.event(Event::Key { key: Key::Char(c), mods: Mods::CTRL, repeat: false }, screen);
            (self.keyboard, self.pointing) = used;
            return true;
        }
        if self.toast_hit.is_some() {
            // It is drawn after the screen, which now gets to know it.
            self.pass(None, screen);
            self.toast_hit = None;
            return true;
        }
        if close {
            match self.keep_open {
                false => self.commands.push(Command::Close),
                // It has a question, so it has to be seen.
                true if !self.commands.contains(&Command::Hide) => self.commands.push(Command::Show),
                true => {}
            }
        }
        if std::mem::take(&mut self.ask_close) {
            self.event(Event::Close, screen);
            return true;
        }
        left.is_none_or(|e| self.default(&e))
    }

    /// Calls the screen while nobody can see it.
    pub(crate) fn think(&mut self, screen: Screen) {
        self.wake = None;
        self.paint.on = false;
        self.pass(None, screen);
    }

    /// Draws the screen into the pixels.
    pub(crate) fn draw(&mut self, screen: Screen) {
        if self.hold.take_if(|h| h.1 <= self.time).is_some() {
            self.event(Event::Again, screen);
        }
        self.paint.on = true;
        // Again when the first time moved something, for example a scroll
        // position that was too far down.
        for _ in 0..4 {
            self.wake = None;
            let before = (self.scroll.clone(), self.heights.clone(), self.after.clone(), self.hover);
            self.glides.values_mut().for_each(|g| g.seen = false);
            self.pass(None, screen);
            self.hover = self.spot_at_pointer().map(|s| s.id);
            if !self.restyled
                && (&self.scroll, &self.heights, &self.after) == (&before.0, &before.1, &before.2)
                && self.hover == before.3
            {
                break;
            }
        }
        self.glides.retain(|_, g| g.seen);
        if let Some((_, at)) = self.hold {
            self.redraw_after(at.saturating_sub(self.time));
        }
    }

    fn pass(&mut self, event: Option<Event>, screen: Screen) {
        self.keep_open = false;
        self.run(event, screen);
        // When a dialog opened or closed, other widgets can be used now.
        for _ in 0..4 {
            self.files.clear();
            if !self.dialogs_changed() {
                break;
            }
            self.run(None, screen);
        }
        if std::mem::take(&mut self.fresh) {
            let first = self.order.iter().find(|o| o.kind != Kind::Button).or(self.order.first());
            self.focus = first.map(|o| o.id);
        }
        match self.order.iter().position(|o| Some(o.id) == self.focus) {
            Some(i) => self.focus_place = i,
            // The widget is gone. Tab goes on from where it was.
            None => self.focus = None,
        }
    }

    fn dialogs_changed(&mut self) -> bool {
        let top = self.dialogs.last().copied();
        if top == self.modal {
            return false;
        }
        while let Some(&(id, focus, place)) = self.before.last()
            && !self.dialogs.contains(&id)
        {
            (self.focus, self.focus_place) = (focus, place);
            self.fresh = false;
            self.before.pop();
        }
        for &id in &self.dialogs {
            if !self.before.iter().any(|b| b.0 == id) {
                self.before.push((id, self.focus, self.focus_place));
                (self.focus, self.focus_place) = (None, 0);
                self.fresh = true;
            }
        }
        self.modal = top;
        self.pressed = None;
        self.grab = None;
        true
    }

    fn run(&mut self, event: Option<Event>, screen: Screen) {
        self.restyled = false;
        if !self.wanted().same(&self.theme) {
            let new = self.wanted().clone();
            if !new.same_font(&self.theme) {
                self.paint.text = crate::text::Text::new(&new);
                self.paint.hard = new.pixel;
                self.paint.clear_icons();
                self.fields.values_mut().for_each(|f| f.editor.stale = true);
            }
            self.theme = new;
        }
        self.closing = matches!(event, Some(Event::Close));
        self.event = event;
        self.disabled = false;
        self.inside = None;
        (self.next, self.now, self.lines) = Default::default();
        (self.prev, self.page, self.named, self.scope) = Default::default();
        self.behind = self.theme.back;
        self.row = None;
        self.side_title = None;
        self.dialogs.clear();
        self.area = self.window();
        self.region = None;
        self.flow = None;
        self.block = None;
        self.editing = None;
        self.title = None;
        self.ime = None;
        self.spots.clear();
        self.order.clear();
        self.regions.clear();
        self.nodes.clear();
        self.open.clear();
        self.tip_text = None;
        self.show = None;
        if let Some(m) = &mut self.menu {
            m.used = false;
        }
        self.set_clip(self.window());
        self.paint.fill(self.window(), self.theme.back);

        let mut root = self.node(Role::Window, &self.name, self.window());
        root.set_transform(Affine::scale(self.paint.scale.into()));
        self.open.push((ROOT, root));
        if self.frame {
            self.start_frame();
        }
        screen(self);
        self.end_text_menu();
        if self.frame {
            self.end_frame();
        }
        self.overlays();
        while !self.open.is_empty() {
            self.close_node();
        }

        if cfg!(debug_assertions) {
            self.check_names();
        }
        self.seen_before = std::mem::take(&mut self.seen);
        let seen = &self.nodes;
        self.drafts.retain(|id, _| seen.iter().any(|(n, _)| n == id));
        self.fields.retain(|id, _| seen.iter().any(|(n, _)| n == id));
        let regions = &self.regions;
        self.scroll.retain(|id, _| regions.iter().any(|r| r.id == *id));
        self.after = std::mem::take(&mut self.after_now);
        self.heights.retain(|id, _| seen.iter().any(|(n, _)| n == id));
        for i in 0..self.regions.len() {
            self.scroll_by(i, 0.0);
        }
        if let Some((r, region)) = self.show.take() {
            self.reveal(r, Some(region));
        }
        if let Some(top) = self.dialogs.last().copied() {
            self.only_node(top);
        }
    }

    /// Leaves only one node and what is in it, directly in the window.
    fn only_node(&mut self, top: Id) {
        let toast = self.toast.as_ref().map(|t| t.id);
        let mut keep: HashSet<Id> = [ROOT, top].into_iter().chain(toast).collect();
        // A node comes after what is in it, so parents are met first.
        for (id, node) in self.nodes.iter().rev() {
            if *id != ROOT && keep.contains(id) {
                keep.extend(node.children());
            }
        }
        self.nodes.retain(|n| keep.contains(&n.0));
        if let Some((_, root)) = self.nodes.last_mut() {
            root.set_children([top].into_iter().chain(toast).collect::<Vec<_>>());
        }
    }

    /// What an event does when no widget wanted it.
    fn default(&mut self, event: &Event) -> bool {
        match *event {
            Event::Wheel(d) => {
                let at = self.pointer.unwrap_or((-1.0, -1.0));
                let mut region = self.regions.iter().rposition(|r| r.live && r.view.contains(at));
                while let Some(i) = region {
                    if self.scroll_by(i, d) {
                        return true;
                    }
                    region = self.regions[i].parent;
                }
                false
            }
            Event::Key { key: Key::Tab, mods, .. } => {
                let n = self.order.len();
                if n == 0 {
                    return false;
                }
                let i = match (self.focus, mods.shift) {
                    (Some(_), false) => (self.focus_place + 1) % n,
                    (None, false) => self.focus_place % n,
                    (_, true) => (self.focus_place + n - 1) % n,
                };
                let Stop { id, rect, region, .. } = self.order[i];
                self.focus = Some(id);
                self.focus_place = i;
                self.entered = true;
                self.reveal(rect, region);
                true
            }
            Event::Key { key, .. } => {
                let inside = self.order.iter().find(|o| Some(o.id) == self.focus).and_then(|o| o.region);
                let Some(i) = inside.or(self.regions.iter().position(|r| r.live)) else {
                    return true;
                };
                let page = (self.regions[i].view.h - STEP).max(STEP);
                match key {
                    Key::Up => self.scroll_by(i, -STEP),
                    Key::Down => self.scroll_by(i, STEP),
                    Key::PageUp => self.scroll_by(i, -page),
                    Key::PageDown => self.scroll_by(i, page),
                    Key::Home => self.scroll_by(i, f32::MIN),
                    Key::End => self.scroll_by(i, f32::MAX),
                    _ => true,
                };
                true
            }
            Event::Access(ref r) => {
                let region = self.regions.iter().position(|x| x.live && x.id == r.target_node);
                match (r.action, region) {
                    (Action::ScrollDown, Some(i)) => _ = self.scroll_by(i, self.regions[i].view.h),
                    (Action::ScrollUp, Some(i)) => _ = self.scroll_by(i, -self.regions[i].view.h),
                    (Action::Focus | Action::ScrollIntoView, _) => {
                        let found = self.order.iter().find(|o| o.id == r.target_node);
                        if let Some(&Stop { rect, region, .. }) = found {
                            self.reveal(rect, region);
                        }
                    }
                    _ => {}
                }
                true
            }
            _ => true,
        }
    }

    fn spot_at_pointer(&self) -> Option<&Spot> {
        let p = self.pointer?;
        self.spots.iter().rev().find(|s| s.rect.contains(p))
    }

    fn in_title(&self) -> bool {
        self.title.zip(self.pointer).is_some_and(|(t, p)| t.contains(p))
    }

    /// The edge of the window under the pointer. Only with our own title bar.
    fn edge(&self) -> Option<Edge> {
        let (x, y) = self.pointer?;
        if self.maximized || self.native || self.title.is_none() {
            return None;
        }
        let (w, h) = self.size;
        // Corners are easier to hit when they are larger.
        let near = |d: f32| if d < EDGE { 2 } else { i32::from(d < EDGE * 3.0) };
        let (l, r, t, b) = (near(x), near(w - x), near(y), near(h - y));
        let corner = |a: i32, b: i32| a + b >= 3;
        Some(match () {
            () if corner(l, t) => Edge::TopLeft,
            () if corner(r, t) => Edge::TopRight,
            () if corner(l, b) => Edge::BottomLeft,
            () if corner(r, b) => Edge::BottomRight,
            () if l == 2 => Edge::Left,
            () if r == 2 => Edge::Right,
            () if t == 2 => Edge::Top,
            () if b == 2 => Edge::Bottom,
            () => return None,
        })
    }

    pub(crate) fn pointer_shape(&self) -> Pointer {
        match (self.edge(), self.spot_at_pointer()) {
            (Some(e), _) => Pointer::Edge(e),
            (None, Some(s)) => s.pointer,
            (None, None) => Pointer::Arrow,
        }
    }

    /// The whole tree for screen readers.
    pub(crate) fn tree(&self) -> TreeUpdate {
        let mut info = TreeInfo::new(ROOT);
        info.toolkit_name = Some("peechy".into());
        info.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
        TreeUpdate {
            nodes: self.nodes.clone(),
            tree: Some(info),
            tree_id: TreeId::ROOT,
            focus: self.focus.or(self.modal).unwrap_or(ROOT),
        }
    }

    pub(crate) fn save_png(&self, path: &Path) -> Result<(), crate::Error> {
        self.paint.pixels.save_png(path).map_err(|e| crate::Error(e.to_string()))
    }
}
