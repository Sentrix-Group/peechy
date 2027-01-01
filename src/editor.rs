//! The text of a field, in pieces that are laid out apart from each other. So
//! a change costs its own piece, and not all of a long text.

use crate::text::{Text, parts};
use crate::{Style, field::Line, field::lines_of};
use parley::{Affinity, BoundingBox, Cursor, Layout, Selection};
use std::{cell::OnceCell, ops::Range};

/// A piece has about so many bytes, and ends after a line break.
const PIECE: usize = 4 << 10;
/// A paragraph is only cut when it is longer than this. Then the line before
/// the cut can be short.
const PARAGRAPH: usize = 16 << 10;

pub(crate) struct Piece {
    /// Where it begins in the text, in pixels, and in lines.
    pub start: usize,
    pub y: f32,
    pub first: usize,
    len: usize,
    h: f32,
    /// Without the empty line after its last break, when a piece follows.
    pub count: usize,
    pub layout: Layout<()>,
    lines: OnceCell<Vec<Line>>,
}

impl Piece {
    pub fn range(&self) -> Range<usize> {
        self.start..self.start + self.len
    }

    pub fn lines(&self) -> &[Line] {
        &self.lines.get_or_init(|| lines_of(&self.layout))[..self.count]
    }
}

/// A place between two letters. At the end of a line that goes on in the next
/// one, the affinity says which of the two.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Spot(pub usize, pub Affinity);

fn spot(at: usize) -> Spot {
    Spot(at, Affinity::Downstream)
}

pub(crate) struct Editor {
    text: String,
    /// Never empty.
    pieces: Vec<Piece>,
    /// One line, which is never cut.
    line: bool,
    style: Style,
    scale: f32,
    width: Option<f32>,
    pub stale: bool,
    anchor: Spot,
    focus: Spot,
    /// The word or the paragraph that was clicked first, while dragging.
    base: Option<(Range<usize>, bool)>,
    /// Where up and down want to go, in pixels.
    column: Option<f32>,
    /// What the input method is not ready with.
    compose: Option<Range<usize>>,
    caret: bool,
}

/// How a cursor moves in one piece.
type Step = fn(&Cursor, &Layout<()>) -> Cursor;

impl Editor {
    pub fn new(line: bool, style: Style) -> Self {
        Self {
            text: String::new(),
            pieces: Vec::new(),
            line,
            style,
            scale: 1.0,
            width: None,
            stale: true,
            anchor: spot(0),
            focus: spot(0),
            base: None,
            column: None,
            compose: None,
            caret: true,
        }
    }

    /// Call it before anything else. `width` is in pixels.
    pub fn fit(&mut self, t: &mut Text, style: Style, scale: f32, width: Option<f32>) {
        let same = !self.stale && (self.style.size, self.scale) == (style.size, scale);
        let wide = self.width == width;
        (self.style, self.scale, self.width, self.stale) = (style, scale, width, false);
        if !same {
            self.pieces = self.cut(t, 0..self.text.len());
        } else if !wide {
            for p in &mut self.pieces {
                p.layout.break_all_lines(width);
                p.lines = OnceCell::new();
            }
        } else {
            return;
        }
        self.place();
    }

    fn cut(&self, t: &mut Text, mut part: Range<usize>) -> Vec<Piece> {
        let mut new = Vec::new();
        loop {
            let text = &self.text[part.clone()];
            let len = if self.line { text.len() } else { first_piece(text) };
            let layout = t.make(&text[..len], &self.style, self.scale, self.width);
            new.push(Piece {
                start: 0,
                y: 0.0,
                first: 0,
                len,
                h: 0.0,
                count: 0,
                layout,
                lines: OnceCell::new(),
            });
            part.start += len;
            if part.is_empty() {
                return new;
            }
        }
    }

    /// Puts the pieces below each other.
    fn place(&mut self) {
        let (mut start, mut y, mut first) = (0, 0.0, 0);
        let last = self.pieces.len() - 1;
        for (i, p) in self.pieces.iter_mut().enumerate() {
            (p.start, p.y, p.first) = (start, y, first);
            (p.count, p.h) = (p.layout.len(), p.layout.height());
            let end = start + p.len;
            if i < last && self.text[..end].ends_with('\n') {
                p.count -= 1;
                p.h = p.layout.get(p.count).map_or(p.h, |l| l.metrics().block_min_coord);
            }
            (start, y, first) = (end, y + p.h, first + p.count);
        }
    }

