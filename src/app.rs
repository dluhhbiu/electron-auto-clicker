//! The eframe application shell: window, fonts, light theme, the five mode
//! buttons, the event pump and the close path.
//!
//! UI parity with the Electron renderer (`index.html`): language selector
//! top-right, heading, three rows of green start buttons, the status line and
//! the escape hint. The coordinate section and the keys grid arrive in Tasks
//! 13/14 — the `coordinates` field already exists but stays empty until then,
//! which keeps the Moving button disabled exactly like the HTML default.

use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use eframe::egui;
use egui::{
    style::WidgetVisuals, vec2, Color32, ComboBox, Context, CornerRadius, FontData,
    FontDefinitions, FontFamily, RichText, Stroke, ViewportCommand,
};

use crate::coords::{to_payload, Coord};
use crate::i18n::{t, Key, Language, ALL_LANGUAGES};
use crate::input::release_all_keys;
use crate::log::log;
use crate::runner::{AppEvent, Mode, Runner};
use crate::settings::{self, Config};

// ── Palette (renderer CSS, index.html:7-271) ────────────────────────────────

/// Body background (`body { background: #f0f0f0 }`).
const BG: Color32 = Color32::from_rgb(0xf0, 0xf0, 0xf0);
/// Heading color (`h1 { color: #333 }`).
const HEADING: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
/// Status line color (`#status { color: #666 }`).
const STATUS: Color32 = Color32::from_rgb(0x66, 0x66, 0x66);
/// Escape hint color (`.escape-hint { color: #888 }`).
const HINT: Color32 = Color32::from_rgb(0x88, 0x88, 0x88);
/// Start buttons (`button { background: #4caf50 }`).
const GREEN: Color32 = Color32::from_rgb(0x4c, 0xaf, 0x50);
/// Start-button hover (`button:hover { background: #45a049 }`).
const GREEN_DARK: Color32 = Color32::from_rgb(0x45, 0xa0, 0x49);
/// Disabled button (`button:disabled { background: #ccc }`).
const DISABLED: Color32 = Color32::from_rgb(0xcc, 0xcc, 0xcc);
/// Accent color (`.add-coord-btn`) — reserved for the Task 13 coordinate
/// section.
#[allow(dead_code)]
const BLUE: Color32 = Color32::from_rgb(0x21, 0x96, 0xf3);
/// "Add point by clicking" (`.select-coord-btn`) — reserved for Task 13.
#[allow(dead_code)]
const ORANGE: Color32 = Color32::from_rgb(0xff, 0x98, 0x00);
/// Delete buttons — reserved for Task 13. There is deliberately no stop
/// button in the current UI (ESC is the stop gesture, as in Electron), so RED
/// has no live call site yet.
#[allow(dead_code)]
const RED: Color32 = Color32::from_rgb(0xf4, 0x43, 0x36);

// ── Layout constants (renderer CSS) ─────────────────────────────────────────

/// `h1 { margin-bottom: 30px }`.
const HEADING_MARGIN: f32 = 30.0;
/// `.buttons { gap: 10px }` — between buttons in one row.
const BUTTON_GAP: f32 = 10.0;
/// `.buttons { margin-bottom: 20px }` — between rows, and before `#status`.
const ROW_MARGIN: f32 = 20.0;
/// Rough height of the centered content block (heading + 3 button rows +
/// status + hint). The flex column's `justify-content: center` needs half of
/// the leftover height reserved above the block; egui cannot measure a block
/// in one pass, so this is a fixed estimate (visual parity lands in the T15
/// checklist).
const CONTENT_HEIGHT: f32 = 310.0;

/// Poll interval for the runner event channel while a run is live (the mpsc
/// channel cannot wake the egui event loop; idle frames stay event-driven).
const REPAINT_POLL_MS: u64 = 100;

// ── Fonts ───────────────────────────────────────────────────────────────────

const LATIN_TTF: &[u8] = include_bytes!("../fonts/latin.ttf");
const SC_TTF: &[u8] = include_bytes!("../fonts/sc.ttf");
const KR_TTF: &[u8] = include_bytes!("../fonts/kr.ttf");

