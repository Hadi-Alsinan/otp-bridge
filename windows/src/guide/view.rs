//! Draws the window: the welcome, install and done screens, and the footer
//! with the buttons. Measurements and colours follow the Mac app's
//! GuideView.swift, whose colours, step dots and badges, buttons and rise-in
//! are adapted from Shelf (MIT, © 2026 Turki Faisal); see
//! windows/THIRD-PARTY-NOTICES.md.

use std::sync::Arc;
use std::time::Instant;

use egui::epaint::Shadow;
use egui::{
    pos2, vec2, Align, Color32, ColorImage, CornerRadius, FontFamily, FontId, Galley, Id, Key,
    Painter, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions,
    Ui, Vec2, ViewportCommand, WidgetInfo,
};

use super::paint::{self, rgb, rgba, spring, EASE_IN_OUT, EASE_OUT};
use super::{Guide, InstallState, InstallWords, Screen, Shared, Situation, WelcomeWords};
use crate::installer::Step;

pub const SIZE: Vec2 = vec2(760.0, 500.0);
pub const WINDOW_RGB: u32 = 0x18191D;
const FOOTER: f32 = 76.0;
/// Four rows of two fit above the footer.
const BROWSERS_SHOWN: usize = 8;

const fn hex(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}
const WINDOW: Color32 = hex(WINDOW_RGB);
const CARD: Color32 = hex(0x222328);
const CARD_LINE: Color32 = hex(0x2F3036);
const KEY: Color32 = hex(0x2A2B30);
const KEY_LINE: Color32 = hex(0x44454C);
const TEXT: Color32 = hex(0xF5F5F7);
const SOFT: Color32 = hex(0xE5E5EA);
const SECONDARY: Color32 = hex(0xA1A1AA);
const MUTED: Color32 = hex(0x8E8E96);
const DOT: Color32 = hex(0x3A3B41);
const ROW: Color32 = hex(0x202126);
const ACCENT: Color32 = hex(0x0A84FF);
const GREEN: Color32 = hex(0x30D158);
const ORANGE: Color32 = hex(0xFF9F0A);

/// A size and weight of text, with its letter spacing and line height.
#[derive(Clone, Copy)]
struct Font {
    size: f32,
    weight: &'static str,
    spacing: f32,
    line: f32,
}

const HEADLINE: Font = Font {
    size: 44.0,
    weight: "bold",
    spacing: -0.8,
    line: 52.0,
};
const TITLE: Font = Font {
    size: 34.0,
    weight: "bold",
    spacing: -0.5,
    line: 41.0,
};
const EYEBROW: Font = Font {
    size: 13.0,
    weight: "semibold",
    spacing: 1.0,
    line: 16.0,
};
const BODY: Font = Font {
    size: 16.0,
    weight: "regular",
    spacing: 0.0,
    line: 22.0,
};
const ROW_TITLE: Font = Font {
    size: 15.0,
    weight: "semibold",
    spacing: 0.0,
    line: 20.0,
};
const ROW_DETAIL: Font = Font {
    size: 13.0,
    weight: "regular",
    spacing: 0.0,
    line: 17.0,
};
const LINK: Font = Font {
    size: 14.0,
    weight: "regular",
    spacing: 0.0,
    line: 18.0,
};
const NOTE: Font = Font {
    size: 14.0,
    weight: "regular",
    spacing: 0.0,
    line: 19.0,
};
const BADGE_NUMBER: Font = Font {
    size: 13.0,
    weight: "semibold",
    spacing: 0.0,
    line: 16.0,
};

