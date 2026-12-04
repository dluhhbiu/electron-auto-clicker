//! The eframe application shell: window, fonts, light theme, the five mode
//! buttons, the event pump, the close path, the keys-in-cycle grid with its
//! run lock and per-toggle persistence, and the coordinate section with its
//! click-capture flow.
//!
//! UI parity with the Electron renderer (`index.html`): language selector
//! top-right, then a whole-window-centered column — heading, three rows of
//! green start buttons, the status line, the escape hint, the "Keys in
//! cycle" card (max 720px) and the "Cursor Movement by Coordinates" card
//! (~490px) — with the same top-align-plus-scroll fallback the flex column
//! shows when the window is too small.

use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use crate::coords::{
    add_coordinate, is_valid_interval, remove_coordinate, replace_coordinate, to_payload,
    update_interval, Coord,
};
use crate::i18n::{t, Key, Language, ALL_LANGUAGES};
use crate::input::release_all_keys;
use crate::keys::{key_groups, key_name, ALL_KEYS};
use crate::log::log;
use crate::runner::{AppEvent, Mode, Runner};
use crate::settings::{self, Config};

use eframe::egui;
use egui::{
    style::WidgetVisuals, vec2, Color32, ComboBox, Context, CornerRadius, FontData,
    FontDefinitions, FontFamily, FontId, Frame, Grid, Margin, Pos2, Rect, RichText, ScrollArea,
    Shadow, Stroke, TextEdit, TextStyle, UiBuilder, Vec2, ViewportCommand,
};

// ── Palette (renderer CSS, index.html:7-271) ────────────────────────────────

/// Body background (`body { background: #f0f0f0 }`).
const BG: Color32 = Color32::from_rgb(0xf0, 0xf0, 0xf0);
/// Heading color (`h1 { color: #333 }`).
const HEADING: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
/// Status line color (`#status { color: #666 }`).
const STATUS: Color32 = Color32::from_rgb(0x66, 0x66, 0x66);
/// `#888` text: the escape hint (`.escape-hint`), also the keys hint
/// (`.keys-hint`), the group labels (`.keys-group-label`) and the label color
/// of an off key button (`button.key-btn.off`).
const HINT: Color32 = Color32::from_rgb(0x88, 0x88, 0x88);
/// Start buttons (`button { background: #4caf50 }`).
const GREEN: Color32 = Color32::from_rgb(0x4c, 0xaf, 0x50);
/// Start-button hover (`button:hover { background: #45a049 }`).
const GREEN_DARK: Color32 = Color32::from_rgb(0x45, 0xa0, 0x49);
/// Disabled button (`button:disabled { background: #ccc }`).
const DISABLED: Color32 = Color32::from_rgb(0xcc, 0xcc, 0xcc);
/// "Keys in cycle" Show/Hide button (`.keys-toggle-btn`, index.html:183-188).
const BLUE: Color32 = Color32::from_rgb(0x21, 0x96, 0xf3);
/// `.keys-toggle-btn:hover` (index.html:189-191).
const BLUE_DARK: Color32 = Color32::from_rgb(0x19, 0x76, 0xd2);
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
/// `button { padding: 15px 30px }` — the mode-button footprint, re-applied in
/// each row scope (egui 0.31 takes `button_padding` from `ui.spacing()` at
/// widget time, so the per-row value is the one that actually governs).
const MODE_BUTTON_PADDING: Vec2 = vec2(30.0_f32, 15.0_f32);
/// Seed height of the centered column, used for the very first frame only
/// (≈ heading + 3 rows + status + hint + both closed cards). The exact value
/// is measured at the end of every frame — see `last_content_height`.
const CONTENT_HEIGHT_SEED: f32 = 560.0;

