//! Where widgets go: the page, a side, rows, columns and the gaps.

use crate::motion::Part;
use crate::shortcut::Shortcut;
use crate::ui::{FADE, Pointer, Region, STEP};
use crate::{Event, Icon, Rect, Ui};
use accesskit::{Action, Node, NodeId, Role};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Between widgets that stand next to each other.
const NEXT: f32 = 12.0;
/// A column that would be narrower takes the whole line.
const COLUMN: f32 = 140.0;

/// What a widget is, to know the gap before and after it.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Gap {
    /// The first widget, or one after `space`.
    #[default]
    Start,
    Title,
    Heading,
    /// A row of a group. These touch.
    Row,
    /// A box to tick. These touch too.
    Check,
    Block,
}

/// Widgets next to each other.
pub(crate) struct Flow {
    left: f32,
    pub width: f32,
    /// Where the next one goes.
    x: f32,
    /// Top and height of this line.
    top: f32,
    height: f32,
    /// With a number, all are equally wide.
    cells: Option<u16>,
    /// `area` is the place of the last widget.
    open: bool,
    id: NodeId,
    /// Width of what comes after a widget that takes the rest of the line,
    /// and what it was the last time.
    after: Option<f32>,
    before: f32,
}

/// Said in front of a widget, for that widget only.
#[derive(Default)]
pub(crate) struct Extra {
    pub key: Option<u64>,
    pub note: Option<String>,
    pub hint: Option<String>,
    pub height: Option<f32>,
    pub step: Option<f64>,
    pub most: Option<usize>,
    /// The icon, and true when it is shown instead of the name.
    pub icon: Option<(Icon, bool)>,
    pub shortcut: Option<Shortcut>,
}

/// The part of the window that widgets go to by themselves.
pub(crate) struct Page {
    region: usize,
    outside: Outside,
    top: f32,
    /// How many there were before it. Later ones are cut with it.
    spots: usize,
}

type Outside = (Rect, Rect, Option<usize>);

