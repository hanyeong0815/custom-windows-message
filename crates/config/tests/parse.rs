//! Public-behaviour tests for `config::parse` (docs/design/phase1.md §2).

use config::{Config, MonitorMode, ParseError, ParseErrorKind, parse};

fn kind(text: &str) -> Option<ParseErrorKind> {
    parse(text).err().map(|e| e.kind)
}

#[test]
fn missing_keys_keep_defaults_and_last_value_wins() {
    assert_eq!(parse(""), Ok(Config::default()));
    assert_eq!(
        parse("offset_x = 1\noffset_x = 2\n"),
        Ok(Config {
            offset_x: 2,
            ..Config::default()
        })
    );
}

#[test]
fn missing_equals_and_unknown_key_report_their_line() {
    assert_eq!(
        parse("# header\nenabled true"),
        Err(ParseError {
            line: 2,
            kind: ParseErrorKind::MissingEquals
        })
    );
    assert_eq!(
        parse("enabled = false\n\nofset_x = 1"),
        Err(ParseError {
            line: 3,
            kind: ParseErrorKind::UnknownKey
        })
    );
}

#[test]
fn offset_range_is_inclusive() {
    for key in ["offset_x", "offset_y"] {
        for value in [-10_000, 10_000] {
            let parsed = parse(&format!("{key} = {value}")).map(|c| {
                if key == "offset_x" {
                    c.offset_x
                } else {
                    c.offset_y
                }
            });
            assert_eq!(parsed, Ok(value), "{key} = {value}");
        }
        for value in ["-10001", "10001", "2147483648", "1.5"] {
            assert!(
                matches!(
                    kind(&format!("{key} = {value}")),
                    Some(ParseErrorKind::InvalidValue(_))
                ),
                "{key} = {value}"
            );
        }
    }
}

#[test]
fn monitor_number_range_is_inclusive() {
    for n in [1, 64] {
        let parsed = parse(&format!("monitor = {n}")).map(|c| c.monitor);
        assert_eq!(parsed, Ok(MonitorMode::Number(n)));
    }
    for value in ["0", "65", "-1", "4294967297"] {
        assert!(
            matches!(
                kind(&format!("monitor = {value}")),
                Some(ParseErrorKind::InvalidValue(_))
            ),
            "monitor = {value}"
        );
    }
}

#[test]
fn empty_value_is_invalid_for_every_key() {
    for key in [
        "enabled", "anchor", "offset_x", "offset_y", "monitor", "language",
    ] {
        for line in [format!("{key} ="), format!("{key} = # comment")] {
            assert!(
                matches!(kind(&line), Some(ParseErrorKind::InvalidValue(_))),
                "{line}"
            );
        }
    }
}

#[test]
fn broken_input_is_an_error_not_a_panic() {
    let long_key = "a".repeat(1 << 20);
    let long_value = format!("offset_x = {}", "9".repeat(1 << 20));
    for text in [
        "\0",
        "enabled = true\0",
        "=",
        "= true",
        "==",
        "enabled == true",
        "키 = 값",
        "\u{feff}\u{feff}",
        long_key.as_str(),
        long_value.as_str(),
    ] {
        // The input is cut so a failure does not dump a megabyte.
        assert!(
            parse(text).is_err(),
            "{:?}",
            text.chars().take(32).collect::<String>()
        );
    }
}

#[test]
fn every_anchor_name_and_enabled_false_map_correctly() {
    use config::Anchor::*;
    for (name, anchor) in [
        ("top-left", TopLeft),
        ("top-center", TopCenter),
        ("top-right", TopRight),
        ("middle-left", MiddleLeft),
        ("middle-center", MiddleCenter),
        ("middle-right", MiddleRight),
        ("bottom-left", BottomLeft),
        ("bottom-center", BottomCenter),
        ("bottom-right", BottomRight),
    ] {
        let parsed = config::parse(&format!("anchor = {name}"));
        assert_eq!(parsed.map(|c| c.anchor), Ok(anchor), "{name}");
    }
    assert_eq!(
        config::parse("enabled = false").map(|c| c.enabled),
        Ok(false)
    );
}

#[test]
fn every_language_name_maps_correctly_and_a_wrong_one_reports_its_line() {
    use config::Language::*;
    // Round trips alone would not notice two names being swapped.
    for (name, language) in [("Auto", Auto), ("EN", En), ("ko", Ko), ("Ja", Ja)] {
        let parsed = parse(&format!("language = {name}"));
        assert_eq!(parsed.map(|c| c.language), Ok(language), "{name}");
    }
    // A locale tag is the likely mistake.
    assert_eq!(
        parse("enabled = true\r\nlanguage = ko-KR\r\n").map_err(|e| e.to_string()),
        Err("line 2: invalid value, expected auto, en, ko or ja".to_string())
    );
}
