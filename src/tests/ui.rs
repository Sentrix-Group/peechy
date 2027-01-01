//! Feeds events to screens without a window.

use super::{CTRL, NONE, SHIFT};
use crate::headless::Headless;
use crate::test::{Key, Mods};
use crate::ui::{Command, Edge};
use crate::{Event, Item, Theme, Ui, Window};
use accesskit::{Action, ActionData, ActionRequest, Node, NodeId, Role, Toggled, TreeId};
use std::time::Duration;

/// A screen with one of every widget, and what it holds.
struct Kit {
    menu: usize,
    on: bool,
    text: String,
    chosen: Option<usize>,
    items: Vec<String>,
    count: u32,
    opened: u32,
    moving: bool,
}

impl Kit {
    fn new() -> Self {
        let items = (0..100).map(|i| format!("Line {i}")).collect();
        Self {
            menu: 0,
            on: false,
            text: "hello".into(),
            chosen: None,
            items,
            count: 0,
            opened: 0,
            moving: false,
        }
    }

    fn screen(&mut self, ui: &mut Ui) {
        ui.title_tabs(&["One", "Two", "Three"], &mut self.menu);
        ui.heading("Things");
        ui.note("A note").switch("Sound", &mut self.on);
        self.opened += u32::from(ui.open_row("Language", "English"));
        ui.hint("Your name").text_field("Name", &mut self.text);
        ui.height(140.0)
            .list("Files", self.items.len(), &mut self.chosen, |i| Item::new(&self.items[i]).detail("1 KB"));
        ui.row(|ui| {
            self.count += u32::from(ui.primary("Add"));
            self.moving ^= ui.button("Move");
        });
        ui.progress("Done", 0.25);
        ui.status("The end");
        if self.moving {
            ui.redraw_after(Duration::from_millis(33));
        }
    }
}

fn window(w: f32, h: f32, theme: Theme) -> Window {
    Window::new("Kit").size(w, h).theme(theme)
}

/// The screen with its state, to keep the tests short.
struct Test {
    ui: Headless,
    kit: Kit,
}

impl Test {
    fn new() -> Self {
        Self::sized(700.0, 900.0, 1.0)
    }

    fn sized(w: f32, h: f32, scale: f32) -> Self {
        let mut new = Self { ui: Headless::new(window(w, h, Theme::pixel()), scale), kit: Kit::new() };
        new.draw();
        new
    }

    fn draw(&mut self) {
        self.ui.draw(|ui| self.kit.screen(ui));
    }

    fn event(&mut self, e: Event) -> bool {
        self.ui.event(e, |ui| self.kit.screen(ui))
    }

    fn key(&mut self, key: Key, mods: Mods) {
        self.event(Event::Key { key, mods, repeat: false });
        self.draw();
    }

    fn type_text(&mut self, text: &str) {
        self.event(Event::Text(text.into()));
        self.draw();
    }

