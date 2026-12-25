//! The window: three screens in the style of Shelf's welcome guide, like the
//! Mac app's. This file holds what the window knows and does; view.rs draws
//! it, and paint.rs has the shapes, curves and effects it is drawn with.

mod paint;
mod view;

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use crate::browsers::Browser;
use crate::installer::{is_newer, Status, Step};
use crate::sound::Sound;

pub use view::{paint_window_colour, set_up_fonts, SIZE, WINDOW_RGB};

/// What the window needs from the installer. Tests give it a stand-in.
pub trait Backend: Send + Sync {
    fn bundled_version(&self) -> String;
    /// Looks at this PC (unpacking what it needs first).
    fn status(&self) -> Result<Status, String>;
    fn install(&self, step: &mut dyn FnMut(Step)) -> Result<(), String>;
    /// The browsers the extension can go to, the default one first.
    fn browsers(&self) -> Vec<Browser>;
    fn open_dashboard(&self, browser: Option<&Browser>) -> Result<(), String>;
}

/// The window's screens, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Screen {
    Welcome,
    Install,
    Browser,
    Done,
}

impl Screen {
    pub const COUNT: usize = 4;

    fn index(self) -> usize {
        self as usize
    }
    fn next(self) -> Option<Screen> {
        match self {
            Screen::Welcome => Some(Screen::Install),
            Screen::Install => Some(Screen::Browser),
            Screen::Browser => Some(Screen::Done),
            Screen::Done => None,
        }
    }
    fn previous(self) -> Option<Screen> {
        match self {
            Screen::Welcome => None,
            Screen::Install => Some(Screen::Welcome),
            Screen::Browser => Some(Screen::Install),
            Screen::Done => Some(Screen::Browser),
        }
    }
}

/// What is on this PC now, which decides what the window offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Situation {
    /// Nothing installed: the whole guide.
    Fresh,
    /// An older version starts at login.
    Update { from: String },
    /// This version, or a newer one, is installed and running.
    Installed(String),
    /// Installed, but not running.
    Stopped(String),
}

