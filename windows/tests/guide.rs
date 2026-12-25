//! Clicks through the window with a stand-in for the installer: the screens,
//! their buttons and what each button sets off.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Key, ViewportCommand, ViewportId};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use otp_bridge_windows::browsers::{Browser, DEFAULT};
use otp_bridge_windows::guide::{
    set_up_fonts, Backend, Guide, InstallState, Options, Screen, SIZE,
};
use otp_bridge_windows::installer::{Status, Step};

/// Says what is installed, and writes down what it is asked to do.
struct StandIn {
    status: Status,
    fail_at: Option<Step>,
    browsers: Vec<Browser>,
    done: Mutex<Vec<String>>,
}

impl StandIn {
    fn new(installed: Option<&str>, running: bool, fail_at: Option<Step>) -> Arc<StandIn> {
        let browser = |name: &str, note| Browser {
            name: name.into(),
            program: format!("{name}.exe").into(),
            note,
        };
        let browsers = vec![
            browser("Microsoft Edge", Some(DEFAULT)),
            browser("Brave", None),
        ];
        Self::with_browsers(installed, running, fail_at, browsers)
    }
    fn with_browsers(
        installed: Option<&str>,
        running: bool,
        fail_at: Option<Step>,
        browsers: Vec<Browser>,
    ) -> Arc<StandIn> {
        Arc::new(StandIn {
            browsers,
            status: Status {
                installed_version: installed.map(String::from),
                running,
            },
            fail_at,
            done: Mutex::new(Vec::new()),
        })
    }
    fn done(&self) -> Vec<String> {
        self.done.lock().unwrap().clone()
    }
}

impl Backend for StandIn {
    fn bundled_version(&self) -> String {
        "1.1.0".into()
    }
    fn status(&self) -> Result<Status, String> {
        Ok(self.status.clone())
    }
    fn install(&self, step: &mut dyn FnMut(Step)) -> Result<(), String> {
        for s in Step::ALL {
            step(s);
            self.done.lock().unwrap().push(format!("{s:?}"));
            std::thread::sleep(Duration::from_millis(20));
            if self.fail_at == Some(s) {
                return Err(
                    "Start at login could not be switched on: EPERM: operation not permitted"
                        .into(),
                );
            }
        }
        Ok(())
    }
    fn browsers(&self) -> Vec<Browser> {
        self.browsers.clone()
    }
    fn open_dashboard(&self, browser: Option<&Browser>) -> Result<(), String> {
        let place = browser.map_or("the default browser", |b| b.name.as_str());
        let what = format!("open the dashboard in {place}");
        self.done.lock().unwrap().push(what);
        Ok(())
    }
}

type Window = Harness<'static, Option<Guide>>;

fn window(stand_in: Arc<StandIn>) -> Window {
    Harness::builder().with_size(SIZE).build_ui_state(
        move |ui, guide: &mut Option<Guide>| match guide {
            Some(guide) => guide.ui(ui),
            // The fonts are there from the next frame on. Without Windows' own
            // fonts there is no ↩, so it is drawn as a box.
            None => {
                set_up_fonts(ui.ctx(), &|_| None);
                ui.ctx()
                    .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                *guide = Some(Guide::new(ui.ctx(), stand_in.clone(), Options::default()));
                ui.ctx().request_repaint();
            }
        },
        None,
    )
}

fn guide(window: &Window) -> &Guide {
    window
        .state()
        .as_ref()
        .expect("the first frame makes the guide")
}