/// `.coordinate-section h2 { margin-bottom: 15px }` — also the
/// `.coordinate-inputs { margin-bottom: 15px }` below it.
const H2_MARGIN: f32 = 15.0;
/// `.coordinate-section { padding: 20px }` (frame inner margin).
const SECTION_PADDING: i8 = 20;
/// `.coordinate-section { margin-top: 30px }` — spacing above the coords
/// card in the centered column.
const SECTION_MARGIN_TOP: f32 = 30.0;
/// The coords card hugs the window content in the renderer (flex item with
/// `width:auto`, ~470px at the default strings); a fixed strip of this width
/// reproduces the compact centered card (the list and inputs fill it).
const COORDS_SECTION_WIDTH: f32 = 490.0;
/// `.coordinates-list { max-height: 200px }` — the scroll box cap.
const LIST_MAX_HEIGHT: f32 = 200.0;

/// `.keys-section { max-width: 720px; width: 100% }` — the card fills the
/// window up to 720px (the flex column's flex items are width:auto, but this
/// one carries the width).
const KEYS_SECTION_MAX_WIDTH: f32 = 720.0;
/// `.keys-section { margin-top: 20px }` — later rule, overrides
/// `.coordinate-section`'s 30px (the card carries BOTH classes,
/// index.html:301).
const KEYS_SECTION_MARGIN_TOP: f32 = 20.0;
/// `.keys-hint { margin-top: 5px }`.
const KEYS_HINT_MARGIN: f32 = 5.0;
/// `.keys-all-off { margin-top: 10px }`.
const KEYS_ALL_OFF_MARGIN: f32 = 10.0;
/// `.keys-grid-container { margin-top: 15px }`.
const KEYS_GRID_CONTAINER_MARGIN: f32 = 15.0;
/// `.keys-grid-container { max-height: 260px }` — the scroll cap.
const KEYS_GRID_MAX_HEIGHT: f32 = 260.0;
/// `.keys-grid { gap: 4px }` — column and row gap.
const KEY_GRID_GAP: f32 = 4.0;
/// `.keys-grid { grid-template-columns: repeat(auto-fill, minmax(44px, 1fr)) }`
/// — the 44px column minimum.
const KEY_BTN_MIN: f32 = 44.0;
/// `.keys-group { margin-bottom: 10px }` — `last-child` drops it, so this is
/// only the between-groups spacing.
const KEY_GROUP_MARGIN: f32 = 10.0;
/// `button.key-btn:disabled { opacity: 0.55 }` — the locked-grid dim factor
/// ("keep the on/off colors, just dim", index.html:232-238).
const KEY_LOCKED_ALPHA: f32 = 0.55;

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

/// Upper bound for waiting out a just-stopped run's workers on app close
/// before releasing the keys. Workers bail within one cycle of the shared
/// stop flag — hybrid ≤50 ms (the four plain `Sleep`s of one `smash`),
/// mouse-only ≈ instantly (tight loop), mover ≤20 ms (one `slice_sleep`
/// slice) — and the joiner clears `busy` ~5 ms after both are gone, so
/// 150 ms is ~3× the worst case. See `on_exit` for why the wait exists.
const EXIT_RELEASE_WAIT_MS: u64 = 150;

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
        // Legacy scrollbars: a solid thin 6px gutter (HTML `overflow-y: auto`
        // reserves its width) — a constant content width means toggling keys
        // or a bar appearing can never reflow the grid mid-scroll.
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        // `button { padding: 15px 30px }` (egui padding is (x, y)). The mode
        // rows re-apply [`MODE_BUTTON_PADDING`] in their own scope; the
        // language selector overrides it with the select's 5px 10px.
        style.spacing.button_padding = MODE_BUTTON_PADDING;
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

/// CSS `opacity` fade (the locked key grid, `button.key-btn:disabled
/// { opacity: 0.55 }`): egui stores premultiplied RGBA, so scaling every
/// channel by `alpha` is exactly the alpha blend over the panel behind it.
fn faded(color: Color32, alpha: f32) -> Color32 {
    let scale = |channel: u8| (channel as f32 * alpha).round() as u8;
    Color32::from_rgba_premultiplied(
        scale(color.r()),
        scale(color.g()),
        scale(color.b()),
        scale(color.a()),
    )
}

// ── Centering helpers (body { display:flex; align-items:center } parity) ────

