// A window, with no console window behind it (the tests' `--install` prints to a file or a pipe).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;
use std::sync::Arc;

use otp_bridge_windows::guide::{self, Guide, Options};
use otp_bridge_windows::{platform, sound, ThisPc};

fn main() -> ExitCode {
    if !cfg!(windows) {
        eprintln!("This app installs OTP Bridge on Windows. On a Mac, use the Mac app; elsewhere, see the README.");
        return ExitCode::FAILURE;
    }
    // `--install` installs without opening a window, the way the tests run it.
    if std::env::args().skip(1).any(|arg| arg == "--install") {
        return install_without_window();
    }
    sound::load();
    let this_pc = Arc::new(ThisPc::new());
    let result = open_window(this_pc.clone());
    drop(this_pc); // removes the unpacked files
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            platform::show_error(&format!("The window could not be opened: {err}"));
            ExitCode::FAILURE
        }
    }
}

fn install_without_window() -> ExitCode {
    use otp_bridge_windows::guide::Backend;
    let this_pc = ThisPc::new();
    let result = this_pc.install(&mut |step| println!("{}…", step.doing()));
    match result {
        Ok(()) => {
            println!(
                "OTP Bridge {} is installed and running.",
                this_pc.bundled_version()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

struct App {
    guide: Guide,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.guide.ui(ui);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(guide::paint_window_colour()).to_array()
    }
}

fn open_window(this_pc: Arc<ThisPc>) -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../AppIcon.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("OTP Bridge")
        .with_inner_size(guide::SIZE)
        .with_resizable(false)
        .with_maximize_button(false);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "OTP Bridge",
        options,
        Box::new(move |cc| {
            platform::match_title_bar(cc, guide::WINDOW_RGB);
            let icon_font = guide::set_up_fonts(&cc.egui_ctx, &platform::font);
            let options = Options {
                reduce_motion: platform::reduce_motion(),
                icon_font,
            };
            Ok(Box::new(App {
                guide: Guide::new(&cc.egui_ctx, this_pc, options),
            }))
        }),
    )
}
