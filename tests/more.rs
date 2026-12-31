//! Waking, closing, dialogs, disabled widgets, undo, scroll bars and keys.

use accesskit::{Action, ActionData, ActionRequest, Node, NodeId, Role, TreeId};
use peechy::{Command, Event, Headless, Image, Item, Key, Mods, Theme, TitleBar, Ui};
use std::time::Duration;

const NONE: Mods = Mods { shift: false, command: false, word: false, alt: false };
const SHIFT: Mods = Mods { shift: true, ..NONE };
const CTRL: Mods = Mods { command: true, word: true, ..NONE };

/// A state, its screen, and a window that is not there.
struct Test<S> {
    ui: Headless,
    s: S,
    screen: fn(&mut S, &mut Ui),
}

impl<S> Test<S> {
    fn new(w: f32, h: f32, s: S, screen: fn(&mut S, &mut Ui)) -> Self {
        Self::themed(w, h, Theme::pixel(), s, screen)
    }

    fn themed(w: f32, h: f32, theme: Theme, s: S, screen: fn(&mut S, &mut Ui)) -> Self {
        let mut new = Self { ui: Headless::new(w, h, 1.0, theme), s, screen };
        new.draw();
        new
    }

    fn draw(&mut self) {
        self.ui.draw(|ui| (self.screen)(&mut self.s, ui));
    }

    /// Handles it and draws, as a window does.
    fn event(&mut self, e: Event) {
        self.ui.event(e, |ui| (self.screen)(&mut self.s, ui));
        self.draw();
    }

    fn key(&mut self, key: Key, mods: Mods) {
        self.event(Event::Key { key, mods, repeat: false });
    }

    fn write(&mut self, text: &str) {
        for c in text.chars() {
            self.key(if c == ' ' { Key::Space } else { Key::Char(c) }, NONE);
            self.event(Event::Text(c.into()));
        }
    }

    /// The last one, because a dialog comes after its title.
    fn find(&self, name: &str) -> Option<(NodeId, Node)> {
        self.ui.tree().nodes.into_iter().rev().find(|n| n.1.label() == Some(name))
    }

    fn node(&self, name: &str) -> Node {
        self.find(name).unwrap_or_else(|| panic!("no {name}")).1
    }

