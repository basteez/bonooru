//! The modal dialog component and its host (Story 4.3, UX-DR7, UX-DR62).
//!
//! [`Modals`] (one per `App`, shared by every screen) shows at most one
//! dialog: a request while one is open waits in a FIFO queue (a request with
//! the id of the open or a queued dialog is ignored) and opens after the
//! current one closes, never in the same frame. Esc closes the open dialog
//! (`Dismissed`), also on the frame it opens (unless the spec opts out with
//! [`ModalSpec::ignoring_opening_esc`], Story 4.6); a click on the backdrop does
//! not (D4). The primary button has keyboard focus when the dialog opens and
//! whenever no button of the dialog has it; Enter activates the focused
//! button (egui: a focused clickable widget is clicked by Enter). Enter,
//! Space and Esc count only once each of them has been up since the dialog
//! opened, so a held or auto-repeating key never answers a dialog that just
//! appeared. Each outcome is kept for the requester ([`Modals::take_outcome`]).
//! A dialog may carry a checkbox on the left of its action row
//! ([`ModalSpec::with_checkbox`], Story 6.3: "Don't ask again"); it starts
//! unticked every time the dialog opens and its state at the answer is kept
//! with the outcome ([`Modals::take_outcome_checked`]). Tab and
//! Shift+Tab stay inside the dialog: egui gives focus only to widgets on the
//! top modal layer or above (`Memory::allows_interaction`).

use std::collections::VecDeque;
use std::hash::Hash;

use egui::epaint::Shadow;
use egui::{
    Align, Align2, Context, Frame, Id, Layout, Margin, Modal, Rect, Response, Sense, Stroke, Ui,
    pos2, vec2,
};

use super::keyboard;
use super::paint;
use super::theme::{self, components::modal_dialog as md};
use super::widgets::{self, ButtonKind};

/// A dialog button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModalAction {
    pub label: String,
    pub enabled: bool,
}

impl ModalAction {
    /// An enabled action.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            enabled: true,
        }
    }

    /// The same action, disabled (drawn in the `button-disabled` look).
    #[must_use]
    pub fn disabled(self) -> Self {
        Self {
            enabled: false,
            ..self
        }
    }
}

/// What the dialog says under its title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModalBody {
    /// One centred text in `dialog-body`.
    Text(String),
    /// Checklist rows in `dialog-body`, each with an amber diamond bullet.
    Checklist(Vec<String>),
}

/// One dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct ModalSpec {
    /// Identifies the dialog (deduplication, egui area id).
    pub id: Id,
    pub title: String,
    /// Requested outer width; clamped to `min-width`..=`width` of
    /// `components.modal-dialog` (D6).
    pub width: f32,
    pub body: ModalBody,
    /// The rightmost button (amber, glow, initial focus).
    pub primary: ModalAction,
    /// The ghost button to its left, if any.
    pub secondary: Option<ModalAction>,
    /// Whether a fresh Esc press in the frame the dialog opens dismisses it
    /// (the Story 4.3 rule, default `true`). `false` for a dialog the app
    /// opens by itself in a frame whose first pass is discarded (Story 4.6,
    /// the firmware dialog): that Esc was pressed before the dialog was ever
    /// painted, so it must not close it. The Esc is not consumed either (it
    /// stays readable for STOP); the dialog answers Esc once every answer
    /// key has been up since it opened (the armed rule).
    pub opening_esc_dismisses: bool,
    /// The label of a checkbox drawn on the left of the action row, if any
    /// (Story 6.3). A dialog without one draws exactly as before.
    pub checkbox: Option<String>,
}

impl ModalSpec {
    /// A dialog at the default width with only a primary button.
    #[must_use]
    pub fn new(
        id: impl Hash + std::fmt::Debug,
        title: impl Into<String>,
        body: ModalBody,
        primary: ModalAction,
    ) -> Self {
        Self {
            id: Id::unique(id),
            title: title.into(),
            width: md::WIDTH,
            body,
            primary,
            secondary: None,
            opening_esc_dismisses: true,
            checkbox: None,
        }
    }

