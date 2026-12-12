//! Resident exe: message loop and wiring only.
#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]

mod geometry;
mod session;
mod settings;
#[allow(dead_code)] // The settings app's strings are in the same table.
mod text;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use platform::{App, Flow, MenuItem, ToastLocator, WindowEvent, WindowId, WindowInfo, autostart};

use crate::geometry::{find_monitor, monitor_number, target};
use crate::session::Session;
use crate::settings::Settings;
use crate::text::{Text, text};

/// Window title of balloons, tray tooltip and name of the Run value.
const APP_NAME: &str = "custom-windows-message";
/// Looked for next to this exe only.
const SETTINGS_EXE: &str = "custom-windows-message-settings.exe";

const PAUSE: u32 = 1;
const OPEN_SETTINGS: u32 = 2;
const TEST: u32 = 3;
const AUTOSTART: u32 = 4;
const EXIT: u32 = 5;

struct Resident {
    exe: PathBuf,
    settings: Settings,
    /// `None` on an unsupported Windows build: nothing is ever moved.
    // `Box<dyn ...>`: like a Java field of an interface type.
    locator: Option<Box<dyn ToastLocator>>,
    session: Option<Session<WindowId>>,
    paused: bool,
    /// Shown once the tray exists.
    startup_warnings: Vec<String>,
}

impl Resident {
    /// Chosen anew for every menu and balloon, so a saved `language` applies at once.
    fn text(&self) -> &'static Text {
        text(self.settings.config.language, platform::ui_language())
    }

    fn active(&self) -> bool {
        !self.paused && self.settings.config.enabled
    }

    /// The window's current state, if we are active and it is a toast.
    fn toast(&self, window: WindowId) -> Option<WindowInfo> {
        if !self.active() {
            return None;
        }
        let locator = self.locator.as_ref()?;
        platform::query_window(window).filter(|info| locator.is_toast(info))
    }

    fn reposition(&mut self, info: &WindowInfo) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        // Read fresh every time; platform sends `Moved` when the monitor layout changes.
        let Some(monitor) = find_monitor(&platform::monitors(), session.monitor) else {
            return;
        };
        let wanted = target(monitor.work_area, info.rect, &self.settings.config);
        if session.should_move(info.rect, wanted, info.cloaked) {
            platform::move_window(session.id, wanted);
        }
    }

    fn open_settings(&self) -> std::io::Result<()> {
        // A full path next to our own exe: the search path is never used.
        let app = self.exe.with_file_name(SETTINGS_EXE);
        if app.is_file() {
            // Our mode, not a path: the settings app must save the file we watch.
            let exe_dir = self.exe.parent().unwrap_or(Path::new(""));
            std::process::Command::new(app)
                .arg(config::mode_arg(exe_dir, &self.settings.path))
                .spawn()?;
            return Ok(());
        }
        settings::create_default(&self.settings.path)?;
        platform::open_in_notepad(&self.settings.path)
    }

    fn toggle_autostart(&self) -> std::io::Result<()> {
        if autostart::is_enabled(APP_NAME, &self.exe) {
            autostart::disable(APP_NAME)
        } else {
            autostart::enable(APP_NAME, &self.exe)
        }
    }
}

impl App for Resident {
    fn window_event(&mut self, event: WindowEvent, window: WindowId) -> bool {
        let ours = self.session.as_ref().is_some_and(|s| s.id == window);
        match event {
            WindowEvent::Uncloaked => {
                let Some(info) = self.toast(window) else {
                    if ours {
                        self.session = None;
                    }
                    return false;
                };
                let monitor = monitor_number(self.settings.config.monitor);
                self.session = Some(Session::new(window, monitor));
                self.reposition(&info);
                return true;
            }
            WindowEvent::Moved if ours => {
                if let Some(info) = self.toast(window) {
                    self.reposition(&info);
                }
            }
            WindowEvent::Cloaked if ours => self.session = None,
            _ => {}
        }
        false
    }

