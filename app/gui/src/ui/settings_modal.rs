//! The Settings modal (Story 5.13, UX-DR58; `DESIGN.md` › Settings modal,
//! spine-only, no mock): a `modal-dialog` with the title and flourish of
//! `ui::modal`, a × close button, three rows (Countdown, Preview volume,
//! and Story 6.3's "Ready to play?" with its reset of "Don't ask again") and
//! the Advanced `collapsible-header` with the five `[timing]` fields of the
//! mapping profile in use, Reset to defaults and Open profile file.
//!
//! It draws and reports; the app saves (the settings file, the profile
//! writer on its thread). Every stepper end that would give a value the
//! core refuses is disabled (`ocb_core::profile::with_timing`, D5), so the
//! UI never asks for an invalid profile. One modal at a time: the app keeps
//! `ui::modal::Modals` waiting while this one is open (D3). Esc closes it
//! (after the app read Esc for STOP at frame start) with the same arming
//! rule as `ui::modal`; a click on the scrim does not close it (as
//! `ui::modal`).

use egui::{Align, Align2, Context, Id, Modal, Rect, Ui, pos2, vec2};
use ocb_core::profile::{self, Timing, TimingField};

use super::keyboard;
use super::modal;
use super::paint;
use super::symbols::Symbol;
use super::theme::{
    self,
    components::{
        collapsible_header as ch, fit_warning as fw, modal_dialog as md, settings_field as sf,
        settings_modal as sm,
    },
};
use super::widgets::{self, IconButton, TextButtonLook};

/// The modal's title (and its AccessKit name).
pub const TITLE: &str = "Settings";
/// The × button's name.
pub const CLOSE: &str = "Close";
pub const COUNTDOWN: &str = "Countdown";
pub const COUNTDOWN_EXPLANATION: &str = "Before a song starts on the Switch.";
pub const VOLUME: &str = "Preview volume";
pub const VOLUME_EXPLANATION: &str = "The Listen preview on this PC.";
/// The readiness confirm's row (Story 6.3 D7).
pub const READY_ROW: &str = "Ready to play?";
/// Its explanation while the confirm is asked.
pub const READY_ASKED: &str = "Asked before every Play.";
/// Its explanation while "Don't ask again" is ticked.
pub const READY_SKIPPED: &str = "Skipped: \u{201c}Don\u{2019}t ask again\u{201d} is ticked.";
/// The `button-small` that clears "Don't ask again".
pub const RESET_CONFIRM: &str = "Reset \u{201c}Don\u{2019}t ask again\u{201d}";
/// The collapsible header's name (drawn uppercase).
pub const ADVANCED: &str = "Advanced";
pub const RESET: &str = "Reset to defaults";
pub const OPEN_PROFILE: &str = "Open profile file";
/// The inline message when the user copy's `[timing]` lines are written in
/// a way the line editor does not change (quoted keys, a dotted or inline
/// table; review 2026-11-30): the fields and Reset are disabled.
pub const NOT_EDITABLE: &str = "This profile's timing can't be edited here. Use Open profile file.";
/// The preview volume's step, in percent.
pub const VOLUME_STEP: u8 = 10;

/// The label of a timing field.
#[must_use]
pub fn field_label(field: TimingField) -> &'static str {
    match field {
        TimingField::MinPressFrames => "Min press",
        TimingField::MinGapSameButtonFrames => "Min gap, same button",
        TimingField::ModifierLeadFrames => "Modifier lead",
        TimingField::MaxSustainMs => "Max sustain",
        TimingField::StartLeadMs => "Start lead",
    }
}

/// The stepper names of a timing field (words only): "Decrease min press"
/// and "Increase min press".
#[must_use]
pub fn field_step_names(field: TimingField) -> (String, String) {
    let words = field_label(field).replace(',', "").to_lowercase();
    (format!("Decrease {words}"), format!("Increase {words}"))
}

/// `frames` at `frame_rate` in ms, one decimal ("50.0").
#[must_use]
pub fn frames_ms(frames: u32, frame_rate: u32) -> String {
    let ms = f64::from(frames) * 1000.0 / f64::from(frame_rate.max(1));
    format!("{ms:.1}")
}