    fn replace(&mut self, t: &mut Text, part: Range<usize>, new: &str) {
        let (a, mut b) = (self.piece_at(part.start), self.piece_at(part.end));
        let start = self.pieces[a].start;
        let mut end = self.pieces[b].range().end - part.len() + new.len();
        self.text.replace_range(part, new);
        // A small rest joins the next one, and so does a word that was cut.
        let small = end - start < PIECE / 4 || !self.text[..end].ends_with(['\n', ' ']);
        if small && let Some(next) = self.pieces.get(b + 1) {
            (b, end) = (b + 1, end + next.len);
        }
        let pieces = self.cut(t, start..end);
        self.pieces.splice(a..=b, pieces);
        self.place();
    }

    fn piece_at(&self, at: usize) -> usize {
        self.pieces.partition_point(|p| p.start <= at).max(1) - 1
    }

    fn find(&self, s: Spot) -> (&Piece, Cursor) {
        let mut i = self.piece_at(s.0);
        let goes_on = s.1 == Affinity::Upstream && !self.text[..s.0].ends_with('\n');
        if goes_on && i > 0 && self.pieces[i].start == s.0 {
            i -= 1;
        }
        let p = &self.pieces[i];
        (p, Cursor::from_byte_index(&p.layout, s.0 - p.start, s.1))
    }

    /// The piece with the cursor or the other end of the selection in it.
    pub fn piece_of(&self, s: Spot) -> &Piece {
        self.find(s).0
    }

    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// Those that can be seen between two heights, in pixels.
    pub fn seen(&self, view: Range<f32>) -> &[Piece] {
        let from = self.pieces.partition_point(|p| p.y + p.h < view.start);
        let to = self.pieces.partition_point(|p| p.y <= view.end);
        &self.pieces[from.min(to)..to]
    }

    /// With what the input method is not ready with.
    pub fn raw(&self) -> &str {
        &self.text
    }

    fn parts(&self) -> [&str; 2] {
        let gap = self.compose.clone().unwrap_or(self.text.len()..self.text.len());
        [&self.text[..gap.start], &self.text[gap.end..]]
    }

    pub fn text(&self) -> String {
        self.parts().concat()
    }

    pub fn is(&self, text: &str) -> bool {
        let [a, b] = self.parts();
        text.len() == a.len() + b.len() && text.starts_with(a) && text.ends_with(b)
    }

    pub fn composing(&self) -> Option<Range<usize>> {
        self.compose.clone()
    }

    pub fn ends(&self) -> (Spot, Spot) {
        (self.anchor, self.focus)
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor.0.min(self.focus.0)..self.anchor.0.max(self.focus.0)
    }

    pub fn selected(&self) -> Option<&str> {
        let some = self.compose.is_none() && self.anchor.0 != self.focus.0;
        some.then(|| &self.text[self.selection()])
    }

    pub fn height(&self) -> f32 {
        self.pieces.last().map_or(0.0, |p| p.y + p.h)
    }

    /// Only lays out again what is different. Also ends what the input method
    /// was doing.
    pub fn set_text(&mut self, t: &mut Text, new: &str) {
        (self.compose, self.caret) = (None, true);
        let old = &self.text;
        let same = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
        let from = old.floor_char_boundary(same).min(new.floor_char_boundary(same));
        let most = old.len().min(new.len()) - from;
        let same = old.bytes().rev().zip(new.bytes().rev()).take(most).take_while(|(a, b)| a == b).count();
        let whole = |s: &str| s.len() - s.ceil_char_boundary(s.len() - same);
        let same = whole(old).min(whole(new));
        self.replace(t, from..old.len() - same, &new[from..new.len() - same]);
        self.select(self.text.len(), self.text.len());
    }

    /// In place of the selection. What the input method was doing stays.
    pub fn insert(&mut self, t: &mut Text, new: &str) {
        self.finish_compose();
        let part = self.selection();
        let end = part.start + new.len();
        self.replace(t, part, new);
        self.select(end, end);
    }

