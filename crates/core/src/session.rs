//! Decisions for one toast, free of OS calls so that they can be tested.

use placement::Point;

/// Stops an endless tug-of-war with another tool that also moves toasts.
const MAX_MOVES: u32 = 32;

/// One uncloak..cloak cycle of a toast window. `Id` is `platform::WindowId` in the app;
/// it is generic because tests cannot construct a `WindowId`.
pub struct Session<Id> {
    pub id: Id,
    /// `DISPLAYn` number chosen when the toast appeared; `None` means the primary one.
    pub monitor: Option<u32>,
    moves: u32,
}

impl<Id> Session<Id> {
    pub fn new(id: Id, monitor: Option<u32>) -> Self {
        Session {
            id,
            monitor,
            moves: 0,
        }
    }

    /// Whether to request a move now. A `true` counts against the limit.
    pub fn should_move(&mut self, current: Point, target: Point, cloaked: bool) -> bool {
        if cloaked || current == target || self.moves >= MAX_MOVES {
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

    #[test]
    fn moves_only_when_needed_and_at_most_32_times() {
        let mut session = Session::new(1, None);
        assert!(!session.should_move(HERE, HERE, false));
        assert!(!session.should_move(HERE, THERE, true));
        // The two refusals above did not use up any of the 32.
        for _ in 0..32 {
            assert!(session.should_move(HERE, THERE, false));
        }
        assert!(!session.should_move(HERE, THERE, false));
    }
}