/// The one-line explanation of a timing field at `value`.
#[must_use]
pub fn field_explanation(field: TimingField, value: u32, frame_rate: u32) -> String {
    let ms = frames_ms(value, frame_rate);
    match field {
        TimingField::MinPressFrames => format!("Shortest press the game hears ({ms} ms)."),
        TimingField::MinGapSameButtonFrames => {
            format!("Release before pressing the same button again ({ms} ms).")
        }
        TimingField::ModifierLeadFrames => {
            format!("D-pad or stick set this early before the note ({ms} ms).")
        }
        TimingField::MaxSustainMs => "Longer notes are pressed again.".to_owned(),
        TimingField::StartLeadMs => "Wait before the first note after START.".to_owned(),
    }
}

/// A timing value with its unit: "3 frames" ("1 frame"), "6000 ms".
#[must_use]
pub fn field_value(field: TimingField, value: u32) -> String {
    if !field.in_frames() {
        format!("{value} ms")
    } else if value == 1 {
        "1 frame".to_owned()
    } else {
        format!("{value} frames")
    }
}

/// The mapping profile as the Advanced section shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileView {
    /// The values shown (the bundled ones when the user copy was refused).
    pub timing: Timing,
    pub frame_rate: u32,
    /// The bundled default's values (Reset to defaults).
    pub bundled: Timing,
    /// A user copy is in use.
    pub user_copy: bool,
    /// The refusal message (`Resolved::refusal_message`): the fields are
    /// disabled and the message shown.
    pub refused: Option<&'static str>,
    /// An inline error from the last write (e.g. the file is not in use).
    pub error: Option<String>,
    /// The profile was re-read since the modal opened (D2b): until then the
    /// fields, Reset and Open are disabled.
    pub ready: bool,
    /// Per field, whether one step down and one step up give a profile the
    /// core accepts (D5).
    allowed: [[bool; 2]; 5],
    /// The line editor can change each of the five values in this text
    /// (`with_timing` to the same value works; review 2026-11-30).
    line_editable: bool,
    /// Reset to defaults would give a profile the core accepts.
    resettable: bool,
}

impl ProfileView {
    /// The view of the profile parsed from `text` (`timing`, `frame_rate`):
    /// each stepper end checked with `profile::with_timing` once here.
    #[must_use]
    pub fn new(
        text: &str,
        timing: Timing,
        frame_rate: u32,
        bundled: Timing,
        user_copy: bool,
        refused: Option<&'static str>,
    ) -> Self {
        let mut allowed = [[false; 2]; 5];
        for (slot, field) in allowed.iter_mut().zip(TimingField::ALL) {
            let current = field.get(&timing);
            for (end, up) in slot.iter_mut().zip([false, true]) {
                *end = field
                    .next(current, up)
                    .is_some_and(|v| profile::with_timing(text, field, v).is_ok());
            }
        }
        let line_editable = TimingField::ALL
            .iter()
            .all(|f| profile::with_timing(text, *f, f.get(&timing)).is_ok());
        let resettable = timing == bundled || profile::reset_timing(text, &bundled).is_ok();
        Self {
            timing,
            frame_rate,
            bundled,
            user_copy,
            refused,
            error: None,
            ready: true,
            allowed,
            line_editable,
            resettable,
        }
    }

    /// The message when the user copy cannot be edited here (the fields
    /// and Reset are then disabled): [`NOT_EDITABLE`].
    #[must_use]
    pub fn not_editable(&self) -> Option<&'static str> {
        (self.user_copy && self.refused.is_none() && !self.line_editable).then_some(NOT_EDITABLE)
    }

    /// Whether one step of `field` (`up` or down) is valid.
    #[must_use]
    pub fn allowed(&self, field: TimingField, up: bool) -> bool {
        TimingField::ALL
            .iter()
            .position(|f| *f == field)
            .and_then(|i| self.allowed.get(i))
            .and_then(|s| s.get(usize::from(up)))
            .copied()
            .unwrap_or(false)
    }

    /// Whether the fields can be edited now: re-read, not refused, and
    /// every `[timing]` line one the line editor changes (else none is
    /// edited here; review 2026-11-30).
    #[must_use]
    pub fn editable(&self) -> bool {
        self.ready && self.refused.is_none() && self.not_editable().is_none()
    }

    /// Reset to defaults: a user copy in use whose five Settings values
    /// differ from the bundled ones, and that the line editor can reset.
    /// Only the five [`TimingField::ALL`] count: Reset writes only those,
    /// so a copy that differs only in `min_gap_other_button_frames` has
    /// nothing to reset (Story 6.7 review 1 M2).
    #[must_use]
    pub fn reset_enabled(&self) -> bool {
        let differs = TimingField::ALL
            .iter()
            .any(|f| f.get(&self.timing) != f.get(&self.bundled));
        self.editable() && self.user_copy && differs && self.resettable
    }
}