    fn middle(&self, name: &str) -> (f32, f32) {
        let b = self.node(name).bounds().unwrap();
        (((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
    }

    fn click_at(&mut self, (x, y): (f32, f32)) {
        for e in [Event::Move(x, y), Event::Press { clicks: 1 }, Event::Release] {
            self.event(e);
        }
    }

    fn click(&mut self, name: &str) {
        self.click_at(self.middle(name));
    }

    fn ask(&mut self, target_node: NodeId, action: Action, data: Option<ActionData>) {
        self.event(Event::Access(ActionRequest { action, target_tree: TreeId::ROOT, target_node, data }));
    }

    fn focus(&self) -> String {
        let tree = self.ui.tree();
        let node = tree.nodes.iter().find(|n| n.0 == tree.focus).expect("the focus is in the tree");
        node.1.label().unwrap_or_default().to_owned()
    }
}

// ---- Waking --------------------------------------------------------------

#[test]
fn many_wakes_count_as_one() {
    let mut waker = None;
    let mut ui = Headless::new(200.0, 100.0, 1.0, Theme::pixel());
    ui.draw(|ui| waker = Some(ui.waker()));
    let waker = waker.unwrap();
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let w = waker.clone();
            std::thread::spawn(move || (0..1000).for_each(|_| w.wake()))
        })
        .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    assert_eq!(ui.wakes(), 1);
    // After a picture the next one counts again.
    ui.draw(|_| {});
    waker.wake();
    waker.wake();
    assert_eq!(ui.wakes(), 1);
    // A change while the screen is drawn may have been missed, so it asks.
    ui.draw(|_| waker.wake());
    assert_eq!(ui.wakes(), 1);
    drop(ui);
    waker.wake();
}

// ---- Closing -------------------------------------------------------------

#[derive(Default)]
struct Doc {
    changed: bool,
    asking: bool,
    asked: u32,
}

fn doc(s: &mut Doc, ui: &mut Ui) {
    let icon = Image::from_png(include_bytes!("../examples/demo/logo.png")).unwrap();
    let bar = TitleBar {
        icon: &icon,
        name: "Doc",
        menu: &["One", "Two"],
        buttons: ["Min", "Max", "Back", "Close"],
    };
    ui.title_bar(&bar, &mut 0);
    if ui.closing() {
        s.asked += 1;
        if s.changed {
            ui.keep_open();
            s.asking = true;
        }
    }
    if s.asking {
        let mut stay = false;
        let escape = ui.dialog("Leave?", "It is not saved.", |ui| {
            ui.row_of(2, |ui| {
                if ui.danger("Leave") {
                    ui.close();
                }
                stay = ui.primary("Stay");
            });
        });
        s.asking = !stay && !escape;
    }
}

#[test]
fn the_app_can_say_no_to_closing() {
    let mut t = Test::new(600.0, 400.0, Doc::default(), doc);
    t.event(Event::Close);
    assert_eq!(t.ui.commands(), [Command::Close]);
    assert_eq!(t.s.asked, 1);

    t.s.changed = true;
    t.event(Event::Close);
    assert_eq!(t.ui.commands(), [Command::Show]);
    assert!(t.s.asking);
    t.click("Stay");
    assert_eq!((t.s.asking, t.ui.commands().len()), (false, 0));

    // The button in the title bar asks too, and so does a screen reader.
    t.click("Close");
    assert_eq!(t.ui.commands(), [Command::Show]);
    t.key(Key::Escape, NONE);
    assert!(!t.s.asking);
    let close = t.find("Close").unwrap().0;
    t.ask(close, Action::Click, None);
    assert_eq!((t.s.asked, t.ui.commands()), (4, vec![Command::Show]));
    t.click("Leave");
    assert_eq!(t.ui.commands(), [Command::Close]);
}

#[test]
fn the_window_buttons_work_behind_a_dialog() {
    let mut t = Test::new(600.0, 400.0, Doc { changed: true, ..Default::default() }, doc);
    let (minimize, close) = (t.middle("Min"), t.middle("Close"));
    t.event(Event::Close);
    t.ui.commands();
    t.click_at(minimize);
    assert_eq!(t.ui.commands(), [Command::Minimize]);
    t.click_at(close);
    assert_eq!((t.ui.commands(), t.s.asking), (vec![Command::Show], true));
}

// ---- Dialogs -------------------------------------------------------------

#[derive(Default)]
struct Page {
    clicks: u32,
    on: bool,
    text: String,
    name: String,
    open: bool,
    second: bool,
    escaped: u32,
}

fn page(s: &mut Page, ui: &mut Ui) {
    ui.scroll("Page", |ui| {
        s.clicks += u32::from(ui.button("Before"));
        s.open |= ui.button("Open");
        ui.switch("Switch", "", &mut s.on);
        ui.text_field("Behind", &mut s.text, "");
        ui.space(600.0);
    });
    if s.open {
        let escape = ui.dialog("Rename", "Others see this name.", |ui| {
            ui.text_field("Name", &mut s.name, "");
            ui.space(12.0);
            ui.row_of(2, |ui| {
                s.second |= ui.button("More");
                if ui.primary("Save") {
                    s.open = false;
                }
            });
            if s.second {
                let escape = ui.dialog("Sure?", "", |ui| {
                    if ui.primary("Yes") {
                        s.second = false;
                    }
                });
                s.second &= !escape;
            }
        });
        if escape {
            s.escaped += 1;
            s.open = false;
        }
    }
}

#[test]
fn a_dialog_keeps_the_focus_and_gives_it_back() {
    let mut t = Test::new(600.0, 400.0, Page::default(), page);
    t.key(Key::Tab, NONE);
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Open");
    t.key(Key::Enter, NONE);
    assert_eq!(t.focus(), "Name");
    for name in ["More", "Save", "Name", "More"] {
        t.key(Key::Tab, NONE);
        assert_eq!(t.focus(), name);
    }
    t.key(Key::Tab, SHIFT);
    t.key(Key::Tab, SHIFT);
    assert_eq!(t.focus(), "Save");
    t.write("x");
    t.key(Key::Escape, NONE);
    assert_eq!((t.s.open, t.s.escaped, t.focus().as_str()), (false, 1, "Open"));
    assert_eq!(t.s.name, "");
    // Escape without a dialog is nothing special.
    t.key(Key::Escape, NONE);
    assert_eq!(t.s.escaped, 1);
}

#[test]
fn nothing_behind_a_dialog_can_be_used() {
    let mut t = Test::new(600.0, 400.0, Page::default(), page);
    // Low enough to be beside the dialog.
    let before = t.middle("Before");
    let ids = ["Before", "Switch", "Behind"].map(|n| t.find(n).unwrap().0);
    t.s.open = true;
    t.draw();
    t.click_at(before);
    assert_eq!((t.s.clicks, t.focus().as_str()), (0, "Name"));
    for id in ids {
        t.ask(id, Action::Click, None);
        t.ask(id, Action::Focus, None);
        t.ask(id, Action::SetValue, Some(ActionData::Value("no".into())));
    }
    assert_eq!((t.s.clicks, t.s.on, t.s.text.as_str(), t.focus().as_str()), (0, false, "", "Name"));
    // The page does not move either.
    t.event(Event::Move(before.0, before.1));
    t.event(Event::Wheel(200.0));
    t.key(Key::PageDown, NONE);
    t.s.open = false;
    t.draw();
    assert_eq!(t.node("Page").scroll_y(), Some(0.0));
    t.click("Before");
    assert_eq!(t.s.clicks, 1);
}

#[test]
fn a_screen_reader_sees_only_the_dialog() {
    let mut t = Test::new(600.0, 400.0, Page { open: true, ..Default::default() }, page);
    let dialog = t.node("Rename");
    assert_eq!((dialog.role(), dialog.is_modal()), (Role::Dialog, true));
    assert_eq!(dialog.description(), Some("Others see this name."));
    assert!(t.find("Before").is_none() && t.find("Page").is_none());
    let reader = accesskit_consumer::Tree::new(t.ui.tree(), true);
    assert_eq!(reader.state().active_dialog().unwrap().label().as_deref(), Some("Rename"));

    // With only buttons it is a question, and the last one opened counts.
    t.click("More");
    assert_eq!(t.node("Sure?").role(), Role::AlertDialog);
    assert!(t.find("Rename").is_none());
    accesskit_consumer::Tree::new(t.ui.tree(), true);
}

#[test]
fn a_dialog_can_open_another() {
    let mut t = Test::new(600.0, 400.0, Page { open: true, ..Default::default() }, page);
    t.key(Key::Tab, NONE);
    t.key(Key::Enter, NONE);
    assert_eq!(t.focus(), "Yes");
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Yes");
    // Escape closes only the last one.
    t.key(Key::Escape, NONE);
    assert_eq!((t.s.second, t.s.open, t.focus().as_str()), (false, true, "More"));
    // Both at once.
    t.s.second = true;
    t.draw();
    (t.s.second, t.s.open) = (false, false);
    t.draw();
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Before");
}

#[test]
fn a_dialog_fits_in_every_window() {
    for (w, h) in [(1.0, 1.0), (40.0, 30.0), (200.0, 120.0), (320.0, 160.0), (480.0, 320.0), (2000.0, 90.0)] {
        for scale in [1.0, 1.5, 2.0] {
            let mut t = Test::new(w, h, Page { open: true, ..Default::default() }, page);
            t.ui.resize(w, h, scale);
            t.draw();
            let b = t.node("Rename").bounds().unwrap();
            // The window itself is rounded to whole pixels.
            let (right, bottom) = (f64::from(w) + 0.5, f64::from(h) + 0.5);
            assert!(b.x0 >= 0.0 && b.y0 >= 0.0 && b.x1 <= right && b.y1 <= bottom, "{w} {h} {b:?}");
            for _ in 0..4 {
                t.key(Key::Tab, NONE);
            }
        }
    }
    // All of it can still be reached.
    let mut t = Test::new(320.0, 160.0, Page { open: true, ..Default::default() }, page);
    t.key(Key::Tab, NONE);
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Save");
    let b = t.node("Save").bounds().unwrap();
    assert!(b.y0 >= 0.0 && b.y1 <= 160.0, "{b:?}");
    t.click("Save");
    assert!(!t.s.open);
}

// ---- Disabled ------------------------------------------------------------

#[derive(Default)]
struct Form {
    off: bool,
    count: u32,
    on: bool,
    text: String,
    chosen: Option<usize>,
}

fn form(s: &mut Form, ui: &mut Ui) {
    s.count += u32::from(ui.button("First"));
    ui.enabled(!s.off, |ui| {
        s.count += u32::from(ui.button("Button"));
        ui.switch("Switch", "", &mut s.on);
        s.count += u32::from(ui.choice("Row", "Value"));
        ui.text_field("Field", &mut s.text, "");
        ui.list("List", 100.0, &[Item { text: "Item", detail: "" }], &mut s.chosen);
    });
    s.count += u32::from(ui.button("Last"));
}

#[test]
fn what_is_disabled_cannot_be_used() {
    let all = ["Button", "Switch", "Row", "Field", "List", "Item"];
    let mut t = Test::new(400.0, 600.0, Form::default(), form);
    assert!(all.iter().all(|n| !t.node(n).is_disabled()));
    let bright = t.ui.pixels().2.to_vec();
    t.s.off = true;
    t.draw();
    assert!(t.ui.pixels().2 != bright);
    for name in all {
        let (id, node) = t.find(name).unwrap();
        assert!(node.is_disabled() && !node.supports_action(Action::Click), "{name}");
        t.click(name);
        t.write("x");
        t.ask(id, Action::Click, None);
        t.ask(id, Action::SetValue, Some(ActionData::Value("x".into())));
    }
    assert_eq!((t.s.count, t.s.on, t.s.text.as_str(), t.s.chosen), (0, false, "", None));
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "First");
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Last");
}

