/// A box in points, which do not depend on the scale of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn contains(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Smaller by `d` on every side, or larger when `d` is negative.
    pub fn inset(self, d: f32) -> Self {
        let (w, h) = ((self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0));
        Self::new(self.x + d, self.y + d, w, h)
    }

    pub fn intersect(self, o: Self) -> Self {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let w = (self.right().min(o.right()) - x).max(0.0);
        let h = (self.bottom().min(o.bottom()) - y).max(0.0);
        Self::new(x, y, w, h)
    }
}
