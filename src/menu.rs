//! Menus and the lists of a dropdown: what opens over the screen and closes
//! after one choice.

use crate::layout::hash;
use crate::motion::Part;
use crate::ui::{Id, Kind, Pointer};
use crate::{Align, Event, Icon, Rect, Style, Ui, test::Key};
use accesskit::{Action, HasPopup, NodeId, Role, Toggled};
use std::time::Duration;

/// Letters typed within this time are one word to jump to.
const WORD: Duration = Duration::from_secs(1);
/// Lines of a dropdown that are in view at most. Half a line more shows that
/// there is more.
const LINES: f32 = 10.5;
/// A line between groups.
const RULE: f32 = 11.0;

/// Where a menu opens.
#[derive(Clone, Copy)]
pub(crate) enum Place {
    At(f32, f32),
    /// Below this, or above it when there is more room. With `true` it ends
    /// at the right edge of it and not at the left.
    Below(Rect, bool),
    /// Beside a line of this menu.
    Beside(Rect, Rect),
}

/// A line of a menu.
#[derive(Default)]
pub(crate) struct Line {
    text: String,
    on: bool,
    icon: Option<Icon>,
    keys: String,
    check: Option<bool>,
    sub: Option<Vec<Line>>,
    rule: bool,
}

impl Line {
    fn can(&self) -> bool {
        self.on && !self.rule
    }
}

/// An open menu, or one that opened from it.
struct Level {
    id: Id,
    rect: Rect,
    active: Option<usize>,
}

/// The menu that is open.
pub(crate) struct Menu {
    owner: Id,
    pub id: Id,
    place: Place,
    levels: Vec<Level>,
    items: Vec<Line>,
    name: String,
    /// The list of a dropdown, with one line that is chosen.
    list: bool,
    /// The screen still has it. Known again for every picture.
    pub used: bool,
    /// A key moved it, so the active line has to come into view.
    follow: bool,
    /// Opened with a key, so it starts on its first line.
    first: bool,
    typed: (String, Duration),
    /// Where the pointer was before it moved.
    pub came_from: Option<(f32, f32)>,
}

/// The lines of a menu while the app names them.
#[derive(Default)]
pub(crate) struct Lines {
    /// The menu, and the ones in it that are not ready.
    stack: Vec<Vec<Line>>,
    path: Vec<usize>,
    chosen: Option<(Vec<usize>, String)>,
}

/// The text that was just added, for its own lines in a menu.
pub(crate) struct Editing {
    owner: Id,
    inside: Option<Id>,
    clip: Rect,
    /// It can be changed.
    field: bool,
    /// Something is selected that can be copied.
    some: bool,
    /// It has text.
    any: bool,
}

fn item_id(level: Id, i: usize) -> Id {
    NodeId(level.0.wrapping_add(1 + i as u64))
}

impl Menu {
    fn new(owner: Id, place: Place, name: &str, by_key: bool) -> Self {
        let id = NodeId(owner.0 ^ (1 << 61));
        Self {
            owner,
            id,
            place,
            levels: vec![Level { id, rect: Rect::default(), active: None }],
            items: Vec::new(),
            name: name.to_owned(),
            list: false,
            used: false,
            follow: false,
            first: by_key,
            typed: Default::default(),
            came_from: None,
        }
    }

    pub fn covers(&self, p: (f32, f32)) -> bool {
        self.levels.iter().any(|l| l.rect.contains(p))
    }

    /// The lines of an open menu.
    fn lines(&self, depth: usize) -> &[Line] {
        let mut lines = &self.items[..];
        for l in &self.levels[..depth] {
            let line = l.active.and_then(|i| lines.get(i));
            lines = line.and_then(|l| l.sub.as_deref()).unwrap_or_default();
        }
        lines
    }

    fn deepest(&self) -> usize {
        self.levels.len() - 1
    }

    fn active(&self) -> Option<usize> {
        self.levels[self.deepest()].active
    }

    fn set_active(&mut self, active: Option<usize>) {
        let d = self.deepest();
        self.levels[d].active = active;
    }

