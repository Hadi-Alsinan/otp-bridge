//! What the app does to install OTP Bridge, without any window. The window
//! runs these steps, and so does `OTP-Bridge-<version>-windows.exe --install`,
//! which the tests use.
//!
//! It does what "Start OTP Bridge when I log in" does for someone who runs the
//! companion from a download, with the Node.js that comes with this app:
//!   1. stop the copy that is running, if there is one;
//!   2. put this app's Node.js into the settings folder, so it stays when the
//!      app is moved or deleted;
//!   3. run `autostart on` with it, which copies the companion and the
//!      extension into the settings folder and writes the login item, a small
//!      launcher in the Startup folder;
//!   4. run that launcher, as Windows does at login, and wait until the copy
//!      answers.
//!
//! Settings, the phone's address and the browser's link stay as they were.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::browsers::Browser;

pub struct Installer {
    /// Node.js, the companion and the extension, unpacked from this app for as long as it runs.
    pub unpacked: PathBuf,
    /// The settings folder, worked out the way the companion does it.
    pub settings: PathBuf,
    /// Where the login item goes: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup`.
    pub startup: PathBuf,
    pub home: PathBuf,
}

/// The steps of an install, in order. The window ticks them off one by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Stop,
    Copy,
    Register,
    Start,
}

impl Step {
    pub const ALL: [Step; 4] = [Step::Stop, Step::Copy, Step::Register, Step::Start];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn doing(self) -> &'static str {
        match self {
            Step::Stop => "Stopping the copy that is running",
            Step::Copy => "Copying OTP Bridge to this PC",
            Step::Register => "Switching on start at login",
            Step::Start => "Starting OTP Bridge",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// The version that starts at login, or None when start at login is not set up.
    pub installed_version: Option<String>,
    pub running: bool,
}

impl Installer {
    pub fn for_this_pc(unpacked: PathBuf) -> Installer {
        let env = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let home = env("USERPROFILE").unwrap_or_else(|| PathBuf::from(r"C:\"));
        let appdata = env("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
        let settings = match env("OTP_BRIDGE_HOME") {
            Some(custom) => std::path::absolute(&custom).unwrap_or(custom),
            None => appdata.join("otp-bridge"),
        };
        let startup = appdata
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        Installer {
            unpacked,
            settings,
            startup,
            home,
        }
    }

    pub fn bundled_node(&self) -> PathBuf {
        self.unpacked.join("node.exe")
    }
    pub fn bundled_app(&self) -> PathBuf {
        self.unpacked.join("otp-bridge")
    }
    /// Named after the app, so that Task Manager's details say "OTP Bridge.exe".
    pub fn runtime_node(&self) -> PathBuf {
        self.settings.join("runtime").join("OTP Bridge.exe")
    }
    pub fn installed_app(&self) -> PathBuf {
        self.settings.join("app")
    }
    /// The login item `autostart on` writes: it starts OTP Bridge with no window.
    pub fn hidden_launcher(&self) -> PathBuf {
        self.startup.join("OTP Bridge.wsf")
    }
    /// The one `autostart on --visible` writes instead.
    pub fn visible_launcher(&self) -> PathBuf {
        self.startup.join("OTP Bridge.cmd")
    }
    fn bundled_cli(&self) -> PathBuf {
        self.bundled_app().join("companion").join("cli.js")
    }
    fn installed_cli(&self) -> PathBuf {
        self.installed_app().join("companion").join("cli.js")
    }

    pub fn bundled_version(&self) -> String {
        version_in(&self.bundled_app()).unwrap_or_else(|| "?".into())
    }

    pub fn status(&self) -> Status {
        let registered = self.hidden_launcher().exists() || self.visible_launcher().exists();
        let installed_version = if registered {
            version_in(&self.installed_app())
        } else {
            None
        };
        let running = matches!(self.run(&self.bundled_node(), &[self.bundled_cli().as_os_str(), "status".as_ref()]), Ok(r) if r.code == 0);
        Status {
            installed_version,
            running,
        }
    }

    /// Runs the steps in order. `step` is told as each one begins.
    pub fn install(&self, step: &mut dyn FnMut(Step)) -> Result<(), String> {
        let cli = self.bundled_cli();
        step(Step::Stop);
        check(
            self.run(&self.bundled_node(), &[cli.as_os_str(), "stop".as_ref()]),
            "OTP Bridge could not be stopped",
        )?;
        step(Step::Copy);
        self.copy_runtime()?;
        step(Step::Register);
        check(
            self.run(
                &self.runtime_node(),
                &[cli.as_os_str(), "autostart".as_ref(), "on".as_ref()],
            ),
            "Start at login could not be switched on",
        )?;
        step(Step::Start);
        self.run_launcher()?;
        self.wait_until_running(Duration::from_secs(30))
    }

    /// Opens the dashboard in `browser`, or in the default one.
    pub fn open_dashboard(&self, browser: Option<&Browser>) -> Result<(), String> {
        let cli = self.bundled_cli();
        let mut args = vec![cli.as_os_str(), "open".as_ref()];
        if let Some(browser) = browser {
            args.extend(["--browser".as_ref(), browser.program.as_os_str()]);
        }
        check(
            self.run(&self.bundled_node(), &args),
            "The dashboard could not be opened",
        )
    }

    // Steps

    fn copy_runtime(&self) -> Result<(), String> {
        let target = self.runtime_node();
        let folder = target.parent().expect("runtime folder");
        let failed = |err: std::io::Error| {
            format!("Node.js could not be copied to {}: {err}", folder.display())
        };
        fs::create_dir_all(folder).map_err(failed)?;
        let incoming = folder.join(".incoming.exe");
        let _ = fs::remove_file(&incoming);
        fs::copy(self.bundled_node(), &incoming).map_err(failed)?;
        // A rename replaces the old copy in one go. The copy that was just
        // stopped can hold on to its file for a moment, so try for a while.
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            match fs::rename(&incoming, &target) {
                Ok(()) => break,
                Err(_) if Instant::now() < deadline => sleep(Duration::from_millis(250)),
                Err(err) => {
                    let _ = fs::remove_file(&incoming);
                    return Err(format!(
                        "{} (it is still in use; restart Windows and try again)",
                        failed(err)
                    ));
                }
            }
        }
        for name in ["Node.js licence.txt", "Third-party notices.txt"] {
            let _ = fs::copy(self.unpacked.join(name), folder.join(name));
        }
        Ok(())
    }

    /// Runs the login item that `autostart on` wrote, the way Windows does at login.
    fn run_launcher(&self) -> Result<(), String> {
        let windows = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let wscript = windows.join("System32").join("wscript.exe");
        // No pipes for its output: OTP Bridge, which it starts and which keeps
        // running, could be handed them, and reading them would never end.
        let status = Command::new(&wscript)
            .args([
                "//B".as_ref(),
                "//Nologo".as_ref(),
                self.hidden_launcher().as_os_str(),
            ])
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|err| format!("Windows did not run the login item: {err}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "Windows did not run the login item (code {}).",
                status.code().unwrap_or(-1)
            ))
        }
    }

