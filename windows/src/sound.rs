//! The window's sounds: Shelf's short WAV files, the same ones the Mac app
//! plays (mac/Sounds; see windows/THIRD-PARTY-NOTICES.md). They are off when
//! the speaker button is, and when Windows' sound scheme is "No Sounds".

use std::sync::atomic::{AtomicBool, Ordering};

use crate::platform;

#[derive(Clone, Copy, Debug)]
pub enum Sound {
    /// The welcome screen: the icon builds and its three dots land.
    Intro,
    /// A screen changes, a step of the install is done.
    Tick,
    /// The install is done.
    Success,
}

static ENABLED: AtomicBool = AtomicBool::new(true);

/// Reads the speaker button's setting from last time. On unless turned off.
pub fn load() {
    set_enabled(platform::sounds_setting().unwrap_or(true));
}

pub fn save() {
    platform::save_sounds_setting(enabled());
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

impl Sound {
    pub fn wav(self) -> &'static [u8] {
        match self {
            Sound::Intro => include_bytes!("../../mac/Sounds/intro.wav"),
            Sound::Tick => include_bytes!("../../mac/Sounds/tick.wav"),
            Sound::Success => include_bytes!("../../mac/Sounds/success.wav"),
        }
    }

    pub fn play(self) {
        if enabled() && platform::system_sounds_on() {
            platform::play(self.wav());
        }
    }
}