/// What the modal shows.
#[derive(Clone, Copy, Debug)]
pub struct SettingsView<'a> {
    pub countdown_s: u8,
    pub preview_volume: u8,
    /// "Don't ask again" is set (Story 6.3): the reset is enabled.
    pub skip_ready_confirm: bool,
    pub profile: &'a ProfileView,
}

/// What happened in the modal this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsOutput {
    /// × or Esc: the modal closed.
    pub close: bool,
    /// A new countdown (seconds).
    pub countdown: Option<u8>,
    /// A new preview volume (percent).
    pub volume: Option<u8>,
    /// A new value of a timing field.
    pub timing: Option<(TimingField, u32)>,
    /// Reset to defaults.
    pub reset: bool,
    /// Open profile file.
    pub open_profile: bool,
    /// Reset "Don't ask again" (Story 6.3).
    pub reset_confirm: bool,
}

/// The modal's egui id (its area, AccessKit dialog node).
#[must_use]
pub fn modal_id() -> Id {
    Id::unique("bonooru-settings-modal")
}

/// The × button's stable id.
#[must_use]
pub fn close_id() -> Id {
    Id::unique("bonooru-settings-close")
}

/// The Advanced header's stable id.
#[must_use]
pub fn advanced_id() -> Id {
    Id::unique("bonooru-settings-advanced")
}

/// The Reset to defaults button's stable id.
#[must_use]
pub fn reset_id() -> Id {
    Id::unique("bonooru-settings-reset")
}

/// The Reset "Don't ask again" button's stable id (Story 6.3).
#[must_use]
pub fn reset_confirm_id() -> Id {
    Id::unique("bonooru-settings-reset-confirm")
}

/// The Open profile file button's stable id.
#[must_use]
pub fn open_profile_id() -> Id {
    Id::unique("bonooru-settings-open-profile")
}

/// The modal's state: open, Advanced expanded, the Esc arming.
#[derive(Clone, Debug, Default)]
pub struct SettingsModal {
    open: bool,
    advanced: bool,
    /// Every answer key has been up since the modal opened (as
    /// `ui::modal`): a held Enter or Esc never acts on it.
    armed: bool,
    /// Frames shown since it opened.
    frames: u32,
}

impl SettingsModal {
    /// Opens the modal, Advanced collapsed (every time).
    pub fn open(&mut self) {
        *self = Self {
            open: true,
            ..Self::default()
        };
    }

    /// Closes the modal.
    pub fn close(&mut self) {
        self.open = false;
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether Advanced is expanded.
    #[must_use]
    pub fn advanced_open(&self) -> bool {
        self.advanced
    }

    /// Draws the open modal over everything drawn before it; closes it on ×
    /// or Esc (reported in the output). Nothing when closed.
    pub fn show(&mut self, ctx: &Context, view: &SettingsView<'_>) -> SettingsOutput {
        let mut out = SettingsOutput::default();
        if !self.open {
            return out;
        }
        let first_frame = self.frames == 0;
        self.frames = self.frames.saturating_add(1);
        if !self.armed {
            self.armed = !keyboard::answer_key_down(ctx);
        }
        let ppp = ctx.pixels_per_point();
        let frame = modal::frame(ppp);
        let border = frame.stroke.width;
        let content_w = md::WIDTH - 2.0 * (md::PADDING_X + border);
        let screen_h = ctx.content_rect().height();
        let id = modal_id();
        let area = Modal::default_area(id).accessible_name(TITLE);
        let mut advanced = self.advanced;
        let response = Modal::new(id)
            .area(area)
            .backdrop_color(theme::SCRIM)
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(content_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let top = ui.cursor().min;
                let title = modal::title_with_flourish(ui, TITLE, content_w);
                let close_rect = Rect::from_min_size(
                    pos2(
                        top.x + content_w - sm::CLOSE,
                        title.center().y - sm::CLOSE / 2.0,
                    ),
                    vec2(sm::CLOSE, sm::CLOSE),
                );
                let close = widgets::icon_button(
                    ui,
                    close_rect,
                    close_id(),
                    &IconButton {
                        symbol: Symbol::Close,
                        icon: sm::CLOSE_ICON,
                        idle: theme::TEXT_MUTED,
                        active: theme::AMBER,
                        name: CLOSE,
                        tooltip: None,
                        enabled: true,
                    },
                );
                if close.clicked() {
                    out.close = true;
                }
                let head = ui.cursor().min.y - top.y;
                let max_body =
                    (screen_h - 2.0 * sm::WINDOW_MARGIN - 2.0 * (md::PADDING_Y + border) - head)
                        .max(sm::STEPPER);
                egui::ScrollArea::vertical()
                    .id_salt("bonooru-settings-body")
                    .max_height(max_body)
                    // The modal's area offers last frame's height; this
                    // lets the body grow to its content (then shrink to
                    // it), up to `max_body`.
                    .min_scrolled_height(max_body)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        body(ui, view, &mut advanced, &mut out, content_w);
                    });
            });
        if !self.armed {
            // A held Enter/Space/Esc from before the modal opened: nothing
            // answers yet.
            return SettingsOutput::default();
        }
        self.advanced = advanced;
        // Esc closes it when it is the top modal and no popup is open
        // (egui's `is_top_modal` is last frame's, so false on the opening
        // frame: one modal at a time, so it is the top one then too). STOP
        // was read at frame start (the contract of `ui::modal::Modals`).
        if (response.is_top_modal || first_frame)
            && !response.any_popup_open
            && keyboard::dialog_takes_esc(ctx)
        {
            out.close = true;
        }
        if out.close {
            self.open = false;
            ctx.request_repaint();
        }
        out
    }
}