pub(crate) fn hash(value: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

impl Ui {
    /// Names the next widget, so that it stays the same one when its text
    /// changes: `ui.key("send").button(text)`.
    pub fn key(&mut self, key: impl Hash) -> &mut Self {
        self.next.key = Some(hash(key));
        self
    }

    /// A smaller line below the name of the next [`Ui::switch`] or
    /// [`Ui::open_row`]: `ui.note("At night too").switch("Sound", &mut on)`.
    pub fn note(&mut self, text: &str) -> &mut Self {
        self.next.note = Some(text.to_owned());
        self
    }

    /// Shown in the next text field while it is empty:
    /// `ui.hint("Optional").text_field("City", &mut city)`.
    pub fn hint(&mut self, text: &str) -> &mut Self {
        self.next.hint = Some(text.to_owned());
        self
    }

    /// The next text field takes at most so many characters, counted as `char`:
    /// `ui.max_length(50).text_field("City", &mut city)`. More cannot be typed,
    /// and what is pasted is cut. A value that the app itself made longer stays
    /// whole.
    ///
    /// Without it that is 4096 in a field of one line, and a million in a
    /// [`Ui::text_area`].
    pub fn max_length(&mut self, characters: usize) -> &mut Self {
        self.next.most = Some(characters);
        self
    }

    /// The height in points of the next list, text area or picture:
    /// `ui.height(200.0).text_area("Text", &mut text)`. With
    /// `f32::INFINITY` it takes what is left of the window.
    pub fn height(&mut self, h: f32) -> &mut Self {
        self.next.height = Some(h);
        self
    }

    /// An icon before the name of the next button, row or line of a menu:
    /// `ui.icon(Icon::TRASH).danger("Delete")`. A [`Ui::list`] has
    /// [`Item::icon`](crate::Item::icon).
    pub fn icon(&mut self, icon: Icon) -> &mut Self {
        self.next.icon = Some((icon, false));
        self
    }

    /// An icon instead of the name of the next button:
    /// `ui.icon_only(Icon::SEARCH).button("Search")`. The name is in its
    /// tooltip, and a screen reader speaks it.
    pub fn icon_only(&mut self, icon: Icon) -> &mut Self {
        self.next.icon = Some((icon, true));
        self
    }

    /// How much one press of an arrow changes the next [`Ui::number`], and
    /// so how many decimals it has:
    /// `ui.step(0.25).number("Hours", &mut hours, 0.0..=24.0)`.
    pub fn step(&mut self, step: f64) -> &mut Self {
        self.next.step = Some(step);
        self
    }

    /// Exactly `h` points instead of the usual gap. 0 puts two widgets right
    /// against each other.
    pub fn space(&mut self, h: f32) {
        self.take(h);
        self.prev = Gap::Start;
    }

    /// Widgets in here stand next to each other, over more lines when they do
    /// not fit. Buttons, texts and pictures are as wide as they are, and
    /// something like a text field takes the rest.
    pub fn row<R>(&mut self, body: impl FnOnce(&mut Ui) -> R) -> R {
        self.any_row(None, body)
    }

    /// Like [`Ui::row`], with `n` widgets in a line that are equally wide.
    /// What gets too narrow takes a whole line. Several widgets below each
    /// other in one column go in a [`Ui::scope`].
    pub fn columns<R>(&mut self, n: u16, body: impl FnOnce(&mut Ui) -> R) -> R {
        self.any_row(Some(n.max(1)), body)
    }

    fn any_row<R>(&mut self, cells: Option<u16>, body: impl FnOnce(&mut Ui) -> R) -> R {
        self.begin(Gap::Block, None);
        let a = self.area;
        let id = self.id("row", "");
        let new = Flow {
            left: a.x,
            width: a.w,
            x: a.x,
            top: a.y,
            height: 0.0,
            cells,
            open: false,
            id,
            after: None,
            before: self.after.get(&id).copied().unwrap_or(0.0),
        };
        let outside = self.flow.replace(new);
        let result = body(self);
        self.end_cell();
        let bottom = self.flow.as_ref().map_or(a.y, |f| f.top + f.height);
        if let Some((id, after)) = self.flow.as_ref().and_then(|f| Some((f.id, f.after?))) {
            self.after_now.insert(id, after);
        }
        self.flow = outside;
        self.area = a;
        self.take(bottom - a.y);
        result
    }

    /// Keeps the widgets of one thing together. Use it when a screen repeats
    /// widgets, with a key that stays with the thing, such as its number in a
    /// database. Then the focus stays right when another one is removed. In
    /// [`Ui::columns`] all of it is one column.
    pub fn scope<R>(&mut self, key: impl Hash, body: impl FnOnce(&mut Ui) -> R) -> R {
        let outside = self.scope;
        self.scope = hash((outside, hash(key)));
        let result = if self.flow.as_ref().is_some_and(|f| f.cells.is_some()) {
            self.begin(Gap::Block, None);
            let flow = self.flow.take();
            self.prev = Gap::Start;
            let result = body(self);
            self.flow = flow;
            result
        } else {
            body(self)
        };
        self.scope = outside;
        result
    }

    /// A part at the left, `w` points wide, that scrolls by itself. The rest
    /// of the screen goes to the right of it. What came before stays above
    /// both. Inside a dialog, a row or columns it is not a part of its own.
    pub fn side<R>(&mut self, w: f32, body: impl FnOnce(&mut Ui) -> R) -> R {
        let free = self.flow.is_none() && self.page.as_ref().is_some_and(|p| self.region == Some(p.region));
        if !free {
            return body(self);
        }
        let mut rest = self.cut_page();
        let w = w.min(rest.w / 2.0).max(0.0);
        let r = Rect { w, ..rest };
        rest = Rect::new(rest.x + w, rest.y, rest.w - w, rest.h);

        let t = self.theme.clone();
        // Up to the top of the window, when the title bar has nothing there.
        let up = self.title.filter(|title| !t.pixel && !self.named && r.y <= title.bottom() && r.x == 0.0);
        let all = up.map_or(r, |title| Rect::new(0.0, 0.0, r.w, title.h + r.h));
        let hair = self.paint.hair();
        self.side_title = up.map(|_| r.w);
        self.paint.set_clip(self.window());
        self.paint.fill(all, t.panel);
        self.paint.fill(Rect::new(all.right() - hair, all.y, hair, all.h), t.line);
        self.paint.set_clip(self.clip);
        let behind = std::mem::replace(&mut self.behind, t.panel);
        let id = self.id("side", "");
        let view = Rect { w: (r.w - 1.0).max(0.0), ..r };
        let node = self.node(Role::ScrollView, "", view);
        let outside = self.begin_region(id, view, FADE);
        self.regions.last_mut().expect("just made").fills = true;
        self.open_node(id, node);
        let pad = t.padding / 2.0;
        self.in_side = !t.pixel;
        // Right below the title bar there is room already.
        let above = if up.is_some() { 4.0 } else { pad };
        let top = view.y + above - self.scroll_of(id);
        self.area = Rect::new(view.x + pad, top, (view.w - 2.0 * pad).max(1.0), f32::MAX);
        self.prev = Gap::Start;
        let result = body(self);
        let content = self.area.y - top + above + pad;
        self.in_side = false;
        self.end_region(outside, content);
        self.close_node();
        self.behind = behind;
        self.start_page(rest, id.0, "");
        result
    }

    // ---- The page --------------------------------------------------------

    /// Fills `view` with a page that scrolls when it has to.
    pub(crate) fn start_page(&mut self, view: Rect, key: u64, name: &str) {
        let pad = self.theme.padding;
        let id = NodeId(hash(("page", key, name)).max(2));
        let node = self.node(Role::ScrollView, name, view);
        let outside = self.begin_region(id, view, FADE);
        self.regions.last_mut().expect("just made").fills = true;
        self.open_node(id, node);
        let top = view.y + pad * 0.75 - self.scroll_of(id);
        // Room for the scroll bar, also when there is none. A thin one fits
        // beside the content.
        let bar = if self.theme.pixel { 14.0 } else { 0.0 };
        let w = (view.w - 2.0 * pad - bar).clamp(0.0, self.theme.max_width);
        let x = view.x + pad.max((view.w - w - bar) / 2.0);
        self.area = Rect::new(x, top, w, f32::MAX);
        self.prev = Gap::Start;
        let region = self.regions.len() - 1;
        self.page = Some(Page { region, outside, top, spots: self.spots.len() });
    }

    pub(crate) fn end_page(&mut self) {
        let Some(p) = self.page.take() else { return };
        let content = self.area.y - p.top + self.theme.padding * 1.75;
        let id = self.regions[p.region].id;
        let view = self.regions[p.region].view;
        self.end_region(p.outside, content);
        // The title bar has no line of its own. One comes when something is
        // out of view below it.
        if !self.theme.pixel && self.title.is_some_and(|t| t.bottom() == view.y) {
            let away = if self.scroll_of(id) > 0.5 { 1.0 } else { 0.0 };
            let part = self.glide(id, Part::On, away, 120);
            let line = Rect { h: self.paint.hair(), ..view };
            self.paint.shade(line, self.theme.line, part);
        }
        self.close_node();
    }

    /// Nothing is on the page yet.
    pub(crate) fn page_is_empty(&self) -> bool {
        self.flow.is_none()
            && self.page.as_ref().is_some_and(|p| self.region == Some(p.region) && self.area.y == p.top)
    }

    /// Ends the page below what is on it, and gives the place that is free.
    /// What is on it can take half of the window, and then scrolls.
    pub(crate) fn cut_page(&mut self) -> Rect {
        let empty = self.page_is_empty();
        let Some(p) = &self.page else { return self.area };
        let (region, spots, top) = (p.region, p.spots, p.top);
        let view = self.regions[region].view;
        // A dialog that was called before is in it, and stays.
        if empty && region + 1 == self.regions.len() {
            let p = self.page.take().expect("just seen");
            self.regions.pop();
            self.open.pop();
            (self.area, self.region) = (p.outside.0, p.outside.2);
            self.set_clip(p.outside.1);
            return view;
        }
        let used = if empty { 0.0 } else { self.area.y - top + self.theme.padding * 1.5 };
        let head = Rect { h: used.min(view.h / 2.0), ..view };
        self.regions[region].view = head;
        self.regions[region].fills = false;
        self.spots[spots..]
            .iter_mut()
            .filter(|s| s.inside.is_none())
            .for_each(|s| s.rect = s.rect.intersect(head));
        self.edit_node(|n| n.set_bounds(crate::ui::bounds(head)));
        self.area.y = top + used - self.theme.padding * 1.75;
        self.end_page();
        let rest = Rect::new(view.x, head.bottom(), view.w, view.h - head.h);
        if empty {
            return rest;
        }
        // Something may stick out below.
        self.paint.fill(rest, self.theme.back);
        let hair = self.paint.hair();
        self.paint.fill(Rect { h: hair, ..rest }, self.theme.line);
        Rect { y: rest.y + hair, h: (rest.h - hair).max(0.0), ..rest }
    }

    // ---- For widgets -----------------------------------------------------

    /// Every widget starts with this. It adds the gap or goes to the next
    /// place in a row, and takes what was said in front. `wide` is how wide
    /// the widget is by itself.
    pub(crate) fn begin(&mut self, gap: Gap, wide: Option<f32>) {
        self.end_text_menu();
        self.now = std::mem::take(&mut self.next);
        self.end_cell();
        if gap != Gap::Row || self.prev != Gap::Row || self.flow.is_some() {
            self.row = None;
        }
        if let Some(f) = &mut self.flow {
            let full = f.width;
            let rest = f.left + full - f.x;
            let w = match f.cells.map(f32::from) {
                Some(n) => {
                    let cell = (full - NEXT * (n - 1.0)) / n;
                    if wide.map_or(cell >= COLUMN.min(full), |w| w <= cell) { cell } else { full }
                }
                None => match (wide, &mut f.after) {
                    (Some(w), after) => {
                        after.iter_mut().for_each(|a| *a += w + NEXT);
                        w
                    }
                    // Leaves room for buttons after it.
                    (None, after @ None) if rest - f.before >= COLUMN => {
                        *after = Some(0.0);
                        rest - f.before
                    }
                    _ if rest < COLUMN => full,
                    _ => rest,
                },
            };
            // Half a point, because widths are rounded.
            if f.x > f.left && w > rest + 0.5 {
                f.top += f.height + NEXT;
                (f.height, f.x) = (0.0, f.left);
            }
            self.area = Rect::new(f.x, f.top, w.min(f.left + full - f.x), f32::MAX);
            f.open = true;
            return;
        }
        let t = &self.theme;
        let h = match (self.prev, gap) {
            (Gap::Start, _) | (Gap::Row, Gap::Row) | (Gap::Check, Gap::Check) => 0.0,
            (Gap::Title, Gap::Heading) if !t.pixel => 20.0,
            (Gap::Title, _) if !t.pixel => 12.0,
            (Gap::Heading, _) if !t.pixel => 8.0,
            (Gap::Heading, Gap::Row) => 0.0,
            (_, Gap::Title | Gap::Heading) => t.section_gap,
            (Gap::Heading, _) => 4.0,
            _ => t.gap,
        };
        self.take(h);
        self.prev = gap;
    }

    fn end_cell(&mut self) {
        if let Some(f) = self.flow.as_mut().filter(|f| f.open) {
            f.height = f.height.max(self.area.y - f.top);
            f.x = self.area.right() + NEXT;
            f.open = false;
        }
    }

    /// How high the line of the row is so far.
    pub(crate) fn line_height(&self) -> f32 {
        self.flow.as_ref().map_or(0.0, |f| f.height)
    }

    /// In a row where every widget is as wide as it wants.
    pub(crate) fn in_row(&self) -> bool {
        self.flow.as_ref().is_some_and(|f| f.cells.is_none())
    }

    /// The next `h` points from the top of what is left.
    pub(crate) fn take(&mut self, h: f32) -> Rect {
        let r = Rect { h, ..self.area };
        self.area.y += h;
        self.area.h = (self.area.h - h).max(0.0);
        r
    }

    /// The height of a widget that may fill the window. Then it is known from
    /// the last time, when everything around it had its place.
    pub(crate) fn height_of(&mut self, id: NodeId, usual: f32) -> f32 {
        let h = self.now.height.take().unwrap_or(usual);
        if h.is_finite() {
            return h.max(1.0);
        }
        let least = self.theme.list_row_height * 4.0;
        let h = self.heights.get(&id).copied().unwrap_or(least);
        match self.region.map(|i| &mut self.regions[i]) {
            // One for each part of the window. The others stay small.
            Some(r) if r.fills && r.filled.is_none() => {
                r.filled = Some((id, h));
                h
            }
            _ => least,
        }
    }

    /// Everything until `end_region` is cut off at `view`.
    /// With `FADE` as the edge, the bottom fades when there is more.
    pub(crate) fn begin_region(&mut self, id: NodeId, view: Rect, edge: f32) -> Outside {
        let outside = (self.area, self.clip, self.region);
        let live = self.live();
        let parent = self.region;
        self.regions.push(Region { id, view, content: 0.0, parent, live, edge, fills: false, filled: None });
        self.region = Some(self.regions.len() - 1);
        self.set_clip(self.clip.intersect(view));
        outside
    }

    pub(crate) fn end_region(&mut self, outside: Outside, content: f32) {
        let Some(i) = self.region else { return };
        self.regions[i].content = content;
        let (id, v) = (self.regions[i].id, self.regions[i].view);
        if let Some((id, old)) = self.regions[i].filled {
            let least = self.theme.list_row_height * 4.0;
            let new = (v.h - (content - old)).max(least);
            // Sums of points are not exact, and it has to come to rest.
            self.heights.insert(id, if (new - old).abs() < 0.5 { old } else { new });
        }
        let max = (content - v.h).max(0.0);
        let y = self.scroll_of(id).min(max);
        if max > 0.5 {
            if y < max - 0.5 && self.regions[i].edge == FADE {
                let h = if self.theme.pixel { FADE } else { 28.0 }.min(v.h / 3.0);
                self.paint.fade(Rect::new(v.x, v.bottom() - h, v.w, h), self.behind);
            }
            self.scroll_bar(id, v, y, max);
        }
        self.edit_node(|n: &mut Node| {
            n.set_scroll_y(y.into());
            n.set_scroll_y_min(0.0);
            n.set_scroll_y_max(max.into());
            n.set_clips_children();
            n.add_action(Action::ScrollDown);
            n.add_action(Action::ScrollUp);
        });
        self.area = outside.0;
        self.region = outside.2;
        self.set_clip(outside.1);
    }

    /// Can be dragged. A click above or below it moves by a page.
    fn scroll_bar(&mut self, region: NodeId, v: Rect, y: f32, max: f32) {
        let h = (v.h * v.h / (max + v.h)).max(24.0).min(v.h);
        let free = v.h - h;
        let mut bar = Rect::new(v.right() - 9.0, v.y + free * (y / max), 4.0, h);
        let id = NodeId(region.0 ^ (1 << 62));
        self.spot(id, Rect::new(v.right() - 14.0, v.y, 14.0, v.h), None, Pointer::Arrow);
        let held = self.live() && self.pressed == Some(id);
        if held && let Some(p) = self.pointer {
            match self.event {
                Some(Event::Press { .. }) => {
                    self.grab = (p.1 >= bar.y && p.1 < bar.bottom()).then_some(p.1 - bar.y);
                    if self.grab.is_none() {
                        let page = (v.h - STEP).max(STEP);
                        self.scroll_to(region, if p.1 < bar.y { y - page } else { y + page });
                    }
                }
                Some(Event::Move(..)) if free > 0.0 => {
                    if let Some(grab) = self.grab {
                        self.scroll_to(region, (p.1 - grab - v.y) / free * max);
                    }
                }
                _ => {}
            }
        }
        let on = held || self.hover == Some(id);
        if self.theme.pixel {
            let color = if on { self.theme.accent } else { self.theme.selection };
            return self.paint.fill(bar, color);
        }
        // Thin at rest, and wide enough to hold when the pointer is there.
        let wide = self.glide(id, Part::Width, if on { 8.0 } else { 4.0 }, 120);
        let v = Rect { y: v.y + 5.0, h: (v.h - 10.0).max(1.0), ..v };
        let h = h.min(v.h);
        bar = Rect::new(v.right() - 3.0 - wide, v.y + (v.h - h) * (y / max), wide, h);
        let part = 0.55 + (wide - 4.0) / 4.0 * 0.45;
        self.paint.wash(bar, wide / 2.0, self.theme.off, part);
    }
}