/// Register the three committed subset fonts. `latin` first — it covers
/// Latin/Cyrillic/arrows, so CJK glyphs fall through to `sc` (Simplified
/// Chinese) and then `kr` (Korean). Coverage of every renderable character is
/// guaranteed by the T5 charset test in `i18n.rs`.
fn load_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [("latin", LATIN_TTF), ("sc", SC_TTF), ("kr", KR_TTF)] {
        fonts
            .font_data
            .insert(name.to_owned(), FontData::from_static(bytes).into());
    }
    fonts.families.insert(
        FontFamily::Proportional,
        vec!["latin".to_owned(), "sc".to_owned(), "kr".to_owned()],
    );
    ctx.set_fonts(fonts);
}

// ── Theme ───────────────────────────────────────────────────────────────────

/// Light visuals with the renderer's #f0f0f0 background. Colored widgets (the
/// green start buttons) are tinted per-widget where they are drawn.
fn apply_theme(ctx: &Context) {
    ctx.set_visuals(egui::Visuals::light());
    ctx.style_mut(|style| {
        style.visuals.panel_fill = BG;
        // `button { padding: 15px 30px }` (egui padding is (x, y)).
        style.spacing.button_padding = vec2(30.0_f32, 15.0_f32);
    });
}

/// Paint one widget state in the flat HTML-button look: solid fill, no
/// border, white label.
fn tint(widget: &mut WidgetVisuals, fill: Color32) {
    widget.bg_fill = fill;
    widget.weak_bg_fill = fill;
    widget.bg_stroke = Stroke::NONE;
    widget.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
}

/// One start button in the HTML look: 18px white label on solid green
/// (`button`), darker green on hover (`button:hover`), grey when disabled
/// (`button:disabled`). `enabled = !busy` for all five buttons — they disable
/// together while a run is live (`disableAllButtons()` parity).
fn green_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let button =
        egui::Button::new(RichText::new(label).size(18.0)).corner_radius(CornerRadius::same(5)); // border-radius: 5px
    ui.scope(|ui| {
        {
            let widgets = &mut ui.style_mut().visuals.widgets;
            tint(&mut widgets.inactive, GREEN);
            tint(&mut widgets.hovered, GREEN_DARK);
            tint(&mut widgets.active, GREEN);
            // egui 0.31 has no `disabled` widget state: a widget added via
            // add_enabled(false) gets Sense::hover, so Widgets::style hands it
            // the `noninteractive` visuals — that is the button:disabled look.
            tint(&mut widgets.noninteractive, DISABLED);
        }
        ui.add_enabled(enabled, button)
    })
    .inner
}

// ── App state ───────────────────────────────────────────────────────────────

/// The UI state and the runner handle. Constructed in [`run`], driven by the
/// eframe event loop.
pub struct ClickerApp {
    /// UI language (persisted).
    lang: Language,
    /// Which i18n key the status line currently shows (`PressToStart` until
    /// the first run event). Kept as a key — not a rendered `String` — so a
    /// language switch re-renders the same meaning in the new language on the
    /// next frame. This mirrors `applyTranslations()`, minus the JS quirk of
    /// resetting a finished run's status back to "Press to start" (the
    /// `#status` div carries `data-i18n="pressToStart"` there).
    status_key: Key,
    /// Raw suffix appended after the translated status key: the error message.
    status_suffix: String,
    /// Shown only while an unlimited (or mover) run is live.
    escape_hint: bool,
    /// VK codes excluded from the hybrid cycle (persisted; the toggle grid
    /// arrives in Task 14 — until then this only feeds `runner.start`).
    excluded: Vec<u8>,
    /// Captured move points (Task 13 fills; empty until then — which keeps
    /// the Moving button disabled, like the HTML `disabled` attribute).
    coordinates: Vec<Coord>,
    /// Run orchestration (threads, cooperative stop, final events).
    runner: Runner,
    /// Runner event feed, drained every frame.
    event_rx: Receiver<AppEvent>,
}

impl ClickerApp {
    /// The rendered status line: translated key + raw suffix (error message).
    fn status_text(&self) -> String {
        format!("{}{}", t(self.lang, self.status_key), self.status_suffix)
    }

    /// Switch the status line to a final state (and hide the hint) — the
    /// Complete/Stopped/Error parity of `onClickerComplete`/`...Stopped`/
    /// `...Error` in index.html.
    fn finish(&mut self, key: Key, suffix: &str) {
        self.status_key = key;
        self.status_suffix = suffix.to_owned();
        self.escape_hint = false;
    }

