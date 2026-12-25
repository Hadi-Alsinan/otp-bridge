//! OTP Bridge for Windows: one file to download, which installs OTP Bridge
//! with Node.js included, in a window like the Mac app's.

pub mod browsers;
pub mod guide;
pub mod installer;
pub mod payload;
pub mod platform;
pub mod sound;

use std::sync::OnceLock;

use browsers::Browser;
use installer::{Installer, Status, Step};

/// The installer for this PC, with what this app carries unpacked the first time it is needed.
pub struct ThisPc {
    ready: OnceLock<Result<Installer, String>>,
}

impl ThisPc {
    pub fn new() -> ThisPc {
        ThisPc {
            ready: OnceLock::new(),
        }
    }

    fn installer(&self) -> Result<&Installer, String> {
        self.ready
            .get_or_init(|| payload::unpack().map(Installer::for_this_pc))
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl Default for ThisPc {
    fn default() -> Self {
        ThisPc::new()
    }
}

/// The unpacked files go when the app does.
impl Drop for ThisPc {
    fn drop(&mut self) {
        if let Some(Ok(installer)) = self.ready.get() {
            payload::remove(&installer.unpacked);
        }
    }
}

impl guide::Backend for ThisPc {
    fn bundled_version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }
    fn status(&self) -> Result<Status, String> {
        Ok(self.installer()?.status())
    }
    fn install(&self, step: &mut dyn FnMut(Step)) -> Result<(), String> {
        self.installer()?.install(step)
    }
    fn browsers(&self) -> Vec<Browser> {
        browsers::on_this_pc()
    }
    fn open_dashboard(&self, browser: Option<&Browser>) -> Result<(), String> {
        self.installer()?.open_dashboard(browser)
    }
}