impl Situation {
    pub fn from(status: &Status, bundled: &str) -> Situation {
        match &status.installed_version {
            None => Situation::Fresh,
            Some(installed) if is_newer(bundled, installed) => Situation::Update {
                from: installed.clone(),
            },
            Some(installed) if status.running => Situation::Installed(installed.clone()),
            Some(installed) => Situation::Stopped(installed.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallState {
    Idle,
    Working(Step),
    Done,
    Failed(Step, String),
}

/// What the install and the other jobs, which run on threads of their own, report back.
#[derive(Clone, Debug)]
pub struct Shared {
    /// None while this PC is being checked.
    pub situation: Option<Situation>,
    pub install: InstallState,
    /// The browsers the extension can go to.
    pub browsers: Vec<Browser>,
    /// Which of them was chosen. The first one is, to begin with.
    pub chosen: usize,
    /// Something did not work outside the install: the check, or opening the dashboard.
    pub problem: Option<String>,
    /// The dashboard is open, so the window closes.
    pub finished: bool,
}

/// How the window should look on this PC.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Windows' "Animation effects" are off: things fade instead of moving.
    pub reduce_motion: bool,
    /// Segoe MDL2 Assets is there, for the icons on the last screen.
    pub icon_font: bool,
}

pub struct Guide {
    backend: Arc<dyn Backend>,
    shared: Arc<Mutex<Shared>>,
    ctx: egui::Context,
    bundled_version: String,
    screen: Screen,
    /// When the screen changed, and which way the screens slide.
    screen_at: Instant,
    /// The screen sliding out, and when it had come in.
    leaving: Option<(Screen, Instant)>,
    forward: bool,
    sound_on: bool,
    reduce_motion: bool,
    view: view::ViewState,
}

impl Shared {
    pub fn browser(&self) -> Option<&Browser> {
        self.browsers.get(self.chosen)
    }
}

impl Guide {
    pub fn new(ctx: &egui::Context, backend: Arc<dyn Backend>, options: Options) -> Guide {
        let guide = Guide {
            bundled_version: backend.bundled_version(),
            backend,
            shared: Arc::new(Mutex::new(Shared {
                situation: None,
                install: InstallState::Idle,
                browsers: Vec::new(),
                chosen: 0,
                problem: None,
                finished: false,
            })),
            ctx: ctx.clone(),
            screen: Screen::Welcome,
            screen_at: Instant::now(),
            leaving: None,
            forward: true,
            sound_on: crate::sound::enabled(),
            reduce_motion: options.reduce_motion,
            view: view::ViewState::new(ctx, options.icon_font),
        };
        guide.check();
        Sound::Intro.play(); // timed to the bubble growing and the three dots landing
        guide
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A copy of what the jobs have reported.
    pub fn snapshot(&self) -> Shared {
        self.shared().clone()
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    pub fn is_working(&self) -> bool {
        matches!(self.shared().install, InstallState::Working(_))
    }

    /// Runs `job` on a thread of its own; it reports through the shared state.
    fn spawn(&self, job: impl FnOnce(&Arc<dyn Backend>, &Arc<Mutex<Shared>>) + Send + 'static) {
        let (backend, shared, ctx) = (self.backend.clone(), self.shared.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            job(&backend, &shared);
            ctx.request_repaint();
        });
    }

    fn check(&self) {
        let bundled = self.bundled_version.clone();
        self.spawn(move |backend, shared| {
            let browsers = backend.browsers();
            let result = backend.status();
            let mut shared = lock(shared);
            shared.browsers = browsers;
            match result {
                Ok(status) => shared.situation = Some(Situation::from(&status, &bundled)),
                Err(problem) => shared.problem = Some(problem),
            }
        });
    }

    pub fn toggle_sound(&mut self) {
        self.sound_on = !self.sound_on;
        crate::sound::set_enabled(self.sound_on);
        crate::sound::save();
        Sound::Tick.play();
    }

    pub fn next(&mut self) {
        if let Some(next) = self.screen.next() {
            self.go(next);
        }
    }

    pub fn back(&mut self) {
        if let Some(previous) = self.screen.previous() {
            if !self.is_working() {
                self.go(previous);
            }
        }
    }

    pub fn go(&mut self, target: Screen) {
        if target == self.screen {
            return;
        }
        self.forward = target > self.screen;
        self.leaving = Some((self.screen, self.screen_at));
        self.screen = target;
        self.screen_at = Instant::now();
        Sound::Tick.play();
        if target == Screen::Welcome {
            Sound::Intro.play();
        }
    }

    pub fn run_install(&mut self) {
        {
            let mut shared = self.shared();
            if matches!(shared.install, InstallState::Working(_)) {
                return;
            }
            shared.problem = None;
            shared.install = InstallState::Working(Step::Stop);
        }
        let ctx = self.ctx.clone();
        self.spawn(move |backend, shared| {
            let mut current = Step::Stop;
            let result = backend.install(&mut |step| {
                current = step;
                if step != Step::Stop {
                    Sound::Tick.play(); // the step before it is done
                }
                lock(shared).install = InstallState::Working(step);
                ctx.request_repaint();
            });
            let mut shared = lock(shared);
            match result {
                Ok(()) => {
                    Sound::Success.play();
                    shared.install = InstallState::Done;
                }
                Err(message) => shared.install = InstallState::Failed(current, message),
            }
        });
    }

    pub fn choose(&mut self, browser: usize) {
        let mut shared = self.shared();
        if browser < shared.browsers.len() && browser != shared.chosen {
            shared.chosen = browser;
            Sound::Tick.play();
        }
    }

    /// Opens the dashboard in the browser, then closes the window. After an
    /// install that is the browser that was chosen: the extension is added from there.
    pub fn open_dashboard(&mut self) {
        self.shared().problem = None;
        let browser = match self.screen {
            Screen::Done => self.shared().browser().cloned(),
            _ => None,
        };
        self.spawn(move |backend, shared| {
            let result = backend.open_dashboard(browser.as_ref());
            let mut shared = lock(shared);
            match result {
                Ok(()) => shared.finished = true,
                Err(problem) => shared.problem = Some(problem),
            }
        });
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// Words

/// What the welcome screen says, for what is on this PC.
pub struct WelcomeWords {
    pub eyebrow: String,
    pub headline: &'static str,
    pub body: String,
}

impl WelcomeWords {
    pub fn new(situation: Option<&Situation>, bundled: &str) -> WelcomeWords {
        match situation {
            None | Some(Situation::Fresh) => WelcomeWords {
                eyebrow: "WELCOME TO OTP BRIDGE".into(),
                headline: "Codes from your phone,\nready to fill in.",
                body: "Codes that arrive by text, WhatsApp or Gmail appear in your browser, and one click fills them in. Setting it up takes two minutes.".into(),
            },
            Some(Situation::Update { from }) => WelcomeWords {
                eyebrow: format!("OTP BRIDGE {bundled}"),
                headline: "A newer OTP Bridge\nis ready.",
                body: format!("This PC has version {from}. Updating keeps your settings, your phone's setup and your browser's link."),
            },
            Some(Situation::Installed(version)) => WelcomeWords {
                eyebrow: format!("OTP BRIDGE {version}"),
                headline: "Already installed,\nand running.",
                body: "It starts by itself when you log in. The dashboard has the rest: the extension, texts, WhatsApp and Gmail.".into(),
            },
            Some(Situation::Stopped(version)) => WelcomeWords {
                eyebrow: format!("OTP BRIDGE {version}"),
                headline: "Installed, but\nnot running.",
                body: "It is installed, but stopped. Start it again: your settings and your phone's setup stay as they are.".into(),
            },
        }
    }
}

/// What the install screen and its button say.
pub struct InstallWords {
    pub title: String,
    pub subtitle: &'static str,
    pub verb: &'static str,
    pub doing: &'static str,
}

impl InstallWords {
    pub fn new(situation: Option<&Situation>, bundled: &str) -> InstallWords {
        const KEEPS: &str =
            "Your settings, your phone's setup and your browser's link stay as they are.";
        const QUIET: &str =
            "It runs quietly in the background and starts by itself when you log in.";
        match situation {
            Some(Situation::Update { .. }) => InstallWords {
                title: format!("Update to {bundled}."),
                subtitle: KEEPS,
                verb: "Update",
                doing: "Updating…",
            },
            Some(Situation::Stopped(_)) => InstallWords {
                title: "Start OTP Bridge again.".into(),
                subtitle: QUIET,
                verb: "Start",
                doing: "Starting…",
            },
            Some(Situation::Installed(_)) => InstallWords {
                title: "Install it again.".into(),
                subtitle: KEEPS,
                verb: "Install",
                doing: "Installing…",
            },
            None | Some(Situation::Fresh) => InstallWords {
                title: "Install OTP Bridge.".into(),
                subtitle: QUIET,
                verb: "Install",
                doing: "Installing…",
            },
        }
    }

    pub fn title(step: Step) -> &'static str {
        match step {
            Step::Stop => "Stop the copy that is running",
            Step::Copy => "Copy OTP Bridge to this PC",
            Step::Register => "Switch on start at login",
            Step::Start => "Start OTP Bridge",
        }
    }

    pub fn detail(step: Step) -> &'static str {
        match step {
            Step::Stop => "If OTP Bridge is running, it stops for a moment.",
            Step::Copy => {
                "With its own Node.js, into your AppData folder. This app can go afterwards."
            }
            Step::Register => {
                "A small launcher in your Startup folder starts it each time you log in."
            }
            Step::Start => {
                "If Windows asks about Node.js and networks, allow private networks for your phone."
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(installed: Option<&str>, running: bool) -> Status {
        Status {
            installed_version: installed.map(String::from),
            running,
        }
    }

    #[test]
    fn the_situation_follows_what_is_installed() {
        assert_eq!(
            Situation::from(&status(None, false), "1.1.0"),
            Situation::Fresh
        );
        assert_eq!(
            Situation::from(&status(None, true), "1.1.0"),
            Situation::Fresh
        );
        assert_eq!(
            Situation::from(&status(Some("1.0.0"), true), "1.1.0"),
            Situation::Update {
                from: "1.0.0".into()
            }
        );
        assert_eq!(
            Situation::from(&status(Some("1.1.0"), true), "1.1.0"),
            Situation::Installed("1.1.0".into())
        );
        assert_eq!(
            Situation::from(&status(Some("1.2.0"), true), "1.1.0"),
            Situation::Installed("1.2.0".into())
        );
        assert_eq!(
            Situation::from(&status(Some("1.1.0"), false), "1.1.0"),
            Situation::Stopped("1.1.0".into())
        );
    }
}
