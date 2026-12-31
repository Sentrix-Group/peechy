//! What happens around the widgets: events, focus, scrolling and the tree for
//! screen readers. The widgets are in `widgets.rs` and `field.rs`.

use crate::field::Field;
use crate::{Event, Key, Painter, Rect, Theme};
use accesskit::{Action, ActionData, Affine, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A widget, known by its kind, its name and what it is in.
pub type Id = NodeId;

pub(crate) const ROOT: Id = NodeId(1);
/// How far arrow keys and one step of the wheel move, in points.
pub(crate) const STEP: f32 = 48.0;
/// Height at the bottom of a scrolling part where its content fades.
pub(crate) const FADE: f32 = 44.0;
/// The edge of the window that changes its size.
const EDGE: f32 = 5.0;

/// What a screen asks of its window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Drag,
    Resize(Edge),
    Minimize,
    Maximize,
    Menu,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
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
struct Spot {
    id: Id,
    rect: Rect,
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
}

pub(crate) enum Clipboard {
    Memory(String),
    System(arboard::Clipboard),
}

impl Clipboard {
    pub fn get(&mut self) -> String {
        match self {
            Self::Memory(s) => s.clone(),
            Self::System(c) => c.get_text().unwrap_or_default(),
        }
    }

    pub fn set(&mut self, text: &str) {
        match self {
            Self::Memory(s) => *s = text.to_owned(),
            // Nothing useful to do when another program holds the clipboard.
            Self::System(c) => _ = c.set_text(text),
        }
    }
}

/// Given to the screen of the app. Holds only what belongs to the picture:
/// focus, pointer, scrolling and the cursor in text. The rest is the app's.
pub struct Ui {
    pub(crate) theme: Theme,
    pub(crate) paint: Painter,
    name: String,
    size: (f32, f32),
    pub(crate) maximized: bool,
    active: bool,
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
    pub(crate) fields: HashMap<Id, Field>,

    // Made again for every picture and every event.
    pub(crate) event: Option<Event>,
    pub(crate) area: Rect,
    pub(crate) clip: Rect,
    /// Inside a row: where the row began, and its height so far.
    pub(crate) row: Option<(f32, f32)>,
    spots: Vec<Spot>,
    order: Vec<(Id, Rect, Option<usize>)>,
    pub(crate) regions: Vec<Region>,
    pub(crate) region: Option<usize>,
    nodes: Vec<(Id, Node)>,
    open: Vec<(Id, Node)>,
    seen: HashMap<u64, u32>,
    files: Vec<PathBuf>,
    pub(crate) title: Option<Rect>,

    // For the window.
    pub(crate) commands: Vec<Command>,
    /// When to draw again, on the clock of `time`.
    pub(crate) wake: Option<Duration>,
    pub(crate) ime: Option<Rect>,
}

pub(crate) type Screen<'a> = &'a mut dyn FnMut(&mut Ui);

impl Ui {
    pub(crate) fn new(name: &str, theme: Theme, clipboard: Clipboard) -> Self {
        Self {
            paint: Painter::new(&theme),
            theme,
            name: name.to_owned(),
            size: (0.0, 0.0),
            maximized: false,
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
            fields: HashMap::new(),
            event: None,
            area: Rect::default(),
            clip: Rect::default(),
            row: None,
            spots: Vec::new(),
            order: Vec::new(),
            regions: Vec::new(),
            region: None,
            nodes: Vec::new(),
            open: Vec::new(),
            seen: HashMap::new(),
            files: Vec::new(),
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
    }

    // ---- For the app -----------------------------------------------------

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The whole window.
    pub fn window(&self) -> Rect {
        Rect::new(0.0, 0.0, self.size.0, self.size.1)
    }

    /// Width that is left for the next widget.
    pub fn width(&self) -> f32 {
        self.area.w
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

    /// Closes the window.
    pub fn close(&mut self) {
        self.commands.push(Command::Close);
    }

    /// Files that were just dropped on the window.
    pub fn dropped_files(&self) -> &[PathBuf] {
        &self.files
    }

    /// Files are held over the window.
    pub fn files_over(&self) -> bool {
        self.files_over
    }

    /// To draw freely, for example over everything at the end of a screen.
    pub fn painter(&mut self) -> &mut Painter {
        &mut self.paint
    }

    /// Takes a place of height `h` and lets the app draw in it. A screen
    /// reader does not see it.
    pub fn canvas(&mut self, h: f32, draw: impl FnOnce(&mut Painter, Rect)) {
        let r = self.take(h);
        draw(&mut self.paint, r);
    }

    pub fn space(&mut self, h: f32) {
        self.take(h);
    }

    // ---- For widgets -----------------------------------------------------

    pub(crate) fn id(&mut self, kind: &str, name: &str) -> Id {
        let mut h = DefaultHasher::new();
        (self.open.last().map(|(id, _)| id.0), kind, name).hash(&mut h);
        let n = self.seen.entry(h.finish()).or_default();
        *n += 1;
        n.hash(&mut h);
        // 0 and 1 are not for widgets.
        NodeId(h.finish().max(2))
    }

    /// The next `h` points from the top of what is left.
    pub(crate) fn take(&mut self, h: f32) -> Rect {
        let r = Rect { h, ..self.area };
        self.area.y += h;
        self.area.h = (self.area.h - h).max(0.0);
        r
    }

    pub(crate) fn node(&self, role: Role, name: &str, r: Rect) -> Node {
        let mut n = Node::new(role);
        n.set_bounds(accesskit::Rect {
            x0: r.x.into(),
            y0: r.y.into(),
            x1: r.right().into(),
            y1: r.bottom().into(),
        });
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
        self.spots.push(Spot { id, rect: rect.intersect(self.clip), focus, pointer });
    }

    /// Puts the widget in the Tab order.
    pub(crate) fn focusable(&mut self, id: Id, rect: Rect) {
        self.order.push((id, rect, self.region));
    }

    /// The widget was clicked, or Enter or Space was pressed on it, or a
    /// screen reader asked for it.
    pub(crate) fn activated(&mut self, id: Id) -> bool {
        let yes = match &self.event {
            Some(Event::Release) => self.pressed == Some(id) && self.hover == Some(id),
            Some(Event::Key { key: Key::Enter | Key::Space, repeat: false, mods }) => {
                self.focus == Some(id) && !mods.command && !mods.alt
            }
            _ => self.asked(id, Action::Click).is_some(),
        };
        if yes {
            self.event = None;
        }
        yes
    }

    /// A request from a screen reader for this widget.
    fn asked(&self, id: Id, action: Action) -> Option<&Option<ActionData>> {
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
        if self.keyboard && self.has_focus(id) {
            let radius = self.theme.radius;
            let radius = if radius > 0.0 { radius + 4.0 } else { 0.0 };
            self.paint.round(r.inset(-4.0), radius, Some(2.0), self.theme.focus);
        }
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
            let (id, view) = (self.regions[i].id, self.regions[i].view);
            let before = self.scroll_of(id);
            let over = r.y - view.y - 8.0;
            let under = r.bottom() - view.bottom() + FADE.min(view.h / 3.0);
            if over < 0.0 {
                self.scroll_by(i, over);
            } else if under > 0.0 {
                self.scroll_by(i, under.min(over));
            }
            r.y -= self.scroll_of(id) - before;
            region = self.regions[i].parent;
        }
    }

    // ---- For the window and tests ----------------------------------------

    /// Handles one event. Says whether a new picture is needed.
    pub(crate) fn event(&mut self, event: Event, screen: Screen) -> bool {
        match &event {
            Event::Move(..) | Event::Leave => {
                self.pointer = match event {
                    Event::Move(x, y) => Some((x, y)),
                    _ => None,
                };
                let old = self.hover;
                self.hover = self.spot_at_pointer().map(|s| s.id);
                // Nothing to do, unless a selection is being dragged.
                if self.pressed.is_none() {
                    return self.hover != old;
                }
            }
            Event::Press { clicks } => {
                self.keyboard = false;
                self.entered = false;
                if let Some(edge) = self.edge() {
                    self.commands.push(Command::Resize(edge));
                    return false;
                }
                let spot = self.spot_at_pointer().map(|s| (s.id, s.focus));
                self.pressed = spot.map(|s| s.0);
                match spot {
                    None if self.in_title() => {
                        let drag = *clicks < 2;
                        self.commands.push(if drag { Command::Drag } else { Command::Maximize });
                        return false;
                    }
                    // The buttons of the window leave the focus alone.
                    Some((_, None)) => {}
                    _ => self.focus = spot.and_then(|s| s.1),
                }
            }
            Event::Menu => {
                if self.in_title() {
                    self.commands.push(Command::Menu);
                }
                return false;
            }
            Event::Key { .. } => self.keyboard = true,
            Event::FilesOver(over) => self.files_over = *over,
            Event::File(path) => {
                self.files_over = false;
                self.files.push(path.clone());
            }
            Event::Active(active) => {
                self.active = *active;
                if !active {
                    self.pressed = None;
                }
            }
            Event::Access(r) if r.action == Action::Focus => self.focus = Some(r.target_node),
            _ => {}
        }
        let released = matches!(event, Event::Release);
        self.paint.on = false;
        self.pass(Some(event), screen);
        let left = self.event.take();
        if released {
            self.pressed = None;
        }
        self.files.clear();
        left.is_none_or(|e| self.default(&e))
    }

    /// Draws the screen into the pixels.
    pub(crate) fn draw(&mut self, screen: Screen) {
        self.paint.on = true;
        // Again when the first time moved something, for example a scroll
        // position that was too far down.
        for _ in 0..3 {
            self.wake = None;
            let scroll = self.scroll.clone();
            let hover = self.hover;
            self.pass(None, screen);
            self.hover = self.spot_at_pointer().map(|s| s.id);
            if self.scroll == scroll && self.hover == hover {
                break;
            }
        }
    }

    fn pass(&mut self, event: Option<Event>, screen: Screen) {
        self.event = event;
        self.area = self.window();
        self.region = None;
        self.row = None;
        self.title = None;
        self.ime = None;
        self.spots.clear();
        self.order.clear();
        self.regions.clear();
        self.nodes.clear();
        self.open.clear();
        self.seen.clear();
        self.set_clip(self.window());
        self.paint.fill(self.window(), self.theme.back);

        let mut root = self.node(Role::Window, &self.name, self.window());
        root.set_transform(Affine::scale(self.paint.scale.into()));
        self.open.push((ROOT, root));
        screen(self);
        while !self.open.is_empty() {
            self.close_node();
        }

        let seen = &self.nodes;
        self.fields.retain(|id, _| seen.iter().any(|(n, _)| n == id));
        let regions = &self.regions;
        self.scroll.retain(|id, _| regions.iter().any(|r| r.id == *id));
        for i in 0..self.regions.len() {
            self.scroll_by(i, 0.0);
        }
        match self.order.iter().position(|o| Some(o.0) == self.focus) {
            Some(i) => self.focus_place = i,
            // The widget is gone. Tab goes on from where it was.
            None => self.focus = None,
        }
    }

    /// What an event does when no widget wanted it.
    fn default(&mut self, event: &Event) -> bool {
        match *event {
            Event::Wheel(d) => {
                let at = self.pointer.unwrap_or((-1.0, -1.0));
                let mut region = self.regions.iter().rposition(|r| r.view.contains(at));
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
                let (id, rect, region) = self.order[i];
                self.focus = Some(id);
                self.focus_place = i;
                self.entered = true;
                self.reveal(rect, region);
                true
            }
            Event::Key { key, .. } => {
                let inside = self.order.iter().find(|o| Some(o.0) == self.focus).and_then(|o| o.2);
                let Some(i) = inside.or((!self.regions.is_empty()).then_some(0)) else {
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
                let region = self.regions.iter().position(|x| x.id == r.target_node);
                match (r.action, region) {
                    (Action::ScrollDown, Some(i)) => _ = self.scroll_by(i, self.regions[i].view.h),
                    (Action::ScrollUp, Some(i)) => _ = self.scroll_by(i, -self.regions[i].view.h),
                    (Action::Focus | Action::ScrollIntoView, _) => {
                        let found = self.order.iter().find(|o| o.0 == r.target_node);
                        if let Some(&(_, rect, region)) = found {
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
        if self.maximized || self.title.is_none() {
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
            focus: self.focus.unwrap_or(ROOT),
        }
    }

    pub(crate) fn save_png(&self, path: &Path) -> Result<(), crate::Error> {
        self.paint.pixels.save_png(path).map_err(|e| crate::Error(e.to_string()))
    }
}
