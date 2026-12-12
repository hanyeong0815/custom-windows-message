//! Settings app (FR-11): converts between the window's values and `Config`.
//! The window itself is `platform::form`.
#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]

// Shared with the resident exe by compiling the same files, so there is one copy.
#[path = "../../core/src/geometry.rs"]
mod geometry;
#[path = "../../core/src/settings.rs"]
#[allow(dead_code)] // `create_default` is only used by the resident exe.
mod store;
#[path = "../../core/src/text.rs"]
#[allow(dead_code)] // The resident app's strings are in the same table.
mod text;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use config::{Anchor, Config, Language, MonitorMode};
use platform::{FormAction, FormReply, FormValues, Monitor, Rect, TOAST_SIZE_96DPI};

use crate::geometry::{find_monitor, monitor_number, target};
use crate::text::{Text, text};

/// The entries of the monitor list. `current` stays selectable even if that monitor
/// is not connected now, so that saving does not silently change it.
fn monitor_choices(
    monitors: &[Monitor],
    current: MonitorMode,
    t: &Text,
) -> (Vec<String>, Vec<MonitorMode>) {
    let mut choices = vec![
        (t.primary.to_string(), MonitorMode::Primary),
        (t.cursor.to_string(), MonitorMode::Cursor),
        (t.foreground.to_string(), MonitorMode::Foreground),
    ];
    let mut numbers: Vec<u32> = monitors.iter().map(|m| m.number).collect();
    numbers.retain(|n| (1..=64).contains(n));
    numbers.sort_unstable();
    for number in numbers {
        let label = format!("{}{number}", t.display);
        choices.push((label, MonitorMode::Number(number)));
    }
    if let MonitorMode::Number(number) = current
        && !choices.iter().any(|(_, mode)| *mode == current)
    {
        let label = format!("{}{number}{}", t.display, t.not_connected);
        choices.push((label, current));
    }
    choices.into_iter().unzip()
}

fn to_values(config: &Config, modes: &[MonitorMode]) -> FormValues {
    FormValues {
        enabled: config.enabled,
        anchor: config.anchor as usize,
        offset_x: config.offset_x.to_string(),
        offset_y: config.offset_y.to_string(),
        monitor: modes.iter().position(|&m| m == config.monitor).unwrap_or(0),
    }
}

fn to_config(
    values: &FormValues,
    modes: &[MonitorMode],
    language: Language,
    t: &Text,
) -> Result<Config, String> {
    // Validated by the file parser, so the app and the file accept the same values.
    let offset = |label: &str, text: &str| {
        // A comment sign would make the parser silently ignore the rest.
        (!text.contains(['#', ';', '\r', '\n']))
            .then(|| config::parse(&format!("offset_x = {text}")).ok())
            .flatten()
            .map(|c| c.offset_x)
            .ok_or_else(|| format!("{label}{}", t.enter_offset))
    };
    Ok(Config {
        enabled: values.enabled,
        anchor: *Anchor::ALL.get(values.anchor).ok_or(t.choose_position)?,
        offset_x: offset(t.offset_x_name, &values.offset_x)?,
        offset_y: offset(t.offset_y_name, &values.offset_y)?,
        monitor: *modes.get(values.monitor).ok_or(t.choose_monitor)?,
        language,
    })
}

/// Where a typical toast would appear on `monitor`.
fn preview_rect(config: &Config, monitor: Monitor) -> Rect {
    let scale = |length: i32| length * monitor.dpi as i32 / 96;
    let size = Rect {
        left: 0,
        top: 0,
        right: scale(TOAST_SIZE_96DPI.width),
        bottom: scale(TOAST_SIZE_96DPI.height),
    };
    let at = target(monitor.work_area, size, config);
    Rect {
        left: at.x,
        top: at.y,
        right: at.x + size.right,
        bottom: at.y + size.bottom,
    }
}

