//! Decisions for one toast, free of OS calls so that they can be tested.

use placement::{Point, Rect, Size};

/// Stops an endless tug-of-war with another tool that also moves toasts.
const MAX_MOVES: u32 = 32;

/// One uncloak..cloak cycle of a toast window. `Id` is `platform::WindowId` in the app;
/// it is generic because tests cannot construct a `WindowId`.
pub struct Session<Id> {
    pub id: Id,
    /// `DISPLAYn` number chosen when the toast appeared; `None` means the primary one.
    pub monitor: Option<u32>,
    moves: u32,
    /// Size and target of the last requested move.
    last: Option<(Size, Point)>,
}

impl<Id> Session<Id> {
    pub fn new(id: Id, monitor: Option<u32>) -> Self {
        Session {
            id,
            monitor,
            moves: 0,
            last: None,
        }
    }

    /// Whether to request a move of `window` to `target` now. A `true` counts against
    /// the limit. The window stays uncloaked across stacked toasts, so the count starts
    /// over when its size (next toast) or the target (monitor change) differs from the
    /// last move; only a repeated fight over the same move is cut off.
    pub fn should_move(&mut self, window: Rect, target: Point, cloaked: bool) -> bool {
        let current = Point {
            x: window.left,
            y: window.top,
        };
        if cloaked || current == target {
            return false;
        }
        let this = (window.size(), target);
        if self.last != Some(this) {
            self.last = Some(this);
            self.moves = 0;
        }
        if self.moves >= MAX_MOVES {
            return false;
        }
        self.moves += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Point = Point { x: 0, y: 0 };
    const THERE: Point = Point { x: 10, y: 10 };
    const ELSEWHERE: Point = Point { x: 20, y: 20 };

    /// A window at `HERE` that is `height` tall.
    fn window(height: i32) -> Rect {
        Rect {
            left: 0,
            top: 0,
            right: 100,
            bottom: height,
        }
    }

    #[test]
    fn moves_only_when_needed_and_at_most_32_times() {
        let mut session = Session::new(1, None);
        assert!(!session.should_move(window(50), HERE, false));
        assert!(!session.should_move(window(50), THERE, true));
        // The two refusals above did not use up any of the 32.
        for _ in 0..32 {
            assert!(session.should_move(window(50), THERE, false));
        }
        assert!(!session.should_move(window(50), THERE, false));
    }

    #[test]
    fn a_new_size_or_target_starts_the_count_over() {
        let mut session = Session::new(1, None);
        for _ in 0..32 {
            assert!(session.should_move(window(50), THERE, false));
        }
        assert!(!session.should_move(window(50), THERE, false));
        // The next stacked toast grows the window.
        assert!(session.should_move(window(80), THERE, false));
        for _ in 0..31 {
            assert!(session.should_move(window(80), THERE, false));
        }
        assert!(!session.should_move(window(80), THERE, false));
        // The monitor layout changed: same size, new target.
        assert!(session.should_move(window(80), ELSEWHERE, false));
    }
}