#[test]
fn tab_goes_on_from_a_widget_that_became_disabled() {
    let mut t = Test::new(400.0, 600.0, Form::default(), form);
    t.key(Key::Tab, NONE);
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Button");
    t.s.off = true;
    // Also when it was not drawn in between.
    t.key(Key::Enter, NONE);
    assert_eq!(t.s.count, 0);
    t.key(Key::Tab, NONE);
    assert_eq!(t.focus(), "Last");
}

// ---- Undo ----------------------------------------------------------------

fn field(s: &mut String, ui: &mut Ui) {
    ui.text_field("Field", s, "");
}

fn typing() -> Test<String> {
    let mut t = Test::new(400.0, 200.0, String::new(), field);
    t.key(Key::Tab, NONE);
    t
}

#[test]
fn undo_goes_back_by_word_and_redo_forward() {
    let mut t = typing();
    t.write("one two three");
    for text in ["one two ", "one ", "", ""] {
        t.key(Key::Char('z'), CTRL);
        assert_eq!(t.s, text);
    }
    t.key(Key::Char('y'), CTRL);
    assert_eq!(t.s, "one ");
    t.key(Key::Char('z'), Mods { shift: true, ..CTRL });
    assert_eq!(t.s, "one two ");
    // The cursor is back too, and a new change ends redo.
    t.write("2");
    t.key(Key::Char('y'), CTRL);
    assert_eq!(t.s, "one two 2");
}

