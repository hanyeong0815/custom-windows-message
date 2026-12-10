//! Which monitor and where on it, as configured.
//! Also compiled into the settings app (`crates/settings`), so its preview cannot drift.

use config::MonitorMode;
use placement::{Anchor, Point, Rect, place};
use platform::Monitor;

/// The `DISPLAYn` number to use right now; `None` means the primary monitor.
pub fn monitor_number(mode: MonitorMode) -> Option<u32> {
    match mode {
        MonitorMode::Primary => None,
        MonitorMode::Cursor => platform::cursor_monitor().map(|m| m.number),
        MonitorMode::Foreground => platform::foreground_monitor().map(|m| m.number),
        MonitorMode::Number(number) => Some(number),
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
            dpi: 96,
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