    /// The status text a started mode shows (`clicking10sec` /
    /// `clickingEsc` / `clicksKeys10sec` / `clicksKeysEsc` /
    /// `movingMouseEsc`).
    fn running_status_key(mode: Mode) -> Key {
        match mode {
            Mode::Clicks => Key::Clicking10sec,
            Mode::ClicksInfinite => Key::ClickingEsc,
            Mode::Hybrid => Key::ClicksKeys10sec,
            Mode::HybridInfinite => Key::ClicksKeysEsc,
            Mode::Moving => Key::MovingMouseEsc,
        }
    }

    /// The escape hint matches the Electron handlers exactly: it is shown for
    /// the unlimited clicker, the unlimited hybrid and the mover only.
    fn shows_escape_hint(mode: Mode) -> bool {
        matches!(
            mode,
            Mode::ClicksInfinite | Mode::HybridInfinite | Mode::Moving
        )
    }

    /// One green start button plus its start logic: label from `label_key`,
    /// busy-disabled, and on click start the run and switch the status line.
    fn mode_button(&mut self, ui: &mut egui::Ui, mode: Mode, label_key: Key) {
        let enabled = !self.runner.is_busy()
            // updateMovingBtnState() parity: the mover needs a point to move
            // to. Coordinates arrive in Task 13; until then this stays off.
            && (mode != Mode::Moving || !self.coordinates.is_empty());
        let clicked = green_button(ui, t(self.lang, label_key), enabled).clicked();
        if !clicked {
            return;
        }
        // Err(Busy) is a deliberate no-op, not a user-facing error: the run
        // slot frees within ~5 ms after the final event (joiner poll), so the
        // losing click of an instant race simply does nothing — the Electron
        // build had nothing to report here either (its buttons were disabled
        // synchronously by the click handler).
        if self
            .runner
            .start(mode, to_payload(&self.coordinates), Some(&self.excluded))
            .is_ok()
        {
            self.status_key = Self::running_status_key(mode);
            self.status_suffix = String::new();
            self.escape_hint = Self::shows_escape_hint(mode);
        }
    }

    /// The language selector (native names, selector order). Persisted on
    /// change; the window title follows immediately.
    fn language_selector(&mut self, ui: &mut egui::Ui) {
        ComboBox::from_id_salt("language-selector")
            .selected_text(language_name(self.lang))
            .show_ui(ui, |ui| {
                for (lang, name) in ALL_LANGUAGES {
                    if ui.selectable_value(&mut self.lang, lang, name).changed() {
                        // localStorage.setItem("lang", ...) parity: persist
                        // immediately. A failed write must not take the UI
                        // down — same best-effort policy as log().
                        let _ = settings::save(&Config {
                            excluded_keys: self.excluded.clone(),
                            language: self.lang,
                        });
                        // Everything drawn through t() (heading, buttons,
                        // status, hint) re-renders in the new language on the
                        // next frame by itself; the OS window title needs an
                        // explicit poke.
                        ui.ctx().send_viewport_cmd(ViewportCommand::Title(
                            t(self.lang, Key::Title).to_owned(),
                        ));
                    }
                }
            });
    }

    /// Drain the runner channel every frame. `HotkeyEsc` shares the same
    /// idempotent `stop()` path as the in-window ESC key (the Electron build
    /// also had two stop paths: the window keydown handler and the global
    /// shortcut). Capture answers belong to Task 13 (coords UI); they are
    /// drained here so the channel never backs up before that task lands.
    fn pump_events(&mut self) {
        loop {
            match self.event_rx.try_recv() {
                Ok(AppEvent::Complete) => self.finish(Key::Done, ""),
                Ok(AppEvent::Stopped) => self.finish(Key::Stopped, ""),
                Ok(AppEvent::Error(message)) => self.finish(Key::Error, &message),
                Ok(AppEvent::HotkeyEsc) => self.runner.stop(),
                Ok(AppEvent::Captured { .. } | AppEvent::CaptureCancelled { .. }) => {}
                Ok(AppEvent::CaptureError(_)) => {}
                // Disconnected is unreachable while the Runner holds a sender.
                Err(_) => break,
            }
        }
    }
}