    /// Opens the menu of the active line, if it has one.
    fn open_sub(&mut self, by_key: bool) -> bool {
        let d = self.deepest();
        let Some(i) =
            self.active().filter(|i| self.lines(d).get(*i).is_some_and(|l| l.can() && l.sub.is_some()))
        else {
            return false;
        };
        let id = NodeId(hash((self.levels[d].id.0, i)).max(2));
        self.levels.push(Level { id, rect: Rect::default(), active: None });
        if by_key {
            self.set_active(self.step(true, 1));
        }
        true
    }

    /// The pointer came on another line, or left them all.
    pub fn point_at(&mut self, hover: Option<Id>, pointer: Option<(f32, f32)>) {
        let found = (0..self.levels.len()).rev().find_map(|d| {
            let id = self.levels[d].id;
            (0..self.lines(d).len()).find(|i| Some(item_id(id, *i)) == hover).map(|i| (d, i))
        });
        let Some((d, i)) = found else { return };
        // On its way to the menu beside it, the pointer goes over other
        // lines. Those do not count.
        if let (Some(open), Some(a), Some(b)) = (self.levels.get(d + 1), self.came_from, pointer)
            && self.levels[d].active != Some(i)
        {
            let r = open.rect;
            let side = if r.x > self.levels[d].rect.x { r.x } else { r.right() };
            let part = (b.0 - a.0) / (side - a.0);
            let y = |to: f32| a.1 + (to - a.1) * part;
            if part > 0.0 && b.1 >= y(r.y) - 1.0 && b.1 <= y(r.bottom()) + 1.0 {
                return;
            }
        }
        if self.levels[d].active == Some(i) && self.levels.len() > d + 1 {
            return;
        }
        self.levels.truncate(d + 1);
        self.levels[d].active = Some(i).filter(|i| self.lines(d)[*i].can());
        self.open_sub(false);
    }

    /// The line `by` further that can be chosen, from the top again after the
    /// last.
    fn step(&self, down: bool, by: usize) -> Option<usize> {
        let lines = self.lines(self.deepest());
        let n = lines.len();
        let Some(at) = self.active() else {
            let mut all = 0..n;
            let can = |i: &usize| lines[*i].can();
            return if down { all.find(can) } else { all.rfind(can) };
        };
        if by > 1 {
            // A page stops at the end.
            let to = if down { (at + by).min(n - 1) } else { at.saturating_sub(by) };
            return (0..n).filter(|i| lines[*i].can()).min_by_key(|i| i.abs_diff(to));
        }
        (1..=n).map(|d| (at + if down { d } else { n - d }) % n).find(|i| lines[*i].can())
    }

    /// Jumps to the next line that begins with what is typed.
    fn jump(&mut self, c: char, now: Duration) {
        if now.saturating_sub(self.typed.1) > WORD {
            self.typed.0.clear();
        }
        self.typed.0.extend(c.to_lowercase());
        self.typed.1 = now;
        let word = &self.typed.0;
        // The same letter again goes to the next one with it.
        let first = word.chars().next().unwrap_or(c);
        let again = word.chars().count() > 1 && word.chars().all(|c| c == first);
        let lines = self.lines(self.deepest());
        let n = lines.len();
        let at = self.active().unwrap_or(0);
        let find = |word: &str, skip: usize| {
            let begins = |i: &usize| lines[*i].can() && lines[*i].text.to_lowercase().starts_with(word);
            (skip..n + skip).map(|i| (at + i) % n).find(begins)
        };
        let skip = usize::from(word.chars().count() == 1 && self.active().is_some());
        let found = find(word, skip).or_else(|| if again { find(&first.to_string(), 1) } else { None });
        if found.is_some() {
            self.set_active(found);
        }
    }

    fn typing(&self, now: Duration) -> bool {
        !self.typed.0.is_empty() && now.saturating_sub(self.typed.1) <= WORD
    }
}