/// The scrolling body: the two rows, the Advanced header and section.
fn body(
    ui: &mut Ui,
    view: &SettingsView<'_>,
    advanced: &mut bool,
    out: &mut SettingsOutput,
    width: f32,
) {
    let c = view.countdown_s;
    let (down, up) = stepper_row(
        ui,
        width,
        &Row {
            label: COUNTDOWN,
            label_style: &theme::BODY,
            label_height: sm::BODY_HEIGHT,
            explanation: COUNTDOWN_EXPLANATION,
            value: &format!("{c} s"),
            names: ("Decrease countdown", "Increase countdown"),
            enabled: (c > 0, c < ocb_services::settings::COUNTDOWN_MAX),
        },
    );
    if down {
        out.countdown = Some(c.saturating_sub(1));
    }
    if up {
        out.countdown = Some(c.saturating_add(1));
    }
    ui.add_space(sm::ROW_GAP);
    let v = view.preview_volume;
    let (down, up) = stepper_row(
        ui,
        width,
        &Row {
            label: VOLUME,
            label_style: &theme::BODY,
            label_height: sm::BODY_HEIGHT,
            explanation: VOLUME_EXPLANATION,
            value: &format!("{v} %"),
            names: ("Decrease preview volume", "Increase preview volume"),
            enabled: (v > 0, v < ocb_services::settings::VOLUME_MAX),
        },
    );
    if down {
        out.volume = Some(v.saturating_sub(VOLUME_STEP));
    }
    if up {
        out.volume = Some(
            v.saturating_add(VOLUME_STEP)
                .min(ocb_services::settings::VOLUME_MAX),
        );
    }
    ui.add_space(sm::ROW_GAP);
    if ready_row(ui, width, view.skip_ready_confirm) {
        out.reset_confirm = true;
    }
    ui.add_space(sm::SECTION_GAP);
    let rect = Rect::from_min_size(ui.cursor().min, vec2(width, ch::HEIGHT));
    let header =
        widgets::collapsible_header(ui, rect, advanced_id(), ADVANCED, ADVANCED, *advanced);
    ui.advance_cursor_after_rect(rect);
    if header.clicked() {
        *advanced = !*advanced;
        // The frame and the scroll area take the new height next frame.
        ui.ctx().request_repaint();
    }
    if *advanced {
        ui.add_space(sm::SECTION_GAP / 2.0);
        advanced_section(ui, view.profile, out, width);
    }
}

/// One row: the label (and its explanation under it) left, the stepper
/// right.
struct Row<'a> {
    label: &'a str,
    label_style: &'a theme::TypeStyle,
    label_height: f32,
    explanation: &'a str,
    value: &'a str,
    names: (&'a str, &'a str),
    enabled: (bool, bool),
}