    fn remove(&mut self, t: &mut Text, part: Range<usize>) {
        self.select(part.start, part.end);
        self.insert(t, "");
    }

    /// The selection, or what `step` goes over.
    pub fn delete(&mut self, t: &mut Text, step: Step) {
        if self.anchor.0 == self.focus.0 {
            self.go(step, true);
        }
        self.insert(t, "");
    }

    /// The selection, or what is before the cursor. Of a letter with accents
    /// only the last one.
    pub fn backspace(&mut self, t: &mut Text) {
        let at = self.focus.0;
        if self.anchor.0 != at || at == 0 {
            return self.insert(t, "");
        }
        let p = &self.pieces[self.piece_at(at - 1)];
        let end = Cursor::from_byte_index(&p.layout, at - p.start, Affinity::Upstream);
        // Not half of a flag or of a boxed digit.
        let half = |c| matches!(c, '\u{1f1e6}'..='\u{1f1ff}' | '\u{20e3}');
        let whole = end.logical_clusters(&p.layout)[0]
            .filter(|c| c.is_emoji() || self.text[..at].ends_with(half))
            .map(|c| p.start + c.text_range().start);
        let letter = self.text[..at].chars().next_back().map_or(0, char::len_utf8);
        self.remove(t, whole.unwrap_or(at - letter)..at);
    }

    /// Text that the input method is not ready with, and the cursor in it.
    pub fn set_compose(&mut self, t: &mut Text, new: &str, cursor: Option<(usize, usize)>) {
        let part = self.compose.take().unwrap_or(self.selection());
        let start = part.start;
        self.replace(t, part, new);
        let (a, b) = cursor.unwrap_or_default();
        self.select(start + a, start + b);
        (self.compose, self.caret) = (Some(start..start + new.len()), cursor.is_some());
    }

    pub fn clear_compose(&mut self, t: &mut Text) {
        if let Some(part) = self.compose.take() {
            self.remove(t, part);
            self.caret = true;
        }
    }

    pub fn finish_compose(&mut self) {
        (self.compose, self.caret) = (None, true);
    }

    fn set(&mut self, to: Spot, extend: bool) {
        self.focus = to;
        if !extend {
            self.anchor = to;
        }
        (self.base, self.column) = (None, None);
    }

    /// Nothing when one of them is inside a code point.
    pub fn select(&mut self, from: usize, to: usize) {
        if self.text.is_char_boundary(from) && self.text.is_char_boundary(to) {
            self.set(spot(from), false);
            self.set(spot(to), true);
        }
    }

    pub fn select_all(&mut self) {
        self.select(0, self.text.len());
    }

    /// Moves the cursor, into the next piece when this one has no more.
    pub fn go(&mut self, step: Step, extend: bool) {
        let (p, at) = self.find(self.focus);
        let mut to = (p.start, step(&at, &p.layout));
        if to.1 == at {
            let (start, end) = (p.start, p.range().end);
            if at.index() == 0 && start > 0 {
                let p = &self.pieces[self.piece_at(start - 1)];
                let at = Cursor::from_byte_index(&p.layout, p.len, Affinity::Upstream);
                to = (p.start, step(&at, &p.layout));
            } else if at.index() == p.len && end < self.text.len() {
                let p = &self.pieces[self.piece_at(end)];
                to = (end, step(&Cursor::from_byte_index(&p.layout, 0, Affinity::Downstream), &p.layout));
            }
        }
        self.set(Spot(to.0 + to.1.index(), to.1.affinity()), extend);
    }

    /// To the start or the end of the line as it is seen.
    pub fn go_edge(&mut self, end: bool, extend: bool) {
        let (p, at) = self.find(self.focus);
        let at = Selection::from(at);
        let to = if end { at.line_end(&p.layout, false) } else { at.line_start(&p.layout, false) }.focus();
        self.set(Spot(p.start + to.index(), to.affinity()), extend);
    }

