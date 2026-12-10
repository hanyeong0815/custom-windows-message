//! Coordinate calculation. Pure logic, OS-independent.
#![forbid(unsafe_code)]

/// A position in screen coordinates (physical pixels, x grows right, y grows down).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    /// `right - left`, saturating at the `i32` limits.
    pub fn width(&self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    /// `bottom - top`, saturating at the `i32` limits.
    pub fn height(&self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }

    pub fn size(&self) -> Size {
        Size {
            width: self.width(),
            height: self.height(),
        }
    }
}

/// Which of the nine positions of the work area the window sticks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    MiddleCenter,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

/// Returns the top-left corner for `window` inside `work_area`.
///
/// `offset` is applied in screen direction regardless of the anchor. The result
/// is clamped so the window stays inside the work area; on an axis where the
/// window is larger than the work area, it is aligned to the left/top edge.
pub fn place(work_area: Rect, window: Size, anchor: Anchor, offset: Point) -> Point {
    use Anchor::*;
    // 0 = left/top, 1 = center/middle, 2 = right/bottom.
    let (column, row) = match anchor {
        TopLeft => (0, 0),
        TopCenter => (1, 0),
        TopRight => (2, 0),
        MiddleLeft => (0, 1),
        MiddleCenter => (1, 1),
        MiddleRight => (2, 1),
        BottomLeft => (0, 2),
        BottomCenter => (1, 2),
        BottomRight => (2, 2),
    };
    Point {
        x: place_axis(
            work_area.left,
            work_area.right,
            window.width,
            column,
            offset.x,
        ),
        y: place_axis(
            work_area.top,
            work_area.bottom,
            window.height,
            row,
            offset.y,
        ),
    }
}

/// One axis of `place`. Computed in `i64` so no `i32` input can overflow.
fn place_axis(start: i32, end: i32, length: i32, slot: i64, offset: i32) -> i32 {
    let start = i64::from(start);
    let last = i64::from(end) - i64::from(length);
    let wanted = start + (last - start) * slot / 2 + i64::from(offset);
    // Not `i64::clamp`: it panics when `last < start` (window larger than area).
    // `max` runs last so that case aligns to `start`.
    let inside = wanted.min(last).max(start);
    // A negative window length can push the value past the i32 range.
    inside.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_offsets_and_clamps() {
        // Monitor left of the primary one (negative x).
        let area = Rect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let window = Size {
            width: 400,
            height: 100,
        };
        let at = |anchor, x, y| place(area, window, anchor, Point { x, y });

        assert_eq!(at(Anchor::TopCenter, 0, 24), Point { x: -1160, y: 24 });
        assert_eq!(at(Anchor::MiddleLeft, 10, 0), Point { x: -1910, y: 470 });
        assert_eq!(at(Anchor::BottomRight, -10, -10), Point { x: -410, y: 930 });
        // Pushed outside: clamped back in.
        assert_eq!(at(Anchor::BottomRight, 50, 50), Point { x: -400, y: 940 });
    }

    #[test]
    fn every_anchor_on_a_portrait_monitor_with_negative_origin() {
        use Anchor::*;
        // 1032x1920: the work area starts right of a taskbar on the left edge.
        let area = Rect {
            left: -1032,
            top: -500,
            right: 0,
            bottom: 1420,
        };
        let window = Size {
            width: 32,
            height: 20,
        };

        for (anchor, x, y) in [
            (TopLeft, -1032, -500),
            (TopCenter, -532, -500),
            (TopRight, -32, -500),
            (MiddleLeft, -1032, 450),
            (MiddleCenter, -532, 450),
            (MiddleRight, -32, 450),
            (BottomLeft, -1032, 1400),
            (BottomCenter, -532, 1400),
            (BottomRight, -32, 1400),
        ] {
            let got = place(area, window, anchor, Point { x: 0, y: 0 });
            assert_eq!(got, Point { x, y }, "{anchor:?}");
        }
        // Offset pushes past the left/top edge: clamped back in.
        let out = Point { x: -50, y: -50 };
        assert_eq!(
            place(area, window, TopLeft, out),
            Point { x: -1032, y: -500 }
        );
    }

    #[test]
    fn window_larger_than_work_area_aligns_left_top() {
        let area = Rect {
            left: -800,
            top: -600,
            right: 0,
            bottom: 0,
        };
        let large = Size {
            width: 801,
            height: 900,
        };
        let corner = Point { x: -800, y: -600 };

        for anchor in [Anchor::TopLeft, Anchor::MiddleCenter, Anchor::BottomRight] {
            for d in [-5000, 0, 5000] {
                let got = place(area, large, anchor, Point { x: d, y: d });
                assert_eq!(got, corner, "{anchor:?} offset {d}");
            }
        }
        // Only one axis too large: the other one still follows the anchor.
        let wide = Size {
            width: 801,
            height: 100,
        };
        assert_eq!(
            place(area, wide, Anchor::BottomRight, Point { x: 0, y: 0 }),
            Point { x: -800, y: -100 }
        );
    }

    #[test]
    fn extreme_input_does_not_overflow() {
        let area = Rect {
            left: i32::MIN,
            top: i32::MIN,
            right: i32::MAX,
            bottom: i32::MAX,
        };
        let window = Size {
            width: i32::MIN,
            height: i32::MIN,
        };
        let max = Point {
            x: i32::MAX,
            y: i32::MAX,
        };

        assert_eq!(place(area, window, Anchor::BottomRight, max), max);
        assert_eq!(area.width(), i32::MAX);
    }
}
