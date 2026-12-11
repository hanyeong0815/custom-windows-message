//! Reading the settings file and taking over changes to it.
//! Also compiled into the settings app (`crates/settings`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use config::Config;

pub const MAX_BYTES: u64 = 64 * 1024;

/// Writes the commented default file unless a file is already there.
pub fn create_default(path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => file.write_all(config::DEFAULT_FILE.as_bytes()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}

pub struct Settings {
    pub path: PathBuf,
    /// The last version of the file that parsed; the default until one does.
    pub config: Config,
    seen: Option<String>,
    reported: Option<String>,
}

impl Settings {
    pub fn new(path: PathBuf) -> Self {
        Settings {
            path,
            config: Config::default(),
            seen: None,
            reported: None,
        }
    }

    /// Reads the file again. Returns an error message that has not been shown yet.
    /// A missing or empty file (editors replace or truncate it while saving) or an
    /// error keeps `config`.
    pub fn reload(&mut self) -> Option<String> {
        let result = match read(&self.path) {
            Ok(None) => return None,
            Ok(Some(text)) if text.trim_start_matches('\u{FEFF}').trim().is_empty() => return None,
            // One save is reported more than once, and so are unrelated files.
            Ok(Some(text)) if self.seen.as_ref() == Some(&text) => return None,
            Ok(Some(text)) => {
                let parsed = config::parse(&text);
                self.seen = Some(text);
                parsed.map_err(|e| e.to_string())
            }
            Err(error) => Err(error.to_string()),
        };
        match result {
            Ok(config) => {
                self.config = config;
                self.reported = None;
                None
            }
            Err(error) if self.reported.as_ref() == Some(&error) => None,
            Err(error) => {
                self.reported = Some(error.clone());
                Some(error)
            }
        }
    }
}

/// `Ok(None)` if there is no file. A file that is too large or not UTF-8 is an
/// error of kind `Other`.
pub fn read(path: &Path) -> io::Result<Option<String>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    // One byte past the limit is enough to know that the file is too large.
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("file is larger than 64 KiB"));
    }
    let text = String::from_utf8(bytes).map_err(|_| io::Error::other("file is not UTF-8"))?;
    Ok(Some(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> io::Result<TempDir> {
            let name = format!("cwm-core-{}-{tag}", std::process::id());
            let path = std::env::temp_dir().join(name);
            fs::create_dir_all(&path)?;
            Ok(TempDir(path))
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reload_keeps_the_last_good_config_and_reports_an_error_once() -> io::Result<()> {
        let dir = TempDir::new("reload")?;
        let path = dir.0.join("sub").join("config.ini");
        create_default(&path)?;
        let mut settings = Settings::new(path.clone());
        assert_eq!(settings.reload(), None);

        fs::write(&path, "offset_x = 5")?;
        // Never overwrites a file of the user.
        create_default(&path)?;
        assert_eq!(settings.reload(), None);
        assert_eq!(settings.config.offset_x, 5);

        fs::write(&path, "oops")?;
        assert_eq!(settings.reload(), Some("line 1: missing '='".into()));
        assert_eq!(settings.reload(), None);
        fs::write(&path, "oops again")?;
        assert_eq!(settings.reload(), None, "same message");
        assert_eq!(settings.config.offset_x, 5);

        fs::remove_file(&path)?;
        assert_eq!(settings.reload(), None);
        assert_eq!(settings.config.offset_x, 5);

        fs::write(&path, "")?;
        assert_eq!(settings.reload(), None);
        assert_eq!(
            settings.config.offset_x, 5,
            "empty file is a save in progress"
        );

        fs::write(&path, "#".repeat(64 * 1024 + 1))?;
        assert_eq!(settings.reload(), Some("file is larger than 64 KiB".into()));
        assert_eq!(settings.config.offset_x, 5);

        // Fixing the file makes the next occurrence of an old error visible again.
        fs::write(&path, "offset_x = 6")?;
        assert_eq!(settings.reload(), None);
        fs::write(&path, "oops")?;
        assert!(settings.reload().is_some());
        Ok(())
    }
}