    fn node(&self, name: &str) -> (NodeId, Node) {
        let tree = self.ui.tree();
        tree.nodes.into_iter().find(|(_, n)| n.label() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
    }

    /// Clicks in the middle of a widget, found in the tree.
    fn click(&mut self, name: &str) {
        let b = self.node(name).1.bounds().unwrap();
        self.click_at(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    }

    fn click_at(&mut self, x: f32, y: f32) {
        for e in [Event::Move(x, y), Event::Press { clicks: 1 }, Event::Release] {
            self.event(e);
        }
        self.draw();
    }

    fn focus(&self) -> String {
        let tree = self.ui.tree();
        let node = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
        node.1.label().unwrap_or_default().to_owned()
    }

    fn tabs(&self) -> NodeId {
        self.ui.tree().nodes.iter().find(|n| n.1.role() == Role::TabList).unwrap().0
    }

    fn focus_on(&mut self, name: &str) {
        for _ in 0..20 {
            if self.focus() == name {
                return;
            }
            self.key(Key::Tab, NONE);
        }
        panic!("Tab does not reach {name}");
    }

    fn ask(&mut self, name: &str, action: Action, data: Option<ActionData>) {
        let target_node = self.node(name).0;
        self.event(Event::Access(ActionRequest { action, target_tree: TreeId::ROOT, target_node, data }));
        self.draw();
    }

    /// Start and end of the selection, counted in letters.
    fn selection(&self) -> (usize, usize) {
        let s = *self.node("Name").1.text_selection().unwrap();
        (s.anchor.character_index, s.focus.character_index)
    }

    /// How far a list is, or the page of a tab.
    fn scroll(&self, name: &str) -> f64 {
        let nodes = self.ui.tree().nodes;
        let mut found = nodes.iter().filter(|n| n.1.label() == Some(name));
        found.find_map(|n| n.1.scroll_y()).unwrap()
    }
}

#[test]
fn clicks_reach_widgets_at_every_scale() {
    for scale in [1.0, 1.5, 2.0] {
        let mut t = Test::sized(700.0, 900.0, scale);
        t.click("Sound");
        assert!(t.kit.on);
        t.click("Sound");
        assert!(!t.kit.on);
        t.click("Add");
        t.click("Language");
        t.click("Two");
        t.click("Line 1");
        assert_eq!((t.kit.count, t.kit.opened, t.kit.menu, t.kit.chosen), (1, 1, 1, Some(1)));
        let (w, h, pixels) = t.ui.pixels();
        assert_eq!((w, h), ((700.0 * scale) as u32, (900.0 * scale) as u32));
        assert!(pixels.chunks(4).all(|p| p[3] == 255));
    }
}

#[test]
fn a_press_that_leaves_the_button_is_no_click() {
    let mut t = Test::new();
    let b = t.node("Add").1.bounds().unwrap();
    t.event(Event::Move(b.x0 as f32 + 5.0, b.y0 as f32 + 5.0));
    t.event(Event::Press { clicks: 1 });
    t.event(Event::Move(5.0, 300.0));
    t.event(Event::Release);
    assert_eq!(t.kit.count, 0);
}

#[test]
fn tab_goes_through_all_and_back() {
    let mut t = Test::new();
    let all = ["Kit", "Sound", "Language", "Name", "Files", "Add", "Move"];
    for name in all.iter().chain(&all[..1]) {
        t.key(Key::Tab, NONE);
        assert_eq!(t.focus(), *name);
    }
    for name in all.iter().rev() {
        t.key(Key::Tab, SHIFT);
        assert_eq!(t.focus(), *name);
    }
}

#[test]
fn enter_space_and_arrows_work() {
    let mut t = Test::new();
    // The window has the same name as its tabs.
    t.key(Key::Tab, NONE);
    t.key(Key::Right, NONE);
    t.key(Key::Right, NONE);
    assert_eq!((t.kit.menu, t.ui.tree().focus), (2, t.tabs()));
    t.key(Key::Left, NONE);
    assert_eq!(t.kit.menu, 1);
    t.focus_on("Sound");
    t.key(Key::Space, NONE);
    assert!(t.kit.on);
    t.focus_on("Add");
    t.key(Key::Enter, NONE);
    t.key(Key::Space, NONE);
    // A key that is held down presses once.
    t.event(Event::Key { key: Key::Enter, mods: NONE, repeat: true });
    assert_eq!(t.kit.count, 2);
}

#[test]
fn the_focus_is_visible_only_with_the_keyboard() {
    let white = |t: &Test| t.ui.pixels().2.chunks(4).filter(|p| p[..3] == [255; 3]).count();
    let mut t = Test::new();
    t.click("Add");
    let before = white(&t);
    t.key(Key::Tab, SHIFT);
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Add");
    assert!(white(&t) > before + 200);
}

#[test]
fn a_list_scrolls_with_the_wheel_and_keys() {
    let mut t = Test::new();
    let b = t.node("Files").1.bounds().unwrap();
    t.event(Event::Move(b.x0 as f32 + 20.0, b.y0 as f32 + 20.0));
    assert!(t.event(Event::Wheel(100.0)));
    t.draw();
    assert_eq!(t.scroll("Files"), 100.0);
    assert!(t.event(Event::Wheel(1e6)));
    t.draw();
    assert_eq!(t.scroll("Files"), 100.0 * 46.0 - 140.0);
    // At the end nothing moves, so nothing has to be drawn.
    assert!(!t.event(Event::Wheel(100.0)));

    t.focus_on("Files");
    t.key(Key::Home, NONE);
    assert_eq!((t.kit.chosen, t.scroll("Files")), (Some(0), 0.0));
    for _ in 0..5 {
        t.key(Key::Down, NONE);
    }
    assert_eq!(t.kit.chosen, Some(5));
    t.key(Key::PageDown, NONE);
    assert_eq!(t.kit.chosen, Some(8));
    t.key(Key::End, NONE);
    assert_eq!(t.kit.chosen, Some(99));
    let (line, list) = (t.node("Line 99").1.bounds().unwrap(), t.node("Files").1.bounds().unwrap());
    assert!(line.y0 >= list.y0 && line.y1 <= list.y1);
}

#[test]
fn a_list_can_become_shorter() {
    let mut t = Test::new();
    t.focus_on("Files");
    t.key(Key::End, NONE);
    t.kit.items.truncate(2);
    t.draw();
    assert_eq!(t.scroll("Files"), 0.0);
    t.kit.items.clear();
    t.key(Key::Down, NONE);
}

#[test]
fn tab_brings_a_widget_into_view() {
    let mut t = Test::sized(500.0, 260.0, 1.0);
    t.focus_on("Move");
    let b = t.node("Move").1.bounds().unwrap();
    assert!(b.y0 >= 48.0 && b.y1 <= 260.0, "{b:?}");
    t.focus_on("Sound");
    let b = t.node("Sound").1.bounds().unwrap();
    assert!(b.y0 >= 48.0 && b.y1 <= 260.0, "{b:?}");
}

#[test]
fn text_can_be_typed_and_selected() {
    let mut t = Test::new();
    t.focus_on("Name");
    // Coming in with Tab selects all, so typing replaces it.
    assert_eq!(t.selection(), (0, 5));
    t.type_text("one two");
    assert_eq!(t.kit.text, "one two");
    t.key(Key::Left, CTRL);
    t.type_text("and ");
    assert_eq!(t.kit.text, "one and two");
    t.key(Key::Home, NONE);
    t.key(Key::Right, SHIFT);
    t.key(Key::Right, SHIFT);
    assert_eq!(t.selection(), (0, 2));
    t.key(Key::Delete, NONE);
    assert_eq!(t.kit.text, "e and two");
    t.key(Key::End, NONE);
    t.key(Key::Backspace, CTRL);
    assert_eq!(t.kit.text, "e and ");
    // Space types a space here and presses nothing.
    t.key(Key::Space, NONE);
    t.key(Key::Enter, NONE);
    assert_eq!(t.kit.text, "e and ");
}

#[test]
fn text_can_be_copied_cut_and_pasted() {
    let mut t = Test::new();
    t.focus_on("Name");
    t.key(Key::Char('c'), CTRL);
    assert_eq!(t.ui.clipboard(), "hello");
    t.key(Key::End, NONE);
    // Nothing is selected, so the clipboard stays.
    t.key(Key::Char('x'), CTRL);
    t.key(Key::Char('v'), CTRL);
    assert_eq!(t.kit.text, "hellohello");
    t.key(Key::Char('a'), CTRL);
    t.key(Key::Char('x'), CTRL);
    assert_eq!((t.kit.text.as_str(), t.ui.clipboard().as_str()), ("", "hellohello"));
    t.ui.set_clipboard("two\r\nlines\u{7}\n");
    t.key(Key::Char('v'), CTRL);
    assert_eq!(t.kit.text, "two lines");
}

#[test]
fn letters_of_several_code_points_stay_whole() {
    // A family, a flag, and an e with a separate accent.
    let family = "👨\u{200d}👩\u{200d}👧";
    let flag = "🇮🇩";
    let accent = "e\u{301}";
    let mut t = Test::new();
    t.focus_on("Name");
    t.type_text(&format!("a{family}{flag}{accent}b"));
    assert_eq!(t.selection(), (5, 5));
    let run = t.ui.tree().nodes.into_iter().find(|n| n.1.role() == Role::TextRun).unwrap().1;
    let lengths = [1, family.len() as u8, flag.len() as u8, 3, 1];
    assert_eq!(run.character_lengths(), lengths);
    for at in [4, 3, 2, 1, 0] {
        t.key(Key::Left, NONE);
        assert_eq!(t.selection(), (at, at));
    }
    t.key(Key::Right, NONE);
    t.key(Key::Delete, NONE);
    assert_eq!(t.kit.text, format!("a{flag}{accent}b"));
    t.key(Key::Right, NONE);
    t.key(Key::Backspace, NONE);
    assert_eq!(t.kit.text, format!("a{accent}b"));
    t.type_text("1\u{fe0f}\u{20e3}");
    t.key(Key::Backspace, NONE);
    assert_eq!(t.kit.text, format!("a{accent}b"));
}

#[test]
fn the_mouse_places_the_cursor_and_selects() {
    let mut t = Test::new();
    t.kit.text = "one two".into();
    t.draw();
    let b = t.node("Name").1.bounds().unwrap();
    // A letter is 8.4 points wide, and the text starts 14 points in.
    let at = |n: f32| Event::Move(b.x0 as f32 + 14.0 + 8.4 * n, b.y0 as f32 + 24.0);
    t.event(at(2.0));
    t.event(Event::Press { clicks: 1 });
    t.event(at(5.0));
    t.event(Event::Release);
    t.draw();
    assert_eq!(t.selection(), (2, 5));
    // The button is up, so the selection stays.
    t.event(at(1.0));
    assert_eq!(t.selection(), (2, 5));
    t.event(at(5.5));
    t.event(Event::Press { clicks: 2 });
    t.event(Event::Release);
    t.type_text("2");
    assert_eq!(t.kit.text, "one 2");
}

#[test]
fn an_input_method_can_write() {
    let mut t = Test::new();
    t.focus_on("Name");
    t.key(Key::End, NONE);
    t.event(Event::Preedit("にほ".into(), Some((6, 6))));
    t.draw();
    // Not ready yet, so the app does not have it.
    assert_eq!(t.kit.text, "hello");
    assert_eq!(t.node("Name").1.value(), Some("helloにほ"));
    t.event(Event::Preedit(String::new(), None));
    t.type_text("日本");
    assert_eq!(t.kit.text, "hello日本");
    // A cursor in the middle of a letter does no harm.
    t.event(Event::Preedit("に".into(), Some((1, 1))));
    t.key(Key::Tab, NONE);
    assert_eq!(t.node("Name").1.value(), Some("hello日本"));
}

#[test]
fn long_text_keeps_the_cursor_in_view() {
    let mut t = Test::sized(320.0, 900.0, 1.5);
    t.focus_on("Name");
    t.type_text(&"wide ".repeat(40));
    let place = |t: &Test| {
        let tree = t.ui.tree();
        let run = tree.nodes.into_iter().find(|n| n.1.role() == Role::TextRun).unwrap().1;
        run.character_positions().unwrap().to_vec()
    };
    let p = place(&t);
    assert!(p[0] < 0.0 && *p.last().unwrap() < 250.0);
    t.key(Key::Home, NONE);
    assert_eq!(place(&t)[0], 0.0);
}

#[test]
fn the_tree_has_roles_names_and_states() {
    let mut t = Test::new();
    t.kit.on = true;
    t.kit.chosen = Some(1);
    t.draw();
    let role = |name| t.node(name).1.role();
    let page = t.ui.tree().nodes.into_iter().find(|n| n.1.role() == Role::ScrollView).unwrap().1;
    assert_eq!(page.label(), Some("One"));
    assert_eq!(role("Kit"), Role::TabList);
    assert_eq!(role("One"), Role::Tab);
    assert_eq!(role("Close"), Role::Button);
    assert_eq!(role("Things"), Role::Heading);
    assert_eq!(role("Sound"), Role::Switch);
    assert_eq!(role("Language"), Role::Button);
    assert_eq!(role("Name"), Role::TextInput);
    assert_eq!(role("Files"), Role::ListBox);
    assert_eq!(role("Add"), Role::Button);
    assert_eq!(role("Done"), Role::ProgressIndicator);
    assert_eq!(t.node("One").1.is_selected(), Some(true));
    assert_eq!(t.node("Sound").1.toggled(), Some(Toggled::True));
    assert_eq!(t.node("Sound").1.description(), Some("A note"));
    assert_eq!(t.node("Language").1.description(), Some("English"));
    assert_eq!(t.node("Name").1.value(), Some("hello"));
    assert_eq!(t.node("Done").1.numeric_value(), Some(25.0));
    let (id, line) = t.node("Line 1");
    assert_eq!(
        (line.is_selected(), line.position_in_set(), line.size_of_set()),
        (Some(true), Some(2), Some(100))
    );
    assert_eq!(t.node("Files").1.active_descendant(), Some(id));

    // Only lines in view are in the tree, and every node has one parent.
    let tree = t.ui.tree();
    assert!(tree.nodes.len() < 40);
    let mut children: Vec<_> = tree.nodes.iter().flat_map(|n| n.1.children()).collect();
    children.sort();
    let n = children.len();
    children.dedup();
    assert_eq!((children.len(), n), (n, tree.nodes.len() - 1));
}

#[test]
fn a_screen_reader_can_follow_and_act() {
    let mut t = Test::new();
    // Panics when the tree is not right.
    let mut reader = accesskit_consumer::Tree::new(t.ui.tree(), true);
    struct Quiet;
    impl accesskit_consumer::TreeChangeHandler for Quiet {
        fn node_added(&mut self, _: &accesskit_consumer::NodeRef) {}
        fn node_updated(&mut self, _: &accesskit_consumer::NodeRef, _: &accesskit_consumer::NodeRef) {}
        fn focus_moved(
            &mut self,
            _: Option<&accesskit_consumer::NodeRef>,
            _: Option<&accesskit_consumer::NodeRef>,
        ) {
        }
        fn node_removed(&mut self, _: &accesskit_consumer::NodeRef) {}
    }
    t.ask("Sound", Action::Click, None);
    t.ask("Add", Action::Click, None);
    t.ask("Line 2", Action::Click, None);
    assert_eq!((t.kit.on, t.kit.count, t.kit.chosen), (true, 1, Some(2)));
    t.ask("Name", Action::Focus, None);
    assert_eq!(t.focus(), "Name");
    reader.update_and_process_changes(t.ui.tree(), &mut Quiet);
    assert_eq!(reader.state().focus().unwrap().label().as_deref(), Some("Name"));
    t.ask("Name", Action::SetValue, Some(ActionData::Value("new\nname".into())));
    assert_eq!(t.kit.text, "new name");
    t.ask("Files", Action::ScrollDown, None);
    assert_eq!(t.scroll("Files"), 140.0);
    t.ask("Close", Action::Click, None);
    assert_eq!(t.ui.commands(), [Command::Close]);
    reader.update_and_process_changes(t.ui.tree(), &mut Quiet);
}

#[test]
fn the_title_bar_moves_and_sizes_the_window() {
    let mut t = Test::new();
    let press = |t: &mut Test, x, y, clicks| {
        t.event(Event::Move(x, y));
        t.event(Event::Press { clicks });
        t.event(Event::Release);
        t.ui.commands()
    };
    assert_eq!(press(&mut t, 160.0, 24.0, 1), [Command::Drag]);
    assert_eq!(press(&mut t, 160.0, 24.0, 2), [Command::Maximize]);
    assert_eq!(press(&mut t, 1.0, 400.0, 1), [Command::Resize(Edge::Left)]);
    assert_eq!(press(&mut t, 698.0, 890.0, 1), [Command::Resize(Edge::BottomRight)]);
    assert_eq!(press(&mut t, 400.0, 1.0, 1), [Command::Resize(Edge::Top)]);
    for (name, command) in
        [("Minimize", Command::Minimize), ("Maximize", Command::Maximize), ("Close", Command::Close)]
    {
        t.click(name);
        assert_eq!(t.ui.commands(), [command]);
    }
}

#[test]
fn a_small_window_does_no_harm() {
    for (w, h) in [(1.0, 1.0), (30.0, 20.0), (120.0, 80.0), (320.0, 60.0), (2000.0, 50.0)] {
        for scale in [1.0, 1.5, 2.0] {
            let mut t = Test::sized(w, h, scale);
            for _ in 0..8 {
                t.key(Key::Tab, NONE);
                t.key(Key::Down, NONE);
            }
            t.type_text("x");
            t.click_at(w / 2.0, h / 2.0);
            t.event(Event::Wheel(50.0));
            t.draw();
        }
    }
}

#[test]
fn size_and_scale_can_change() {
    let mut t = Test::sized(700.0, 300.0, 1.0);
    t.event(Event::Move(300.0, 200.0));
    t.event(Event::Wheel(1e6));
    t.draw();
    assert!(t.scroll("One") > 0.0);
    t.ui.resize(700.0, 1000.0, 2.0);
    t.draw();
    assert_eq!(t.scroll("One"), 0.0);
    assert_eq!(t.ui.pixels().0, 1400);
    t.click("Add");
    assert_eq!(t.kit.count, 1);
}

#[test]
fn nothing_is_drawn_without_a_reason() {
    let mut t = Test::new();
    assert_eq!(t.ui.next_draw(), None);
    let b = t.node("Sound").1.bounds().unwrap();
    let y = b.y0 as f32 + 10.0;
    assert!(t.event(Event::Move(100.0, y)));
    // Still on the same widget.
    assert!(!t.event(Event::Move(130.0, y)));
    t.click("Move");
    assert_eq!(t.ui.next_draw(), Some(Duration::from_millis(33)));
    t.click("Move");
    assert_eq!(t.ui.next_draw(), None);
}

#[test]
fn the_same_screen_gives_the_same_picture() {
    let (mut a, mut b) = (Test::new(), Test::new());
    a.draw();
    assert!(a.ui.pixels() == b.ui.pixels());
    b.click("Sound");
    assert!(a.ui.pixels() != b.ui.pixels());
}

#[test]
fn another_theme_works_with_the_same_screen() {
    let mut kit = Kit::new();
    let mut ui = Headless::new(window(700.0, 900.0, Theme::light()), 1.0);
    ui.draw(|ui| kit.screen(ui));
    assert_eq!(ui.pixels().2[(890 * 700 + 5) * 4..][..3], Theme::light().back.0);
}
