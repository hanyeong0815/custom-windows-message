//! FR-12 PoC: moves KakaoTalk's popup to an anchor. Run on a real desktop, stop with Ctrl+C.
//!
//! Usage: kakao_popup_probe [top|middle|bottom]-[left|center|right] [dx,dy]
//! Diagnostics are printed to stderr.

use placement::{Anchor, Point};

fn parse() -> Option<(Anchor, Point)> {
    let mut args = std::env::args().skip(1);
    let anchor = match args.next().as_deref().unwrap_or("top-left") {
        "top-left" => Anchor::TopLeft,
        "top-center" => Anchor::TopCenter,
        "top-right" => Anchor::TopRight,
        "middle-left" => Anchor::MiddleLeft,
        "middle-center" => Anchor::MiddleCenter,
        "middle-right" => Anchor::MiddleRight,
        "bottom-left" => Anchor::BottomLeft,
        "bottom-center" => Anchor::BottomCenter,
        "bottom-right" => Anchor::BottomRight,
        _ => return None,
    };
    let offset = match args.next() {
        Some(value) => {
            let (x, y) = value.split_once(',')?;
            Point {
                x: x.parse().ok()?,
                y: y.parse().ok()?,
            }
        }
        None => Point { x: 0, y: 0 },
    };
    Some((anchor, offset))
}

fn main() {
    let Some((anchor, offset)) = parse() else {
        eprintln!("usage: kakao_popup_probe [top|middle|bottom]-[left|center|right] [dx,dy]");
        std::process::exit(2);
    };
    if let Err(e) = platform::run_kakao_popup_probe(anchor, offset) {
        eprintln!("failed: {e}");
        std::process::exit(1);
    }
}
