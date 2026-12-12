//! Settings model, parsing and validation. OS-independent.
#![forbid(unsafe_code)]

use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};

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

impl Anchor {
    /// Row-major order, so `ALL[anchor as usize] == anchor`.
    pub const ALL: [Anchor; 9] = [
        Anchor::TopLeft,
        Anchor::TopCenter,
        Anchor::TopRight,
        Anchor::MiddleLeft,
        Anchor::MiddleCenter,
        Anchor::MiddleRight,
        Anchor::BottomLeft,
        Anchor::BottomCenter,
        Anchor::BottomRight,
    ];
}

/// The spelling of `Anchor::ALL` in the file.
const ANCHOR_NAMES: [&str; 9] = [
    "top-left",
    "top-center",
    "top-right",
    "middle-left",
    "middle-center",
    "middle-right",
    "bottom-left",
    "bottom-center",
    "bottom-right",
];

/// Which monitor the toast goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorMode {
    Primary,
    Cursor,
    Foreground,
    /// The `n` of `\\.\DISPLAYn`.
    Number(u32),
}

/// UI language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// Follow the Windows display language.
    Auto,
    En,
    Ko,
    Ja,
}

impl Language {
    /// Declaration order, so `ALL[language as usize] == language`.
    pub const ALL: [Language; 4] = [Language::Auto, Language::En, Language::Ko, Language::Ja];
}

/// The spelling of `Language::ALL` in the file.
const LANGUAGE_NAMES: [&str; 4] = ["auto", "en", "ko", "ja"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub anchor: Anchor,
    /// Physical pixels, screen direction (x grows right).
    pub offset_x: i32,
    /// Physical pixels, screen direction (y grows down).
    pub offset_y: i32,
    pub monitor: MonitorMode,
    pub language: Language,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            anchor: Anchor::TopCenter,
            offset_x: 0,
            offset_y: 24,
            monitor: MonitorMode::Primary,
            language: Language::Auto,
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
language = auto            # auto (Windows display language) | en | ko | ja
";

/// The settings file for `config`, with the comments of `DEFAULT_FILE`.
pub fn to_ini(config: &Config) -> String {
    let monitor = monitor_value(config.monitor);
    let line = |key: &str, value: &str, help: &str| {
        format!("{:<27}# {help}\n", format!("{key} = {value}"))
    };
    [
        format!(
            "# custom-windows-message settings\nenabled = {}\n",
            config.enabled
        ),
        line(
            "anchor",
            ANCHOR_NAMES[config.anchor as usize],
            "top-left ... bottom-right (top|middle|bottom + -left|-center|-right)",
        ),
        line(
            "offset_x",
            &config.offset_x.to_string(),
            "-10000..=10000, physical pixels, + is right",
        ),
        line(
            "offset_y",
            &config.offset_y.to_string(),
            "-10000..=10000, physical pixels, + is down",
        ),
        line(
            "monitor",
            &monitor,
            "primary | cursor | foreground | 1..=64 (DISPLAYn)",
        ),
        line(
            "language",
            LANGUAGE_NAMES[config.language as usize],
            "auto (Windows display language) | en | ko | ja",
        ),
    ]
    .concat()
}

fn monitor_value(monitor: MonitorMode) -> String {
    match monitor {
        MonitorMode::Primary => "primary".to_string(),
        MonitorMode::Cursor => "cursor".to_string(),
        MonitorMode::Foreground => "foreground".to_string(),
        MonitorMode::Number(number) => number.to_string(),
    }
}

/// `existing` with the values of `config`: only the value text of each key line
/// changes (every one, if a key repeats) and missing keys are added at the end.
/// Text that does not parse is replaced by `to_ini`.
pub fn update_ini(existing: &str, config: &Config) -> String {
    if parse(existing).is_err() {
        return to_ini(config);
    }
    let values = [
        ("enabled", config.enabled.to_string()),
        ("anchor", ANCHOR_NAMES[config.anchor as usize].to_string()),
        ("offset_x", config.offset_x.to_string()),
        ("offset_y", config.offset_y.to_string()),
        ("monitor", monitor_value(config.monitor)),
        (
            "language",
            LANGUAGE_NAMES[config.language as usize].to_string(),
        ),
    ];
    let mut found = [false; 6];
    let body = existing.strip_prefix('\u{feff}').unwrap_or(existing);
    // The BOM, if there is one.
    let mut out = existing[..existing.len() - body.len()].to_string();
    // `split_inclusive` keeps each line's own "\n" or "\r\n".
    for line in body.split_inclusive('\n') {
        // The same cut and trims as `parse_line`.
        let code = line.split(['#', ';']).next().unwrap_or_default();
        let entry = code.split_once('=').and_then(|(key, value)| {
            let key = key.trim();
            let index = values
                .iter()
                .position(|(name, _)| key.eq_ignore_ascii_case(name))?;
            Some((index, value))
        });
        match entry {
            Some((index, value)) => {
                found[index] = true;
                let start = code.len() - value.trim_start().len();
                out.push_str(&line[..start]);
                out.push_str(&values[index].1);
                out.push_str(&line[start + value.trim().len()..]);
            }
            None => out.push_str(line),
        }
    }
    let eol = if body.contains("\r\n") { "\r\n" } else { "\n" };
    for ((key, value), _) in values.iter().zip(found).filter(|(_, found)| !found) {
        if !body.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(&format!("{key} = {value}{eol}"));
    }
    out
}

const FILE_NAME: &str = "config.ini";
const PORTABLE_ARG: &str = "--portable";
const APPDATA_ARG: &str = "--appdata";

/// `config.ini` in `exe_dir` if there is one (portable mode), else under `appdata`.
pub fn locate(exe_dir: &Path, appdata: Option<&Path>) -> PathBuf {
    let portable = exe_dir.join(FILE_NAME);
    if portable.exists() {
        portable
    } else {
        roaming(exe_dir, appdata)
    }
}

/// The `appdata` location; next to the exe if there is no usable `appdata`.
fn roaming(exe_dir: &Path, appdata: Option<&Path>) -> PathBuf {
    match appdata {
        Some(dir) if dir.is_absolute() => dir.join("custom-windows-message").join(FILE_NAME),
        _ => exe_dir.join(FILE_NAME),
    }
}

/// The argument that tells the settings app which location `path` is.
pub fn mode_arg(exe_dir: &Path, path: &Path) -> &'static str {
    if path.parent() == Some(exe_dir) {
        PORTABLE_ARG
    } else {
        APPDATA_ARG
    }
}

