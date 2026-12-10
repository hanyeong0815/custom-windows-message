//! Decisions for one toast, free of OS calls so that they can be tested.

use placement::{Anchor, Point, Rect, place};
use platform::Monitor;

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

/// The monitor with `number`, or the primary one if there is no such monitor.
pub fn find_monitor(monitors: &[Monitor], number: Option<u32>) -> Option<Monitor> {
    monitors
        .iter()
        .find(|m| Some(m.number) == number)
        .or_else(|| monitors.iter().find(|m| m.primary))
        .copied()
}

/// Where the top-left corner of a toast with `rect` belongs.
pub fn target(work_area: Rect, rect: Rect, config: &config::Config) -> Point {
    let offset = Point {
        x: config.offset_x,
        y: config.offset_y,
    };
    place(work_area, rect.size(), anchor(config.anchor), offset)
}

// `config` and `placement` do not depend on each other, so each has its own enum.
fn anchor(anchor: config::Anchor) -> Anchor {
    use config::Anchor as C;
    match anchor {
        C::TopLeft => Anchor::TopLeft,
        C::TopCenter => Anchor::TopCenter,
        C::TopRight => Anchor::TopRight,
        C::MiddleLeft => Anchor::MiddleLeft,
        C::MiddleCenter => Anchor::MiddleCenter,
        C::MiddleRight => Anchor::MiddleRight,
        C::BottomLeft => Anchor::BottomLeft,
        C::BottomCenter => Anchor::BottomCenter,
        C::BottomRight => Anchor::BottomRight,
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

    #[test]
    fn unknown_monitor_falls_back_to_primary() {
        let monitor = |number, primary| Monitor {
            work_area: Rect {
                left: 0,
                top: 0,
                right: 100,
                bottom: 100,
            },
            number,
            primary,
        };
        let all = [monitor(2, false), monitor(1, true)];
        let number = |wanted| find_monitor(&all, wanted).map(|m| m.number);
        assert_eq!(number(Some(2)), Some(2));
        assert_eq!(number(Some(7)), Some(1));
        assert_eq!(number(None), Some(1));
        assert_eq!(find_monitor(&[], None), None);
    }

    #[test]
    fn target_uses_the_configured_anchor_and_offset() {
        let rect = |right, bottom| Rect {
            left: 0,
            top: 0,
            right,
            bottom,
        };
        let config = config::Config {
            anchor: config::Anchor::BottomRight,
            offset_x: -10,
            offset_y: -20,
            ..Default::default()
        };
        let got = target(rect(1000, 800), rect(400, 150), &config);
        assert_eq!(got, Point { x: 590, y: 630 });
    }
}
