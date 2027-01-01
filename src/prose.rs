//! Text to read: what can be selected and copied, and links in it.

use crate::field::{position, run_id};
use crate::text::parts;
use crate::ui::{Id, Kind, Pointer};
use crate::{Color, Event, Rect, Ui, test::Key};
use accesskit::{Action, Node, Role, TextSelection};
use parley::{Affinity, BoundingBox, Cursor, Layout, Selection};
use std::{ops::Range, rc::Rc};

/// Which paragraph, and where in its text.
type Spot = (usize, usize);

/// What is selected, from where it began to where it is now.
pub(crate) struct Selected {
    block: Id,
    from: Spot,
    to: Spot,
}

impl Selected {
    /// The first and the last.
    fn ends(&self) -> (Spot, Spot) {
        (self.from.min(self.to), self.from.max(self.to))
    }

    /// The part that is in this paragraph.
    fn part(&self, i: usize, text: &str) -> Range<usize> {
        let (a, b) = self.ends();
        // The app can have another text by now.
        let real =
            |at: usize| (0..=at.min(text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
        let start = if i == a.0 { real(a.1) } else { 0 };
        let end = if i == b.0 { real(b.1) } else { text.len() };
        if (a.0..=b.0).contains(&i) { start..end.max(start) } else { 0..0 }
    }
}

/// A paragraph that can be selected. `x` and `y` are in pixels.
struct Paragraph {
    layout: Rc<Layout<()>>,
    text: String,
    x: f32,
    y: f32,
    place: Rect,
}

/// The texts of a part that can be selected, while the app names them.
pub(crate) struct Block {
    id: Id,
    all: Vec<Paragraph>,
}

/// An address that is fine to open: of the web, or for a letter. Texts can
/// come from strangers, and a system opens much more than that.
fn is_safe(address: &str) -> bool {
    let start = |s: &str| address.get(..s.len()).is_some_and(|a| a.eq_ignore_ascii_case(s));
    let long = SCHEMES.iter().any(|s| start(s) && address.len() > s.len());
    long && !address.chars().any(|c| c.is_whitespace() || c.is_control() || turns(c))
}

const SCHEMES: [&str; 3] = ["https://", "http://", "mailto:"];

/// Signs that nobody sees and that let text run the other way. With them an
/// address can look like another one.
fn turns(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// A screen reader hears what is selected in a block of at most so many bytes.
pub(crate) const SPOKEN: usize = 100_000;

/// A longer address is not a link, and after so many links the rest of a text
/// has none. Texts can come from strangers, and every picture looks for them.
const LONG: usize = 4096;
const MOST: usize = 1000;

/// Where the addresses are in a text. Goes over it once, whatever is in it.
pub(crate) fn find_links(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut free = 0;
    for (colon, _) in text.match_indices(':') {
        if found.len() == MOST {
            break;
        }
        let begins = |s: &&str| {
            let start = colon.checked_sub(s.find(':')?).filter(|at| *at >= free)?;
            let same = text.get(start..start + s.len())?.eq_ignore_ascii_case(s);
            same.then_some((start, s.len()))
        };
        let Some((start, scheme)) = SCHEMES.iter().find_map(begins) else { continue };
        let rest = &text[start..];
        if text[..start].ends_with(char::is_alphanumeric)
            || !rest[scheme..].starts_with(char::is_alphanumeric)
        {
            continue;
        }
        let mail = !rest[..scheme].ends_with('/');
        let stop = |c: char| {
            c.is_whitespace() || c.is_control() || turns(c) || "<>\"`{}|\\^".contains(c) || (mail && c == '?')
        };
        let mut link = &rest[..rest.find(stop).unwrap_or(rest.len())];
        if link.len() > LONG {
            free = start + link.len();
            continue;
        }
        // The end of a sentence is not a part of it, and a bracket only when
        // it was opened in it.
        let extra = |open, close| link.matches(close).count() as isize - link.matches(open).count() as isize;
        let (mut round, mut square) = (extra('(', ')'), extra('[', ']'));
        while let Some(c) = link.chars().last() {
            match c {
                '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_' | '\u{2019}' | '\u{201d}' => {}
                ')' if round > 0 => round -= 1,
                ']' if square > 0 => square -= 1,
                _ => break,
            }
            link = &link[..link.len() - c.len_utf8()];
        }
        free = start + link.len();
        found.push(start..free);
    }
    found
}

impl Ui {
    /// Titles and texts in here can be selected with the mouse and copied,
    /// also several together. For something to read: a message, a log, a help
    /// page. With the keyboard, Tab comes here, Ctrl+A selects all and Shift
    /// with the arrows a part. A right click opens a menu to copy. A screen
    /// reader hears what is selected, up to 100 kB of text.
    ///
    /// ```no_run
    /// # let letter = "Dear Ana,";
    /// # peechy::run("Letter", move |ui| {
    /// ui.selectable(|ui| {
    ///     ui.heading("From Budi");
    ///     ui.text(letter);
    /// });
    /// # }).unwrap();
    /// ```
    pub fn selectable<R>(&mut self, body: impl FnOnce(&mut Ui) -> R) -> R {
        if self.block.is_some() {
            return body(self);
        }
        self.now = std::mem::take(&mut self.next);
        let id = self.id("selectable", "");
        // Below the links and buttons that are in it.
        let (spot, stop) = (self.spots.len(), self.order.len());
        self.block = Some(Block { id, all: Vec::new() });
        let mut node = self.node(Role::Document, "", Rect::default());
        node.set_read_only();
        node.add_action(Action::Focus);
        self.open_node(id, node);
        let result = body(self);
        let all = self.block.take().map(|b| b.all).unwrap_or_default();
        let place = all.iter().map(|p| p.place).reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
        });
        if let Some(place) = place {
            self.edit_node(|n| n.set_bounds(crate::ui::bounds(place)));
            self.spot(id, place, Some(id), Pointer::Text);
            self.focusable(id, place, Kind::Button);
            if self.live()
                && let (Some(s), Some(o)) = (self.spots.pop(), self.order.pop())
            {
                self.spots.insert(spot, s);
                self.order.insert(stop, o);
            }
            self.select(id, &all);
            self.speak(id, &all);
            // What is selected shows already where the keys go.
            if self.selected.as_ref().is_none_or(|s| s.from == s.to) {
                self.ring(id, place.inset(-2.0));
            }
        }
        self.close_node();
        if let Some(last) = all.last() {
            let some = self.selected.as_ref().is_some_and(|s| s.block == id && s.from != s.to);
            self.text_menu(id, false, some, all.len() > 1 || !last.text.is_empty());
        }
        result
    }

    /// Tells a screen reader what is selected. For that it needs every letter,
    /// so only while the text has the focus, and not for a very long one.
    fn speak(&mut self, id: Id, all: &[Paragraph]) {
        let Some(s) = self.selected.as_ref().filter(|s| s.block == id) else { return };
        let (from, to) = (s.from, s.to);
        if all.iter().map(|p| p.text.len()).sum::<usize>() > SPOKEN {
            return;
        }
        let (mut n, mut ends) = (0, [None; 2]);
        for (i, p) in all.iter().enumerate() {
            let lines = self.paint.text.lines(&p.layout);
            for (end, spot) in ends.iter_mut().zip([from, to]).filter(|e| e.1.0 == i) {
                *end = Some(position(id, n, &lines, spot.1));
            }
            for (j, line) in lines.iter().enumerate() {
                let s = self.paint.scale;
                let place = Rect { y: (p.y + line.y) / s, h: line.h / s, ..p.place };
                let mut run = self.text_run(line, &p.text, place, p.x, (false, false));
                if j + 1 == lines.len() && i + 1 < all.len() {
                    end_line(&mut run);
                }
                self.add_node(run_id(id, n + j), run);
            }
            n += lines.len();
        }
        if let [Some(anchor), Some(focus)] = ends {
            self.edit_node(|n| n.set_text_selection(TextSelection { anchor, focus }));
        }
    }

    /// Mouse and keys for the texts of a block.
    fn select(&mut self, id: Id, all: &[Paragraph]) {
        let mine = self.takes_keys(id);
        // A menu or a dialog over it does not change it, nor what opens one.
        if !mine && self.live() && !matches!(self.event, Some(Event::Menu)) {
            self.selected.take_if(|s| s.block == id);
        }
        let scale = self.paint.scale;
        let at = |(x, y): (f32, f32)| {
            let i = all.iter().rposition(|p| p.place.y <= y).unwrap_or(0);
            let p = &all[i];
            (i, x * scale - p.x, y * scale - p.y)
        };
        let end = all.len() - 1;
        let last = (end, all[end].text.len());
        let old = self.selected.as_ref().filter(|s| s.block == id).map(|s| (s.from, s.to));
        let mut follow = false;
        let new = match &self.event {
            Some(Event::Press { clicks }) if self.pressed == Some(id) => {
                let (i, x, y) = at(self.pointer.unwrap_or_default());
                let p = &all[i];
                Some(match clicks {
                    1 => {
                        let to = (i, Cursor::from_point(&p.layout, x, y).index());
                        (to, to)
                    }
                    2 => {
                        let word = Selection::word_from_point(&p.layout, x, y).text_range();
                        ((i, word.start), (i, word.end))
                    }
                    _ => ((i, 0), (i, p.text.len())),
                })
            }
            Some(Event::Move(..)) if self.pressed == Some(id) => {
                follow = true;
                let (i, x, y) = at(self.pointer.unwrap_or_default());
                old.map(|(from, _)| (from, (i, Cursor::from_point(&all[i].layout, x, y).index())))
            }
            Some(Event::Key { key: Key::Char('a'), mods, .. }) if mine && mods.command && !mods.alt => {
                Some(((0, 0), last))
            }
            Some(Event::Key { key: Key::Char('c'), mods, .. })
                if mine && mods.command && !mods.alt && !mods.shift && old.is_some_and(|(a, b)| a != b) =>
            {
                let text = self.selected_text(all);
                self.copy(&text);
                old
            }
            Some(Event::Key { key: Key::Escape, .. }) if mine && old.is_some_and(|(a, b)| a != b) => {
                old.map(|(_, to)| (to, to))
            }
            Some(Event::Key { key, mods, .. }) if mine && mods.shift && !mods.alt => {
                follow = true;
                let (from, to) = old.unwrap_or_default();
                step(all, to, *key, mods.word).map(|to| (from, to))
            }
            _ => None,
        };
        if let Some((from, to)) = new {
            self.selected = Some(Selected { block: id, from, to });
            self.event = None;
            // A drag only scrolls when it goes out of view.
            let view = self.region.map(|r| self.regions[r].view);
            let out = self.pressed.is_none()
                || self.pointer.zip(view).is_some_and(|(p, v)| p.1 < v.y || p.1 > v.bottom());
            if let (true, true, Some(region)) = (follow, out, self.region) {
                let p = &all[to.0.min(end)];
                let c =
                    Cursor::from_byte_index(&p.layout, to.1, Affinity::Downstream).geometry(&p.layout, 1.0);
                let (y, h) = ((p.y + c.y0 as f32) / scale, (c.y1 - c.y0) as f32 / scale);
                self.show = Some((Rect { y, h, ..p.place }, region));
            }
        }
    }

    fn selected_text(&self, all: &[Paragraph]) -> String {
        let Some(s) = &self.selected else { return String::new() };
        let (a, b) = s.ends();
        let parts = all.iter().enumerate().take(b.0 + 1).skip(a.0);
        parts.map(|(i, p)| &p.text[s.part(i, &p.text)]).collect::<Vec<_>>().join("\n")
    }

    /// Every text comes through here just before it is drawn. Paints what is
    /// selected in it, and gives the colour of the letters there.
    pub(crate) fn paragraph(
        &mut self,
        layout: &Rc<Layout<()>>,
        text: &str,
        (x, y): (f32, f32),
        place: Rect,
    ) -> Vec<(Rect, Color)> {
        let Some(block) = &mut self.block else { return Vec::new() };
        let (id, i) = (block.id, block.all.len());
        block.all.push(Paragraph { layout: layout.clone(), text: text.to_owned(), x, y, place });
        let part = match &self.selected {
            Some(s) if s.block == id && self.paint.on => s.part(i, text),
            _ => return Vec::new(),
        };
        let (back, color) = (self.theme.selection, self.theme.text);
        let boxes = parts(layout, part);
        let boxes: Vec<_> = boxes.iter().map(|b| (self.place_of(b, (x, y)), color)).collect();
        boxes.iter().for_each(|b| self.paint.fill(b.0, back));
        boxes
    }

    /// Where a part of a text that is drawn at `x` and `y` is in the window.
    fn place_of(&self, b: &BoundingBox, (x, y): (f32, f32)) -> Rect {
        let s = self.paint.scale;
        let (w, h) = ((b.x1 - b.x0) as f32, (b.y1 - b.y0) as f32);
        Rect::new((x + b.x0 as f32) / s, (y + b.y0 as f32) / s, w / s, h / s)
    }

    /// Text that leads to an address. Gives the address when it was just
    /// pressed, and the app opens it, for example with the crate
    /// [open](https://docs.rs/open):
    ///
    /// ```ignore
    /// if let Some(address) = ui.link("Read the guide", "https://example.com/guide") {
    ///     _ = open::that(address);
    /// }
    /// ```
    ///
    /// Only `https:`, `http:` and `mailto:` work. Any other address could
    /// start a program, so then this is only text. Its tooltip shows the
    /// address.
    pub fn link<'a>(&mut self, text: &str, address: &'a str) -> Option<&'a str> {
        if !is_safe(address) {
            self.any_text(text, None, Role::Label);
            return None;
        }
        self.any_text(text, Some(address), Role::Link).map(|_| address)
    }

    /// Like [`Ui::text`], and the addresses in it can be pressed. Gives the
    /// one that was. For messages and notes: what it finds begins with
    /// `https://`, `http://` or `mailto:`, and nothing else is a link. That
    /// goes for the first 1000, and for addresses up to 4096 bytes.
    ///
    /// ```no_run
    /// # let message = "The map is on https://example.com/map.";
    /// # fn open(address: &str) {}
    /// # peechy::run("Chat", move |ui| {
    /// if let Some(address) = ui.text_with_links(message) {
    ///     open(&address);
    /// }
    /// # }).unwrap();
    /// ```
    pub fn text_with_links(&mut self, text: &str) -> Option<String> {
        self.any_text(text, Some(""), Role::Label).map(|part| text[part].to_owned())
    }

    /// The links in a text that was just placed. `address` is for one that is
    /// the whole text, and else it is empty. Gives the one that was pressed.
    pub(crate) fn links(
        &mut self,
        layout: &Rc<Layout<()>>,
        text: &str,
        at: (f32, f32),
        address: &str,
    ) -> (Vec<(Rect, Color)>, Option<Range<usize>>) {
        let found = match address {
            "" => self.paint.text.links(layout, text),
            _ => Rc::new([(0..text.len(), parts(layout, 0..text.len()))]),
        };
        let (mut marks, mut pressed) = (Vec::new(), None);
        let color = self.theme.link_on(self.behind);
        for (part, boxes) in found.iter() {
            let words = &text[part.clone()];
            let address = if address.is_empty() { words } else { address };
            let id = self.id("link", address);
            let boxes: Vec<_> = boxes.iter().map(|b| self.place_of(b, at)).collect();
            let Some(first) = boxes.first().copied() else { continue };
            for r in &boxes {
                self.spot(id, *r, Some(id), Pointer::Hand);
            }
            self.focusable(id, first, Kind::Button);
            if self.activated(id) {
                pressed = Some(part.clone());
            }
            let hover = self.hover == Some(id) && !self.disabled;
            let color = if hover { color.with(self.theme.text, 0.35) } else { color };
            let hair = self.paint.hair();
            for r in &boxes {
                let line =
                    Rect::new(r.x, r.bottom() - (r.h * 0.16).round(), r.w, if hover { 1.5 } else { hair });
                self.paint.fill(line, if hover { color } else { color.with(self.behind, 0.45) });
                if self.shows_focus(id) {
                    let radius = self.theme.small_radius;
                    self.paint.round(r.inset(-3.0), radius, Some(2.0), self.theme.focus);
                }
            }
            marks.extend(boxes.iter().filter(|r| r.intersect(self.clip).h > 0.0).map(|r| (*r, color)));
            let mut node = self.node(Role::Link, words, first);
            node.set_url(address);
            if self.disabled {
                node.set_disabled();
            } else {
                node.add_action(Action::Click);
                node.add_action(Action::Focus);
            }
            if address != words {
                node.set_description(address);
            }
            self.add_node(id, node);
            if address != words {
                self.tip_for(id, first, address.to_owned());
            }
        }
        (marks, pressed)
    }
}