    fn wait_until_running(&self, time: Duration) -> Result<(), String> {
        let deadline = Instant::now() + time;
        loop {
            if matches!(self.run(&self.runtime_node(), &[self.installed_cli().as_os_str(), "status".as_ref()]), Ok(r) if r.code == 0)
            {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "OTP Bridge was set up but did not start within {} seconds.",
                    time.as_secs()
                ));
            }
            sleep(Duration::from_millis(500));
        }
    }

    // Running the companion's commands

    pub fn run(&self, program: &Path, args: &[&std::ffi::OsStr]) -> Result<Output, String> {
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(&self.home)
            .stdin(Stdio::null());
        #[cfg(windows)]
        {
            // Node.js is a console program: without this, a black window would flash up each time.
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let output = command
            .output()
            .map_err(|err| format!("{} could not be started: {err}", program.display()))?;
        Ok(Output {
            code: output.status.code().unwrap_or(-1),
            output: String::from_utf8_lossy(&output.stdout).into_owned(),
            errors: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

pub struct Output {
    pub code: i32,
    pub output: String,
    pub errors: String,
}

impl Output {
    /// The line that says what went wrong, without a stack trace after it.
    pub fn reason(&self) -> String {
        let text = format!("{}\n{}", self.errors, self.output);
        match text.lines().map(str::trim).find(|line| !line.is_empty()) {
            None => format!("it stopped with code {}", self.code),
            Some(line) => line.strip_prefix("Error: ").unwrap_or(line).to_string(),
        }
    }
}

fn check(result: Result<Output, String>, what: &str) -> Result<(), String> {
    let output = result.map_err(|err| format!("{what}: {err}"))?;
    if output.code == 0 {
        Ok(())
    } else {
        Err(format!("{what}: {}", output.reason()))
    }
}

// Versions

/// The version in a folder's package.json.
pub fn version_in(folder: &Path) -> Option<String> {
    package_version(&fs::read_to_string(folder.join("package.json")).ok()?)
}

/// The value of the first "version" in a package.json, which is the package's own.
pub fn package_version(json: &str) -> Option<String> {
    let after = &json[json.find("\"version\"")? + "\"version\"".len()..];
    let value = after
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    Some(value[..value.find('"')?].to_string())
}

/// Whether version `a` is newer than version `b`, comparing 1.10.0 above 1.9.0.
pub fn is_newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| {
        v.split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    let (left, right) = (parts(a), parts(b));
    for i in 0..left.len().max(right.len()) {
        let (x, y) = (
            left.get(i).copied().unwrap_or(0),
            right.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_versions() {
        assert!(is_newer("1.10.0", "1.9.0"));
        assert!(is_newer("1.1.0", "1.0.0"));
        assert!(is_newer("2", "1.9.9"));
        assert!(!is_newer("1.1.0", "1.1.0"));
        assert!(!is_newer("1.0.0", "1.0"));
        assert!(!is_newer("1.0.9", "1.1.0"));
    }

    #[test]
    fn reads_the_package_version() {
        assert_eq!(package_version("{\n  \"name\": \"otp-bridge\",\n  \"version\" : \"1.1.0\",\n  \"x\": {\"version\": \"9\"}\n}").as_deref(), Some("1.1.0"));
        assert_eq!(package_version("{\"name\": \"x\"}"), None);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        assert_eq!(
            version_in(root).as_deref(),
            Some(env!("CARGO_PKG_VERSION")),
            "Cargo.toml's version is package.json's"
        );
    }

    #[test]
    fn says_what_went_wrong_in_one_line() {
        let out = |errors: &str, output: &str| Output {
            code: 1,
            output: output.into(),
            errors: errors.into(),
        };
        assert_eq!(
            out("Error: Port 4812 is in use.\n    at main (cli.js:1)\n", "").reason(),
            "Port 4812 is in use."
        );
        assert_eq!(
            out("", "\n  OTP Bridge is not running.\n").reason(),
            "OTP Bridge is not running."
        );
        assert_eq!(out("", "").reason(), "it stopped with code 1");
    }

    #[test]
    fn paths_follow_the_companion() {
        let installer = Installer {
            unpacked: PathBuf::from("u"),
            settings: PathBuf::from("s"),
            startup: PathBuf::from("st"),
            home: PathBuf::from("h"),
        };
        assert_eq!(
            installer.runtime_node(),
            Path::new("s").join("runtime").join("OTP Bridge.exe")
        );
        assert_eq!(installer.installed_app(), Path::new("s").join("app"));
        assert_eq!(
            installer.hidden_launcher(),
            Path::new("st").join("OTP Bridge.wsf")
        );
        assert_eq!(
            installer.visible_launcher(),
            Path::new("st").join("OTP Bridge.cmd")
        );
    }
}
