//! Security self-check on the sources (REQUIREMENTS §6.2 NFR-S1..S6, §10).
//! Reads files only. The checks on the built exe are in docs/poc/phase1-security.md.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn collect(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let name = path.to_string_lossy().replace('\\', "/");
            out.push((name, fs::read_to_string(&path).expect("read")));
        }
    }
}

/// `(path, code)` of every product source file, without its trailing unit test module.
fn product_sources() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for krate in fs::read_dir(root().join("crates")).expect("crates") {
        collect(&krate.expect("entry").path().join("src"), &mut files);
    }
    for (_, text) in &mut files {
        if let Some(at) = text.find("#[cfg(test)]\nmod ") {
            text.truncate(at);
        } else if let Some(at) = text.find("#[cfg(test)]\r\nmod ") {
            text.truncate(at);
        }
    }
    assert!(files.len() >= 10, "sources not found");
    files
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with("//")
}

/// Files with a non-comment line containing `needle`.
fn users(files: &[(String, String)], needle: &str) -> Vec<String> {
    files
        .iter()
        .filter(|(_, text)| text.lines().any(|l| !is_comment(l) && l.contains(needle)))
        .map(|(path, _)| path.clone())
        .collect()
}

#[test]
fn unsafe_is_confined_to_platform_and_documented() {
    let files = product_sources();
    // The compiler enforces it as long as the attribute stays.
    for root in [
        "placement/src/lib.rs",
        "config/src/lib.rs",
        "core/src/main.rs",
        "settings/src/main.rs",
    ] {
        let found = files
            .iter()
            .any(|(p, t)| p.ends_with(root) && t.contains("#![forbid(unsafe_code)]"));
        assert!(found, "{root} lacks #![forbid(unsafe_code)]");
    }

    let mut blocks = 0;
    for (path, text) in &files {
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if is_comment(line) || !line.contains("unsafe {") {
                continue;
            }
            blocks += 1;
            // Walk up to the end of the previous statement or block.
            let documented = lines[..i]
                .iter()
                .rev()
                .take_while(|l| is_comment(l) || !l.trim_end().ends_with([';', '{', '}']))
                .any(|l| l.contains("// SAFETY:"));
            assert!(documented, "{path}:{} unsafe without // SAFETY:", i + 1);
        }
    }
    assert!(blocks > 0, "no unsafe block found: the scan is broken");
}

#[test]
fn no_forbidden_api_names() {
    let files = product_sources();
    for needle in [
        // NFR-S1: injection
        "SetWindowsHookEx",
        "WINEVENT_INCONTEXT",
        "CreateRemoteThread",
        "NtCreateThreadEx",
        "QueueUserAPC",
        "WriteProcessMemory",
        "ReadProcessMemory",
        "VirtualAllocEx",
        "PROCESS_ALL_ACCESS",
        "PROCESS_VM_",
        // NFR-S2
        "WH_KEYBOARD_LL",
        "WH_MOUSE_LL",
        // NFR-S3
        "runas",
        // NFR-S4
        "std::net",
        "TcpStream",
        "UdpSocket",
        "Win32::Networking",
        // Loading by name would not show up in the import check (scripts/check-release.ps1).
        "LoadLibrary",
        "GetProcAddress",
        // NFR-S6 / NFR-C2: no way to read notification text or to log anything
        "GetWindowText",
        "WM_GETTEXT",
        "UIAutomation",
        "UserNotificationListener",
        "println!",
        "print!",
        "dbg!",
        "OutputDebugString",
        // no polling
        "SetTimer",
    ] {
        assert_eq!(users(&files, needle), Vec::<String>::new(), "{needle}");
    }
}

/// Sensitive calls may appear only where they were reviewed (NFR-S1, S5, S6).
#[test]
fn writes_hooks_and_process_handles_stay_in_their_reviewed_files() {
    let files = product_sources();
    let allowed: [(&str, &str); 14] = [
        ("RegSetKeyValue", "platform/src/autostart.rs"),
        ("RegDeleteKeyValue", "platform/src/autostart.rs"),
        ("RegSetValue", ""),
        ("RegCreateKey", ""),
        ("SystemParametersInfo", ""),
        ("OpenOptions", "core/src/settings.rs"),
        ("write_all", "core/src/settings.rs"),
        // The settings app saving its own file: temporary file, then rename.
        ("fs::write", ""),
        ("fs::rename", "settings/src/main.rs"),
        ("fs::remove", ""),
        // Reading control text: only the controls of our own settings window.
        ("GetDlgItemText", "platform/src/form.rs"),
        ("File::create", "settings/src/main.rs"),
        ("SetWinEventHook(", "platform/src/win_event.rs"),
        ("OpenProcess(", "platform/src/window.rs"),
    ];
    for (needle, file) in allowed {
        for path in users(&files, needle) {
            assert!(
                !file.is_empty() && path.ends_with(file),
                "{needle} used in {path}"
            );
        }
    }
    for (path, text) in &files {
        for line in text.lines().filter(|l| !is_comment(l)) {
            if line.contains("OpenProcess(") {
                assert!(
                    line.contains("OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,"),
                    "{path}: {line}"
                );
            }
        }
    }
    let hook = files.iter().find(|(p, _)| p.ends_with("win_event.rs"));
    assert!(hook.is_some_and(|(_, t)| t.contains("WINEVENT_OUTOFCONTEXT")));
}

/// NFR-S4, REQUIREMENTS §7.2. An allow list: any new crate needs the user's approval.
#[test]
fn only_approved_crates_are_locked() {
    let lock = fs::read_to_string(root().join("Cargo.lock")).expect("Cargo.lock");
    let names: Vec<&str> = lock
        .lines()
        .filter_map(|l| l.strip_prefix("name = "))
        .map(|n| n.trim_matches('"'))
        .collect();
    assert_eq!(
        names,
        [
            "config",
            "custom-windows-message",
            "custom-windows-message-settings",
            "placement",
            "platform",
            "windows-link",
            "windows-sys",
        ]
    );
    let manifest = fs::read_to_string(root().join("crates/platform/Cargo.toml")).expect("toml");
    assert!(!manifest.contains("Win32_Networking"));
}

/// NFR-S3. That the exe really embeds this file is checked with mt.exe.
#[test]
fn manifest_requests_no_elevation() {
    let xml = fs::read_to_string(root().join("res/app.manifest")).expect("manifest");
    assert!(xml.contains(r#"level="asInvoker" uiAccess="false""#));
    let build = fs::read_to_string(root().join("crates/core/build.rs")).expect("build.rs");
    assert!(build.contains("/MANIFEST:EMBED"));
    assert!(build.contains("/DEPENDENTLOADFLAG:0x800"));
    // The settings exe is built with the same script: same manifest and flags.
    let settings = fs::read_to_string(root().join("crates/settings/Cargo.toml")).expect("toml");
    assert!(settings.contains(r#"build = "../core/build.rs""#));
}