/// The new file, keeping the comments of the one at `path`.
fn contents(path: &Path, config: &Config) -> io::Result<String> {
    let text = match store::read(path) {
        Ok(Some(old)) => {
            // The window has no language control: keep what the file says now.
            let language = config::parse(&old).map_or(config.language, |c| c.language);
            let config = Config {
                language,
                ..*config
            };
            config::update_ini(&old, &config)
        }
        Ok(None) => config::to_ini(config),
        // Too large or not UTF-8: nothing the resident app could use.
        Err(error) if error.kind() == io::ErrorKind::Other => config::to_ini(config),
        // For example locked: overwriting now would lose the comments.
        Err(error) => return Err(error),
    };
    // The resident app would refuse to read it.
    if text.len() as u64 > store::MAX_BYTES {
        return Err(io::Error::other("file would be larger than 64 KiB"));
    }
    Ok(text)
}

/// Replaces the file in one step, so the resident app never reads half of it.
fn save(path: &Path, config: &Config) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = contents(path, config)?;
    let temporary = path.with_extension("ini.tmp");
    let mut file = fs::File::create(&temporary)?;
    write!(file, "{text}")?;
    // On disk before the rename, so a power cut cannot leave an empty config.ini.
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

fn respond(
    action: FormAction,
    values: &FormValues,
    modes: &[MonitorMode],
    path: &Path,
    language: Language,
    t: &Text,
) -> FormReply {
    if action == FormAction::TestNotification {
        return FormReply::Notify {
            title: t.title.to_string(),
            text: t.test_notification.to_string(),
        };
    }
    let config = match to_config(values, modes, language, t) {
        Ok(config) => config,
        Err(message) => return FormReply::Status(message),
    };
    if action == FormAction::Preview {
        let number = monitor_number(config.monitor);
        return match find_monitor(&platform::monitors(), number) {
            Some(monitor) => FormReply::Preview(preview_rect(&config, monitor)),
            None => FormReply::Status(t.no_monitor.to_string()),
        };
    }
    FormReply::Status(match save(path, &config) {
        Ok(()) => t.saved.to_string(),
        Err(error) => format!("{}{error}", t.not_saved),
    })
}