    /// Down by so many lines, or up. Further than the text goes to its end.
    pub fn go_lines(&mut self, n: isize, extend: bool) {
        let (p, at) = self.find(self.focus);
        let c = at.geometry(&p.layout, 0.0);
        let x = self.column.unwrap_or(c.x0 as f32);
        let middle = ((c.y0 + c.y1) / 2.0) as f32;
        let above = |l: &parley::Line<'_, ()>| l.metrics().block_max_coord <= middle;
        let line = p.first + p.layout.lines().take_while(above).count().min(p.count - 1);
        let to = line.checked_add_signed(n).map(|line| {
            let p = &self.pieces[self.pieces.partition_point(|p| p.first <= line).max(1) - 1];
            let line = (line - p.first < p.count).then(|| p.layout.get(line - p.first)).flatten()?;
            let m = line.metrics();
            let at = Cursor::from_point(&p.layout, x, (m.block_min_coord + m.block_max_coord) / 2.0);
            Some(Spot(p.start + at.index(), at.affinity()))
        });
        let past = to.is_none_or(|to| to.is_none());
        self.set(to.unwrap_or(Some(spot(0))).unwrap_or(spot(self.text.len())), extend);
        self.column = (!past).then_some(x);
    }

    /// The piece at a height, and the height in it.
    fn at_height(&self, y: f32) -> (&Piece, f32) {
        let p = &self.pieces[self.pieces.partition_point(|p| p.y <= y).max(1) - 1];
        (p, (y - p.y).clamp(0.0, (p.h - 1.0).max(0.0)))
    }

    fn spot_at(&self, x: f32, y: f32) -> Spot {
        let (p, y) = self.at_height(y);
        let at = Cursor::from_point(&p.layout, x, y);
        Spot(p.start + at.index(), at.affinity())
    }

    fn word_at(&self, x: f32, y: f32) -> Range<usize> {
        let (p, y) = self.at_height(y);
        let word = Selection::word_from_point(&p.layout, x, y).text_range();
        let word = p.start + word.start..p.start + word.end;
        // Beside the end of a line, the last word and not the line break.
        if self.text.get(word.clone()) != Some("\n") {
            return word;
        }
        if self.text[..word.start].ends_with('\n') || word.start == 0 {
            return word.start..word.start;
        }
        let end = Cursor::from_byte_index(&p.layout, word.start - p.start, Affinity::Upstream);
        p.start + end.previous_visual_word(&p.layout).index()..word.start
    }

    fn paragraph_at(&self, x: f32, y: f32) -> Range<usize> {
        let at = self.spot_at(x, y).0;
        let start = self.text[..at].rfind('\n').map_or(0, |i| i + 1);
        start..self.text[at..].find('\n').map_or(self.text.len(), |i| at + i)
    }

    /// A click, or several in a row: for a word and for a paragraph.
    pub fn click(&mut self, clicks: u8, x: f32, y: f32) {
        let word = clicks == 2;
        let part = match clicks {
            1 => return self.set(self.spot_at(x, y), false),
            2 => self.word_at(x, y),
            _ => self.paragraph_at(x, y),
        };
        self.select(part.start, part.end);
        self.base = Some((part, word));
    }

    /// As the last click did: by letters, by words or by paragraphs.
    pub fn drag(&mut self, x: f32, y: f32) {
        let Some((base, word)) = self.base.clone() else { return self.set(self.spot_at(x, y), true) };
        let to = if word { self.word_at(x, y) } else { self.paragraph_at(x, y) };
        match to.start < base.start {
            true => self.select(base.end, to.start),
            false => self.select(base.start, to.end.max(base.end)),
        }
        self.base = Some((base, word));
    }

    /// Where the cursor is, in pixels. None when the input method hides it.
    pub fn cursor(&self) -> Option<BoundingBox> {
        self.caret.then(|| {
            let (p, at) = self.find(self.focus);
            lower(at.geometry(&p.layout, 0.0), p.y)
        })
    }

    /// The places of a part of the text that is in view, in pixels.
    pub fn boxes(&self, part: Range<usize>, view: Range<f32>) -> Vec<BoundingBox> {
        let mut all = Vec::new();
        for p in self.seen(view) {
            let from = part.start.max(p.start) - p.start;
            let to = part.end.min(p.range().end).saturating_sub(p.start);
            if from < to {
                let boxes = parts(&p.layout, from..to).into_iter();
                all.extend(boxes.filter(|b| b.y0 < p.h.into()).map(|b| lower(b, p.y)));
            }
        }
        all
    }