/// Draws frames until `ready` is true, for at most five seconds.
fn wait_for(window: &mut Window, what: &str, ready: impl Fn(&Window) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    window.step();
    while !ready(window) {
        assert!(Instant::now() < deadline, "gave up waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
        window.step();
    }
}

fn enabled(window: &Window, label: &str) -> bool {
    window
        .query_by_label(label)
        .is_some_and(|node| !node.accesskit_node().is_disabled())
}

fn click(window: &mut Window, label: &str) {
    window.get_by_label(label).click();
    window.step();
    window.step();
}

fn closing(window: &Window) -> bool {
    window
        .output()
        .viewport_output
        .get(&ViewportId::ROOT)
        .is_some_and(|out| out.commands.contains(&ViewportCommand::Close))
}

#[test]
fn a_first_install_from_start_to_finish() {
    let stand_in = StandIn::new(None, false, None);
    let mut window = window(stand_in.clone());
    wait_for(&mut window, "Get started", |w| enabled(w, "Get started"));
    assert!(window
        .query_by_label("Codes from your phone,\nready to fill in.")
        .is_some());
    assert!(window.query_by_label("Install again").is_none());

    click(&mut window, "Get started");
    assert_eq!(guide(&window).screen(), Screen::Install);
    assert!(window.query_by_label("Install OTP Bridge.").is_some());
    assert!(window
        .query_by_label("Copy OTP Bridge to this PC")
        .is_some());
    assert!(window.query_by_label("Back").is_some());

    click(&mut window, "Install");
    wait_for(&mut window, "the install to finish", |w| {
        guide(w).snapshot().install == InstallState::Done
    });
    assert_eq!(stand_in.done(), ["Stop", "Copy", "Register", "Start"]);
    wait_for(&mut window, "Continue", |w| enabled(w, "Continue"));
    assert!(
        window.query_by_label("Back").is_none(),
        "there is no going back after installing"
    );

    click(&mut window, "Continue");
    assert_eq!(guide(&window).screen(), Screen::Browser);
    assert!(window.query_by_label("Choose your browser.").is_some());
    let edge = "Microsoft Edge, Your default browser";
    assert!(
        window.query_by_label(edge).is_some(),
        "the default is offered"
    );
    assert_eq!(guide(&window).snapshot().chosen, 0, "and chosen already");
    click(&mut window, "Brave");
    assert_eq!(guide(&window).snapshot().chosen, 1);

    click(&mut window, "Continue");
    assert_eq!(guide(&window).screen(), Screen::Done);
    assert!(window.query_by_label("You're all set.").is_some());
    assert!(window
        .query_by_label("The dashboard walks you through each one. It opens in Brave.")
        .is_some());

    click(&mut window, "Open the dashboard");
    wait_for(&mut window, "the window to close", closing);
    assert_eq!(
        stand_in.done().last().map(String::as_str),
        Some("open the dashboard in Brave")
    );
}

/// Installs, and stops at the choice of browser.
fn install(window: &mut Window) {
    wait_for(window, "Get started", |w| enabled(w, "Get started"));
    click(window, "Get started");
    click(window, "Install");
    wait_for(window, "Continue", |w| enabled(w, "Continue"));
    click(window, "Continue");
    assert_eq!(guide(window).screen(), Screen::Browser);
}

#[test]
fn a_choice_can_be_changed_before_the_dashboard_opens() {
    let stand_in = StandIn::new(None, false, None);
    let mut window = window(stand_in.clone());
    install(&mut window);
    click(&mut window, "Brave");
    // Enter still presses the main button after a click on a browser.
    window.key_press(Key::Enter);
    window.step();
    assert_eq!(guide(&window).screen(), Screen::Done);

    std::thread::sleep(Duration::from_millis(1300)); // the last screen has slid out
    window.step();
    click(&mut window, "Back");
    assert_eq!(guide(&window).screen(), Screen::Browser);
    click(&mut window, "Microsoft Edge, Your default browser");
    click(&mut window, "Continue");
    click(&mut window, "Open the dashboard");
    wait_for(&mut window, "the window to close", closing);
    assert_eq!(
        stand_in.done().last().map(String::as_str),
        Some("open the dashboard in Microsoft Edge")
    );
}

#[test]
fn without_a_browser_for_the_extension_the_default_one_opens() {
    let stand_in = StandIn::with_browsers(None, false, None, Vec::new());
    let mut window = window(stand_in.clone());
    install(&mut window);
    assert!(window.query_by_label("No browser that can have the extension was found on this PC. Install Chrome, Edge or Brave, then open the dashboard in it.").is_some());
    click(&mut window, "Continue");
    click(&mut window, "Open the dashboard");
    wait_for(&mut window, "the window to close", closing);
    assert_eq!(
        stand_in.done().last().map(String::as_str),
        Some("open the dashboard in the default browser")
    );
}

#[test]
fn already_installed_offers_the_dashboard_or_installing_again() {
    let mut window = window(StandIn::new(Some("1.1.0"), true, None));
    wait_for(&mut window, "Open the dashboard", |w| {
        enabled(w, "Open the dashboard")
    });
    assert!(window
        .query_by_label("Already installed,\nand running.")
        .is_some());
    assert!(window.query_by_label("Get started").is_none());

    click(&mut window, "Install again");
    assert_eq!(guide(&window).screen(), Screen::Install);
    assert!(window.query_by_label("Install it again.").is_some());
}

#[test]
fn an_older_version_is_offered_an_update() {
    let mut window = window(StandIn::new(Some("1.0.0"), true, None));
    wait_for(&mut window, "Get started", |w| enabled(w, "Get started"));
    assert!(window.query_by_label("This PC has version 1.0.0. Updating keeps your settings, your phone's setup and your browser's link.").is_some());
    // Enter presses the main button.
    window.key_press(Key::Enter);
    window.step();
    assert_eq!(guide(&window).screen(), Screen::Install);
    assert!(enabled(&window, "Update"));
}

#[test]
fn a_step_that_fails_says_why_and_can_be_tried_again() {
    let stand_in = StandIn::new(None, false, Some(Step::Register));
    let mut window = window(stand_in.clone());
    wait_for(&mut window, "Get started", |w| enabled(w, "Get started"));
    click(&mut window, "Get started");
    click(&mut window, "Install");
    wait_for(&mut window, "Try again", |w| enabled(w, "Try again"));
    assert!(matches!(
        guide(&window).snapshot().install,
        InstallState::Failed(Step::Register, _)
    ));
    assert!(window
        .query_by_label("Start at login could not be switched on: EPERM: operation not permitted")
        .is_some());
    assert!(window.query_by_label("Back").is_some());

    click(&mut window, "Try again");
    wait_for(&mut window, "the second try to fail as well", |w| {
        matches!(guide(w).snapshot().install, InstallState::Failed(..))
    });
    assert_eq!(stand_in.done().len(), 6);
}

#[test]
fn enter_on_a_focused_link_does_not_also_press_the_main_button() {
    let stand_in = StandIn::new(None, false, None);
    let mut window = window(stand_in.clone());
    wait_for(&mut window, "Get started", |w| enabled(w, "Get started"));
    click(&mut window, "Get started");
    assert_eq!(guide(&window).screen(), Screen::Install);

    window.get_by_label("Back").focus();
    window.step();
    window.key_press(Key::Enter);
    window.step();
    window.step();
    assert_eq!(
        guide(&window).screen(),
        Screen::Welcome,
        "Enter pressed the focused Back"
    );
    std::thread::sleep(Duration::from_millis(100));
    window.step();
    assert_eq!(
        guide(&window).snapshot().install,
        InstallState::Idle,
        "and nothing else"
    );
    assert!(stand_in.done().is_empty());
}