/// Draws `row` at the cursor; returns which stepper end was clicked.
fn stepper_row(ui: &mut Ui, width: f32, row: &Row<'_>) -> (bool, bool) {
    let ctx = ui.ctx().clone();
    let control_w = 2.0 * sm::STEPPER + 2.0 * sm::STEPPER_GAP + sm::VALUE_WIDTH;
    let text_w = (width - control_w - sm::COLUMN_GAP).max(1.0);
    let left = ui.cursor().min;
    let label = paint::layout(
        &ctx,
        row.label_style,
        row.label,
        sf::LABEL_COLOR,
        text_w,
        Align::Min,
    );
    let explanation = paint::layout(
        &ctx,
        &sf::EXPLANATION_STYLE,
        row.explanation,
        sf::EXPLANATION,
        text_w,
        Align::Min,
    );
    let lines = explanation.rows.len().max(1) as f32;
    let text_h = row.label_height + sm::EXPLANATION_GAP + lines * sm::SMALL_HEIGHT;
    let row_h = text_h.max(sm::STEPPER);
    let row_rect = Rect::from_min_size(left, vec2(width, row_h));
    let label_rect = Rect::from_min_size(left, vec2(text_w, row.label_height));
    let _ = widgets::text_node_colored(ui, label_rect, label, Align2::LEFT_CENTER, sf::LABEL_COLOR);
    let expl_rect = Rect::from_min_size(
        pos2(left.x, label_rect.bottom() + sm::EXPLANATION_GAP),
        vec2(text_w, lines * sm::SMALL_HEIGHT),
    );
    let _ = widgets::text_node_colored(
        ui,
        expl_rect,
        explanation,
        Align2::LEFT_TOP,
        sf::EXPLANATION,
    );
    let cy = row_rect.center().y;
    let x0 = row_rect.right() - control_w;
    let minus = Rect::from_min_size(
        pos2(x0, cy - sm::STEPPER / 2.0),
        vec2(sm::STEPPER, sm::STEPPER),
    );
    let value_rect = Rect::from_min_size(
        pos2(minus.right() + sm::STEPPER_GAP, cy - sm::LABEL_HEIGHT / 2.0),
        vec2(sm::VALUE_WIDTH, sm::LABEL_HEIGHT),
    );
    let plus = Rect::from_min_size(
        pos2(value_rect.right() + sm::STEPPER_GAP, minus.top()),
        vec2(sm::STEPPER, sm::STEPPER),
    );
    let down =
        widgets::stepper_button(ui, minus, "\u{2212}", row.names.0, false, row.enabled.0).clicked();
    let value = paint::layout_line(&ctx, &theme::BODY_STRONG, row.value, theme::TEXT);
    let _ = widgets::text_node(ui, value_rect, value, Align2::CENTER_CENTER);
    let up = widgets::stepper_button(ui, plus, "+", row.names.1, false, row.enabled.1).clicked();
    ui.advance_cursor_after_rect(row_rect);
    (down && row.enabled.0, up && row.enabled.1)
}

/// The "Ready to play?" row (Story 6.3 D7): the label in `body` and its
/// explanation left, the `button-small` "Reset “Don’t ask again”" right,
/// vertically centred, enabled only while `skipped`. Returns whether it was
/// clicked (enabled).
fn ready_row(ui: &mut Ui, width: f32, skipped: bool) -> bool {
    let ctx = ui.ctx().clone();
    let look = TextButtonLook::button_small();
    let button = widgets::text_button_size(&ctx, &look, RESET_CONFIRM);
    let text_w = (width - button.x - sm::COLUMN_GAP).max(1.0);
    let left = ui.cursor().min;
    let label = paint::layout(
        &ctx,
        &theme::BODY,
        READY_ROW,
        sf::LABEL_COLOR,
        text_w,
        Align::Min,
    );
    let text = if skipped { READY_SKIPPED } else { READY_ASKED };
    let explanation = paint::layout(
        &ctx,
        &sf::EXPLANATION_STYLE,
        text,
        sf::EXPLANATION,
        text_w,
        Align::Min,
    );
    let lines = explanation.rows.len().max(1) as f32;
    let label_h = label.rows.len().max(1) as f32 * sm::BODY_HEIGHT;
    let text_h = label_h + sm::EXPLANATION_GAP + lines * sm::SMALL_HEIGHT;
    let row_rect = Rect::from_min_size(left, vec2(width, text_h.max(button.y)));
    let label_rect = Rect::from_min_size(left, vec2(text_w, label_h));
    let _ = widgets::text_node_colored(ui, label_rect, label, Align2::LEFT_CENTER, sf::LABEL_COLOR);
    let expl_rect = Rect::from_min_size(
        pos2(left.x, label_rect.bottom() + sm::EXPLANATION_GAP),
        vec2(text_w, lines * sm::SMALL_HEIGHT),
    );
    let _ = widgets::text_node_colored(
        ui,
        expl_rect,
        explanation,
        Align2::LEFT_TOP,
        sf::EXPLANATION,
    );
    let button_rect = Rect::from_min_size(
        pos2(
            row_rect.right() - button.x,
            row_rect.center().y - button.y / 2.0,
        ),
        button,
    );
    let clicked = widgets::text_button_enabled(
        ui,
        &look,
        RESET_CONFIRM,
        button_rect,
        reset_confirm_id(),
        skipped,
    )
    .clicked();
    ui.advance_cursor_after_rect(row_rect);
    clicked && skipped
}