    /// What the window of an input method should not cover, with some room.
    pub fn ime_area(&self, view: Range<f32>) -> BoundingBox {
        let (p, at) = self.find(self.focus);
        let focus = lower(at.geometry(&p.layout, 0.0), p.y);
        let boxes = self.boxes(self.compose.clone().unwrap_or(self.selection()), view);
        let here = boxes.into_iter().filter(|b| self.compose.is_some() || b.y0 == focus.y0);
        let all = here.fold(focus, |a, b| a.union(b));
        let room = f64::from(1.8 * self.style.size * self.scale);
        let most = self.width.map_or(f64::INFINITY, f64::from);
        BoundingBox { x0: (all.x0 - room).max(0.0), x1: (all.x1 + room).min(most), ..all }
    }
}

fn lower(b: BoundingBox, y: f32) -> BoundingBox {
    BoundingBox { y0: b.y0 + f64::from(y), y1: b.y1 + f64::from(y), ..b }
}

/// How long the first piece of a text is.
fn first_piece(text: &str) -> usize {
    let first = &text[..text.floor_char_boundary(PIECE)];
    if let Some(i) = first.rfind('\n').filter(|_| first.len() < text.len()) {
        return i + 1;
    }
    let most = &text[..text.floor_char_boundary(PARAGRAPH)];
    if let Some(i) = most[first.len()..].find('\n') {
        return first.len() + i + 1;
    }
    if most.len() == text.len() {
        return text.len();
    }
    // Before a letter, so that no accent stands alone.
    let letter = || most.char_indices().rev().take(PIECE).find(|(_, c)| c.is_alphanumeric());
    most.rfind(' ').map(|i| i + 1).or_else(|| Some(letter()?.0).filter(|i| *i > 0)).unwrap_or(most.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Theme};

    struct Rand(u64);

    impl Rand {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % n
        }
    }

    fn editor(t: &mut Text, text: &str) -> Editor {
        let mut e = Editor::new(false, Style::new(14.0, Color::hex(0)));
        e.fit(t, e.style, 1.0, Some(300.0));
        e.set_text(t, text);
        e
    }

    fn check(e: &Editor) {
        let (mut at, mut y, mut first) = (0, 0.0, 0);
        for p in &e.pieces {
            assert_eq!((p.start, p.y, p.first), (at, y, first));
            assert!(p.len <= PARAGRAPH && (p.len > 0 || e.text.is_empty()));
            assert!(p.count > 0 && p.lines().len() == p.count);
            (at, y, first) = (at + p.len, y + p.h, first + p.count);
        }
        assert_eq!(at, e.text.len());
    }

    #[test]
    fn pieces_look_like_one_text() {
        let mut t = Text::new(&Theme::light());
        let text =
            "Picked the lower rows before noon, the fruit by the wall is a week ahead.\nThe ladder\n\n";
        let e = editor(&mut t, &text.repeat(200));
        check(&e);
        assert!(e.pieces.len() > 3);
        let whole = t.make(&e.text, &e.style, 1.0, Some(300.0));
        // Every piece begins at a whole pixel.
        let near = e.pieces.len() as f32;
        assert!((e.height() - whole.height()).abs() <= near);
        assert_eq!(e.pieces.iter().map(|p| p.count).sum::<usize>(), whole.len());
        let all = e.boxes(0..e.text.len(), 0.0..f32::INFINITY);
        let same = |a: BoundingBox, b: BoundingBox| {
            assert_eq!((a.x0, a.x1), (b.x0, b.x1));
            assert!((a.y0 - b.y0).abs() <= near.into(), "{a:?} {b:?}");
        };
        let boxes = parts(&whole, 0..e.text.len());
        assert_eq!(all.len(), boxes.len());
        all.into_iter().zip(boxes).for_each(|(a, b)| same(a, b));
        for at in (0..e.text.len()).step_by(37) {
            let one = Cursor::from_byte_index(&whole, at, Affinity::Downstream);
            let (p, c) = e.find(spot(at));
            same(lower(c.geometry(&p.layout, 0.0), p.y), one.geometry(&whole, 0.0));
        }
    }

    #[test]
    fn keys_go_through_all_pieces() {
        let mut t = Text::new(&Theme::light());
        let notes = "Dry until Friday.\n\nThe ladder needs a new step.\n".repeat(200);
        // The second one has no place to be cut, and the third only spaces.
        for text in [notes, "x".repeat(40_000), "ab ".repeat(14_000)] {
            let mut e = editor(&mut t, &text);
            assert!(e.pieces.len() > 2);
            let steps: [(Step, Step); 2] = [
                (Cursor::next_visual, Cursor::previous_visual),
                (Cursor::next_visual_word, Cursor::previous_visual_word),
            ];
            for (right, left) in steps {
                e.select(0, 0);
                for (step, end) in [(right, text.len()), (left, 0)] {
                    let mut n = 0;
                    while e.focus.0 != end {
                        let before = e.focus.0;
                        e.go(step, false);
                        // Only to the other side of a line counts too.
                        let forward = e.focus.0 >= before;
                        assert!(e.focus.0 == before || forward == (end > 0));
                        n += 1;
                        assert!(n <= text.len() + e.pieces.len() * 1000, "it hangs at {before}");
                    }
                }
            }
            let lines = e.pieces.iter().map(|p| p.count).sum::<usize>();
            for (n, end) in [(1, text.len()), (-1, 0)] {
                let mut seen = 0;
                while e.focus.0 != end {
                    e.go_lines(n, false);
                    seen += 1;
                    assert!(seen <= lines + 1);
                }
                assert!(seen + 1 >= lines, "{seen} of {lines}");
            }
        }
    }

    #[test]
    fn changes_are_as_if_all_was_laid_out_again() {
        let mut t = Text::new(&Theme::light());
        let mut r = Rand(7);
        let some = ["a", " ", "\n", "\n\n", "peach ", "\u{1f351}", "e\u{301}", "سلام ", "\u{1f1ee}\u{1f1e9}"];
        let long = ["x".repeat(9000), "Dry until noon.\n".repeat(700), "ripe ".repeat(5000)];
        for start in ["", "one\ntwo", &long[1], &long[2], &long[0]] {
            let mut e = editor(&mut t, start);
            let mut text = start.to_owned();
            for _ in 0..120 {
                let mut at = || text.floor_char_boundary(r.below(text.len() + 1));
                let (a, mut b) = (at(), at());
                if r.below(4) > 0 {
                    b = text.floor_char_boundary((a + r.below(5)).min(text.len())).max(a);
                }
                let part = a.min(b)..a.max(b);
                let new = match r.below(20) {
                    0 => long[r.below(3)].as_str(),
                    n => some[n % some.len()],
                };
                e.select(part.start, part.end);
                e.insert(&mut t, new);
                text.replace_range(part, new);
                assert!(e.is(&text));
                check(&e);
            }
            // Undo sets the old text again.
            e.set_text(&mut t, start);
            assert!(e.is(start));
            check(&e);
            e.set_text(&mut t, &text);
            check(&e);
            for _ in 0..40 {
                let at = text.floor_char_boundary(r.below(text.len() + 1));
                e.select(at, at);
                e.backspace(&mut t);
                e.delete(&mut t, Cursor::next_logical_word);
                check(&e);
            }
        }
    }

    #[test]
    fn keys_while_the_input_method_is_busy_do_no_harm() {
        let mut t = Text::new(&Theme::light());
        let all: [fn(&mut Editor, &mut Text); 5] = [
            |e, t| e.backspace(t),
            |e, t| e.delete(t, Cursor::previous_logical_word),
            |e, t| e.insert(t, ""),
            |e, t| e.set_text(t, "a"),
            |e, t| e.clear_compose(t),
        ];
        for act in all {
            let mut e = editor(&mut t, "ab");
            e.set_compose(&mut t, "\u{304b}\u{304d}", Some((0, 6)));
            assert!(e.is("ab") && e.raw().len() == 8);
            act(&mut e, &mut t);
            assert!(e.composing().is_none() && e.text() == e.raw());
            check(&e);
        }
    }

    #[test]
    fn a_paragraph_that_was_cut_grows_together() {
        let mut t = Text::new(&Theme::light());
        let mut e = editor(&mut t, &"ripe ".repeat(5000));
        let cut = e.pieces[1].start;
        // Without the space there is no place for a new line.
        e.select(cut, cut);
        e.backspace(&mut t);
        check(&e);
        assert!(e.pieces.iter().all(|p| p.start != cut - 1));
    }
}