#[test]
fn undo_keeps_other_changes_apart() {
    let mut t = typing();
    t.write("abcd");
    t.key(Key::Backspace, NONE);
    t.key(Key::Backspace, NONE);
    t.ui.set_clipboard("XY");
    t.key(Key::Char('v'), CTRL);
    t.key(Key::Char('v'), CTRL);
    assert_eq!(t.s, "abXYXY");
    for text in ["abXY", "ab", "abcd", ""] {
        t.key(Key::Char('z'), CTRL);
        assert_eq!(t.s, text);
    }
    // Replacing a selection is one step, and brings the selection back.
    t.write("word");
    t.key(Key::Char('a'), CTRL);
    t.write("new");
    t.key(Key::Char('z'), CTRL);
    assert_eq!(t.s, "word");
    t.write("x");
    assert_eq!(t.s, "x");
}

#[test]
fn a_pause_or_a_moved_cursor_starts_a_new_step() {
    let mut t = typing();
    t.write("ab");
    t.ui.wait(Duration::from_secs(3));
    t.write("cd");
    t.key(Key::Left, NONE);
    t.key(Key::Right, NONE);
    t.write("ef");
    for text in ["abcd", "ab", ""] {
        t.key(Key::Char('z'), CTRL);
        assert_eq!(t.s, text);
    }
}