    /// Adds a checkbox labelled `label` on the left of the action row
    /// (unticked on open; its state comes back with the outcome,
    /// [`Modals::take_outcome_checked`]).
    #[must_use]
    pub fn with_checkbox(self, label: impl Into<String>) -> Self {
        Self {
            checkbox: Some(label.into()),
            ..self
        }
    }

    /// The egui id of the checkbox (`id.with("checkbox")`).
    #[must_use]
    pub fn checkbox_id(&self) -> Id {
        self.id.with("checkbox")
    }

    /// Adds the ghost secondary button.
    #[must_use]
    pub fn with_secondary(self, secondary: ModalAction) -> Self {
        Self {
            secondary: Some(secondary),
            ..self
        }
    }

    /// A fresh Esc in the opening frame does not dismiss this dialog (see
    /// [`ModalSpec::opening_esc_dismisses`]).
    #[must_use]
    pub fn ignoring_opening_esc(self) -> Self {
        Self {
            opening_esc_dismisses: false,
            ..self
        }
    }

    /// Asks for an outer width (clamped when shown).
    #[must_use]
    pub fn with_width(self, width: f32) -> Self {
        Self { width, ..self }
    }

    /// The outer width the dialog is drawn at.
    #[must_use]
    pub fn outer_width(&self) -> f32 {
        if self.width.is_nan() {
            md::WIDTH
        } else {
            self.width.clamp(md::MIN_WIDTH, md::WIDTH)
        }
    }
}

/// How a dialog closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalOutcome {
    Primary,
    Secondary,
    /// Esc.
    Dismissed,
}

#[derive(Debug)]
struct Open {
    spec: ModalSpec,
    /// Every answer key has been up at some frame since the dialog opened.
    /// Until then no answer counts: a key held (or auto-repeating) from
    /// before the dialog appeared must not answer a dialog nobody has seen.
    armed: bool,
    /// Frames shown so far (0 on the opening frame).
    frames: u32,
    /// The checkbox's state (false on open; unused without a checkbox).
    checked: bool,
}

impl Open {
    fn new(spec: ModalSpec) -> Self {
        Self {
            spec,
            armed: false,
            frames: 0,
            checked: false,
        }
    }
}

/// The app's dialog host: at most one dialog open, the others queued.
///
/// Esc contract with Story 4.7: Esc is STOP, always. Story 4.7 reads it at
/// the top of the frame without consuming it (`EXPERIENCE.md` Interaction
/// Primitives); then the open dialog, if any, consumes it and closes as
/// `Dismissed`. So with a dialog open one Esc press does both, which is
/// harmless when nothing plays. [`Modals::is_open`] tells a screen whether a
/// dialog will take Esc.
#[derive(Debug, Default)]
pub struct Modals {
    open: Option<Open>,
    queue: VecDeque<ModalSpec>,
    /// How each dialog closed (and its checkbox's state then), kept until
    /// the requester reads it.
    outcomes: Vec<(Id, ModalOutcome, bool)>,
}

impl Modals {
    /// Asks for a dialog. Shown now if none is open, else queued (FIFO);
    /// ignored if a dialog with the same id is open or queued.
    pub fn request(&mut self, spec: ModalSpec) {
        let open_id = self.open.as_ref().map(|o| o.spec.id);
        if open_id == Some(spec.id) || self.queue.iter().any(|q| q.id == spec.id) {
            return;
        }
        if self.open.is_none() {
            self.open = Some(Open::new(spec));
        } else {
            self.queue.push_back(spec);
        }
    }

    /// Whether a dialog is open (and will take Esc this frame).
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The id of the open dialog.
    #[must_use]
    pub fn open_id(&self) -> Option<Id> {
        self.open.as_ref().map(|o| o.spec.id)
    }