impl Ui {
    /// A menu for the widget before it, on a right click, Shift+F10 or the
    /// menu key. The buttons in `body` are its lines. What else can be in a
    /// menu is at [`Ui::menu_button`].
    ///
    /// ```no_run
    /// # let mut text = String::new();
    /// # peechy::run("Menu", move |ui| {
    /// ui.text_area("Text", &mut text);
    /// ui.context_menu(|ui| {
    ///     if ui.button("Copy all") {
    ///         ui.copy(&text);
    ///     }
    ///     if ui.enabled(!text.is_empty(), |ui| ui.button("Clear")) {
    ///         text.clear();
    ///     }
    /// });
    /// # }).unwrap();
    /// ```
    ///
    /// A [`Ui::shortcut`] in it works while the widget has the focus.
    ///
    /// Text fields and [`Ui::selectable`] have a menu already, to copy and
    /// paste. What is in `body` comes below that.
    pub fn context_menu(&mut self, body: impl FnOnce(&mut Ui)) {
        if self.lines.is_some() {
            return;
        }
        let editing = self.editing.take();
        // A field can have buttons after it that belong to it.
        let owner = editing.as_ref().map(|e| e.owner).or(self.nodes.last().map(|n| n.0));
        let Some((owner, node)) = self.nodes.iter_mut().rev().find(|n| Some(n.0) == owner) else { return };
        let owner = *owner;
        if node.is_disabled() {
            return;
        }
        node.add_action(Action::ShowContextMenu);
        node.set_has_popup(HasPopup::Menu);
        let name = node.label().unwrap_or_default().to_owned();
        let (row, r) = (node.active_descendant(), crate::overlay::place(node));

        if self.menu.is_none() && self.live() {
            let key = self.takes_keys(owner) && matches!(self.event, Some(Event::Key { key: Key::Menu, .. }));
            let at = if key || self.asked(owner, Action::ShowContextMenu).is_some() {
                // At the chosen line of a list.
                let row = self.nodes.iter().rev().find(|n| Some(n.0) == row);
                let r = row.map_or(r, |n| crate::overlay::place(&n.1)).intersect(self.clip);
                Some((r.x + 14.0, r.bottom() - 4.0))
            } else if matches!(self.event, Some(Event::Menu)) {
                self.pointer.filter(|p| r.intersect(self.clip).contains(*p))
            } else {
                None
            };
            if let Some((x, y)) = at {
                let by_key = !matches!(self.event.take(), Some(Event::Menu));
                self.menu = Some(Menu::new(owner, Place::At(x, y), &name, by_key));
                if editing.is_some() {
                    // It can have opened on a link in the text.
                    self.focus = Some(owner);
                }
            }
        }
        let keys = self.takes_keys(owner);
        self.run_menu(owner, keys, |ui| {
            if let Some(e) = editing {
                ui.edit_lines(&e);
                ui.separator();
            }
            body(ui);
            // Nothing came below it.
            let lines = ui.lines.as_mut().and_then(|l| l.stack.last_mut());
            _ = lines.and_then(|l| l.pop_if(|l| l.rule));
        });
    }

    /// The text that was just added gets a menu. The app can add to it until
    /// the next widget comes.
    pub(crate) fn text_menu(&mut self, owner: Id, field: bool, some: bool, any: bool) {
        let can = self.live() || (self.menu_of(owner) && !self.disabled);
        if can && self.lines.is_none() {
            self.editing = Some(Editing { owner, inside: self.inside, clip: self.clip, field, some, any });
        }
    }

    /// The menu of a text, when the app added nothing to it.
    pub(crate) fn end_text_menu(&mut self) {
        let Some(e) = &self.editing else { return };
        let inside = std::mem::replace(&mut self.inside, e.inside);
        let clip = std::mem::replace(&mut self.clip, e.clip);
        let disabled = std::mem::take(&mut self.disabled);
        let (next, now) = (std::mem::take(&mut self.next), std::mem::take(&mut self.now));
        self.context_menu(|_| {});
        (self.inside, self.clip, self.disabled, self.next, self.now) = (inside, clip, disabled, next, now);
    }

    /// Each does the same as its keys, which the text gets after this.
    fn edit_lines(&mut self, e: &Editing) {
        let w = &self.words;
        let all = [
            (w.cut.clone(), 'x', e.some, e.field),
            (w.copy.clone(), 'c', e.some, true),
            (w.paste.clone(), 'v', true, e.field),
            (w.select_all.clone(), 'a', e.any, true),
        ];
        for (name, c, on, _) in all.into_iter().filter(|l| l.3) {
            if self.enabled(on, |ui| ui.menu_line(&name, None)) {
                self.edit = Some((e.owner, c));
            }
            let keys = self.control(c);
            // Only to show. As a shortcut they would take keys from the app.
            if let Some(l) = self.lines.as_mut().and_then(|l| l.stack.last_mut()).and_then(|l| l.last_mut()) {
                l.keys = keys;
            }
        }
    }