/// Horizontal strip width for a centered card: `width` capped by the window
/// (16px side margins in the overflow case), never below a usable minimum.
fn centered_card_width(width: f32, region_width: f32) -> f32 {
    width.min(region_width - 16.0).max(80.0)
}

/// The `.coordinate-section` / `.keys-section` card: a white rounded box with
/// a soft shadow (`padding: 20px; border-radius: 8px; box-shadow: 0 2px 4px
/// rgba(0,0,0,.1)`), horizontally centered at exactly `width` CSS pixels
/// (`.keys-section { width:100%; max-width:720px }`, the coords section
/// hugging its ~470px content — [`COORDS_SECTION_WIDTH`] approximates the
/// rendered width).
///
/// Implementation note: the card is drawn into a strip that is centered by
/// hand — `Pos2` at `(region_width - card_width) / 2` — because egui 0.31
/// places child UIs at the cursor without honoring the parent's
/// `cross_align` (`Ui::with_layout` → `new_child` never re-centers; only
/// widgets and `allocate_ui` get `justify_and_align`). `Ui::scope_builder`
/// then advances the column's cursor by the strip's ACTUAL used height, which
/// keeps stacked cards flowing like block elements (allocating the full strip
/// height up front would push every later card below the fold).
///
/// Inside the card the layout is plain left-aligned top-down, like the HTML
/// block flow — NOT the centered column the card lives in (the parent's
/// `cross_align: Center` would otherwise center every label inside the card).
fn centered_card<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let region = ui.available_rect_before_wrap();
    let card_width = centered_card_width(width, region.width());
    let strip = Rect::from_min_size(
        Pos2::new(
            region.left() + (region.width() - card_width) / 2.0,
            region.top(),
        ),
        Vec2::new(card_width, ui.available_height()),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(strip)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
        |card_ui| {
            Frame::new()
                .fill(Color32::WHITE)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(SECTION_PADDING))
                .shadow(Shadow {
                    offset: [0, 2],
                    blur: 4,
                    spread: 0,
                    color: SECTION_SHADOW,
                })
                .show(card_ui, |ui| {
                    // `.coordinate-section` is width-constrained even when its
                    // content (a closed grid, the "No coordinates" placeholder)
                    // hugs: force the card to the strip's full width.
                    ui.set_min_width(ui.available_width());
                    add(ui)
                })
                .inner
        },
    )
    .inner
}

/// Width estimate of one [`green_button`] label: the same galley the widget
/// builds (18px proportional, no wrap) plus the CSS padding. Used only to
/// seed a row's width on the very first frame — the exact rendered width is
/// measured at the end of that frame (see [`ClickerApp::centered_mode_row`]).
fn green_button_width(ui: &egui::Ui, label: &str) -> f32 {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(18.0), Color32::WHITE);
    galley.size().x + 2.0 * MODE_BUTTON_PADDING.x
}