    /// How many requests wait behind the open dialog.
    #[must_use]
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// How the dialog `id` closed, if it has closed since the last call for
    /// that id: the requesting screen reads its answer here. The outcome is
    /// kept until read (a later close of the same id replaces it).
    pub fn take_outcome(&mut self, id: Id) -> Option<ModalOutcome> {
        self.take_outcome_checked(id).map(|(o, _)| o)
    }

    /// [`Modals::take_outcome`] with the state of the dialog's checkbox
    /// when it closed (`false` for a dialog without one).
    pub fn take_outcome_checked(&mut self, id: Id) -> Option<(ModalOutcome, bool)> {
        let i = self.outcomes.iter().position(|(o, _, _)| *o == id)?;
        let (_, outcome, checked) = self.outcomes.remove(i);
        Some((outcome, checked))
    }

    /// Whether the open dialog's checkbox is ticked (false with no dialog
    /// or no checkbox).
    #[must_use]
    pub fn open_checked(&self) -> bool {
        self.open.as_ref().is_some_and(|o| o.checked)
    }

    /// Shows the open dialog, if any, over everything drawn before it in
    /// this frame. In the frame it closes, the outcome is stored for
    /// [`Modals::take_outcome`] and also returned; the next queued dialog
    /// then opens from the next frame.
    pub fn show(&mut self, ctx: &Context) -> Option<(Id, ModalOutcome)> {
        if self.open.is_none() {
            let spec = self.queue.pop_front()?;
            self.open = Some(Open::new(spec));
        }
        let open = self.open.as_mut()?;
        let outcome = show_dialog(ctx, open);
        let id = open.spec.id;
        let checked = open.checked;
        let outcome = outcome?;
        self.open = self.queue.pop_front().map(Open::new);
        self.outcomes.retain(|(o, _, _)| *o != id);
        self.outcomes.push((id, outcome, checked));
        ctx.request_repaint();
        Some((id, outcome))
    }
}

/// The dialog frame: `panel-raised`, 1 pt `rim` (floored to one physical
/// pixel), `rounded.lg`, padding 20 / 26, no shadow (no drop shadows as
/// hierarchy). Shared with the Settings modal (Story 5.13).
pub fn frame(ppp: f32) -> Frame {
    // The paddings are whole points well inside i8.
    Frame {
        inner_margin: Margin::symmetric(md::PADDING_X as i8, md::PADDING_Y as i8),
        outer_margin: Margin::ZERO,
        fill: theme::PANEL_RAISED,
        stroke: paint::stroke(1.0, theme::RIM, ppp),
        corner_radius: theme::corner(theme::rounded::LG),
        shadow: Shadow::NONE,
    }
}

fn show_dialog(ctx: &Context, open: &mut Open) -> Option<ModalOutcome> {
    let first_frame = open.frames == 0;
    open.frames = open.frames.saturating_add(1);
    if !open.armed {
        open.armed = !keyboard::answer_key_down(ctx);
    }
    let spec = &open.spec;
    let frame = frame(ctx.pixels_per_point());
    let border = frame.stroke.width;
    let content_w = spec.outer_width() - 2.0 * (md::PADDING_X + border);
    let area = Modal::default_area(spec.id).accessible_name(spec.title.clone());
    let response = Modal::new(spec.id)
        .area(area)
        .backdrop_color(theme::SCRIM)
        .frame(frame)
        .show(ctx, |ui| contents(ui, spec, content_w, open.checked));
    // A fresh Esc press (not a repeat) in the opening frame dismisses even
    // though the key is still down: it was pressed with the dialog there.
    let fresh_esc = first_frame && spec.opening_esc_dismisses && keyboard::fresh_esc(ctx);
    if !open.armed && !fresh_esc {
        // A held Enter/Space/Esc from before the dialog opened: no answer.
        return None;
    }
    let (clicked, toggled) = response.inner;
    // Like an answer, a toggle counts once the dialog is armed.
    if toggled && open.armed {
        open.checked = !open.checked;
    }
    let clicked = clicked.filter(|_| open.armed);
    if clicked.is_some() {
        return clicked;
    }
    // Esc closes the topmost dialog when no popup is open. egui's
    // `is_top_modal` compares with the previous frame's top modal layer, so
    // it is false on the opening frame; the host shows one dialog at a time,
    // so on that frame this dialog is the top one too. Consumed here; Story
    // 4.7 has already read it for STOP at the top of the frame (see the
    // contract on [`Modals`]).
    if (response.is_top_modal || first_frame)
        && !response.any_popup_open
        && keyboard::dialog_takes_esc(ctx)
    {
        return Some(ModalOutcome::Dismissed);
    }
    None
}