/// Like `locate`, but a `mode_arg` value fixes the location whatever files exist now.
/// Any other argument is ignored: a path is never taken from the command line.
pub fn locate_for(arg: Option<&OsStr>, exe_dir: &Path, appdata: Option<&Path>) -> PathBuf {
    match arg.and_then(OsStr::to_str) {
        Some(PORTABLE_ARG) => exe_dir.join(FILE_NAME),
        Some(APPDATA_ARG) => roaming(exe_dir, appdata),
        _ => locate(exe_dir, appdata),
    }
}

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
        "language" => config.language = parse_language(value)?,
        _ => return Err(ParseErrorKind::UnknownKey),
    }
    Ok(())
}

fn parse_anchor(value: &str) -> Result<Anchor, ParseErrorKind> {
    ANCHOR_NAMES
        .iter()
        .position(|&name| name == value)
        .map(|index| Anchor::ALL[index])
        .ok_or(ParseErrorKind::InvalidValue(
            "top|middle|bottom followed by -left|-center|-right",
        ))
}

fn parse_language(value: &str) -> Result<Language, ParseErrorKind> {
    LANGUAGE_NAMES
        .iter()
        .position(|&name| name == value)
        .map(|index| Language::ALL[index])
        .ok_or(ParseErrorKind::InvalidValue("auto, en, ko or ja"))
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
    fn to_ini_round_trips() {
        assert_eq!(to_ini(&Config::default()), DEFAULT_FILE);
        let monitors = [
            MonitorMode::Primary,
            MonitorMode::Cursor,
            MonitorMode::Foreground,
            MonitorMode::Number(64),
        ];
        for (index, anchor) in Anchor::ALL.into_iter().enumerate() {
            let config = Config {
                enabled: index % 2 == 0,
                anchor,
                offset_x: -10_000,
                offset_y: 10_000,
                monitor: monitors[index % monitors.len()],
                language: Language::ALL[index % Language::ALL.len()],
            };
            assert_eq!(anchor as usize, index);
            assert_eq!(config.language as usize, index % Language::ALL.len());
            assert_eq!(parse(&to_ini(&config)), Ok(config));
        }
    }

    #[test]
    fn portable_file_wins_over_appdata() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("cwm-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let appdata = dir.join("roaming");
        let roaming = appdata.join("custom-windows-message").join("config.ini");
        let portable = dir.join("config.ini");
        assert_eq!(locate(&dir, Some(&appdata)), roaming);
        assert_eq!(locate(&dir, None), portable);
        assert_eq!(locate(&dir, Some(Path::new(""))), portable);

        std::fs::write(&portable, "")?;
        assert_eq!(locate(&dir, Some(&appdata)), portable);
        std::fs::remove_dir_all(&dir)
    }

    #[test]
    fn mode_arg_keeps_the_location_the_resident_app_chose() {
        // Neither directory exists, so `locate` alone would answer `roaming`.
        let exe_dir = std::env::temp_dir().join("cwm-no-such-dir");
        let appdata = exe_dir.join("roaming");
        let roaming = appdata.join("custom-windows-message").join("config.ini");
        let portable = exe_dir.join("config.ini");
        for path in [&portable, &roaming] {
            let arg = OsStr::new(mode_arg(&exe_dir, path));
            assert_eq!(&locate_for(Some(arg), &exe_dir, Some(&appdata)), path);
        }
        let appdata_arg = Some(OsStr::new("--appdata"));
        assert_eq!(locate_for(appdata_arg, &exe_dir, None), portable);
        for other in [None, Some(OsStr::new("C:\\elsewhere.ini"))] {
            assert_eq!(locate_for(other, &exe_dir, Some(&appdata)), roaming);
        }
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