/// One key toggle in the grid (`button.key-btn` / `.off` / `:disabled`,
/// index.html:216-247): on is solid green with a white 12px label (hover
/// darker green), off is grey with a struck-through #888 label (hover stays
/// grey), locked is the same on/off colors dimmed to 55% opacity — the CSS
/// comment is explicit about keeping the colors. `width` is the resolved
/// `minmax(44px, 1fr)` column width (see [`ClickerApp::keys_section`]).
fn key_button(
    ui: &mut egui::Ui,
    label: &str,
    on: bool,
    enabled: bool,
    width: f32,
) -> egui::Response {
    let (fill, hover, text) = match (on, enabled) {
        // button.key-btn / :hover.
        (true, true) => (GREEN, GREEN_DARK, Color32::WHITE),
        // button.key-btn:disabled — green at 55% (hover keeps it).
        (true, false) => {
            let green = faded(GREEN, KEY_LOCKED_ALPHA);
            let white = faded(Color32::WHITE, KEY_LOCKED_ALPHA);
            (green, green, white)
        }
        // button.key-btn.off / .off:hover — grey stays grey on hover.
        (false, true) => (DISABLED, DISABLED, HINT),
        // button.key-btn.off:disabled — grey at 55% (hover keeps it).
        (false, false) => {
            let grey = faded(DISABLED, KEY_LOCKED_ALPHA);
            let label = faded(HINT, KEY_LOCKED_ALPHA);
            (grey, grey, label)
        }
    };
    let mut text = RichText::new(label).size(12.0).color(text);
    if !on {
        // button.key-btn.off { text-decoration: line-through }.
        text = text.strikethrough();
    }
    let button = egui::Button::new(text)
        .corner_radius(CornerRadius::same(5)) // base button radius
        .min_size(vec2(width, 0.0));
    ui.scope(|ui| {
        let widgets = &mut ui.style_mut().visuals.widgets;
        tint(&mut widgets.inactive, fill);
        tint(&mut widgets.hovered, hover);
        tint(&mut widgets.active, fill);
        // add_enabled(false) hands the widget the noninteractive visuals —
        // that is `button.key-btn:disabled` (see green_button).
        tint(&mut widgets.noninteractive, fill);
        ui.style_mut().spacing.button_padding = vec2(2.0_f32, 6.0_f32); // padding: 6px 2px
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
    /// VK codes excluded from the hybrid cycle (persisted; the keys grid
    /// toggles it, and every toggle is saved — `saveExcludedKeys` parity).
    excluded: Vec<u8>,
    /// The keys grid container's user-driven visibility (`#keysGridContainer`
    /// starts `hidden`, index.html:313; the Show/Hide button toggles it).
    /// Effective visibility derives per frame as `!is_busy() && self` —
    /// `setKeysLocked(true)` hides the container UNCONDITIONALLY
    /// (index.html:858-860), and since the toggle button is disabled while
    /// locked, this field still holds the pre-run value at unlock — which is
    /// exactly the JS restore (`hidden = !keysGridWasOpen`, index.html:862),
    /// so no shadow copy of the expansion state is needed.
    keys_grid_open: bool,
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
    /// Measured height of the centered content column, from the previous
    /// frame. `body { justify-content: center }` needs half the leftover
    /// height reserved above the column, but egui cannot measure a block
    /// before drawing it, so this converges over two frames (visually
    /// instant; the seed is [`CONTENT_HEIGHT_SEED`]). Heights ≥ the available
    /// height mean overflow: the column top-aligns with a 24px head start
    /// inside the frame's ScrollArea, like a scrollable flex column.
    last_content_height: f32,
    /// Measured widths of the three mode-button rows, from the previous
    /// frame. The rows are centered by allocating a strip of exactly their
    /// rendered width; like [`Self::last_content_height`] the value is
    /// measured one frame ahead (0.0 = use the galley-based estimate, exact
    /// from frame 2, self-correcting after a language switch).
    mode_row_widths: [f32; 3],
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

    /// One mode-button row as a horizontally centered group — the `.buttons`
    /// flex row (`gap: 10px`) centered by `body { align-items: center }`.
    ///
    /// egui 0.31 has no working main-axis centering for a horizontal layout:
    /// `Layout::with_main_align(Align::Center)` is a no-op there —
    /// `Layout::next_frame_ignore_wrap` hardcodes `Align::LEFT` for left-to-right
    /// rows (egui/src/layout.rs:621) and `Ui::with_layout`/`Ui::horizontal`
    /// children never get cross-aligned by their parent either (the original bug
    /// that pinned the rows to the left edge). So the row is placed the way
    /// [`centered_card`] is: `allocate_ui_with_layout` on a strip of exactly the
    /// row's rendered width, which the surrounding `cross_align: Center` column
    /// centers horizontally.
    ///
    /// `row` indexes `mode_row_widths`: frame 1 centers within a galley-based
    /// estimate, every later frame uses the measured width of the row drawn one
    /// frame earlier (exact, and self-correcting after a language switch).
    fn centered_mode_row(&mut self, ui: &mut egui::Ui, row: usize, buttons: &[(Mode, Key)]) {
        let cached = self.mode_row_widths[row];
        let width = if cached > 0.0 {
            cached
        } else {
            buttons
                .iter()
                .map(|(_, key)| green_button_width(ui, t(self.lang, *key)))
                .sum::<f32>()
                + BUTTON_GAP * (buttons.len() - 1) as f32
        };
        // The strip height is irrelevant (buttons define it); content may
        // overflow it slightly on the estimate frame without harm.
        let response = ui.allocate_ui_with_layout(
            vec2(width, 0.0),
            egui::Layout::left_to_right(egui::Align::TOP),
            |ui| {
                // technique parity: `button { padding: 15px 30px; font-size: 18px }`.
                ui.style_mut().spacing.button_padding = MODE_BUTTON_PADDING;
                if let Some(style) = ui.style_mut().text_styles.get_mut(&TextStyle::Button) {
                    style.size = 18.0;
                }
                for (index, (mode, key)) in buttons.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(BUTTON_GAP);
                    }
                    self.mode_button(ui, *mode, *key);
                }
            },
        );
        self.mode_row_widths[row] = response.response.rect.width();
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
        // .coordinate-section: the compact white card (~470px in the
        // renderer), horizontally centered — the margin-top 30px spacing is
        // applied by the caller, in DOM order.
        centered_card(ui, COORDS_SECTION_WIDTH, |ui| {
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
                        .id_salt("coords_list_scroll")
                        .max_height(LIST_MAX_HEIGHT)
                        .show(ui, |ui| {
                            if self.coordinates.is_empty() {
                                // .empty-list: centered grey placeholder.
                                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(t(self.lang, Key::NoCoordinates))
                                            .size(14.0)
                                            .color(EMPTY_LIST),
                                    );
                                });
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
                                self.set_coordinates(remove_coordinate(&self.coordinates, index));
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

    /// The "Keys in cycle" section (index.html:301-339 — the card carries
    /// BOTH the `coordinate-section` and `keys-section` classes, so it is the
    /// same white rounded card with `margin-top: 20px`, `width: 100%`,
    /// `max-width: 720px`) plus the `setKeysLocked`/`renderKeysGrid` logic
    /// (index.html:789-868): a Show/Hide toggle, the on/total counter, the
    /// all-off warning and six groups of click-to-toggle key buttons, each
    /// toggle persisted immediately. While a run is live the whole grid is
    /// locked (buttons disabled) and the container hides, restoring its
    /// pre-run visibility afterwards.
    fn keys_section(&mut self, ui: &mut egui::Ui) {
        // setKeysLocked parity is derived per frame: `locked` IS is_busy()
        // (the runner slot — a pending capture does not lock the grid, exactly
        // like the JS, whose setKeysLocked is only driven by the start
        // buttons). setKeysLocked(true) hides the container UNCONDITIONALLY
        // (index.html:858-860); at unlock `keys_grid_open` is restored as-is —
        // exact JS semantics, because the Show/Hide button is disabled while
        // locked and cannot have changed during the run (no keysGridWasOpen
        // capture needed). The toggle label follows the same effective
        // visibility (updateKeysToggleText, index.html:835-837).
        let locked = self.runner.is_busy();
        let visible = !locked && self.keys_grid_open;
        let lang = self.lang;
        let all_count = ALL_KEYS.len();
        // updateKeysCount: the number of keys the hybrid mode WILL press,
        // "on/86". The all-off warning shows when nothing is left.
        let on_count = all_count - self.excluded.len();
        let all_off = self.excluded.len() == all_count;
        // The drawing pass reads state only; toggles are collected and
        // applied after (immediate-mode borrow dance, same as coords_section).
        let excluded = self.excluded.clone();
        let groups = key_groups();
        let group_count = groups.len();

        let mut toggle_clicked = false;
        let mut toggled = None;

        // .keys-section: the white rounded card, horizontally centered and
        // exactly min(720px, window) wide (see [`centered_card`]). The
        // `.keys-section { margin-top: 20px }` spacing is applied by the
        // caller, in DOM order.
        centered_card(ui, KEYS_SECTION_MAX_WIDTH, |ui| {
            // .keys-header: flex row, gap 10px, 18px #333.
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t(lang, Key::KeysInCycle))
                        .size(18.0)
                        .color(HEADING),
                );
                ui.add_space(BUTTON_GAP);
                // #keysCount — bold (`.keys-count`).
                ui.label(
                    RichText::new(format!("{on_count}/{all_count}"))
                        .size(18.0)
                        .strong(),
                );
                // #keysToggle: margin-left:auto pins it right; disabled
                // while locked (keysToggle.disabled = locked,
                // index.html:857).
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if visible {
                        t(lang, Key::KeysHide)
                    } else {
                        t(lang, Key::KeysShow)
                    };
                    toggle_clicked =
                        flat_button(ui, label, !locked, BLUE, BLUE_DARK, 14.0, vec2(15.0, 5.0))
                            .clicked();
                });
            });
            // .keys-hint { margin-top: 5px }.
            ui.add_space(KEYS_HINT_MARGIN);
            ui.label(RichText::new(t(lang, Key::KeysHint)).size(12.0).color(HINT));
            if all_off {
                // #keysAllOff: display:block only when every key is
                // excluded (updateKeysCount, index.html:793-794).
                ui.add_space(KEYS_ALL_OFF_MARGIN);
                ui.label(
                    RichText::new(t(lang, Key::KeysAllOff))
                        .size(13.0)
                        .color(RED_DARK),
                );
            }
            if visible {
                // .keys-grid-container { margin-top: 15px } — counted from
                // the warning when shown, from the hint otherwise (the JS
                // div is display:none, not removed, so the margin collapses
                // with it).
                ui.add_space(KEYS_GRID_CONTAINER_MARGIN);
                // #keysGridContainer: #ddd border, 4px corners, 10px
                // padding, scrollable past 260px (max-height +
                // overflow-y).
                Frame::new()
                    .inner_margin(Margin::same(10))
                    .corner_radius(CornerRadius::same(4))
                    .stroke(Stroke::new(1.0_f32, LIST_BORDER))
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .id_salt("keys_grid_scroll")
                            // The bar never pops in/out on toggle (it would
                            // re-wrap the grid — the "scroll jumped" bug):
                            // solid style reserves its gutter, visibility is
                            // pinned to AlwaysVisible.
                            .scroll_bar_visibility(
                                egui::containers::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            )
                            .max_height(KEYS_GRID_MAX_HEIGHT)
                            .show(ui, |ui| {
                                for (index, (label, codes)) in groups.into_iter().enumerate() {
                                    // .keys-group-label: 12px #888.
                                    ui.label(
                                        RichText::new(t(lang, group_key(label)))
                                            .size(12.0)
                                            .color(HINT),
                                    );
                                    // .keys-grid: repeat(auto-fill,
                                    // minmax(44px, 1fr)) — pack as many
                                    // 44px columns as fit, then stretch
                                    // them so the row fills exactly
                                    // (the 1fr part).
                                    let available = ui.available_width();
                                    let columns = ((available + KEY_GRID_GAP)
                                        / (KEY_BTN_MIN + KEY_GRID_GAP))
                                        .floor()
                                        .max(1.0)
                                        as usize;
                                    let column_width = ((available
                                        - (columns as f32 - 1.0) * KEY_GRID_GAP)
                                        / columns as f32)
                                        .max(KEY_BTN_MIN);
                                    Grid::new(label).spacing([KEY_GRID_GAP, KEY_GRID_GAP]).show(
                                        ui,
                                        |ui| {
                                            for (position, code) in codes.iter().enumerate() {
                                                if position > 0 && position % columns == 0 {
                                                    ui.end_row();
                                                }
                                                let on = !excluded.contains(code);
                                                // The Numpad group shows
                                                // short labels ("0", "*")
                                                // — the header already
                                                // says Numpad
                                                // (index.html:806-811).
                                                let text = if label == "kgNumpad" {
                                                    short_numpad_label(code)
                                                } else {
                                                    key_name(*code)
                                                };
                                                if key_button(ui, text, on, !locked, column_width)
                                                    .clicked()
                                                {
                                                    toggled = Some(*code);
                                                }
                                            }
                                        },
                                    );
                                    // .keys-group { margin-bottom: 10px },
                                    // last-child drops it.
                                    if index + 1 < group_count {
                                        ui.add_space(KEY_GROUP_MARGIN);
                                    }
                                }
                            });
                    });
            }
        });

        // keysToggle click (index.html:839-842): toggle the container. Cannot
        // fire while locked — the button is disabled.
        if toggle_clicked {
            self.keys_grid_open = !self.keys_grid_open;
        }
        // toggleExcludedKey (index.html:824-833): flip the code, persist on
        // EVERY change (saveExcludedKeys parity). The grid re-renders on the
        // next frame by itself.
        if let Some(code) = toggled {
            match self.excluded.iter().position(|excluded| *excluded == code) {
                Some(position) => {
                    self.excluded.remove(position);
                }
                None => self.excluded.push(code),
            }
            // Best-effort write, like the language selector: a failed disk
            // write must not take the UI down.
            let _ = settings::save(&Config {
                excluded_keys: self.excluded.clone(),
                language: self.lang,
            });
        }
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