/// Advanced: the refusal (if any), the five fields, the write error (if
/// any), then Reset to defaults and Open profile file.
fn advanced_section(ui: &mut Ui, p: &ProfileView, out: &mut SettingsOutput, width: f32) {
    if let Some(message) = p.refused.or_else(|| p.not_editable()) {
        inline_warning(ui, message, width);
        ui.add_space(sm::ROW_GAP);
    }
    for (i, field) in TimingField::ALL.into_iter().enumerate() {
        if i > 0 {
            ui.add_space(sm::ROW_GAP);
        }
        let value = field.get(&p.timing);
        let explanation = field_explanation(field, value, p.frame_rate);
        let (down_name, up_name) = field_step_names(field);
        let editable = p.editable();
        let (down, up) = stepper_row(
            ui,
            width,
            &Row {
                label: field_label(field),
                label_style: &sf::LABEL,
                label_height: sm::LABEL_HEIGHT,
                explanation: &explanation,
                value: &field_value(field, value),
                names: (&down_name, &up_name),
                enabled: (
                    editable && p.allowed(field, false),
                    editable && p.allowed(field, true),
                ),
            },
        );
        if let Some(v) = field.next(value, up).filter(|_| down || up) {
            out.timing = Some((field, v));
        }
    }
    if let Some(error) = &p.error {
        ui.add_space(sm::ROW_GAP);
        inline_warning(ui, error, width);
    }
    ui.add_space(sm::SECTION_GAP);
    let look = TextButtonLook::button_small();
    let ctx = ui.ctx().clone();
    let reset_size = widgets::text_button_size(&ctx, &look, RESET);
    let open_size = widgets::text_button_size(&ctx, &look, OPEN_PROFILE);
    let left = ui.cursor().min;
    let reset_rect = Rect::from_min_size(left, reset_size);
    let open_rect =
        Rect::from_min_size(pos2(reset_rect.right() + sm::ACTION_GAP, left.y), open_size);
    if widgets::text_button_enabled(ui, &look, RESET, reset_rect, reset_id(), p.reset_enabled())
        .clicked()
        && p.reset_enabled()
    {
        out.reset = true;
    }
    if widgets::text_button_enabled(
        ui,
        &look,
        OPEN_PROFILE,
        open_rect,
        open_profile_id(),
        p.ready,
    )
    .clicked()
        && p.ready
    {
        out.open_profile = true;
    }
    ui.advance_cursor_after_rect(Rect::from_min_size(
        left,
        vec2(width, reset_size.y.max(open_size.y)),
    ));
}

/// An inline message in the `fit-warning` look (ember wash, 3 pt ember
/// left border, `small-strong` in `ember-text`).
fn inline_warning(ui: &mut Ui, text: &str, width: f32) {
    let ctx = ui.ctx().clone();
    let wrap = (width - fw::BORDER_LEFT - 2.0 * fw::PADDING_X).max(1.0);
    let g = paint::layout(&ctx, &theme::SMALL_STRONG, text, fw::FG, wrap, Align::Min);
    let lines = g.rows.len().max(1) as f32;
    let r = Rect::from_min_size(
        ui.cursor().min,
        vec2(width, lines * sm::SMALL_HEIGHT + 2.0 * fw::PADDING_Y),
    );
    ui.painter().rect_filled(r, 0, fw::FILL);
    ui.painter().rect_filled(
        Rect::from_min_size(r.min, vec2(fw::BORDER_LEFT, r.height())),
        0,
        fw::BORDER_COLOR,
    );
    let tr = Rect::from_min_size(
        pos2(
            r.left() + fw::BORDER_LEFT + fw::PADDING_X,
            r.top() + fw::PADDING_Y,
        ),
        vec2(wrap, lines * sm::SMALL_HEIGHT),
    );
    let _ = widgets::text_node_colored(ui, tr, g, Align2::LEFT_TOP, fw::FG);
    ui.advance_cursor_after_rect(r);
}