    /// A button that opens a menu. In a menu it is a line that opens another
    /// one.
    ///
    /// ```no_run
    /// use peechy::Icon;
    /// # let (mut grid, mut text) = (true, String::new());
    /// # peechy::run("Menu", move |ui| {
    /// ui.icon_only(Icon::MORE).menu_button("More", |ui| {
    ///     if ui.icon(Icon::TRASH).shortcut("Ctrl+Delete").button("Clear") {
    ///         text.clear();
    ///     }
    ///     ui.separator();
    ///     ui.checkbox("Grid", &mut grid);
    ///     ui.menu_button("Share", |ui| {
    ///         if ui.button("Copy") {
    ///             ui.copy(&text);
    ///         }
    ///     });
    /// });
    /// # }).unwrap();
    /// ```
    ///
    /// A [`Ui::shortcut`] in it also works while it is closed. `body` is only
    /// called when it is open, and to look for a shortcut.
    pub fn menu_button(&mut self, text: &str, body: impl FnOnce(&mut Ui)) {
        if self.lines.is_some() {
            return self.sub_menu(text, body);
        }
        let by_key = !matches!(self.event, Some(Event::Release));
        let pressed = self.any_button(text, false, self.theme.border, true);
        let Some((owner, node)) = self.nodes.last_mut() else { return };
        let (owner, r) = (*owner, crate::overlay::place(node));
        let open = self.menu.as_ref().is_some_and(|m| m.owner == owner);
        node.set_has_popup(HasPopup::Menu);
        node.set_expanded(open);
        if self.opens(owner, pressed, &[Key::Down]) {
            self.menu = Some(Menu::new(owner, Place::Below(r, false), text, by_key));
        }
        let live = self.live();
        self.run_menu(owner, live, body);
    }

    /// A line between groups in a menu, or between widgets.
    pub fn separator(&mut self) {
        if let Some(l) = self.lines.as_mut().and_then(|l| l.stack.last_mut()) {
            l.push(Line { rule: true, ..Line::default() });
            return;
        }
        self.begin(crate::layout::Gap::Block, None);
        let hair = self.paint.hair();
        let r = self.take(1.0);
        self.paint.fill(Rect { h: hair, ..r }, self.theme.line);
    }

    pub(crate) fn menu_of(&self, owner: Id) -> bool {
        self.menu.as_ref().is_some_and(|m| m.owner == owner)
    }

    /// Opens the menu of `owner` when it was pressed or got one of `keys`.
    fn opens(&mut self, owner: Id, pressed: bool, keys: &[Key]) -> bool {
        let by_key = self.takes_keys(owner)
            && matches!(&self.event, Some(Event::Key { key, mods, .. }) if keys.contains(key) && !mods.command);
        if by_key {
            self.event = None;
        }
        (pressed || by_key) && self.menu.is_none() && self.live()
    }

    /// Opens the list of a dropdown, and gives what was chosen in it.
    pub(crate) fn run_list(
        &mut self,
        owner: Id,
        name: &str,
        place: Place,
        pressed: bool,
        options: &[impl AsRef<str>],
        chosen: usize,
    ) -> Option<usize> {
        let typed = match self.event {
            Some(Event::Key { key: Key::Char(c), mods, .. }) if !mods.command && !mods.alt => Some(c),
            _ => None,
        };
        let mut keys = vec![Key::Up, Key::Down];
        keys.extend(typed.map(Key::Char));
        let now = self.time;
        let fresh = self.opens(owner, pressed, &keys);
        if fresh {
            let mut m = Menu::new(owner, place, name, false);
            m.list = true;
            m.follow = true;
            self.menu = Some(m);
        }
        let mut m = self.menu.take_if(|m| m.owner == owner)?;
        (m.used, m.place) = (true, place);
        let (open, path) = self.menu_event(&mut m);
        if m.items.len() != options.len()
            || m.items
                .iter()
                .zip(options)
                .enumerate()
                .any(|(i, (a, b))| a.text != b.as_ref() || a.check != Some(i == chosen))
        {
            let line = |(i, o): (usize, &_)| Line {
                text: AsRef::<str>::as_ref(o).to_owned(),
                on: true,
                check: Some(i == chosen),
                ..Line::default()
            };
            m.items = options.iter().enumerate().map(line).collect();
        }
        if fresh {
            m.set_active(Some(chosen).filter(|c| *c < options.len()));
            if let Some(c) = typed.filter(|_| !pressed) {
                m.jump(c, now);
            }
        }
        m.set_active(m.active().filter(|i| *i < options.len()));
        if open && path.is_none() && !m.items.is_empty() {
            self.dialogs.push(m.id);
            self.menu = Some(m);
        }
        path?.first().copied().filter(|i| *i < options.len())
    }