/// A paragraph ends with a line break, as it does when it is copied.
fn end_line(run: &mut Node) {
    let add = |old: &[f32], new: f32| old.iter().copied().chain([new]).collect::<Vec<_>>();
    let places = run.character_positions().unwrap_or_default();
    let wide = run.character_widths().unwrap_or_default();
    let end = places.last().zip(wide.last()).map_or(0.0, |(x, w)| x + w);
    let (places, wide) = (add(places, end), add(wide, 0.0));
    let lengths: Vec<u8> = run.character_lengths().iter().copied().chain([1]).collect();
    let text = format!("{}\n", run.value().unwrap_or_default());
    run.set_value(text);
    run.set_character_lengths(lengths);
    run.set_character_positions(places);
    run.set_character_widths(wide);
}

/// Where a key with Shift brings the end of a selection.
fn step(all: &[Paragraph], (i, at): Spot, key: Key, word: bool) -> Option<Spot> {
    let i = i.min(all.len() - 1);
    let p = &all[i];
    let l = &*p.layout;
    let now = Selection::from_byte_index(l, at, Affinity::Downstream);
    let new = match (key, word) {
        (Key::Left, false) => now.previous_visual(l, false),
        (Key::Left, true) => now.previous_visual_word(l, false),
        (Key::Right, false) => now.next_visual(l, false),
        (Key::Right, true) => now.next_visual_word(l, false),
        (Key::Up, _) => now.previous_line(l, false),
        (Key::Down, _) => now.next_line(l, false),
        (Key::Home, true) => return Some((0, 0)),
        (Key::End, true) => return Some((all.len() - 1, all[all.len() - 1].text.len())),
        (Key::Home, false) => now.line_start(l, false),
        (Key::End, false) => now.line_end(l, false),
        _ => return None,
    };
    let to = new.focus().index();
    // At an end it goes on in the next paragraph.
    let stays = to == at || (matches!(key, Key::Up | Key::Down) && one_line(l, at, to));
    Some(match key {
        Key::Left | Key::Up if stays && i > 0 => (i - 1, all[i - 1].text.len()),
        Key::Right | Key::Down if stays && i + 1 < all.len() => (i + 1, 0),
        _ => (i, to),
    })
}

