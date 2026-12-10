//! Public-behaviour tests for `config::to_ini` and `config::locate` (docs/design/phase2.md).

use config::{Anchor, Config, MonitorMode, locate, parse, to_ini};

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