/// The dialog content. Returns the clicked button, if any, and whether the
/// checkbox (if any) was clicked; `checked` is its state to draw.
fn contents(
    ui: &mut Ui,
    spec: &ModalSpec,
    content_w: f32,
    checked: bool,
) -> (Option<ModalOutcome>, bool) {
    ui.set_width(content_w);
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();

    let _ = title_with_flourish(ui, &spec.title, content_w);

    match &spec.body {
        ModalBody::Text(text) => {
            let galley = paint::layout(
                &ctx,
                &theme::DIALOG_BODY,
                text,
                theme::TEXT,
                content_w,
                Align::Center,
            );
            let rect = Rect::from_min_size(ui.cursor().min, vec2(content_w, galley.rect.height()));
            widgets::text_node(ui, rect, galley, Align2::CENTER_TOP);
            ui.add_space(md::TEXT_MARGIN_BOTTOM);
        }
        ModalBody::Checklist(rows) => {
            checklist(ui, rows, content_w, ppp);
            ui.add_space(md::CHECKLIST_MARGIN_BOTTOM);
        }
    }

    // Actions, right-aligned (the primary rightmost, the ghost to its
    // left), and the checkbox, if any, on the left of the row. Registered
    // in the order checkbox → secondary → primary, so that Tab cycles in
    // that order (egui's Tab order is the registration order; Story 6.3):
    // the row is laid out left to right after a leading space instead of
    // right to left, the same rects.
    let mut clicked = None;
    let mut toggled = false;
    let row = Rect::from_min_size(ui.cursor().min, vec2(content_w, md::ACTION_HEIGHT));
    let checkbox = spec.checkbox.as_ref().map(|label| {
        let size = widgets::checkbox_size(&ctx, label);
        let rect = Rect::from_min_size(pos2(row.left(), row.center().y - size.y / 2.0), size);
        widgets::checkbox(ui, rect, spec.checkbox_id(), label, checked)
    });
    if checkbox.as_ref().is_some_and(Response::clicked) {
        toggled = true;
    }
    let primary_w = widgets::button_size(ui, &spec.primary.label, false).x;
    let secondary_w = spec.secondary.as_ref().map_or(0.0, |s| {
        widgets::button_size(ui, &s.label, false).x + md::ACTION_GAP
    });
    // The checkbox is placed outside the row's layout: it must leave room
    // for the buttons (review 2026-12-01; "Don’t ask again" with Play and
    // Cancel fits in a 440 pt dialog with room to spare).
    debug_assert!(
        checkbox
            .as_ref()
            .is_none_or(|c| c.rect.width() + md::ACTION_GAP <= content_w - primary_w - secondary_w),
        "the checkbox overlaps the buttons"
    );
    ui.allocate_ui_with_layout(
        vec2(content_w, md::ACTION_HEIGHT),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(md::ACTION_GAP, 0.0);
            ui.add_space((content_w - primary_w - secondary_w).max(0.0));
            let secondary = spec.secondary.as_ref().map(|secondary| {
                widgets::button(
                    ui,
                    ButtonKind::Ghost,
                    &secondary.label,
                    secondary.enabled,
                    None,
                )
            });
            if secondary.as_ref().is_some_and(Response::clicked) {
                clicked = Some(ModalOutcome::Secondary);
            }
            let primary = widgets::button(
                ui,
                ButtonKind::Primary,
                &spec.primary.label,
                spec.primary.enabled,
                None,
            );
            if primary.clicked() {
                clicked = Some(ModalOutcome::Primary);
            }
            // The primary holds keyboard focus whenever no control of the
            // dialog has it: on open, and again after a click on the
            // backdrop or the frame (egui drops focus on any click
            // elsewhere), so Enter always answers.
            if spec.primary.enabled {
                let focused = ui.ctx().memory(|m| m.focused());
                let inside = focused.is_some_and(|f| {
                    f == primary.id
                        || secondary.as_ref().is_some_and(|s| s.id == f)
                        || checkbox.as_ref().is_some_and(|c| c.id == f)
                });
                if !inside {
                    primary.request_focus();
                }
            }
        },
    );
    (clicked, toggled)
}