/// The i18n key for a `key_groups()` label — the `data-i18n` attribute on
/// each `.keys-group-label` (index.html:315-335). The label set is fixed by
/// `key_groups()` (its union is asserted by the keys test suite), so the
/// catch-all is unreachable.
fn group_key(label: &str) -> Key {
    match label {
        "kgLetters" => Key::KgLetters,
        "kgDigits" => Key::KgDigits,
        "kgNumpad" => Key::KgNumpad,
        "kgNavigation" => Key::KgNavigation,
        "kgOther" => Key::KgOther,
        "kgF13" => Key::KgF13,
        _ => unreachable!("unknown key_groups() label: {label}"),
    }
}

/// The Numpad group's short label: strip the leading "Numpad" or "Num" from
/// `key_name(code)` — the `replace(/^(Numpad|Num)/, "")` of renderKeysGrid
/// (index.html:806-811). "Numpad" is tried first: "Numpad0" must lose the
/// whole prefix, not become "pad0"; "Num*" then strips down to "*".
fn short_numpad_label(code: &u8) -> &'static str {
    let name = key_name(*code);
    name.strip_prefix("Numpad")
        .or_else(|| name.strip_prefix("Num"))
        .unwrap_or(name)
}

// ── Entry point ─────────────────────────────────────────────────────────────