fn main() -> ExitCode {
    // Two windows could save over each other.
    let Some(_instance) = platform::single_instance("custom-windows-message-settings.instance")
    else {
        platform::focus_form();
        return ExitCode::SUCCESS;
    };
    let Ok(exe) = std::env::current_exe() else {
        return ExitCode::FAILURE;
    };
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let exe_dir = exe.parent().map(PathBuf::from).unwrap_or_default();
    // The resident app passes its mode, so both use the same file.
    let mode = std::env::args_os().nth(1);
    let path = config::locate_for(mode.as_deref(), &exe_dir, appdata.as_deref());
    let mut file = store::Settings::new(path);
    // On an error `file.config` stays the default.
    let error = file.reload();
    // Chosen once: the window keeps its language until it is closed.
    let language = file.config.language;
    let t = text(language, platform::ui_language());
    let status = error.map_or_else(String::new, |error| format!("{}{error}", t.file_error));

    let (labels, modes) = monitor_choices(&platform::monitors(), file.config.monitor, t);
    let initial = to_values(&file.config, &modes);
    let path = file.path;
    // `move`: the closure takes ownership of `modes` and `path`. A Java lambda only
    // captures references; here nothing else can use the two afterwards.
    let handler =
        move |action, values: &FormValues| respond(action, values, &modes, &path, language, t);
    match platform::run_form(t.title, &t.form, &labels, initial, &status, handler) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(number: u32, dpi: u32) -> Monitor {
        Monitor {
            work_area: Rect {
                left: -1000,
                top: 0,
                right: 0,
                bottom: 800,
            },
            number,
            primary: number == 1,
            dpi,
        }
    }

    fn english() -> &'static Text {
        text(Language::En, 0)
    }

    #[test]
    fn values_round_trip_and_bad_input_is_rejected() {
        let t = english();
        let config = Config {
            enabled: false,
            anchor: Anchor::MiddleRight,
            offset_x: -5,
            offset_y: 7,
            monitor: MonitorMode::Number(3),
            language: Language::Ja,
        };
        let (labels, modes) = monitor_choices(&[monitor(1, 96)], config.monitor, t);
        assert_eq!(
            labels.last().map(String::as_str),
            Some("Display 3 (not connected)")
        );
        let mut values = to_values(&config, &modes);
        assert_eq!(to_config(&values, &modes, Language::Ja, t), Ok(config));

        for bad in ["", "abc", "10001", "5 # x", "5;"] {
            values.offset_y = bad.to_string();
            let error = to_config(&values, &modes, Language::Ja, t)
                .err()
                .unwrap_or_default();
            assert!(error.starts_with("Offset Y"), "{bad:?}: {error}");
        }
    }

    #[test]
    fn preview_is_toast_sized_for_the_monitor_dpi() {
        let config = Config {
            anchor: Anchor::BottomRight,
            offset_x: 0,
            offset_y: 0,
            ..Default::default()
        };
        let want = Rect {
            left: -594,
            top: 572,
            right: 0,
            bottom: 800,
        };
        assert_eq!(preview_rect(&config, monitor(1, 144)), want);
    }

    #[test]
    fn save_replaces_the_file_and_leaves_no_temporary() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("cwm-settings-{}", std::process::id()));
        let path = dir.join("config.ini");
        save(&path, &Config::default())?;
        let config = Config {
            offset_x: 9,
            ..Default::default()
        };
        save(&path, &config)?;
        assert_eq!(config::parse(&fs::read_to_string(&path)?), Ok(config));
        assert_eq!(fs::read_dir(&dir)?.count(), 1);

        fs::write(&path, "# mine\r\noffset_x = 1 ; why\r\n")?;
        save(&path, &config)?;
        let text = fs::read_to_string(&path)?;
        assert!(
            text.starts_with("# mine\r\noffset_x = 9 ; why\r\n"),
            "{text:?}"
        );

        // Unusable files are replaced, as before.
        for bad in [vec![0xff], vec![b'#'; 64 * 1024 + 1]] {
            fs::write(&path, bad)?;
            save(&path, &config)?;
            assert_eq!(fs::read_to_string(&path)?, config::to_ini(&config));
        }

        // Adding the missing keys must not push the file over the read limit.
        let full = "#".repeat(64 * 1024);
        fs::write(&path, &full)?;
        assert!(save(&path, &config).is_err());
        assert_eq!(fs::read_to_string(&path)?, full);
        fs::remove_dir_all(&dir)
    }

    #[test]
    fn save_keeps_the_language_of_the_file() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("cwm-settings-lang-{}", std::process::id()));
        let path = dir.join("config.ini");
        let language = |path: &Path| {
            let text = fs::read_to_string(path)?;
            Ok::<_, io::Error>(config::parse(&text).map(|c| c.language))
        };
        // No file yet: the value the window started with.
        let started = Config {
            language: Language::Ja,
            ..Default::default()
        };
        save(&path, &started)?;
        assert_eq!(language(&path)?, Ok(Language::Ja));
        // Edited by hand while the window is open: the file wins.
        fs::write(&path, "language = ko\r\n")?;
        save(&path, &started)?;
        assert_eq!(language(&path)?, Ok(Language::Ko));
        fs::remove_dir_all(&dir)
    }

    #[test]
    fn save_does_not_overwrite_a_file_it_cannot_read() -> io::Result<()> {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = std::env::temp_dir().join(format!("cwm-settings-locked-{}", std::process::id()));
        let path = dir.join("config.ini");
        let old = "# mine\r\noffset_x = 1\r\n";
        fs::create_dir_all(&dir)?;
        fs::write(&path, old)?;

        // FILE_SHARE_DELETE only: others cannot read the file while this is open.
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(4) // FILE_SHARE_DELETE only: others cannot read
            .open(&path)?;
        // Checked on `contents` itself, whatever `rename` does with the locked file.
        assert!(contents(&path, &Config::default()).is_err());
        assert!(save(&path, &Config::default()).is_err());
        drop(lock);

        assert_eq!(fs::read_to_string(&path)?, old);
        assert_eq!(fs::read_dir(&dir)?.count(), 1);
        fs::remove_dir_all(&dir)
    }
}