/// The dialog's title, centred in `dialog-title` / `parchment`, then the
/// flourish rule with its margins (shared with the Settings modal, Story
/// 5.13). Returns the title's rect.
pub fn title_with_flourish(ui: &mut Ui, title: &str, content_w: f32) -> Rect {
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    let title = paint::layout(
        &ctx,
        &theme::DIALOG_TITLE,
        title,
        theme::PARCHMENT,
        content_w,
        Align::Center,
    );
    let title_rect = Rect::from_min_size(ui.cursor().min, vec2(content_w, title.rect.height()));
    widgets::text_node(ui, title_rect, title, Align2::CENTER_TOP);
    ui.add_space(md::FLOURISH_MARGIN_TOP);
    let (flourish, _) =
        ui.allocate_exact_size(vec2(content_w, md::FLOURISH_HEIGHT), Sense::hover());
    paint::paint_flourish(
        ui.painter(),
        pos2(flourish.center().x, flourish.top()),
        theme::RIM,
        ppp,
    );
    ui.add_space(md::FLOURISH_MARGIN_BOTTOM);
    title_rect
}

/// Checklist rows: `row-padding-y` above and below the text, a
/// `bullet-size` amber diamond (a square turned 45°) centred on the text,
/// `row-gap` between the diamond's right corner and the text, and a 1 pt
/// `rule` line after every row but the last.
fn checklist(ui: &mut Ui, rows: &[String], content_w: f32, ppp: f32) {
    let ctx = ui.ctx().clone();
    let diagonal = md::BULLET_SIZE * std::f32::consts::SQRT_2;
    let text_x = diagonal + md::ROW_GAP;
    let count = rows.len();
    for (i, row) in rows.iter().enumerate() {
        ui.add_space(md::ROW_PADDING_Y);
        let galley = paint::layout(
            &ctx,
            &theme::DIALOG_BODY,
            row,
            theme::TEXT,
            content_w - text_x,
            Align::Min,
        );
        let left = ui.cursor().min;
        let text_rect = Rect::from_min_size(pos2(left.x + text_x, left.y), galley.rect.size());
        widgets::text_node(ui, text_rect, galley, Align2::LEFT_TOP);
        let center = pos2(left.x + diagonal / 2.0, text_rect.center().y);
        // A diamond is convex by construction; a refusal would only drop it.
        let _ = paint::fill_convex(
            ui.painter(),
            paint::diamond_points(center, md::BULLET_SIZE),
            theme::AMBER,
            Stroke::NONE,
        );
        ui.add_space(md::ROW_PADDING_Y);
        if i + 1 < count {
            let width = paint::stroke(1.0, theme::RULE, ppp);
            let y = ui.cursor().min.y + width.width / 2.0;
            ui.painter()
                .line_segment([pos2(left.x, y), pos2(left.x + content_w, y)], width);
            ui.add_space(width.width);
        }
    }
}
