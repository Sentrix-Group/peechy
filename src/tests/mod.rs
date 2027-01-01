//! Tests that look inside, and what they share.

mod fonts;
mod layout;
mod look;
mod more;
mod parts;
mod prose;
mod ui;

use crate::headless::Headless;
use crate::test::{Key, Mods};
use crate::{Event, Theme, Ui, Window};
use accesskit::{Action, ActionData, ActionRequest, Node, NodeId, Role, TreeId};

pub const NONE: Mods = Mods::NONE;
pub const SHIFT: Mods = Mods::SHIFT;
pub const CTRL: Mods = Mods::CTRL;

/// A state, its screen, and a window that is not there.
pub struct Test<S> {
    pub ui: Headless,
    pub s: S,
    screen: fn(&mut S, &mut Ui),
}

impl<S> Test<S> {
    pub fn new(w: f32, h: f32, s: S, screen: fn(&mut S, &mut Ui)) -> Self {
        Self::themed(w, h, Theme::pixel(), s, screen)
    }

    /// With the title bar and the page.
    pub fn framed(w: f32, h: f32, s: S, screen: fn(&mut S, &mut Ui)) -> Self {
        let ui = Headless::new(Window::new("App").size(w, h).theme(Theme::pixel()), 1.0);
        let mut new = Self { ui, s, screen };
        new.draw();
        new
    }

    pub fn themed(w: f32, h: f32, theme: Theme, s: S, screen: fn(&mut S, &mut Ui)) -> Self {
        let mut ui = Headless::new(Window::new("App").size(w, h).theme(theme), 1.0);
        ui.ui.frame = false;
        ui.ui.still = true;
        let mut new = Self { ui, s, screen };
        new.draw();
        new
    }

    pub fn draw(&mut self) {
        self.ui.draw(|ui| (self.screen)(&mut self.s, ui));
    }

    /// Handles it and draws, as a window does.
    pub fn event(&mut self, e: Event) {
        self.ui.event(e, |ui| (self.screen)(&mut self.s, ui));
        self.draw();
    }

    pub fn key(&mut self, key: Key, mods: Mods) {
        self.event(Event::Key { key, mods, repeat: false });
    }

    pub fn write(&mut self, text: &str) {
        for c in text.chars() {
            self.key(if c == ' ' { Key::Space } else { Key::Char(c) }, NONE);
            self.event(Event::Text(c.into()));
        }
    }

    /// The last one, because a dialog comes after its title.
    pub fn find(&self, name: &str) -> Option<(NodeId, Node)> {
        self.ui.tree().nodes.into_iter().rev().find(|n| n.1.label() == Some(name))
    }

    pub fn node(&self, name: &str) -> Node {
        self.find(name).unwrap_or_else(|| panic!("no {name}")).1
    }

    pub fn middle(&self, name: &str) -> (f32, f32) {
        let b = self.node(name).bounds().unwrap();
        (((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
    }

    pub fn click_at(&mut self, (x, y): (f32, f32)) {
        for e in [Event::Move(x, y), Event::Press { clicks: 1 }, Event::Release] {
            self.event(e);
        }
    }

    pub fn click(&mut self, name: &str) {
        self.click_at(self.middle(name));
    }

    pub fn ask(&mut self, target_node: NodeId, action: Action, data: Option<ActionData>) {
        self.event(Event::Access(ActionRequest { action, target_tree: TreeId::ROOT, target_node, data }));
    }

    /// The part that scrolls, without its own name.
    pub fn page(&self) -> Node {
        self.ui.tree().nodes.into_iter().rev().find(|n| n.1.role() == Role::ScrollView).expect("a page").1
    }

    pub fn focus(&self) -> String {
        let tree = self.ui.tree();
        let node = tree.nodes.iter().find(|n| n.0 == tree.focus).expect("the focus is in the tree");
        node.1.label().unwrap_or_default().to_owned()
    }
}
