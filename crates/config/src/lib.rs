//! Settings model, parsing and validation. OS-independent.
#![forbid(unsafe_code)]

use std::fmt;

/// Which of the nine positions of the work area the toast sticks to.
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

/// Which monitor the toast goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorMode {
    Primary,
    Cursor,
    Foreground,
    /// The `n` of `\\.\DISPLAYn`.
    Number(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub anchor: Anchor,
    /// Physical pixels, screen direction (x grows right).
    pub offset_x: i32,
    /// Physical pixels, screen direction (y grows down).
    pub offset_y: i32,
    pub monitor: MonitorMode,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            anchor: Anchor::TopCenter,
            offset_x: 0,
            offset_y: 24,
            monitor: MonitorMode::Primary,
        }
    }
}

/// Contents of a newly created settings file. Parses to `Config::default()`.
pub const DEFAULT_FILE: &str = "\
# custom-windows-message settings
enabled = true
anchor = top-center        # top-left ... bottom-right (top|middle|bottom + -left|-center|-right)
offset_x = 0               # -10000..=10000, physical pixels, + is right
offset_y = 24              # -10000..=10000, physical pixels, + is down
monitor = primary          # primary | cursor | foreground | 1..=64 (DISPLAYn)
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseErrorKind {
    MissingEquals,
    UnknownKey,
    /// Holds a description of the accepted values, never the file contents.
    InvalidValue(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError {
    /// 1-based line number.
    pub line: usize,
    pub kind: ParseErrorKind,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match self.kind {
            ParseErrorKind::MissingEquals => f.write_str("missing '='"),
            ParseErrorKind::UnknownKey => f.write_str("unknown key"),
            ParseErrorKind::InvalidValue(expected) => {
                write!(f, "invalid value, expected {expected}")
            }
        }
    }
}

/// Parses `key = value` settings text.
///
/// Missing keys keep their default and a repeated key takes the last value.
/// `#` and `;` start a comment anywhere on a line. Keys and values are
/// case-insensitive. The first bad line is returned as the error.
pub fn parse(text: &str) -> Result<Config, ParseError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut config = Config::default();
    for (index, line) in text.lines().enumerate() {
        parse_line(&mut config, line).map_err(|kind| ParseError {
            line: index + 1,
            kind,
        })?;
    }
    Ok(config)
}

fn parse_line(config: &mut Config, line: &str) -> Result<(), ParseErrorKind> {
    // No value can contain '#' or ';', so cutting at the first one is enough.
    let line = line.split(['#', ';']).next().unwrap_or_default().trim();
    if line.is_empty() {
        return Ok(());
    }
    let line = line.to_ascii_lowercase();
    let (key, value) = line.split_once('=').ok_or(ParseErrorKind::MissingEquals)?;
    let value = value.trim();
    match key.trim() {
        "enabled" => {
            config.enabled = value
                .parse()
                .map_err(|_| ParseErrorKind::InvalidValue("true or false"))?;
        }
        "anchor" => config.anchor = parse_anchor(value)?,
        "offset_x" => config.offset_x = parse_offset(value)?,
        "offset_y" => config.offset_y = parse_offset(value)?,
        "monitor" => config.monitor = parse_monitor(value)?,
        _ => return Err(ParseErrorKind::UnknownKey),
    }
    Ok(())
}

fn parse_anchor(value: &str) -> Result<Anchor, ParseErrorKind> {
    use Anchor::*;
    Ok(match value {
        "top-left" => TopLeft,
        "top-center" => TopCenter,
        "top-right" => TopRight,
        "middle-left" => MiddleLeft,
        "middle-center" => MiddleCenter,
        "middle-right" => MiddleRight,
        "bottom-left" => BottomLeft,
        "bottom-center" => BottomCenter,
        "bottom-right" => BottomRight,
        _ => {
            return Err(ParseErrorKind::InvalidValue(
                "top|middle|bottom followed by -left|-center|-right",
            ));
        }
    })
}

fn parse_offset(value: &str) -> Result<i32, ParseErrorKind> {
    value
        .parse()
        .ok()
        .filter(|n| (-10_000..=10_000).contains(n))
        .ok_or(ParseErrorKind::InvalidValue("-10000..=10000"))
}

fn parse_monitor(value: &str) -> Result<MonitorMode, ParseErrorKind> {
    match value {
        "primary" => Ok(MonitorMode::Primary),
        "cursor" => Ok(MonitorMode::Cursor),
        "foreground" => Ok(MonitorMode::Foreground),
        _ => value
            .parse()
            .ok()
            .filter(|n| (1..=64).contains(n))
            .map(MonitorMode::Number)
            .ok_or(ParseErrorKind::InvalidValue(
                "primary, cursor, foreground or 1..=64",
            )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_parses_to_default() {
        assert_eq!(parse(DEFAULT_FILE), Ok(Config::default()));
    }

    #[test]
    fn bom_crlf_case_and_error_line() {
        let ok = "\u{feff}Monitor = 2 ; second\r\nANCHOR=Bottom-Right\r\n";
        let config = parse(ok).map(|c| (c.monitor, c.anchor));
        assert_eq!(config, Ok((MonitorMode::Number(2), Anchor::BottomRight)));

        assert_eq!(
            parse("\noffset_x = 10001").map_err(|e| e.to_string()),
            Err("line 2: invalid value, expected -10000..=10000".to_string())
        );
    }
}