/// Decode the committed app icon for the runtime window icon (title bar and
/// taskbar). The exe-level icon comes from winresource in build.rs, but eframe
/// keeps showing its default "E" logo in the window unless an icon is supplied
/// here — parity with `BrowserWindow { icon }` (main.js:30-38). `None` falls
/// back to the built-in logo instead of crashing on a corrupt asset.
fn load_icon() -> Option<egui::IconData> {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).ok()
}

/// Load settings, create the window and hand over to the eframe event loop.
pub fn run() -> eframe::Result<()> {
    let (event_tx, event_rx) = channel();
    let runner = Runner::new(event_tx);
    let config = settings::load();
    log("App started");

    let mut viewport = egui::ViewportBuilder::default()
        // Startup title in the restored language; later switches go
        // through ViewportCommand::Title in the language selector.
        .with_title(t(config.language, Key::Title))
        .with_maximized(true);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        // App id (persistence folder naming); the visible title comes from
        // the viewport builder. The exe/taskbar icon is embedded by build.rs
        // (winresource); the runtime window icon comes from load_icon().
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
                // #keysGridContainer starts hidden (index.html:313).
                keys_grid_open: false,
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
                last_content_height: CONTENT_HEIGHT_SEED,
                // Frame 1 centers each row on the galley estimate; the
                // measured widths take over from frame 2.
                mode_row_widths: [0.0; 3],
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
            // .lang-selector (`position:absolute; top:10px; right:15px`): a
            // right-aligned row pinned ABOVE the scroll area, so like the
            // absolute div it never scrolls away and never takes part in the
            // column's vertical centering. The white frame with a 1px #ccc
            // border and 4px corners is the `.lang-selector select` look
            // (padding: 5px 10px; font-size: 14px; background: #fff).
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                ui.style_mut().spacing.button_padding = vec2(10.0_f32, 5.0_f32);
                Frame::new()
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.0_f32, INPUT_BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        self.language_selector(ui);
                    });
            });

            // body { height:100vh; display:flex; flex-direction:column;
            // align-items:center; justify-content:center }: reserve half the
            // leftover height above the column. egui cannot measure a block
            // before drawing it, so the reserve comes from the PREVIOUS
            // frame's measured height (converges after one frame). Once the
            // column no longer fits, the flex column top-aligns with ~24px
            // of headroom and the ScrollArea below provides the overflow
            // scrolling (the body's implicit overflow behavior).
            let available = ui.available_height();
            let top_pad = if self.last_content_height >= available {
                24.0_f32
            } else {
                (available - self.last_content_height) / 2.0
            };
            ScrollArea::vertical()
                .id_salt("page_scroll")
                .show(ui, |ui| {
                    ui.add_space(top_pad);

                    let column =
                        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                            // h1: 24px #333.
                            ui.label(
                                RichText::new(t(self.lang, Key::Title))
                                    .heading()
                                    .size(24.0)
                                    .color(HEADING),
                            );
                            ui.add_space(HEADING_MARGIN);

                            // Row 1 — clicks; row 2 — click+keys; row 3 — mover.
                            // Each row is one centered group (see
                            // [`ClickerApp::centered_mode_row`]).
                            self.centered_mode_row(
                                ui,
                                0,
                                &[
                                    (Mode::Clicks, Key::Clicks10sec),
                                    (Mode::ClicksInfinite, Key::ClicksEsc),
                                ],
                            );
                            ui.add_space(ROW_MARGIN);
                            self.centered_mode_row(
                                ui,
                                1,
                                &[
                                    (Mode::Hybrid, Key::ClickKeys10sec),
                                    (Mode::HybridInfinite, Key::ClickKeysEsc),
                                ],
                            );
                            ui.add_space(ROW_MARGIN);
                            self.centered_mode_row(ui, 2, &[(Mode::Moving, Key::StartMovingMouse)]);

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

                            // .keys-section { margin-top: 20px } — the DOM order has
                            // the keys card BEFORE the coordinate card (index.html:301
                            // vs 341): "Keys in cycle" first, coordinates second.
                            ui.add_space(KEYS_SECTION_MARGIN_TOP);
                            self.keys_section(ui);
                            // .coordinate-section { margin-top: 30px }
                            // (index.html:341).
                            ui.add_space(SECTION_MARGIN_TOP);
                            self.coords_section(ui);
                        });

                    // Feed the next frame's `justify-content:center` reserve with
                    // the height this column actually used (two-frame trick, see
                    // `last_content_height`).
                    self.last_content_height = column.response.rect.height();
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
    //
    // Ordering matters inside the stop→release pair. The hybrid smash does
    // NOT poll the stop flag mid-cycle (the 15/10/15/10 plain sleeps are the
    // Bongo Cat timing contract), so a worker stopped mid-`smash` can still
    // fire ONE more press batch up to ~40 ms after stop() — releasing the
    // keys immediately would leave that batch pressed forever, because the
    // process exits before the worker's release batches run. The old app got
    // this ordering for free: its close handler ran `taskkill` on the clicker
    // process BEFORE the release script (main.js:46-57). So: stop(), then
    // wait (bounded) for the runners to actually finish, and only then
    // release. A double release is harmless — every event is a plain KEYUP.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.runner.stop();
        let deadline = Instant::now() + Duration::from_millis(EXIT_RELEASE_WAIT_MS);
        while self.runner.is_busy() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        release_all_keys();
    }
}