#[test]
fn undo_works_with_an_input_method_and_a_new_text() {
    let mut t = typing();
    t.write("a");
    t.event(Event::Preedit("に".into(), Some((3, 3))));
    t.key(Key::Char('z'), CTRL);
    t.event(Event::Preedit("にほ".into(), Some((6, 6))));
    t.event(Event::Preedit(String::new(), None));
    t.event(Event::Text("日本".into()));
    assert_eq!(t.s, "a日本");
    t.key(Key::Char('z'), CTRL);
    assert!(t.s == "a" || t.s.is_empty(), "{}", t.s);
    // The app sets another text. Old steps do not fit it.
    t.s = "from the app".into();
    t.draw();
    t.key(Key::Char('z'), CTRL);
    assert_eq!(t.s, "from the app");
}

// ---- Scroll bar ----------------------------------------------------------

fn long(s: &mut Option<usize>, ui: &mut Ui) {
    ui.scroll("Page", |ui| {
        let items: Vec<Item> = (0..50).map(|_| Item { text: "Line", detail: "" }).collect();
        ui.list("List", 200.0, &items, s);
        ui.space(1000.0);
    });
}

#[test]
fn the_scroll_bar_can_be_dragged_and_clicked() {
    let mut t = Test::new(400.0, 300.0, None, long);
    let y = |t: &Test<_>, name: &str| t.node(name).scroll_y().unwrap();
    let max = t.node("Page").scroll_y_max().unwrap();
    // Down by half of the free way, and past the end.
    t.event(Event::Move(393.0, 10.0));
    t.event(Event::Press { clicks: 1 });
    let free = 300.0 - 300.0 * 300.0 / (max + 300.0);
    t.event(Event::Move(393.0, 10.0 + free as f32 / 2.0));
    assert!((y(&t, "Page") - max / 2.0).abs() < 1.0);
    // The pointer may leave the bar while it is held.
    t.event(Event::Move(100.0, 5000.0));
    assert_eq!(y(&t, "Page"), max);
    t.event(Event::Move(100.0, 10.0));
    assert_eq!(y(&t, "Page"), 0.0);
    t.event(Event::Release);
    t.event(Event::Move(100.0, 200.0));
    assert_eq!(y(&t, "Page"), 0.0);

    // Below the bar, then above it.
    t.click_at((393.0, 290.0));
    assert_eq!(y(&t, "Page"), 252.0);
    t.click_at((393.0, 2.0));
    assert_eq!(y(&t, "Page"), 0.0);

    // The bar of the list moves the list, and chooses no line.
    let b = t.node("List").bounds().unwrap();
    t.click_at((b.x1 as f32 - 7.0, b.y1 as f32 - 5.0));
    assert_eq!((y(&t, "List"), y(&t, "Page"), t.s), (152.0, 0.0, None));
}

// ---- Theme and keys ------------------------------------------------------

#[test]
fn a_chosen_row_stays_inside_round_corners() {
    let theme = Theme::plain();
    let back = theme.back.to_be_bytes();
    let mut t = Test::themed(400.0, 300.0, theme, Some(0), long);
    t.draw();
    let b = t.node("List").bounds().unwrap();
    let pixel = |x: f64, y: f64| {
        let i = (y as usize * 400 + x as usize) * 4;
        t.ui.pixels().2[i..i + 3].to_vec()
    };
    assert_eq!(pixel(b.x0, b.y0), back[1..]);
    assert_eq!(pixel(b.x0 + 1.0, b.y0), back[1..]);
    assert_ne!(pixel(b.x0 + 1.0, b.y0 + 20.0), back[1..]);
}

#[test]
fn a_key_keeps_the_focus_when_the_text_changes() {
    fn screen(s: &mut (bool, bool), ui: &mut Ui) {
        let text = if s.1 { "Stop" } else { "Start" };
        let pressed = if s.0 { ui.key("go").button(text) } else { ui.button(text) };
        s.1 ^= pressed;
        ui.button("Other");
    }
    for (keyed, focus) in [(true, "Stop"), (false, "peechy")] {
        let mut t = Test::new(300.0, 200.0, (keyed, false), screen);
        t.key(Key::Tab, NONE);
        t.key(Key::Enter, NONE);
        assert_eq!(t.focus(), focus);
    }
}