    /// Handles the menu of `owner` if it is open. Otherwise looks in it for a
    /// shortcut, if `keys` may do something.
    fn run_menu(&mut self, owner: Id, keys: bool, body: impl FnOnce(&mut Ui)) {
        let Some(mut m) = self.menu.take_if(|m| m.owner == owner) else {
            if keys && self.hotkey.is_some() {
                self.menu_lines(body, None);
            }
            return;
        };
        m.used = true;
        let (open, path) = self.menu_event(&mut m);
        let chosen = path.map(|path| {
            let text = m.lines(path.len() - 1)[path[path.len() - 1]].text.clone();
            (path, text)
        });
        let done = chosen.is_some();
        m.items = self.menu_lines(body, chosen);
        // The app can have taken lines away.
        for d in 0..m.levels.len() {
            let lines = m.lines(d);
            let active = m.levels[d].active.filter(|i| lines.get(*i).is_some_and(Line::can));
            let sub = active.is_some_and(|i| lines[i].sub.is_some());
            m.levels[d].active = active;
            if !sub {
                m.levels.truncate(d + 1);
                break;
            }
        }
        if std::mem::take(&mut m.first) {
            m.set_active(m.step(true, 1));
        }
        if open && !done && !m.items.is_empty() {
            self.dialogs.push(m.id);
            self.menu = Some(m);
        }
    }

