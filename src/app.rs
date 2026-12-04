//! The eframe application shell: window, fonts, light theme, the five mode
//! buttons, the event pump, the close path and the coordinate section with
//! its click-capture flow.
//!
//! UI parity with the Electron renderer (`index.html`): language selector
//! top-right, heading, three rows of green start buttons, the status line,
//! the escape hint and the "Cursor Movement by Coordinates" section. The keys
//! grid arrives in Task 14.

use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use eframe::egui;
use egui::{
    style::WidgetVisuals, vec2, Color32, ComboBox, Context, CornerRadius, FontData,
    FontDefinitions, FontFamily, FontId, Frame, Margin, RichText, ScrollArea, Shadow, Stroke,
    TextEdit, TextStyle, Vec2, ViewportCommand,
};

use crate::coords::{
    add_coordinate, is_valid_interval, remove_coordinate, replace_coordinate, to_payload,
    update_interval, Coord,
};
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
/// Accent color (`.add-coord-btn`) — the class exists in the renderer CSS,
/// but no element uses it, so there is no live call site yet.
#[allow(dead_code)]
const BLUE: Color32 = Color32::from_rgb(0x21, 0x96, 0xf3);
/// "Add point by clicking" / "Change position" (`.select-coord-btn`,
/// index.html:675).
const ORANGE: Color32 = Color32::from_rgb(0xff, 0x98, 0x00);
/// "Add point" hover (`.select-coord-btn:hover`). The Change position button
/// does NOT use it: its inline `style="background: #ff9800"`
/// (index.html:675) outranks the `.delete-btn:hover` rule, so it keeps the
/// plain orange even while hovered — see its call site.
const ORANGE_DARK: Color32 = Color32::from_rgb(0xf5, 0x7c, 0x00);
/// Delete buttons (`.coordinate-item .delete-btn`, index.html:141).
const RED: Color32 = Color32::from_rgb(0xf4, 0x43, 0x36);
/// Delete-button hover (`.coordinate-item .delete-btn:hover`) — also the
/// `.keys-all-off` text color (Task 14).
const RED_DARK: Color32 = Color32::from_rgb(0xd3, 0x2f, 0x2f);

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

/// `.coordinate-section h2 { margin-bottom: 15px }` — also the
/// `.coordinate-inputs { margin-bottom: 15px }` below it.
const H2_MARGIN: f32 = 15.0;
/// `.coordinate-section { padding: 20px }` (frame inner margin).
const SECTION_PADDING: i8 = 20;
/// `.coordinate-section { margin-top: 30px }` (frame outer margin).
const SECTION_MARGIN_TOP: i8 = 30;
/// `.coordinates-list { max-height: 200px }` — the scroll box cap.
const LIST_MAX_HEIGHT: f32 = 200.0;

// ── Section palette (renderer CSS) ──────────────────────────────────────────

