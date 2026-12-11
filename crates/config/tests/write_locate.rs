//! Public-behaviour tests for `config::to_ini` and `config::locate` (docs/design/phase2.md),
//! and for `mode_arg` with `locate_for` (docs/DECISIONS.md, 2026-12-12).

use std::ffi::OsStr;
use std::path::Path;

use config::{Anchor, Config, MonitorMode, locate, locate_for, mode_arg, parse, to_ini};

#[test]
fn every_valid_config_survives_a_round_trip() {
    const OFFSETS: [i32; 5] = [-10_000, -1, 0, 1, 10_000];
    let monitors = [
        MonitorMode::Primary,
        MonitorMode::Cursor,
        MonitorMode::Foreground,
        MonitorMode::Number(1),
        MonitorMode::Number(64),
    ];
    for enabled in [false, true] {
        for anchor in Anchor::ALL {
            for monitor in monitors {
                for offset_x in OFFSETS {
                    for offset_y in OFFSETS {
                        let config = Config {
                            enabled,
                            anchor,
                            offset_x,
                            offset_y,
                            monitor,
                        };
                        assert_eq!(parse(&to_ini(&config)), Ok(config), "{config:?}");
                    }
                }
            }
        }
    }
}

/// The design does not say what a directory named `config.ini` means. This pins
/// the current choice: it still selects portable mode, so the mistake surfaces as
/// a read error instead of silently switching to the APPDATA file.
#[test]
fn directory_named_config_ini_still_selects_portable_mode() -> std::io::Result<()> {
    let dir = std::env::temp_dir().join(format!("cwm-config-dir-{}", std::process::id()));
    let portable = dir.join("config.ini");
    std::fs::create_dir_all(&portable)?;
    assert_eq!(locate(&dir, Some(&dir.join("roaming"))), portable);
    assert!(std::fs::read_to_string(&portable).is_err());
    std::fs::remove_dir_all(&dir)
}

/// The resident app calls `locate` once and passes `mode_arg` on; the settings app
/// must reach the same file even if the portable file appeared or went in between.
#[test]
fn settings_app_reaches_the_file_of_the_resident_app() -> std::io::Result<()> {
    let root = std::env::temp_dir().join(format!("cwm-config-mode-{}", std::process::id()));
    let absolute = root.join("사용자 이름 ユーザー").join("App Data");
    let trailing = absolute.join("");
    let appdatas = [
        None,
        Some(Path::new("")),
        Some(Path::new("relative dir")),
        Some(absolute.as_path()),
        Some(trailing.as_path()),
    ];
    let exe_dirs = [
        root.join("app"),
        root.join("포터블 폴더 テスト"),
        // The exe was unpacked into the settings folder: both locations are one file.
        absolute.join("custom-windows-message"),
    ];
    for exe_dir in &exe_dirs {
        std::fs::create_dir_all(exe_dir)?;
        let portable = exe_dir.join("config.ini");
        for appdata in appdatas {
            for (at_start, at_open) in [(false, false), (false, true), (true, false), (true, true)]
            {
                let set_portable = |exists: bool| match exists {
                    true => std::fs::write(&portable, ""),
                    false if portable.exists() => std::fs::remove_file(&portable),
                    false => Ok(()),
                };
                set_portable(at_start)?;
                let resident = locate(exe_dir, appdata);
                let arg = mode_arg(exe_dir, &resident);
                set_portable(at_open)?;
                let settings = locate_for(Some(OsStr::new(arg)), exe_dir, appdata);
                let case = format!("{exe_dir:?} {appdata:?} {at_start} -> {at_open} {arg}");
                assert_eq!(settings, resident, "{case}");
                // A relative path would depend on each process's working directory.
                assert!(settings.is_absolute(), "{case}");
            }
        }
    }
    std::fs::remove_dir_all(&root)
}