    /// What the event does in an open menu: whether it stays open, and where
    /// the line is that was chosen.
    fn menu_event(&mut self, m: &mut Menu) -> (bool, Option<Vec<usize>>) {
        // Not yet for the event that opened it.
        if self.modal != Some(m.id) {
            return (true, None);
        }
        let path = |m: &Menu| m.levels.iter().map(|l| l.active).collect::<Option<Vec<_>>>();
        let (mut open, mut chosen) = (true, None);
        match self.event {
            Some(Event::Key { key, repeat, mods }) => {
                let inner = m.deepest() > 0;
                match key {
                    Key::Char(c) if !mods.command && !mods.alt => m.jump(c, self.time),
                    Key::Space if m.typing(self.time) => m.jump(' ', self.time),
                    Key::Up | Key::Down => m.set_active(m.step(key == Key::Down, 1)),
                    Key::PageUp | Key::PageDown => m.set_active(m.step(key == Key::PageDown, 9)),
                    Key::Home | Key::End => {
                        m.set_active(None);
                        m.set_active(m.step(key == Key::Home, 1));
                    }
                    Key::Right => _ = m.open_sub(true),
                    Key::Left | Key::Escape if inner => _ = m.levels.pop(),
                    Key::Enter | Key::Space if !repeat && !m.open_sub(true) => chosen = path(m),
                    Key::Escape | Key::Tab | Key::Menu => open = false,
                    _ => {}
                }
                m.follow = true;
                self.event = None;
            }
            Some(Event::Release | Event::Access(_)) => {
                let by_reader = matches!(self.event, Some(Event::Access(_)));
                for d in 0..m.levels.len() {
                    let id = m.levels[d].id;
                    let n = m.lines(d).len();
                    let hit = (0..n).find(|i| m.lines(d)[*i].can() && self.always_activated(item_id(id, *i)));
                    if let Some(i) = hit {
                        if m.levels[d].active == Some(i) && m.levels.len() > d + 1 {
                            // It is open already.
                            break;
                        }
                        m.levels.truncate(d + 1);
                        m.levels[d].active = Some(i);
                        if !m.open_sub(by_reader) {
                            chosen = path(m);
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
        (open, chosen)
    }

    /// Lets the app name the lines. Whatever else it adds is left out.
    fn menu_lines(&mut self, body: impl FnOnce(&mut Ui), chosen: Option<(Vec<usize>, String)>) -> Vec<Line> {
        self.lines = Some(Lines { stack: vec![Vec::new()], path: Vec::new(), chosen });
        let before = (self.area, self.flow.take(), self.prev, self.paint.on);
        let row = self.row.take();
        let count = (self.nodes.len(), self.spots.len(), self.order.len());
        self.paint.on = false;
        body(self);
        (self.area, self.flow, self.prev, self.paint.on) = before;
        self.row = row;
        self.nodes.truncate(count.0);
        self.spots.truncate(count.1);
        self.order.truncate(count.2);
        self.next = Default::default();
        self.lines.take().and_then(|mut l| l.stack.pop()).unwrap_or_default()
    }

    /// A button in a menu, or with `check` a box to tick.
    pub(crate) fn menu_line(&mut self, text: &str, check: Option<bool>) -> bool {
        self.now = std::mem::take(&mut self.next);
        let on = !self.disabled;
        let (icon, keys) = (self.now.icon.map(|i| i.0), self.shown(self.now.shortcut));
        let by_key = self.shortcut_hit();
        let Some(l) = &mut self.lines else { return false };
        let Some(lines) = l.stack.last_mut() else { return false };
        // Not when another line is at this place now.
        let hit = l
            .chosen
            .as_ref()
            .is_some_and(|(path, was)| path.split_last() == Some((&lines.len(), &l.path[..])) && was == text);
        lines.push(Line { text: text.to_owned(), on, icon, keys, check, ..Line::default() });
        (hit || by_key) && on
    }

    fn sub_menu(&mut self, text: &str, body: impl FnOnce(&mut Ui)) {
        self.now = std::mem::take(&mut self.next);
        let (on, icon) = (!self.disabled, self.now.icon.map(|i| i.0));
        let Some(l) = &mut self.lines else { return };
        l.path.push(l.stack.last().map_or(0, Vec::len));
        l.stack.push(Vec::new());
        body(self);
        let Some(l) = &mut self.lines else { return };
        l.path.pop();
        let sub = l.stack.pop();
        if let Some(lines) = l.stack.last_mut() {
            lines.push(Line { text: text.to_owned(), on, icon, sub, ..Line::default() });
        }
    }

    pub(crate) fn draw_menu(&mut self, mut m: Menu) {
        let mut parts = Vec::new();
        let mut place = m.place;
        for d in 0..m.levels.len() {
            let from = self.nodes.len();
            let row = self.draw_level(&mut m, d, place);
            parts.push(self.nodes.split_off(from));
            place = Place::Beside(row, m.levels[d].rect);
        }
        m.follow = false;
        // For a screen reader a menu is in the line that opened it. A node
        // comes after what is in it.
        for d in 1..m.levels.len() {
            let line = m.levels[d - 1].active.map(|i| item_id(m.levels[d - 1].id, i));
            if let Some((_, node)) = parts[d - 1].iter_mut().find(|n| Some(n.0) == line) {
                node.push_child(m.levels[d].id);
            }
        }
        let last = m.levels.iter().rev().find_map(|l| l.active.map(|i| item_id(l.id, i)));
        if let (Some(last), Some((_, node))) = (last, parts[0].last_mut()) {
            node.set_active_descendant(last);
        }
        self.nodes.extend(parts.into_iter().rev().flatten());
        self.menu = Some(m);
    }

    /// Draws one open menu and gives the place of its active line.
    fn draw_level(&mut self, m: &mut Menu, d: usize, place: Place) -> Rect {
        let t = self.theme.clone();
        let style = Style::new(t.text_size, t.text);
        let small = Style::new(t.small_size, t.dim).align(Align::Right);
        let height = t.list_row_height - if t.pixel { 8.0 } else { 6.0 };
        // The round corners stay free.
        let pad = if t.pixel { 6.0 } else { 5.0 };
        let (id, active, list) = (m.levels[d].id, m.levels[d].active, m.list);
        let (follow, deepest) = (m.follow, d == m.deepest());
        let lines = m.lines(d);

        // The top of every line, and of the end.
        let mut tops = Vec::with_capacity(lines.len() + 1);
        let mut y = 0.0;
        for l in lines {
            tops.push(y);
            y += if l.rule { RULE } else { height };
        }
        tops.push(y);
        let content = y + 2.0 * pad;
        // A very long list does not have to be measured to its end.
        let measured = || lines.iter().take(500);
        let mut widest = |f: &dyn Fn(&Line) -> &str, style| {
            measured().map(|l| self.paint.text_width(f(l), style).ceil()).fold(0.0, f32::max)
        };
        let words = widest(&|l| &l.text, style);
        let keys = widest(&|l| &l.keys, small);
        let keys = if keys > 0.0 { keys + 28.0 } else { 0.0 };
        let sub = if lines.iter().any(|l| l.sub.is_some()) { 22.0f32 } else { 0.0 };
        let signs = !list && lines.iter().any(|l| l.icon.is_some() || l.check.is_some());
        let left = if signs { 26.0 } else { 0.0 };
        let tick = if list { 26.0 } else { 0.0 };
        let w = (left + words + keys.max(sub) + tick + 34.0).max(142.0);

        let window = self.window();
        let top = self.title.map_or(0.0, |r| r.bottom()).min(window.h);
        // Free of the edges, where a window can have a border of its own.
        let free = 8f32.min(window.w / 8.0).min((window.h - top) / 8.0);
        let (right, bottom) = (window.w - free, window.h - free);
        let most = if list { content.min(LINES * height + pad) } else { content };
        let (mut w, mut h) = (w.min(right - free), most.min(bottom - top));
        // To the other side of the pointer when there is no room.
        let fit = |at: f32, size: f32, from: f32, to: f32| {
            let start = if at + size > to && at - size >= from { at - size } else { at };
            start.min(to - size).max(from).round()
        };
        let (x, y) = match place {
            Place::At(x, y) => (fit(x, w, free, right), fit(y, h, top, bottom)),
            Place::Below(r, end) => {
                let gap = if t.pixel { -1.0 } else { 4.0 };
                if list && !end {
                    w = w.max(r.w).min(right - free);
                }
                let (above, below) = (r.y - gap - top, bottom - r.bottom() - gap);
                let up = below < h && above > below;
                h = h.min(if up { above } else { below }.max(height + 2.0 * pad));
                let x = if end || r.x + w > right { r.right() - w } else { r.x };
                let y = if up { r.y - gap - h } else { r.bottom() + gap };
                (x.min(right - w).max(free).round(), y.min(bottom - h).max(top).round())
            }
            Place::Beside(row, menu) => {
                let over = if t.pixel { 1.0 } else { 3.0 };
                let x = menu.right() - over;
                let x = if x + w > right { menu.x - w + over } else { x };
                (x.min(right - w).max(free).round(), (row.y - pad).min(bottom - h).max(top).round())
            }
        };
        let r = Rect::new(x, y, w, h);
        let layer = self.paint.begin_layer();
        self.paint.fill(r, t.float);

        if d == 0 {
            self.focusable(id, r, Kind::Other);
        }
        let name = match d {
            0 => m.name.clone(),
            _ => m.levels[d - 1].active.map_or(String::new(), |i| m.lines(d - 1)[i].text.clone()),
        };
        let mut node = self.node(if list { Role::ListBox } else { Role::Menu }, &name, r);
        if let Some(i) = active {
            node.set_active_descendant(item_id(id, i));
        }
        let outside = self.begin_region(id, r, pad);
        self.open_node(id, node);
        let start = r.y + pad - self.scroll_of(id).min((content - h).max(0.0));
        // Beside the scroll bar.
        let bar = if content > h + 0.5 { 6.0 } else { 0.0 };
        let place = |i: usize| Rect::new(r.x, start + tops[i], r.w, tops[i + 1] - tops[i]);
        if let Some(i) = active.filter(|_| follow && deepest) {
            self.show = self.region.map(|region| (place(i), region));
        }
        // Only what is in view, and what a screen reader is at.
        let first = tops.partition_point(|y| start + y + height < r.y).min(lines.len());
        let end = tops.partition_point(|y| start + y < r.bottom()).min(lines.len());
        let hidden = active.filter(|i| !(first..end).contains(i));
        let count = lines.iter().filter(|l| !l.rule).count();
        for i in (first..end).chain(hidden) {
            let (l, row) = (&lines[i], place(i));
            if l.rule {
                let y = row.y + (RULE / 2.0).floor();
                let inset = if t.pixel { 1.0 } else { 0.0 };
                let hair = self.paint.hair();
                self.paint.fill(Rect::new(r.x + inset, y, r.w - 2.0 * inset, hair), t.line);
                continue;
            }
            let item = item_id(id, i);
            self.spot(item, row, None, if l.on { Pointer::Hand } else { Pointer::Arrow });
            let on = active == Some(i);
            if on {
                if t.pixel {
                    self.paint.fill(row.inset(1.0), t.tint);
                    self.paint.fill(Rect::new(row.x + 1.0, row.y + 1.0, 3.0, height - 2.0), t.accent);
                } else {
                    let row = Rect::new(row.x + pad, row.y, row.w - 2.0 * pad - bar, row.h);
                    self.paint.round(row, t.large_radius - pad, None, t.tint);
                }
            }
            let color = if on && t.pixel { t.accent } else { t.text };
            let quiet = if on && t.pixel { t.accent } else { t.soft };
            let mut inner = Rect::new(row.x + 16.0, row.y, (row.w - 32.0 - bar).max(0.0), row.h);
            if l.sub.is_some() {
                self.paint.icon(Icon::RIGHT, Rect::new(inner.right() - 12.0, row.y, 16.0, row.h), quiet);
            }
            if list && l.check == Some(true) {
                self.paint.icon(Icon::CHECK, Rect::new(inner.right() - 14.0, row.y, 16.0, row.h), t.accent);
            }
            if signs {
                let sign = if l.check == Some(true) { Some(Icon::CHECK) } else { l.icon };
                if let Some(sign) = sign {
                    self.paint.icon(sign, Rect::new(inner.x - 2.0, row.y, 16.0, row.h), quiet);
                }
                (inner.x, inner.w) = (inner.x + left - 2.0, (inner.w - left + 2.0).max(0.0));
            }
            self.paint.text(&l.keys, inner, small);
            let room = if l.keys.is_empty() { sub.max(tick) } else { keys };
            inner.w = (inner.w - room).max(0.0);
            self.paint.text(&l.text, inner, Style { color, ..style });

            self.disabled = !l.on;
            let role = match l.check {
                _ if list => Role::ListBoxOption,
                Some(_) => Role::MenuItemCheckBox,
                None => Role::MenuItem,
            };
            let mut node = self.widget(role, &l.text, row.inset(1.0), &[Action::Click]);
            self.disabled = false;
            if let Some(on) = l.check {
                match list {
                    true => node.set_selected(on),
                    false => node.set_toggled(if on { Toggled::True } else { Toggled::False }),
                }
            }
            if !l.keys.is_empty() {
                node.set_keyboard_shortcut(&*l.keys);
            }
            if l.sub.is_some() {
                node.set_has_popup(HasPopup::Menu);
                node.set_expanded(on && !deepest);
            }
            node.set_position_in_set(
                if list { i } else { lines[..i].iter().filter(|l| !l.rule).count() } + 1,
            );
            node.set_size_of_set(count);
            self.add_node(item, node);
        }
        let line = active.map_or(r, place);
        m.levels[d].rect = r;
        self.end_region(outside, content);
        self.close_node();
        let hair = if t.pixel { 1.0 } else { self.paint.hair() };
        let edge = if t.pixel { t.border } else { self.edge_line() };
        self.paint.round(r, t.large_radius, Some(hair), edge);
        let open = self.glide_from(id, Part::Open, 0.0, 1.0, 110);
        self.float(layer, r, t.large_radius, 0.75, open);
        line
    }
}