/// The selector's native name for `lang` (`ALL_LANGUAGES` lists every
/// variant, so the fallback never fires).
fn language_name(lang: Language) -> &'static str {
    ALL_LANGUAGES
        .iter()
        .find_map(|(entry, name)| (*entry == lang).then_some(*name))
        .unwrap_or("English")
}

// ── Entry point ─────────────────────────────────────────────────────────────

/// Load settings, create the window and hand over to the eframe event loop.
pub fn run() -> eframe::Result<()> {
    let (event_tx, event_rx) = channel();
    let runner = Runner::new(event_tx);
    let config = settings::load();
    log("App started");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            // Startup title in the restored language; later switches go
            // through ViewportCommand::Title in the language selector.
            .with_title(t(config.language, Key::Title))
            .with_maximized(true),
        ..Default::default()
    };

    eframe::run_native(
        // App id (persistence folder naming); the visible title comes from
        // the viewport builder. The window icon is attached by build.rs
        // (winresource) — nothing to do here.
        "Auto Clicker",
        options,
        Box::new(move |cc| {
            load_fonts(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx);
            Ok(Box::new(ClickerApp {
                lang: config.language,
                status_key: Key::PressToStart,
                status_suffix: String::new(),
                escape_hint: false,
                excluded: config.excluded_keys,
                coordinates: Vec::new(),
                runner,
                event_rx,
            }))
        }),
    )
}

impl eframe::App for ClickerApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.pump_events();

        // In-window ESC (document keydown parity): the same idempotent stop()
        // the global hotkey takes. Both paths exist in the Electron build.
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.runner.stop();
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            // .lang-selector: pinned to the top-right corner.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                self.language_selector(ui);
            });

            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                // The body is a 100vh flex column with justify-content:center;
                // reserve half the leftover height above the block (see
                // CONTENT_HEIGHT for why this is an estimate).
                ui.add_space(((ui.available_height() - CONTENT_HEIGHT) / 2.0).max(0.0));

                // h1: 24px #333.
                ui.label(
                    RichText::new(t(self.lang, Key::Title))
                        .heading()
                        .size(24.0)
                        .color(HEADING),
                );
                ui.add_space(HEADING_MARGIN);

                // Row 1 — clicks; row 2 — click+keys; row 3 — mover.
                ui.horizontal(|ui| {
                    self.mode_button(ui, Mode::Clicks, Key::Clicks10sec);
                    ui.add_space(BUTTON_GAP);
                    self.mode_button(ui, Mode::ClicksInfinite, Key::ClicksEsc);
                });
                ui.add_space(ROW_MARGIN);
                ui.horizontal(|ui| {
                    self.mode_button(ui, Mode::Hybrid, Key::ClickKeys10sec);
                    ui.add_space(BUTTON_GAP);
                    self.mode_button(ui, Mode::HybridInfinite, Key::ClickKeysEsc);
                });
                ui.add_space(ROW_MARGIN);
                ui.horizontal(|ui| {
                    self.mode_button(ui, Mode::Moving, Key::StartMovingMouse);
                });

                // #status: 16px #666, margin-top 20px.
                ui.add_space(ROW_MARGIN);
                ui.label(RichText::new(self.status_text()).size(16.0).color(STATUS));
                if self.escape_hint {
                    // .escape-hint: 14px #888, margin-top 10px — only while an
                    // unlimited (or mover) run is live.
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(t(self.lang, Key::PressEscToStop))
                            .size(14.0)
                            .color(HINT),
                    );
                }
            });
        });

        // The runner reports through a plain mpsc channel which cannot wake
        // the egui event loop; while a run is live, poll at 10 Hz so final
        // events (Complete/Stopped/Error) repaint promptly.
        if self.runner.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(REPAINT_POLL_MS));
        }
    }

    // App-close parity (main.js `window-all-closed`, main.js:46-57): stop()
    // FIRST, then release_all_keys(), unconditionally on every shutdown —
    // main.js calls releaseAllKeys on close regardless of the clicker state.
    // stop() is idempotent: while busy, its joiner releases the keys and
    // emits the single final Stopped; while idle, the direct release is
    // harmless. eframe 0.31 has no on_close_event — on_exit is its shutdown
    // hook (documented API adaptation; the trait's on_close_event mention in
    // the docstring is stale).
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.runner.stop();
        release_all_keys();
    }
}