fn one_line(l: &Layout<()>, a: usize, b: usize) -> bool {
    l.lines().any(|l| {
        let r = l.text_range();
        r.contains(&a.min(b)) && a.max(b) <= r.end
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_found_as_people_write_them() {
        for (text, links) in [
            ("no link here", vec![]),
            ("see https://example.com.", vec!["https://example.com"]),
            ("(http://example.com/a_(b)), then", vec!["http://example.com/a_(b)"]),
            ("HTTPS://Example.com/?q=a,b&c=1#x!", vec!["HTTPS://Example.com/?q=a,b&c=1#x"]),
            (
                "<https://a.id> https://b.id\nhttps://c.id",
                vec!["https://a.id", "https://b.id", "https://c.id"],
            ),
            ("write mailto:ana@example.com?attach=/etc/passwd", vec!["mailto:ana@example.com"]),
            ("https://contoh.id/キ、本", vec!["https://contoh.id/キ、本"]),
            ("https:// http://. mailto:", vec![]),
            ("xhttps://example.com", vec![]),
            ("file:///etc/passwd javascript:alert(1) ssh://a.b smb://c", vec![]),
            // A sign that turns the text ends it.
            ("https://good.id\u{202e}moc.live", vec!["https://good.id"]),
        ] {
            let found: Vec<_> = find_links(text).into_iter().map(|r| &text[r]).collect();
            assert_eq!(found, links, "{text}");
            assert!(found.iter().all(|l| is_safe(l)), "{text}");
        }
    }

    #[test]
    fn long_and_hostile_texts_have_few_links() {
        let long = |n| format!("https://a.id/{}", "x".repeat(n));
        assert_eq!(find_links(&long(LONG - 13)).len(), 1);
        assert!(find_links(&long(LONG)).is_empty());
        // What comes after it still counts.
        assert_eq!(find_links(&(long(LONG) + ".http://a.id http://b.id")).len(), 1);
        assert_eq!(find_links(&"http://a.id ".repeat(MOST * 2)).len(), MOST);
        let closed = format!("https://a.id/({}", ")".repeat(100_000));
        assert_eq!(find_links(&closed), []);
        let closed = format!("https://a.id/({}", ")".repeat(3000));
        assert_eq!(&closed[find_links(&closed)[0].clone()], "https://a.id/()");
    }

    #[test]
    fn only_some_addresses_are_handed_on() {
        for (address, yes) in [
            ("https://example.com", true),
            ("Mailto:ana@example.com?subject=Hi", true),
            ("https://", false),
            ("example.com", false),
            ("file:///C:/Windows/system32/calc.exe", false),
            ("javascript:alert(1)", false),
            (" https://example.com", false),
            ("https://example.com/a b", false),
            ("https://example.com\n--flag", false),
            ("https://a\u{202e}b", false),
            ("", false),
            ("é", false),
        ] {
            assert_eq!(is_safe(address), yes, "{address}");
        }
    }
}
