//! The browsers on this PC that the extension can be added to. Windows keeps
//! a list of installed browsers in the registry; platform.rs reads it, and
//! `choices` decides which of them to offer.

use std::path::{Path, PathBuf};

/// A browser the extension can be added to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Browser {
    pub name: String,
    pub program: PathBuf,
    /// What to know before choosing it.
    pub note: Option<&'static str>,
}

/// A browser as Windows lists it: its name, and the command that opens it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub command: String,
}

pub const DEFAULT: &str = "Your default browser";
pub const FORGETS: &str = "Keeps it only until it closes";

/// Chromium browsers known by their program. Others are recognised by their files.
const KNOWN: [(&str, &str); 6] = [
    ("chrome.exe", "Google Chrome"),
    ("msedge.exe", "Microsoft Edge"),
    ("brave.exe", "Brave"),
    ("vivaldi.exe", "Vivaldi"),
    ("opera.exe", "Opera"),
    ("chromium.exe", "Chromium"),
];

/// The browsers to offer: the default one first, the others by name, and Firefox last.
/// `is_chromium` looks at a program's files.
pub fn choices(
    listed: &[Listed],
    default_command: Option<&str>,
    is_chromium: &dyn Fn(&Path) -> bool,
) -> Vec<Browser> {
    let same = |a: &Path, b: &Path| {
        a.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    };
    let default = default_command.and_then(program_in);
    let mut found: Vec<(u8, Browser)> = Vec::new();
    for entry in listed {
        let Some(program) = program_in(&entry.command) else {
            continue;
        };
        // A browser can be listed twice: for this user, and for everyone.
        if found.iter().any(|(_, b)| same(&b.program, &program)) {
            continue;
        }
        let file = file_name(&program);
        let known = KNOWN.iter().find(|(name, _)| *name == file);
        let firefox = file == "firefox.exe";
        if !firefox && known.is_none() && !is_chromium(&program) {
            continue;
        }
        // Some programs give a name to look up in their files ("@C:\…,-123") instead of a name.
        let name = match entry.name.trim() {
            name if !name.is_empty() && !name.starts_with('@') => name.to_string(),
            _ if firefox => "Firefox".into(),
            _ => match known {
                Some((_, name)) => name.to_string(),
                None => continue,
            },
        };
        let is_default = default.as_ref().is_some_and(|d| same(d, &program));
        let (rank, note) = match (firefox, is_default) {
            (true, _) => (2, Some(FORGETS)),
            (false, true) => (0, Some(DEFAULT)),
            (false, false) => (1, None),
        };
        found.push((
            rank,
            Browser {
                name,
                program,
                note,
            },
        ));
    }
    found.sort_by_key(|(rank, browser)| (*rank, browser.name.to_lowercase()));
    found.into_iter().map(|(_, browser)| browser).collect()
}

/// The program in a command such as `"C:\…\chrome.exe" --single-argument %1`.
fn program_in(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => {
            let end = command.to_ascii_lowercase().find(".exe")? + ".exe".len();
            &command[..end]
        }
    };
    (!program.is_empty()).then(|| PathBuf::from(program))
}

/// The last part of a Windows path, in small letters. (Not `Path::file_name`,
/// which knows backslashes only on Windows, where the tests do not always run.)
fn file_name(program: &Path) -> String {
    let path = program.to_string_lossy().to_lowercase();
    path.rsplit(['\\', '/']).next().unwrap_or("").to_string()
}

/// Every browser built on Chromium keeps its pictures in a file with this
/// ending, beside its program or in the folder of its version.
pub fn looks_like_chromium(program: &Path) -> bool {
    let Some(folder) = program.parent() else {
        return false;
    };
    let has_pictures = |folder: &Path| {
        std::fs::read_dir(folder).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .ends_with("_100_percent.pak")
            })
        })
    };
    has_pictures(folder)
        || std::fs::read_dir(folder).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|e| e.path().is_dir() && has_pictures(&e.path()))
        })
}

pub fn on_this_pc() -> Vec<Browser> {
    choices(
        &crate::platform::listed_browsers(),
        crate::platform::default_browser_command().as_deref(),
        &looks_like_chromium,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(name: &str, command: &str) -> Listed {
        Listed {
            name: name.into(),
            command: command.into(),
        }
    }

    const CHROME: &str = r#""C:\Program Files\Google\Chrome\Application\chrome.exe""#;
    const EDGE: &str = r#""C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe""#;
    const FIREFOX: &str = r#""C:\Program Files\Mozilla Firefox\firefox.exe""#;

    #[test]
    fn the_default_comes_first_and_firefox_last() {
        let browsers = choices(
            &[
                listed("Mozilla Firefox", FIREFOX),
                listed("Google Chrome", CHROME),
                listed("Brave", r"C:\Users\Sam\AppData\Local\Brave\brave.exe"),
                listed(
                    "Internet Explorer",
                    r"C:\Program Files\Internet Explorer\iexplore.exe",
                ),
                listed("Microsoft Edge", EDGE),
                listed("Google Chrome", &CHROME.to_uppercase()),
            ],
            Some(&format!("{EDGE} --single-argument %1")),
            &|_| false,
        );
        let names: Vec<_> = browsers.iter().map(|b| (b.name.as_str(), b.note)).collect();
        assert_eq!(
            names,
            [
                ("Microsoft Edge", Some(DEFAULT)),
                ("Brave", None),
                ("Google Chrome", None),
                ("Mozilla Firefox", Some(FORGETS)),
            ]
        );
        assert_eq!(
            browsers[0].program,
            Path::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
        );
    }

    #[test]
    fn a_name_kept_in_a_file_is_replaced_and_unknown_browsers_are_looked_at() {
        let browsers = choices(
            &[
                listed(r"@C:\Edge\msedge.exe,-100", EDGE),
                listed("Newcomer", r"C:\Newcomer\newcomer.exe"),
                listed("Not a browser of ours", r"C:\Other\other.exe"),
                listed("Broken", ""),
            ],
            None,
            &|program| program.to_string_lossy().contains("Newcomer"),
        );
        let names: Vec<_> = browsers.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Microsoft Edge", "Newcomer"]);
    }

    #[test]
    fn chromium_is_recognised_by_its_files() {
        let folder =
            std::env::temp_dir().join(format!("otp-bridge-browsers-{}", std::process::id()));
        let version = folder.join("150.0.1.2");
        std::fs::create_dir_all(&version).unwrap();
        let program = folder.join("newcomer.exe");
        assert!(!looks_like_chromium(&program));
        std::fs::write(version.join("newcomer_100_percent.pak"), b"").unwrap();
        assert!(looks_like_chromium(&program));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