    fn menu(&mut self) -> Vec<MenuItem> {
        let item = |id, label, checked| MenuItem { id, label, checked };
        let t = self.text();
        vec![
            item(PAUSE, if self.paused { t.resume } else { t.pause }, false),
            item(OPEN_SETTINGS, t.open_settings, false),
            item(TEST, t.send_test, false),
            item(
                AUTOSTART,
                t.autostart,
                autostart::is_enabled(APP_NAME, &self.exe),
            ),
            item(EXIT, t.exit, false),
        ]
    }

    fn command(&mut self, id: u32) -> Flow {
        let result = match id {
            PAUSE => {
                self.paused = !self.paused;
                Ok(())
            }
            OPEN_SETTINGS => self.open_settings(),
            TEST => return Flow::Notify(self.text().test_notification.to_string()),
            AUTOSTART => self.toggle_autostart(),
            EXIT => return Flow::Quit,
            _ => Ok(()),
        };
        // `Result` is Rust's checked exception as a return value.
        match result {
            Ok(()) => Flow::Continue,
            Err(error) => Flow::Notify(error.to_string()),
        }
    }

    fn files_changed(&mut self) -> Option<String> {
        let error = self.settings.reload()?;
        // After the reload: the new file may name another language.
        let prefix = self.text().not_applied;
        Some(format!("{prefix}{error}"))
    }

    fn watch_lost(&mut self) -> String {
        self.text().watch_lost.to_string()
    }

    fn started(&mut self, watching: bool) -> Vec<String> {
        if !watching {
            self.startup_warnings
                .push(self.text().cannot_watch.to_string());
        }
        let mut balloons = Vec::new();
        if !self.startup_warnings.is_empty() {
            balloons.push(self.startup_warnings.join("\n"));
            self.startup_warnings.clear();
        }
        // Saves made between the first read in `main` and the watch being armed.
        balloons.extend(self.files_changed());
        balloons
    }
}

fn main() -> ExitCode {
    // Held until the end of `main`; `_` alone would release it immediately.
    let Some(_instance) = platform::single_instance(&format!("{APP_NAME}.instance")) else {
        return ExitCode::SUCCESS;
    };
    // No console and no log file: if startup fails there is only the exit code.
    let Ok(exe) = std::env::current_exe() else {
        return ExitCode::FAILURE;
    };

    let locator = platform::os_build().and_then(platform::toast_locator_for);
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let exe_dir = exe.parent().map(PathBuf::from).unwrap_or_default();
    let path = config::locate(&exe_dir, appdata.as_deref());
    let created = settings::create_default(&path);
    let watch_dir = path.parent().map(PathBuf::from).unwrap_or_default();
    let mut settings = Settings::new(path);
    let loaded = settings.reload();

    // Worded after the file is read: it may name the language.
    let t = text(settings.config.language, platform::ui_language());
    let mut startup_warnings = Vec::new();
    if locator.is_none() {
        startup_warnings.push(t.unsupported_windows.to_string());
    }
    if let Err(error) = created {
        startup_warnings.push(format!("{}{error}", t.cannot_create_settings));
    }
    if let Some(error) = loaded {
        startup_warnings.push(format!("{}{error}", t.using_defaults));
    }

    let app = Resident {
        exe,
        settings,
        locator,
        session: None,
        paused: false,
        startup_warnings,
    };
    match platform::run(Box::new(app), APP_NAME, &watch_dir) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn started_returns_the_startup_warnings_then_the_reload_error() -> std::io::Result<()> {
        let name = format!("cwm-core-{}-started.ini", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, "oops")?;
        let mut app = Resident {
            exe: PathBuf::new(),
            settings: Settings::new(path.clone()),
            locator: None,
            session: None,
            paused: false,
            startup_warnings: vec!["first".into()],
        };
        let t = app.text();

        let balloons = app.started(false);
        std::fs::remove_file(&path)?;

        assert_eq!(
            balloons,
            [
                format!("first\n{}", t.cannot_watch),
                format!("{}line 1: missing '='", t.not_applied),
            ]
        );
        assert!(matches!(app.command(TEST), Flow::Notify(s) if s == t.test_notification));
        Ok(())
    }
}