/// Puts Windows' own fonts under the names the window uses: Segoe UI in
/// three weights, Segoe MDL2 Assets for the icons and Segoe UI Symbol for the
/// odd character. `load` reads a font file by name; egui's fonts stand in
/// for any it cannot. Says whether the icons font was found.
pub fn set_up_fonts(ctx: &egui::Context, load: &dyn Fn(&str) -> Option<Vec<u8>>) -> bool {
    let mut fonts = egui::FontDefinitions::default();
    let defaults = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut found = Vec::new();
    for (name, file) in crate::platform::FONT_FILES {
        if let Some(bytes) = load(file) {
            fonts.font_data.insert(
                name.to_string(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            found.push(name);
        }
    }
    let family = |names: &[&str]| -> Vec<String> {
        names
            .iter()
            .filter(|name| found.contains(name))
            .map(|name| name.to_string())
            .chain(defaults.iter().cloned())
            .collect()
    };
    let families = [
        ("regular", family(&["regular", "symbols"])),
        ("semibold", family(&["semibold", "regular", "symbols"])),
        ("bold", family(&["bold", "semibold", "regular", "symbols"])),
        ("icons", family(&["icons"])),
    ];
    for (name, list) in families {
        fonts.families.insert(FontFamily::Name(name.into()), list);
    }
    ctx.set_fonts(fonts);
    found.contains(&"icons")
}

/// How a step's badge looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Badge {
    Number(usize),
    Active,
    Done,
    Failed,
}

/// What the drawing keeps from one frame to the next, to animate changes.
pub struct ViewState {
    gradient: TextureHandle,
    pub icon_font: bool,
    /// Each step's badge now, the one before it, and when it changed.
    badges: [(Badge, Option<Badge>, Option<Instant>); 4],
    /// The step dots: the screen they moved from, and when.
    dots: (usize, usize, Option<Instant>),
    /// When the check of this PC came back (or failed).
    checked_at: Option<Instant>,
}

impl ViewState {
    pub fn new(ctx: &egui::Context, icon_font: bool) -> ViewState {
        // The icon's gradient, from its top-left corner to its bottom-right one (see paint::icon_build).
        let (from, to) = ([0x6D, 0x6F, 0xF5], [0x2F, 0x5F, 0xE8]);
        let middle: Vec<u8> = (0..3)
            .map(|i| ((from[i] as u16 + to[i] as u16) / 2) as u8)
            .collect();
        let pixels: Vec<u8> = [&from[..], &middle, &middle, &to[..]]
            .iter()
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect();
        let gradient = ctx.load_texture(
            "icon gradient",
            ColorImage::from_rgba_unmultiplied([2, 2], &pixels),
            TextureOptions::LINEAR,
        );
        ViewState {
            gradient,
            icon_font,
            badges: std::array::from_fn(|i| (Badge::Number(i + 1), None, None)),
            dots: (0, 0, None),
            checked_at: None,
        }
    }
}

fn since(at: Instant) -> f32 {
    at.elapsed().as_secs_f32()
}

enum Action {
    Next,
    Back,
    Go(Screen),
    Install,
    Choose(usize),
    OpenDashboard,
    ToggleSound,
    Close,
}

impl Guide {
    /// Draws the window and acts on what was clicked or pressed.
    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let shared = self.snapshot();
        if self.view.checked_at.is_none()
            && (shared.situation.is_some() || shared.problem.is_some())
        {
            self.view.checked_at = Some(Instant::now());
        }
        let working = matches!(shared.install, InstallState::Working(_));
        if shared.finished {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        // The window does not close while installing.
        if working && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }

        let area = Rect::from_min_size(ui.max_rect().min, SIZE);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, WINDOW);

        // Screens slide in from the side they come from.
        let t = since(self.screen_at);
        let slide = if self.reduce_motion {
            paint::bezier(t, 0.15, EASE_OUT)
        } else {
            spring(t, 0.42, 0.88)
        };
        let settled = t > 1.2;
        if settled {
            self.leaving = None;
        }
        let direction = if self.forward { 1.0 } else { -1.0 };
        let shift = if self.reduce_motion { 0.0 } else { 28.0 };

        // The screen sliding out goes under the one sliding in. Each keeps its own time.
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let screens = [
            self.leaving.map(|(screen, appeared)| {
                (
                    screen,
                    appeared,
                    1.0 - slide,
                    -shift * direction * slide,
                    false,
                )
            }),
            Some((
                self.screen,
                self.screen_at,
                slide,
                shift * direction * (1.0 - slide),
                true,
            )),
        ];
        let mut actions = Vec::new();
        for (screen, appeared, opacity, dx, current) in screens.into_iter().flatten() {
            let mut faded = painter.clone();
            faded.multiply_opacity(opacity.clamp(0.0, 1.0));
            match screen {
                Screen::Welcome => {
                    paint::backdrop(&faded, area, since(appeared), pointer, self.reduce_motion)
                }
                Screen::Done if !self.reduce_motion => {
                    paint::confetti(&faded, area, since(appeared))
                }
                _ => {}
            }
            self.draw_screen(
                ui,
                &faded,
                screen,
                area.min + vec2(dx, 0.0),
                appeared,
                &shared,
                current,
                &mut actions,
            );
        }

        self.footer(ui, &painter, area, &shared, &mut actions);
        self.speaker(ui, &painter, area, &mut actions);
        if !working && ctx.input(|i| i.key_pressed(Key::Escape)) {
            actions.push(Action::Close);
        }
        for action in actions {
            match action {
                Action::Next => self.next(),
                Action::Back => self.back(),
                Action::Go(screen) => self.go(screen),
                Action::Install => self.run_install(),
                Action::Choose(browser) => self.choose(browser),
                Action::OpenDashboard => self.open_dashboard(),
                Action::ToggleSound => self.toggle_sound(),
                Action::Close => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }

        // Keep drawing while anything moves: the welcome screen's lights always do.
        let animating = self.screen == Screen::Welcome
            || !settled
            || working
            || self.screen == Screen::Done && t < 3.5
            || self
                .view
                .badges
                .iter()
                .any(|(_, _, at)| at.is_some_and(|at| since(at) < 1.0));
        if animating {
            ctx.request_repaint();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_screen(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        screen: Screen,
        origin: Pos2,
        appeared: Instant,
        shared: &Shared,
        current: bool,
        actions: &mut Vec<Action>,
    ) {
        match screen {
            Screen::Welcome => self.welcome(ui, painter, origin, appeared, shared, current),
            Screen::Install => self.install_screen(ui, painter, origin, shared, current),
            Screen::Browser => self.browser_screen(ui, painter, origin, shared, current, actions),
            Screen::Done => self.done(ui, painter, origin, shared, current),
        }
    }

    // 1 · Welcome

    fn welcome(
        &self,
        ui: &Ui,
        painter: &Painter,
        origin: Pos2,
        appeared: Instant,
        shared: &Shared,
        current: bool,
    ) {
        let words = WelcomeWords::new(shared.situation.as_ref(), &self.bundled_version);
        let width = SIZE.x;
        let eyebrow = layout(ui, &words.eyebrow, EYEBROW, MUTED, f32::INFINITY, true);
        let headline = layout(ui, words.headline, HEADLINE, TEXT, f32::INFINITY, true);
        let (body_text, body_colour) = match &shared.problem {
            Some(problem) => (problem.as_str(), ORANGE),
            None => (words.body.as_str(), SECONDARY),
        };
        let body = layout(ui, body_text, BODY, body_colour, 500.0, true);
        // Room for three lines of the body, so nothing moves when the words arrive.
        let body_height = body.size().y.max(3.0 * BODY.line);
        let icon = 136.0;
        let total = icon + 30.0 + eyebrow.size().y + 10.0 + headline.size().y + 16.0 + body_height;
        let top = 36.0 + ((SIZE.y - FOOTER - 36.0) - total) / 2.0;
        let centre_x = origin.x + width / 2.0;

        paint::icon_build(
            painter,
            pos2(centre_x - icon / 2.0, origin.y + top),
            icon,
            since(appeared),
            true,
            self.reduce_motion,
            &self.view.gradient,
        );

        // The words wait for the check of this PC, so they never change once shown.
        let shown = self.view.checked_at.map(|at| since(at.max(appeared)));
        let mut y = origin.y + top + icon + 30.0;
        for (galley, delay, gap) in [
            (eyebrow, 0.95, 10.0),
            (headline, 1.05, 16.0),
            (body, 1.2, 0.0),
        ] {
            let height = galley.size().y;
            if let Some(shown) = shown {
                let (opacity, dy) = rise(shown, delay, self.reduce_motion);
                let mut faded = painter.clone();
                faded.multiply_opacity(opacity);
                if current {
                    describe(
                        ui,
                        Rect::from_center_size(pos2(centre_x, y + height / 2.0), galley.size()),
                        galley.text(),
                    );
                }
                faded.galley(pos2(centre_x, y + dy), galley, TEXT);
            }
            y += height + gap;
        }
    }

    // 2 · Install

    fn install_screen(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        origin: Pos2,
        shared: &Shared,
        current: bool,
    ) {
        let words = InstallWords::new(shared.situation.as_ref(), &self.bundled_version);
        let left = origin.x + 64.0;
        let width = SIZE.x - 128.0;
        let mut y = origin.y + 54.0;
        y = heading(
            ui,
            painter,
            pos2(left, y),
            width,
            &words.title,
            words.subtitle,
            current,
        ) + 22.0;

        // Each step's badge, animating when it changes.
        if current {
            for step in Step::ALL {
                let look = badge_for(step, &shared.install);
                let (now, before, at) = &mut self.view.badges[step.index()];
                if *now != look {
                    *before = Some(*now);
                    *now = look;
                    *at = Some(Instant::now());
                }
            }
        }

        let inner_left = left + 16.0;
        let text_left = inner_left + 28.0 + 14.0;
        let text_width = left + width - 16.0 - text_left;
        let mut rows = Vec::new();
        for step in Step::ALL {
            let title = layout(
                ui,
                InstallWords::title(step),
                ROW_TITLE,
                TEXT,
                f32::INFINITY,
                false,
            );
            let detail = match &shared.install {
                InstallState::Failed(at, message) if *at == step => layout(
                    ui,
                    &first_lines(message, 3),
                    ROW_DETAIL,
                    ORANGE,
                    text_width,
                    false,
                ),
                _ => layout(
                    ui,
                    InstallWords::detail(step),
                    ROW_DETAIL,
                    SECONDARY,
                    text_width,
                    false,
                ),
            };
            let height = 9.0 + (title.size().y + 2.0 + detail.size().y).max(28.0) + 9.0;
            rows.push((step, title, detail, height));
        }
        let card_height = rows.iter().map(|row| row.3).sum::<f32>() + (rows.len() - 1) as f32;
        let card = Rect::from_min_size(pos2(left, y), vec2(width, card_height));
        painter.rect(
            card,
            CornerRadius::same(12),
            CARD,
            Stroke::new(1.0, CARD_LINE),
            StrokeKind::Inside,
        );

        for (i, (step, title, detail, height)) in rows.into_iter().enumerate() {
            if i > 0 {
                painter.hline(
                    inner_left..=left + width - 16.0,
                    y + 0.5,
                    Stroke::new(1.0, CARD_LINE),
                );
                y += 1.0;
            }
            let middle = y + height / 2.0;
            let (now, before, at) = self.view.badges[step.index()];
            draw_badge(
                ui,
                painter,
                pos2(inner_left + 14.0, middle),
                now,
                before,
                at,
                self.reduce_motion,
            );
            let text_top = middle - (title.size().y + 2.0 + detail.size().y) / 2.0;
            if current {
                describe(
                    ui,
                    Rect::from_min_size(pos2(text_left, text_top), title.size()),
                    title.text(),
                );
                describe(
                    ui,
                    Rect::from_min_size(
                        pos2(text_left, text_top + title.size().y + 2.0),
                        detail.size(),
                    ),
                    detail.text(),
                );
            }
            let title_height = title.size().y;
            painter.galley(pos2(text_left, text_top), title, TEXT);
            painter.galley(pos2(text_left, text_top + title_height + 2.0), detail, TEXT);
            y += height;
        }
    }

    // 3 · Browser

    #[allow(clippy::too_many_arguments)]
    fn browser_screen(
        &self,
        ui: &Ui,
        painter: &Painter,
        origin: Pos2,
        shared: &Shared,
        current: bool,
        actions: &mut Vec<Action>,
    ) {
        let left = origin.x + 64.0;
        let width = SIZE.x - 128.0;
        let subtitle = if shared.browsers.is_empty() {
            "No browser that can have the extension was found on this PC. Install Chrome, Edge or Brave, then open the dashboard in it."
        } else {
            "The extension goes there. The dashboard opens in it next, and shows how to add it."
        };
        let top = heading(
            ui,
            painter,
            pos2(left, origin.y + 58.0),
            width,
            "Choose your browser.",
            subtitle,
            current,
        ) + 24.0;
        let tile = vec2((width - 10.0) / 2.0, 56.0);
        for (i, browser) in shared.browsers.iter().take(BROWSERS_SHOWN).enumerate() {
            let at = pos2(
                left + (i % 2) as f32 * (tile.x + 10.0),
                top + (i / 2) as f32 * (tile.y + 10.0),
            );
            let rect = Rect::from_min_size(at, tile);
            let chosen = i == shared.chosen;
            let mut lit = chosen;
            if current {
                let response = ui.interact(rect, Id::unique(("browser", i)), Sense::click());
                let label = match browser.note {
                    Some(note) => format!("{}, {note}", browser.name),
                    None => browser.name.clone(),
                };
                response
                    .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, chosen, &label));
                lit |= response.hovered() || response.has_focus();
                if response.clicked() {
                    actions.push(Action::Choose(i));
                }
            }
            painter.rect(
                rect,
                CornerRadius::same(10),
                if lit { CARD } else { ROW },
                if chosen {
                    Stroke::new(1.5, ACCENT)
                } else {
                    Stroke::new(1.0, CARD_LINE)
                },
                StrokeKind::Inside,
            );

            // The mark on the right: a ring, or a tick when chosen.
            let mark = pos2(rect.max.x - 21.0, rect.center().y);
            if chosen {
                painter.circle_filled(mark, 8.5, ACCENT);
                let tick = [vec2(-3.7, 0.2), vec2(-1.1, 2.8), vec2(3.8, -2.7)].map(|v| mark + v);
                painter.add(egui::epaint::PathShape::line(
                    tick.to_vec(),
                    Stroke::new(1.8, TEXT),
                ));
            } else {
                painter.circle_stroke(mark, 7.5, Stroke::new(1.3, KEY_LINE));
            }

            let text_left = rect.min.x + 16.0;
            let text_width = mark.x - 16.0 - text_left;
            let title = one_line(ui, &browser.name, ROW_TITLE, TEXT, text_width);
            let note = browser
                .note
                .map(|note| one_line(ui, note, ROW_DETAIL, SECONDARY, text_width));
            let title_height = title.size().y;
            let height = title_height + note.as_ref().map_or(0.0, |note| 1.0 + note.size().y);
            let text_top = rect.center().y - height / 2.0;
            painter.galley(pos2(text_left, text_top), title, TEXT);
            if let Some(note) = note {
                painter.galley(pos2(text_left, text_top + title_height + 1.0), note, TEXT);
            }
        }
    }

    // 4 · Done

    fn done(&self, ui: &Ui, painter: &Painter, origin: Pos2, shared: &Shared, current: bool) {
        let left = origin.x + 64.0;
        let width = SIZE.x - 128.0;
        let mut y = heading(
            ui,
            painter,
            pos2(left, origin.y + 58.0),
            width,
            "You're all set.",
            "OTP Bridge is running, and starts by itself when you log in.",
            current,
        ) + 24.0;
        let extension = format!(
            "To {}. The dashboard shows the folder to pick.",
            shared
                .browser()
                .map_or("Chrome, Edge or Brave", |browser| browser.name.as_str())
        );
        // Segoe MDL2 Assets: Puzzle, CellPhone, Mail.
        let rows = [
            ('\u{EA86}', "Add the extension", extension.as_str()),
            (
                '\u{E8EA}',
                "Connect your phone",
                "Scan the code on the dashboard. For texts, and WhatsApp on an iPhone.",
            ),
            (
                '\u{E715}',
                "Codes from Gmail",
                "One switch in the extension. No phone needed.",
            ),
        ];
        for (icon, title, detail) in rows {
            let row = Rect::from_min_size(pos2(left, y), vec2(width, 56.0));
            painter.rect_filled(row, CornerRadius::same(10), ROW);
            let tile = Rect::from_min_size(pos2(left + 12.0, y + 11.0), vec2(36.0, 34.0));
            painter.rect(
                tile,
                CornerRadius::same(8),
                KEY,
                Stroke::new(1.0, KEY_LINE),
                StrokeKind::Inside,
            );
            if self.view.icon_font {
                painter.text(
                    tile.center(),
                    egui::Align2::CENTER_CENTER,
                    icon,
                    FontId::new(15.0, FontFamily::Name("icons".into())),
                    SOFT,
                );
            }
            let title = layout(ui, title, ROW_TITLE, TEXT, f32::INFINITY, false);
            let detail = layout(ui, detail, ROW_DETAIL, SECONDARY, f32::INFINITY, false);
            let text_left = tile.max.x + 14.0;
            let text_top = row.center().y - (title.size().y + 1.0 + detail.size().y) / 2.0;
            if current {
                describe(
                    ui,
                    Rect::from_min_size(pos2(text_left, text_top), title.size()),
                    title.text(),
                );
            }
            let title_height = title.size().y;
            painter.galley(pos2(text_left, text_top), title, TEXT);
            painter.galley(pos2(text_left, text_top + title_height + 1.0), detail, TEXT);
            y += 56.0 + 10.0;
        }
        let walks = match shared.browser() {
            Some(browser) => format!(
                "The dashboard walks you through each one. It opens in {}.",
                browser.name
            ),
            None => "The dashboard walks you through each one.".into(),
        };
        let (note, colour) = match &shared.problem {
            Some(problem) => (problem.as_str(), ORANGE),
            None => (walks.as_str(), SECONDARY),
        };
        let note = layout(ui, note, NOTE, colour, width, false);
        if current {
            describe(
                ui,
                Rect::from_min_size(pos2(left, y + 8.0), note.size()),
                note.text(),
            );
        }
        painter.galley(pos2(left, y + 8.0), note, TEXT);
    }

    // The footer: a link on the left, the step dots, the main button on the right.

    fn footer(
        &mut self,
        ui: &mut Ui,
        painter: &Painter,
        area: Rect,
        shared: &Shared,
        actions: &mut Vec<Action>,
    ) {
        let middle = area.max.y - FOOTER / 2.0;
        // Enter presses the main button, unless another button has the focus:
        // then Enter presses that one, as everywhere on Windows.
        let enter = ui.ctx().input(|i| i.key_pressed(Key::Enter))
            && ui.ctx().memory(|m| m.focused().is_none());
        let working = matches!(shared.install, InstallState::Working(_));

        let link = match self.screen {
            Screen::Welcome if matches!(shared.situation, Some(Situation::Installed(_))) => {
                Some(("Install again", Action::Go(Screen::Install)))
            }
            Screen::Install if !working && shared.install != InstallState::Done => {
                Some(("Back", Action::Back))
            }
            Screen::Done if !shared.browsers.is_empty() => Some(("Back", Action::Back)),
            _ => None,
        };
        if let Some((label, action)) = link {
            if link_button(ui, painter, pos2(area.min.x + 28.0, middle), label) {
                actions.push(action);
            }
        }

        // The dots: the current screen's is wider.
        let index = self.screen.index();
        if self.view.dots.1 != index {
            self.view.dots = (self.view.dots.1, index, Some(Instant::now()));
        }
        let (from, to, at) = self.view.dots;
        let p = at.map_or(1.0, |at| spring(since(at), 0.35, 0.8));
        let widths: Vec<f32> = (0..Screen::COUNT)
            .map(|i| {
                let w = |on: bool| if on { 18.0 } else { 6.0 };
                w(i == from) + (w(i == to) - w(i == from)) * p
            })
            .collect();
        let total = widths.iter().sum::<f32>() + 6.0 * (Screen::COUNT - 1) as f32;
        let mut x = area.center().x - total / 2.0;
        for (i, w) in widths.iter().enumerate() {
            let colour = if i == to { TEXT } else { DOT };
            painter.rect_filled(
                Rect::from_min_size(pos2(x, middle - 3.0), vec2(*w, 6.0)),
                CornerRadius::same(3),
                colour,
            );
            x += w + 6.0;
        }
        describe(
            ui,
            Rect::from_center_size(pos2(area.center().x, middle), vec2(total, 6.0)),
            &format!("Step {} of {}", index + 1, Screen::COUNT),
        );

        // The main button, which Enter presses too.
        let words = InstallWords::new(shared.situation.as_ref(), &self.bundled_version);
        let (label, action, enabled, shimmer) = match self.screen {
            Screen::Welcome => match shared.situation {
                Some(Situation::Installed(_)) => (
                    "Open the dashboard",
                    Some(Action::OpenDashboard),
                    true,
                    false,
                ),
                _ => (
                    "Get started",
                    Some(Action::Next),
                    shared.situation.is_some(),
                    true,
                ),
            },
            Screen::Install => match shared.install {
                InstallState::Idle => (words.verb, Some(Action::Install), true, false),
                InstallState::Working(_) => (words.doing, None, false, false),
                InstallState::Done => ("Continue", Some(Action::Next), true, false),
                InstallState::Failed(..) => ("Try again", Some(Action::Install), true, false),
            },
            Screen::Browser => ("Continue", Some(Action::Next), true, false),
            Screen::Done => (
                "Open the dashboard",
                Some(Action::OpenDashboard),
                true,
                false,
            ),
        };
        let t = since(self.screen_at);
        let clicked = primary_button(
            ui,
            painter,
            pos2(area.max.x - 28.0, middle),
            label,
            enabled,
            shimmer && !self.reduce_motion,
            t,
        );
        if let Some(action) = action {
            if enabled && (clicked || enter) {
                actions.push(action);
            }
        }
    }

    /// The speaker button, top left: turns the sounds on and off.
    fn speaker(&self, ui: &mut Ui, painter: &Painter, area: Rect, actions: &mut Vec<Action>) {
        let rect = Rect::from_min_size(area.min + vec2(14.0, 12.0), vec2(26.0, 26.0));
        let label = if self.sound_on {
            "Turn sounds off"
        } else {
            "Turn sounds on"
        };
        let response = ui.interact(rect, Id::unique("speaker"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        let colour = if response.hovered() { TEXT } else { SECONDARY };
        // A little speaker: its box and cone, then waves, or a cross when off.
        let c = rect.center();
        let stroke = Stroke::new(1.3, colour);
        painter.rect_filled(
            Rect::from_min_max(c + vec2(-6.0, -2.5), c + vec2(-3.5, 2.5)),
            CornerRadius::same(1),
            colour,
        );
        painter.add(egui::epaint::PathShape::convex_polygon(
            vec![
                c + vec2(-3.5, -2.5),
                c + vec2(0.5, -6.0),
                c + vec2(0.5, 6.0),
                c + vec2(-3.5, 2.5),
            ],
            colour,
            Stroke::NONE,
        ));
        if self.sound_on {
            for radius in [3.5f32, 6.5] {
                let points = (0..=10)
                    .map(|i| -0.9 + i as f32 * 0.18)
                    .map(|a| c + vec2(1.5, 0.0) + vec2(a.cos(), a.sin()) * radius)
                    .collect();
                painter.add(egui::epaint::PathShape::line(points, stroke));
            }
        } else {
            painter.line_segment([c + vec2(3.0, -2.5), c + vec2(8.0, 2.5)], stroke);
            painter.line_segment([c + vec2(3.0, 2.5), c + vec2(8.0, -2.5)], stroke);
        }
        if response.clicked() {
            actions.push(Action::ToggleSound);
        }
        response.on_hover_text(label);
    }
}

// Pieces

/// Lays out text in one of the window's fonts. Centred text is centred on the x it is drawn at.
fn layout(
    ui: &Ui,
    text: &str,
    font: Font,
    colour: Color32,
    wrap: f32,
    centred: bool,
) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: FontId::new(font.size, FontFamily::Name(font.weight.into())),
            extra_letter_spacing: font.spacing,
            line_height: Some(font.line),
            color: colour,
            ..Default::default()
        },
    );
    job.wrap.max_width = wrap;
    job.halign = if centred { Align::Center } else { Align::LEFT };
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Lays out one line of text, cut short with "…" where it does not fit.
fn one_line(ui: &Ui, text: &str, font: Font, colour: Color32, width: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.into(),
        egui::TextFormat {
            font_id: FontId::new(font.size, FontFamily::Name(font.weight.into())),
            line_height: Some(font.line),
            color: colour,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Tells screen readers (and the tests) what a piece of drawn text says.
fn describe(ui: &Ui, rect: Rect, text: &str) {
    let response = ui.interact(rect, Id::unique(("text", text)), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
}

/// A screen's title and the line under it. Returns where the next thing goes.
fn heading(
    ui: &Ui,
    painter: &Painter,
    at: Pos2,
    width: f32,
    title: &str,
    subtitle: &str,
    current: bool,
) -> f32 {
    let title = layout(ui, title, TITLE, TEXT, width, false);
    let subtitle = layout(ui, subtitle, BODY, SECONDARY, width, false);
    let below = at.y + title.size().y + 8.0;
    if current {
        describe(ui, Rect::from_min_size(at, title.size()), title.text());
        describe(
            ui,
            Rect::from_min_size(pos2(at.x, below), subtitle.size()),
            subtitle.text(),
        );
    }
    let end = below + subtitle.size().y;
    painter.galley(at, title, TEXT);
    painter.galley(pos2(at.x, below), subtitle, TEXT);
    end
}

/// Fades in and rises a little, after a delay (only fades with reduced motion).
fn rise(t: f32, delay: f32, reduce_motion: bool) -> (f32, f32) {
    let p = spring(t - delay, 0.6, 0.85);
    (
        p.clamp(0.0, 1.0),
        if reduce_motion { 0.0 } else { 12.0 * (1.0 - p) },
    )
}

fn first_lines(text: &str, count: usize) -> String {
    text.lines().take(count).collect::<Vec<_>>().join("\n")
}

fn badge_for(step: Step, install: &InstallState) -> Badge {
    let number = Badge::Number(step.index() + 1);
    match install {
        InstallState::Idle => number,
        InstallState::Working(current) if step.index() < current.index() => Badge::Done,
        InstallState::Working(current) if step == *current => Badge::Active,
        InstallState::Working(_) => number,
        InstallState::Done => Badge::Done,
        InstallState::Failed(at, _) if step.index() < at.index() => Badge::Done,
        InstallState::Failed(at, _) if step == *at => Badge::Failed,
        InstallState::Failed(..) => number,
    }
}

/// A numbered step that turns into a turning ring while it runs, then a
/// green tick (with a burst of little pieces), or an orange mark if it went wrong.
fn draw_badge(
    ui: &Ui,
    painter: &Painter,
    centre: Pos2,
    now: Badge,
    before: Option<Badge>,
    at: Option<Instant>,
    reduce_motion: bool,
) {
    let t = at.map_or(10.0, since);
    let p = spring(t, 0.35, 0.8);
    if let Some(before) = before.filter(|_| p < 1.0) {
        let mut fading = painter.clone();
        fading.multiply_opacity((1.0 - p).clamp(0.0, 1.0));
        badge_shape(
            ui,
            &fading,
            centre,
            1.0 - 0.4 * p.clamp(0.0, 1.0),
            before,
            10.0,
        );
    }
    if now == Badge::Done && !reduce_motion {
        paint::burst(painter, centre, t, 14, 46.0, vec2(7.0, 9.0), true);
    }
    let mut appearing = painter.clone();
    appearing.multiply_opacity(p.clamp(0.0, 1.0));
    badge_shape(ui, &appearing, centre, 0.6 + 0.4 * p, now, t);
}

fn badge_shape(ui: &Ui, painter: &Painter, centre: Pos2, scale: f32, look: Badge, t: f32) {
    let r = 14.0 * scale;
    match look {
        Badge::Done => {
            painter.circle_filled(centre, r, GREEN);
            let tick =
                [vec2(-4.5, 0.2), vec2(-1.3, 3.4), vec2(4.6, -3.2)].map(|v| centre + v * scale);
            painter.add(egui::epaint::PathShape::line(
                tick.to_vec(),
                Stroke::new(2.4 * scale, rgb(0x0B2E16)),
            ));
        }
        Badge::Failed => {
            painter.circle_filled(centre, r, ORANGE);
            let ink = rgb(0x3A2300);
            painter.line_segment(
                [
                    centre + vec2(0.0, -5.0) * scale,
                    centre + vec2(0.0, 1.5) * scale,
                ],
                Stroke::new(2.6 * scale, ink),
            );
            painter.circle_filled(centre + vec2(0.0, 5.0) * scale, 1.5 * scale, ink);
        }
        Badge::Active => {
            painter.circle_filled(centre, r, KEY);
            paint::spinner(painter, centre, r - 4.0 * scale, t, ACCENT);
        }
        Badge::Number(n) => {
            painter.circle_filled(centre, r, KEY);
            painter.circle_stroke(centre, r - 0.5, Stroke::new(1.0, DOT));
            let number = layout(
                ui,
                &n.to_string(),
                Font {
                    size: BADGE_NUMBER.size * scale,
                    ..BADGE_NUMBER
                },
                TEXT,
                f32::INFINITY,
                true,
            );
            let height = number.size().y;
            painter.galley(centre - vec2(0.0, height / 2.0), number, TEXT);
        }
    }
}

/// White, with ↩ when Enter presses it. Returns whether it was clicked.
fn primary_button(
    ui: &mut Ui,
    painter: &Painter,
    right_middle: Pos2,
    label: &str,
    enabled: bool,
    shimmer: bool,
    t: f32,
) -> bool {
    let id = Id::unique(("primary", label));
    let pressed = ui
        .ctx()
        .read_response(id)
        .is_some_and(|r| r.is_pointer_button_down_on());
    let scale = if pressed { 0.97 } else { 1.0 };
    let text = layout(
        ui,
        label,
        Font {
            size: 15.0 * scale,
            weight: "semibold",
            spacing: 0.0,
            line: 20.0 * scale,
        },
        if enabled { WINDOW } else { MUTED },
        f32::INFINITY,
        false,
    );
    let key = layout(
        ui,
        "↩",
        Font {
            size: 12.0 * scale,
            weight: "regular",
            spacing: 0.0,
            line: 16.0,
        },
        rgb(0x3A3B41),
        f32::INFINITY,
        true,
    );
    let key_width = (key.size().x + 12.0).max(22.0);
    let width = 18.0
        + text.size().x
        + if enabled {
            10.0 + key_width + 11.0
        } else {
            18.0
        };
    let full = Rect::from_min_size(
        pos2(right_middle.x - width, right_middle.y - 20.0),
        vec2(width, 40.0),
    );
    let response: Response = ui.interact(
        full,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));

    let rect = Rect::from_center_size(full.center(), full.size() * scale);
    if shimmer && enabled {
        painter.add(
            Shadow {
                offset: [0, 8],
                blur: 30,
                spread: 0,
                color: rgba(0x508CFF, 0.35),
            }
            .as_shape(rect, CornerRadius::same(10)),
        );
    }
    let fill = if !enabled {
        KEY
    } else if pressed {
        rgb(0xD5D5DA)
    } else {
        TEXT
    };
    painter.rect_filled(rect, CornerRadius::same(10), fill);
    if shimmer && enabled {
        // Light sweeping across every few seconds.
        let phase = t.rem_euclid(3.5);
        if phase > 2.2 {
            let across = paint::bezier(phase - 2.2, 1.3, EASE_IN_OUT);
            let middle = rect.center() + vec2(-120.0 + 240.0 * across, 0.0);
            paint::sheen(
                painter,
                &paint::rounded_outline(rect, 10.0),
                middle,
                25.0,
                18f32.to_radians(),
                0.75,
            );
        }
    }
    let text_height = text.size().y;
    let text_width = text.size().x;
    painter.galley(
        pos2(
            rect.min.x + 18.0 * scale,
            rect.center().y - text_height / 2.0,
        ),
        text,
        TEXT,
    );
    if enabled {
        let chip = Rect::from_min_size(
            pos2(
                rect.min.x + (18.0 + 10.0) * scale + text_width,
                rect.center().y - 11.0 * scale,
            ),
            vec2(key_width, 22.0) * scale,
        );
        painter.rect_filled(chip, CornerRadius::same(5), rgba(0x000000, 0.08));
        let key_height = key.size().y;
        painter.galley(
            pos2(chip.center().x, chip.center().y - key_height / 2.0),
            key,
            TEXT,
        );
    }
    enabled && response.clicked()
}

fn link_button(ui: &mut Ui, painter: &Painter, left_middle: Pos2, label: &str) -> bool {
    let id = Id::unique(("link", label));
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let text = layout(
        ui,
        label,
        LINK,
        if hovered { TEXT } else { SECONDARY },
        f32::INFINITY,
        false,
    );
    let rect = Rect::from_min_size(
        pos2(left_middle.x, left_middle.y - text.size().y / 2.0),
        text.size(),
    )
    .expand(4.0);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    painter.galley(rect.min + vec2(4.0, 4.0), text, TEXT);
    response.clicked()
}

/// The window's background, for the moment before the first frame is drawn.
pub fn paint_window_colour() -> Color32 {
    WINDOW
}