/// `.coordinate-inputs label { color: #555 }`.
const LABEL: Color32 = Color32::from_rgb(0x55, 0x55, 0x55);
/// `.empty-list { color: #999 }`.
const EMPTY_LIST: Color32 = Color32::from_rgb(0x99, 0x99, 0x99);
/// `.coordinate-inputs input { border: 1px solid #ccc }`.
const INPUT_BORDER: Color32 = Color32::from_rgb(0xcc, 0xcc, 0xcc);
/// `.coordinates-list { border: 1px solid #ddd }`.
const LIST_BORDER: Color32 = Color32::from_rgb(0xdd, 0xdd, 0xdd);
/// `.coordinate-section { box-shadow: 0 2px 4px rgba(0, 0, 0, 0.1) }` —
/// alpha 0.1 ≈ 26/255.
const SECTION_SHADOW: Color32 = Color32::from_black_alpha(26);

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
    // The coordinate rows render `(x, y) - ${t("interval")} Nms` in the
    // monospace face (index.html:667), and `t(Interval)` can be CJK/Korean —
    // same fallthrough as the proportional family, or those labels render as
    // tofu.
    fonts.families.insert(
        FontFamily::Monospace,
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

/// The coordinate section's flat buttons — the same solid-fill look as
/// [`green_button`], but per-call colors and sizes: `.select-coord-btn`
/// (14px, padding 10px 20px) and `.coordinate-item .delete-btn` (12px,
/// padding 5px 10px), both keeping the base `button` radius of 5px and the
/// `button:disabled` grey.
fn flat_button(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    fill: Color32,
    hover: Color32,
    font_size: f32,
    padding: Vec2,
) -> egui::Response {
    let button = egui::Button::new(RichText::new(label).size(font_size))
        .corner_radius(CornerRadius::same(5));
    ui.scope(|ui| {
        {
            let widgets = &mut ui.style_mut().visuals.widgets;
            tint(&mut widgets.inactive, fill);
            tint(&mut widgets.hovered, hover);
            tint(&mut widgets.active, fill);
            tint(&mut widgets.noninteractive, DISABLED);
        }
        ui.style_mut().spacing.button_padding = padding;
        ui.add_enabled(enabled, button)
    })
    .inner
}

/// One single-line text field — the face of the HTML number inputs
/// (`.coordinate-inputs input` / `.interval-edit`): white background, #ccc
/// border, 4px corners, per-call font size. `min="10"` is deliberately not
/// enforced here: the JS input lets you type anything and only the `change`
/// handler validates (`updateCoordInterval`), which is exactly where the
/// commit path validates in this port.
fn text_input(
    ui: &mut egui::Ui,
    buffer: &mut String,
    width: f32,
    font_size: f32,
) -> egui::Response {
    ui.scope(|ui| {
        let visuals = &mut ui.style_mut().visuals;
        visuals.extreme_bg_color = Color32::WHITE;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, INPUT_BORDER);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(4);
        ui.style_mut()
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(font_size));
        ui.add(
            TextEdit::singleline(buffer)
                .desired_width(width)
                .font(TextStyle::Body),
        )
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
    /// Captured move points. The Moving button is enabled exactly when this
    /// is non-empty (`updateMovingBtnState` parity, index.html:657 — egui
    /// re-evaluates it every frame, so no explicit re-render step is needed).
    coordinates: Vec<Coord>,
    /// The coordinate section's "Interval (ms)" field text (HTML #coordInterval
    /// default "5000"); parsed only when a captured point is added, with the
    /// `parseInt() || 5000` fallback inside `add_coordinate`.
    coord_interval_input: String,
    /// True while a click-capture request is in flight: the section's select
    /// button is disabled and shows the waiting text — `selectCoordBtn`
    /// parity, and the ONLY button a pending capture disables (the run
    /// buttons stay live: `disableAllButtons` never touches `selectCoordBtn`,
    /// and a live run never disables it either — controller ruling).
    capture_pending: bool,
    /// Generation of the latest capture request (see
    /// `Runner::current_capture_gen`): `Captured`/`CaptureCancelled` answers
    /// with any other gen belong to a superseded request and are dropped.
    capture_gen: u64,
    /// The row whose position the pending capture will replace; `None` means
    /// the pending capture appends a new point (`editingIndex` parity,
    /// index.html:653/724).
    editing_index: Option<usize>,
    /// One interval-edit field per coordinate row, index-aligned. Rebuilt
    /// from the canonical values on every list mutation, because the JS
    /// `renderCoordinates()` rebuilds the DOM (and thus every input's value)
    /// after each mutation — uncommitted edits elsewhere reset, here too.
    interval_buffers: Vec<String>,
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
            // to. A pending capture does NOT disable these buttons (see the
            // `capture_pending` field doc).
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

    /// Send a click-capture request and record its generation — the UI side
    /// of index.html:715-720 (Add point) and 689-697 (Change position),
    /// invoked after `editing_index` has been set for the change-position
    /// path. The runner supersedes any live poller before spawning the new
    /// one, so exactly one request is ever outstanding.
    fn begin_capture(&mut self) {
        self.runner.start_capture();
        self.capture_gen = self.runner.current_capture_gen();
        self.capture_pending = true;
    }

    /// Replace the coordinates list and resync the per-row interval buffers.
    /// Every mutation funnels through here, reproducing the JS
    /// `renderCoordinates()` DOM rebuild: input values go back to the
    /// canonical `coord.interval` on every change, uncommitted edits included
    /// (index.html:662-681).
    fn set_coordinates(&mut self, next: Vec<Coord>) {
        self.coordinates = next;
        self.interval_buffers = self
            .coordinates
            .iter()
            .map(|coord| coord.interval.to_string())
            .collect();
    }

    /// Commit one row's interval edit — `updateCoordInterval`
    /// (index.html:705-713) with the no-alert() adaptation from the
    /// controller ruling: an invalid value shows `t(intervalMin10)` in the
    /// STATUS LINE (the JS called alert()) and the field reverts to the
    /// stored value, which is exactly what the JS re-render in the invalid
    /// branch does to the input. Valid values go through `update_interval`,
    /// whose unchanged return for out-of-range indexes keeps a stale index
    /// harmless. The escape hint is left untouched either way — alert()
    /// doesn't touch the hint either.
    fn commit_interval(&mut self, index: usize, value: &str) {
        if !is_valid_interval(value) {
            self.status_key = Key::IntervalMin10;
            self.status_suffix.clear();
            if let Some(coord) = self.coordinates.get(index) {
                self.interval_buffers[index] = coord.interval.to_string();
            }
            return;
        }
        self.set_coordinates(update_interval(&self.coordinates, index, value));
    }

    /// The "Cursor Movement by Coordinates" section (index.html:341-360 +
    /// `renderCoordinates`/`updateCoordInterval`/`selectCoordBtn`,
    /// index.html:656-720): white rounded card with an h2, the interval row
    /// (label + number input + orange Add point button) and the scrollable
    /// list of points, each with a monospace position line, an interval edit
    /// field, an orange Change position button and a red Delete button.
    fn coords_section(&mut self, ui: &mut egui::Ui) {
        // .coordinate-section: margin-top 30px, padding 20px, white card,
        // 8px corners, soft shadow. In the renderer this div is a flex item
        // with width:auto, so the card hugs its content and centers — the
        // egui frame does the same inside the centered top-down layout.
        Frame::new()
            .outer_margin(Margin::symmetric(0, SECTION_MARGIN_TOP))
            .inner_margin(Margin::same(SECTION_PADDING))
            .corner_radius(CornerRadius::same(8))
            .fill(Color32::WHITE)
            .shadow(Shadow {
                offset: [0, 2],
                blur: 4,
                spread: 0,
                color: SECTION_SHADOW,
            })
            .show(ui, |ui| {
                // h2: 18px #333.
                ui.label(
                    RichText::new(t(self.lang, Key::CursorMovement))
                        .size(18.0)
                        .color(HEADING),
                );
                ui.add_space(H2_MARGIN);

                // .coordinate-inputs row (gap: 10px).
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t(self.lang, Key::IntervalMs))
                            .size(14.0)
                            .color(LABEL),
                    );
                    ui.add_space(10.0);
                    let _ = text_input(ui, &mut self.coord_interval_input, 100.0, 16.0);
                    ui.add_space(10.0);
                    // `selectCoordBtn` (index.html:715-720): idle it is the
                    // enabled "Add point by clicking" button; while a capture
                    // is in flight it alone is disabled and shows the waiting
                    // text — "Click on new position..." when the request will
                    // replace a row (index.html:694), "Click anywhere..."
                    // otherwise (index.html:718).
                    let (label, enabled) = if self.capture_pending {
                        let waiting = match self.editing_index {
                            Some(_) => Key::ClickNewPosition,
                            None => Key::ClickAnywhere,
                        };
                        (t(self.lang, waiting), false)
                    } else {
                        (t(self.lang, Key::AddPoint), true)
                    };
                    if flat_button(
                        ui,
                        label,
                        enabled,
                        ORANGE,
                        ORANGE_DARK,
                        14.0,
                        vec2(20.0, 10.0),
                    )
                    .clicked()
                    {
                        self.begin_capture();
                    }
                });
                ui.add_space(H2_MARGIN);

                // .coordinates-list: #ddd-bordered scroll box (max-height
                // 200px; shrink-wraps below that, like CSS max-height).
                Frame::new()
                    .inner_margin(Margin::same(10))
                    .corner_radius(CornerRadius::same(4))
                    .stroke(Stroke::new(1.0_f32, LIST_BORDER))
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .max_height(LIST_MAX_HEIGHT)
                            .show(ui, |ui| {
                                if self.coordinates.is_empty() {
                                    // .empty-list: centered grey placeholder.
                                    ui.with_layout(
                                        egui::Layout::top_down(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(t(self.lang, Key::NoCoordinates))
                                                    .size(14.0)
                                                    .color(EMPTY_LIST),
                                            );
                                        },
                                    );
                                    return;
                                }

                                // Immediate-mode borrow dance: the pass below
                                // reads the list and the row buffers, so the
                                // state changes the widgets request are
                                // collected and applied right after the loop.
                                let coords = self.coordinates.clone();
                                let mut buffers = std::mem::take(&mut self.interval_buffers);
                                let mut commit = None;
                                let mut delete = None;
                                let mut reposition = None;
                                for (index, coord) in coords.iter().enumerate() {
                                    // .coordinate-item { border-bottom } —
                                    // except on the last row.
                                    if index > 0 {
                                        ui.separator();
                                    }
                                    let Some(buffer) = buffers.get_mut(index) else {
                                        // Unreachable: `interval_buffers` stays
                                        // index-aligned with `coordinates` (see
                                        // `set_coordinates`).
                                        continue;
                                    };
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            // index.html:667 — monospace 14px
                                            // position line.
                                            ui.label(
                                                RichText::new(format!(
                                                    "({}, {}) - {} {}ms",
                                                    coord.x,
                                                    coord.y,
                                                    t(self.lang, Key::Interval),
                                                    coord.interval
                                                ))
                                                .monospace()
                                                .size(14.0),
                                            );
                                            // index.html:669-671 — the row's
                                            // interval edit field.
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(t(self.lang, Key::Interval))
                                                        .size(12.0)
                                                        .color(LABEL),
                                                );
                                                ui.add_space(5.0);
                                                let response = text_input(ui, buffer, 70.0, 12.0);
                                                // The JS input fires `change` on
                                                // blur/Enter; an egui single-line
                                                // field loses focus on Enter too.
                                                if response.lost_focus() {
                                                    commit = Some((index, buffer.clone()));
                                                }
                                            });
                                        });
                                        // index.html:674-677 — the two row
                                        // buttons, right-aligned like the flex
                                        // row's second column.
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if flat_button(
                                                    ui,
                                                    t(self.lang, Key::Delete),
                                                    true,
                                                    RED,
                                                    RED_DARK,
                                                    12.0,
                                                    vec2(10.0, 5.0),
                                                )
                                                .clicked()
                                                {
                                                    delete = Some(index);
                                                }
                                                ui.add_space(5.0);
                                                // Inline style pins the plain
                                                // orange (hover keeps it — see
                                                // ORANGE_DARK).
                                                if flat_button(
                                                    ui,
                                                    t(self.lang, Key::ChangePosition),
                                                    true,
                                                    ORANGE,
                                                    ORANGE,
                                                    12.0,
                                                    vec2(10.0, 5.0),
                                                )
                                                .clicked()
                                                {
                                                    reposition = Some(index);
                                                }
                                            },
                                        );
                                    });
                                    // .coordinate-item { padding: 8px }.
                                    ui.add_space(8.0);
                                }
                                self.interval_buffers = buffers;
                                if let Some((index, value)) = commit {
                                    self.commit_interval(index, &value);
                                }
                                if let Some(index) = delete {
                                    // index.html:682-688.
                                    self.set_coordinates(remove_coordinate(
                                        &self.coordinates,
                                        index,
                                    ));
                                }
                                if let Some(index) = reposition {
                                    // index.html:689-697: mark the row, then
                                    // request the capture (supersedes any live
                                    // request; its stale answer is dropped by
                                    // gen in `pump_events`).
                                    self.editing_index = Some(index);
                                    self.begin_capture();
                                }
                            });
                    });
            });
    }

    /// Drain the runner channel every frame. `HotkeyEsc` shares the same
    /// idempotent `stop()` path as the in-window ESC key (the Electron build
    /// also had two stop paths: the window keydown handler and the global
    /// shortcut). Capture answers (index.html:722-745) are wired here too —
    /// add/replace on `Captured`, a quiet reset on `CaptureCancelled`, and
    /// the status-line error on `CaptureError`.
    fn pump_events(&mut self) {
        loop {
            match self.event_rx.try_recv() {
                Ok(AppEvent::Complete) => self.finish(Key::Done, ""),
                Ok(AppEvent::Stopped) => self.finish(Key::Stopped, ""),
                Ok(AppEvent::Error(message)) => self.finish(Key::Error, &message),
                Ok(AppEvent::HotkeyEsc) => self.runner.stop(),
                Ok(AppEvent::Captured { gen, x, y }) => {
                    // Stale-answer filter: a superseded poller can still emit
                    // one answer before it notices its stop flag (see
                    // capture.rs) — main.js could not hit this because it
                    // killed the whole PowerShell process. Anything not from
                    // the latest request is dropped.
                    if gen == self.capture_gen {
                        let next = match self.editing_index {
                            // "Change position" (index.html:724-726): move the
                            // row, keep its interval.
                            Some(index) => replace_coordinate(&self.coordinates, index, x, y),
                            // "Add point" (index.html:727-732): append with the
                            // section interval field's value (the
                            // `parseInt() || 5000` fallback lives inside
                            // `add_coordinate`).
                            None => {
                                add_coordinate(&self.coordinates, x, y, &self.coord_interval_input)
                            }
                        };
                        self.set_coordinates(next);
                        self.editing_index = None;
                        self.capture_pending = false;
                    }
                }
                Ok(AppEvent::CaptureCancelled { gen }) => {
                    // Same gen filter as `Captured`. "Cancelled" parity
                    // (index.html:744 `error !== "Cancelled"`): a quiet reset
                    // — ESC leaving capture mode is the normal way out, no
                    // alert.
                    if gen == self.capture_gen {
                        self.editing_index = None;
                        self.capture_pending = false;
                    }
                }
                Ok(AppEvent::CaptureError(message)) => {
                    // alert(t("error") + error) parity (index.html:744),
                    // shown in the status line (no alert() in egui). Direct
                    // status fields, NOT `finish()`: the JS alert() leaves the
                    // escape hint untouched. No gen filter needed: the error
                    // is emitted synchronously at spawn time of the current
                    // request and can never be stale.
                    self.editing_index = None;
                    self.capture_pending = false;
                    self.status_key = Key::Error;
                    self.status_suffix = message;
                }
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
                // #coordInterval default (index.html:350).
                coord_interval_input: "5000".to_owned(),
                capture_pending: false,
                // No request has been made yet; answers carry gen >= 1, so 0
                // cannot match anything by accident.
                capture_gen: 0,
                editing_index: None,
                interval_buffers: Vec::new(),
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

                // .coordinate-section: the DOM order has it last (after the
                // keys section that Task 14 will slot in before it).
                self.coords_section(ui);
            });
        });

        // The runner reports through a plain mpsc channel which cannot wake
        // the egui event loop; while a run is live, poll at 10 Hz so final
        // events (Complete/Stopped/Error) repaint promptly. Same story for a
        // pending capture — and its answer usually arrives from a click
        // OUTSIDE the window, so egui input cannot wake the loop either.
        if self.runner.is_busy() || self.capture_pending {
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
