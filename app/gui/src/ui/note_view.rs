//! The note-view card's content (Story 5.7, UX-DR47, UX-DR48, UX-DR49):
//! the header (Roll / Staff toggle, the preview transport ▶ ■ and the
//! time, "Preview · PC only"; Story 5.8; the transport plays the preview
//! and an audio failure shows a line with Retry, Story 5.11), the empty state (drop zone, Open…, the
//! example chips), the Roll (`ui::roll`, Story 5.8), the drop outline and
//! the import failure banner. The card itself (parchment, brackets) is painted by
//! `main_screen`.

use egui::{Align, Align2, Rect, Sense, StrokeKind, Ui, pos2, vec2};

use super::paint;
use super::roll::{self, RollOutput, RollSong, RollView};
use super::symbols::{self, Symbol};
use super::theme::{
    self,
    components::{
        banner_dialogue as bd, drop_outline, drop_zone as dz, note_view_header as hd,
        preview_label as pv, segmented_toggle as st,
    },
};
use super::widgets::{self, TextButtonLook};
use crate::song::{self, EXAMPLES, Song};

/// What the card shows.
#[derive(Clone, Copy, Debug)]
pub struct NoteViewView<'a> {
    pub song: Option<&'a Song>,
    /// A file hovers the window (UX-DR48).
    pub hovering: bool,
    /// The import-failure banner's text, if one is up.
    pub banner: Option<&'a str>,
    /// The Roll's data for the song (Story 5.8).
    pub roll: Option<&'a RollSong>,
    /// The Roll's view (pan, zoom, scroll).
    pub view: RollView,
    /// The shared cursor, song µs.
    pub cursor_us: u64,
    /// The PC preview (Story 5.11).
    pub preview: super::main_screen::PreviewView<'a>,
}

/// What the card reports for the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoteViewOutput {
    /// The empty state's Open… was activated.
    pub open: bool,
    /// An example chip was activated (its index in [`EXAMPLES`]).
    pub example: Option<usize>,
    /// The banner's Dismiss was activated.
    pub dismiss: bool,
    /// The Roll's view and cursor after this frame (`None` with no song).
    pub roll: Option<RollOutput>,
    /// The header ▶, ■ and the audio failure's Retry (Story 5.11).
    pub play: bool,
    pub stop: bool,
    pub retry: bool,
}

/// "Drop a .mid or score here".
pub const DROP_TITLE: &str = "Drop a .mid or score here";
/// The examples group label (shown uppercase).
pub const EXAMPLES_LABEL: &str = "Or try an example";
/// The banner's name tab.
pub const BANNER_TAB: &str = "Couldn\u{2019}t open";
/// The banner's action.
pub const DISMISS: &str = "Dismiss";

/// Fixed line heights for the layout (whole points, at least every
/// galley's height at pixel densities 1–2, G.28), so nothing moves with the
/// density (G.1).
pub mod heights {
    /// A toggle segment's label (`SEGMENT`, 13 pt / 600).
    pub const SEGMENT: f32 = 18.0;
    /// "Preview · PC only" (12 pt).
    pub const PREVIEW: f32 = 17.0;
    /// The header's time (`body-strong`).
    pub const TIME: f32 = 19.0;
    /// The audio failure line (`small-strong`, Story 5.11).
    pub const ERROR: f32 = 18.0;
    /// The drop zone's title (`DROP_TITLE`).
    pub const DROP_TITLE: f32 = 24.0;
    /// The examples label (`label`).
    pub const LABEL: f32 = 16.0;
}

/// The header's time: "<cursor> / <duration>" ("0:00 / 0:00" with no
/// song). Story 5.8: the cursor is the shared cursor, the duration the
/// Roll's (the timeline's end or the last note's, whichever is later).
#[must_use]
pub fn time_text(duration_us: Option<u64>, cursor_us: u64) -> String {
    match duration_us {
        Some(d) => format!("{} / {}", song::clock(cursor_us.min(d)), song::clock(d)),
        None => "0:00 / 0:00".to_owned(),
    }
}

/// The toggle's labels and the header's right label (Story 5.8).
pub const ROLL: &str = "Roll";
pub const STAFF: &str = "Staff";
pub const PREVIEW: &str = "Preview \u{b7} PC only";

/// The header's rect in `card`.
#[must_use]
pub fn header_rect(card: Rect) -> Rect {
    Rect::from_min_size(
        card.min,
        vec2(
            card.width(),
            theme::spacing::NOTE_VIEW_HEADER_HEIGHT.min(card.height()),
        ),
    )
}

/// Where the drop zone goes in `card` for the given title height (the
/// empty state's column is centred in the card below the header).
#[must_use]
pub fn empty_layout(card: Rect, title_h: f32, label_h: f32, chip_h: f32) -> (Rect, Rect) {
    let button_h = theme::components::parchment_button::HEIGHT;
    let zone_h = dz::PADDING_TOP
        + dz::ICON_HEIGHT
        + dz::TITLE_GAP_TOP
        + title_h
        + dz::TITLE_GAP_BOTTOM
        + button_h
        + dz::PADDING_BOTTOM;
    let group_h = label_h + dz::LABEL_GAP + chip_h;
    let body = Rect::from_min_max(pos2(card.left(), header_rect(card).bottom()), card.max);
    let total = zone_h + dz::STACK_GAP + group_h;
    // Never above the header in a short card (the stack then runs off the
    // bottom, clipped, rather than over the header).
    let top = (body.center().y - total / 2.0).round().max(body.top());
    let left = (body.center().x - dz::WIDTH / 2.0).round();
    let zone = Rect::from_min_size(pos2(left, top), vec2(dz::WIDTH, zone_h));
    let group = Rect::from_min_size(
        pos2(left, zone.bottom() + dz::STACK_GAP),
        vec2(dz::WIDTH, group_h),
    );
    (zone, group)
}

/// The banner's rect over the bottom of `card` for a text `text_h` high.
#[must_use]
pub fn banner_rect(card: Rect, text_h: f32) -> Rect {
    let h = bd::PADDING_TOP
        + bd::TEXT_GAP_TOP
        + text_h
        + bd::TEXT_GAP_BOTTOM
        + bd::ACTION_HEIGHT
        + bd::PADDING_BOTTOM;
    Rect::from_min_max(
        pos2(
            card.left() + bd::INSET_X,
            card.bottom() - bd::INSET_BOTTOM - h,
        ),
        pos2(card.right() - bd::INSET_X, card.bottom() - bd::INSET_BOTTOM),
    )
}

/// Draws the card's content over `card`.
pub fn show(ui: &mut Ui, card: Rect, view: &NoteViewView<'_>) -> NoteViewOutput {
    let mut out = NoteViewOutput::default();
    let duration = view
        .roll
        .map(|r| r.duration_us)
        .or(view.song.map(Song::duration_us));
    header(ui, card, duration, view, &mut out);
    match view.song {
        None => empty_state(ui, card, view.hovering, &mut out),
        Some(_) => {
            let body = Rect::from_min_max(pos2(card.left(), header_rect(card).bottom()), card.max);
            if let Some(r) = view.roll {
                out.roll = Some(roll::show_with_playhead(
                    ui,
                    body,
                    r,
                    view.view,
                    view.cursor_us,
                    view.preview.playhead_us,
                ));
            }
            if view.hovering {
                let ppp = ui.ctx().pixels_per_point();
                paint::paint_dashed_rect(
                    ui.painter(),
                    card.shrink(drop_outline::INSET),
                    theme::rounded::XL - drop_outline::INSET,
                    paint::stroke(drop_outline::WIDTH, drop_outline::COLOR, ppp),
                    dz::DASH,
                    dz::DASH_GAP,
                );
            }
        }
    }
    if let Some(text) = view.banner {
        out.dismiss = banner(ui, card, text);
    }
    out
}

fn header(
    ui: &mut Ui,
    card: Rect,
    duration_us: Option<u64>,
    view: &NoteViewView<'_>,
    out: &mut NoteViewOutput,
) {
    use crate::preview::{AUDIO_ERROR, PLAY_PREVIEW, RETRY, STOP_PREVIEW};
    use theme::components::header_error as he;
    let pv_state = view.preview;
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    let rect = header_rect(card);
    let r = theme::corner(theme::rounded::XL);
    ui.painter()
        .rect_filled(rect, egui::CornerRadius { sw: 0, se: 0, ..r }, hd::FILL);
    ui.painter().line_segment(
        [
            pos2(rect.left(), rect.bottom() - 0.5),
            pos2(rect.right(), rect.bottom() - 0.5),
        ],
        paint::stroke(1.0, hd::RULE, ppp),
    );
    let mut x = rect.left() + hd::PADDING_X;
    x = toggle(ui, rect, x) + pv::GROUP_GAP;
    // The preview transport (Story 5.11): ▶ starts the preview from the
    // cursor, ■ stops it; each is dimmed and unfocusable while it can't act.
    let d = hd::TRANSPORT_BUTTON;
    let buttons = [
        (
            Symbol::Play,
            PLAY_PREVIEW,
            pv_state.allowed && pv_state.idle,
        ),
        (Symbol::Stop, STOP_PREVIEW, pv_state.playing),
    ];
    for (i, (sym, name, enabled)) in buttons.into_iter().enumerate() {
        if i > 0 {
            x += hd::TRANSPORT_GAP;
        }
        let c = Rect::from_min_size(pos2(x, rect.center().y - d / 2.0), vec2(d, d));
        let clicked = widgets::transport_button(ui, c, sym, name, enabled).clicked() && enabled;
        match sym {
            Symbol::Play => out.play |= clicked,
            _ => out.stop |= clicked,
        }
        x += d;
    }
    // The time: the playhead while the preview plays, else the cursor.
    let at = pv_state.playhead_us.unwrap_or(view.cursor_us);
    let text = time_text(duration_us, at);
    let w = paint::digits_size(&ctx, &theme::BODY_STRONG, &text)
        .x
        .ceil();
    let trect = Rect::from_min_size(
        pos2(x + hd::TIME_GAP, rect.center().y - heights::TIME / 2.0),
        vec2(w, heights::TIME),
    );
    let resp = ui.allocate_rect(trect, Sense::hover());
    paint::paint_digits(
        ui.painter(),
        trect.min,
        &text,
        &theme::BODY_STRONG,
        theme::INK,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
    // The audio failure (UX-DR34, D7): an ember bar, the message, Retry.
    let mut used = trect.right();
    if pv_state.error.is_some() {
        let bar_x = trect.right() + he::GAP;
        let g = paint::layout_line(&ctx, &theme::SMALL_STRONG, AUDIO_ERROR, he::FG);
        let look = TextButtonLook::retry_pill();
        let size = widgets::text_button_size(&ctx, &look, RETRY);
        // In a narrow header (an hour-long song at the minimum window) the
        // message gives way and Retry stays (review 2026-11-29); its tooltip
        // then carries the message.
        let room = rect.right() - hd::PADDING_X - bar_x - he::BAR_WIDTH - he::BAR_GAP;
        let fits = g.rect.width().ceil() + he::RETRY_GAP + size.x <= room;
        let gw = if fits { g.rect.width().ceil() } else { 0.0 };
        let msg = Rect::from_min_size(
            pos2(
                bar_x + he::BAR_WIDTH + he::BAR_GAP,
                rect.center().y - heights::ERROR / 2.0,
            ),
            vec2(gw, heights::ERROR),
        );
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(bar_x, msg.top()),
                pos2(bar_x + he::BAR_WIDTH, msg.bottom()),
            ),
            0,
            he::BAR_COLOR,
        );
        let retry_x = if fits {
            widgets::text_node_colored(ui, msg, g, Align2::LEFT_TOP, he::FG);
            msg.right() + he::RETRY_GAP
        } else {
            msg.left()
        };
        let rr = Rect::from_min_size(pos2(retry_x, rect.center().y - size.y / 2.0), size);
        let resp = widgets::text_button(ui, &look, RETRY, Some(rr));
        let resp = if fits {
            resp
        } else {
            resp.on_hover_text(AUDIO_ERROR)
        };
        out.retry = resp.clicked() && pv_state.idle;
        used = rr.right();
    }
    // "Preview · PC only", right-aligned at 75 %; it gives way to the
    // failure line when the header is too narrow for both.
    let color = pv::COLOR.gamma_multiply(pv::OPACITY);
    let galley = paint::layout_line(&ctx, &theme::PREVIEW_LABEL, PREVIEW, color);
    let pw = galley.rect.width().ceil();
    let prect = Rect::from_min_size(
        pos2(
            rect.right() - hd::PADDING_X - pw,
            rect.center().y - heights::PREVIEW / 2.0,
        ),
        vec2(pw, heights::PREVIEW),
    );
    if prect.left() >= used + pv::GROUP_GAP {
        widgets::text_node_colored(ui, prect, galley, Align2::LEFT_TOP, color);
    }
}

/// The Roll / Staff toggle from `x`; returns its right edge. Roll is
/// active, Staff disabled (Epic 9); neither is focusable (D3).
fn toggle(ui: &mut Ui, header: Rect, x: f32) -> f32 {
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    let h = heights::SEGMENT + 2.0 * st::PADDING_Y;
    let top = (header.center().y - h / 2.0).round();
    let mut right = x;
    for (i, label) in [ROLL, STAFF].into_iter().enumerate() {
        let active = i == 0;
        let fg = if active { st::ACTIVE_FG } else { st::FG };
        let galley = paint::layout_line(&ctx, &theme::SEGMENT, label, fg);
        let w = galley.rect.width().ceil() + 2.0 * st::PADDING_X;
        let seg = Rect::from_min_size(pos2(right, top), vec2(w, h));
        let rad = st::RADIUS as u8;
        let corners = if active {
            egui::CornerRadius {
                nw: rad,
                sw: rad,
                ne: 0,
                se: 0,
            }
        } else {
            egui::CornerRadius {
                nw: 0,
                sw: 0,
                ne: rad,
                se: rad,
            }
        };
        let mut painter = ui.painter().clone();
        if !active {
            painter.set_opacity(st::DISABLED_OPACITY);
        }
        if active {
            painter.rect_filled(seg, corners, st::ACTIVE_FILL);
        } else {
            painter.rect_stroke(
                seg,
                corners,
                paint::stroke(st::BORDER, st::BORDER_COLOR, ppp),
                StrokeKind::Inside,
            );
        }
        let text = Rect::from_min_size(
            pos2(seg.left() + st::PADDING_X, seg.top() + st::PADDING_Y),
            vec2(galley.rect.width().ceil(), heights::SEGMENT),
        );
        painter.galley(text.min, galley, fg);
        let resp = ui.allocate_rect(seg, Sense::hover());
        resp.widget_info(|| {
            if active {
                egui::WidgetInfo::selected(egui::Role::Button, true, true, label)
            } else {
                egui::WidgetInfo::labeled(egui::Role::Button, false, label)
            }
        });
        right = seg.right();
    }
    right
}

fn empty_state(ui: &mut Ui, card: Rect, hovering: bool, out: &mut NoteViewOutput) {
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    let title = paint::layout_line(&ctx, &theme::DROP_TITLE, DROP_TITLE, theme::INK);
    let label = paint::layout_line(
        &ctx,
        &theme::LABEL,
        &EXAMPLES_LABEL.to_uppercase(),
        theme::INK_SOFT,
    );
    let chip = TextButtonLook::example_chip();
    let chip_h = widgets::text_button_size(&ctx, &chip, "Ode").y;
    let (zone, group) = empty_layout(card, heights::DROP_TITLE, heights::LABEL, chip_h);
    let border = if hovering {
        dz::BORDER_HOVER
    } else {
        dz::BORDER_COLOR
    };
    paint::paint_dashed_rect(
        ui.painter(),
        zone.shrink(dz::BORDER / 2.0),
        dz::RADIUS,
        paint::stroke(dz::BORDER, border, ppp),
        dz::DASH,
        dz::DASH_GAP,
    );
    let mut y = zone.top() + dz::PADDING_TOP;
    let icon = Rect::from_min_size(
        pos2(zone.center().x - dz::ICON_WIDTH / 2.0, y),
        vec2(dz::ICON_WIDTH, dz::ICON_HEIGHT),
    );
    paint::paint_drop_icon(ui.painter(), icon, dz::ICON_COLOR, ppp);
    y += dz::ICON_HEIGHT + dz::TITLE_GAP_TOP;
    let trect = Rect::from_min_size(
        pos2((zone.center().x - title.rect.width() / 2.0).round(), y),
        vec2(title.rect.width().ceil(), heights::DROP_TITLE),
    );
    y += heights::DROP_TITLE + dz::TITLE_GAP_BOTTOM;
    widgets::text_node_colored(ui, trect, title, Align2::LEFT_TOP, theme::INK);
    let open = TextButtonLook::parchment_ink();
    let size = widgets::text_button_size(&ctx, &open, super::song_panel::OPEN);
    let brect = Rect::from_min_size(pos2((zone.center().x - size.x / 2.0).round(), y), size);
    out.open = widgets::text_button(ui, &open, super::song_panel::OPEN, Some(brect)).clicked();

    // The examples group.
    let lrect = Rect::from_min_size(group.min, vec2(label.rect.width().ceil(), heights::LABEL));
    widgets::text_node_colored(ui, lrect, label, Align2::LEFT_TOP, theme::INK_SOFT);
    let mut x = group.left();
    let mut cy = lrect.bottom() + dz::LABEL_GAP;
    for (i, e) in EXAMPLES.iter().enumerate() {
        let s = widgets::text_button_size(&ctx, &chip, e.title);
        if x + s.x > group.right() && x > group.left() {
            x = group.left();
            cy += s.y + theme::components::example_chip::GAP;
        }
        let r = Rect::from_min_size(pos2(x, cy), s);
        if widgets::text_button(ui, &chip, e.title, Some(r)).clicked() {
            out.example = Some(i);
        }
        x += s.x + theme::components::example_chip::GAP;
    }
}

/// The banner; returns whether Dismiss was activated.
fn banner(ui: &mut Ui, card: Rect, text: &str) -> bool {
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    let max_w = (card.width() - 2.0 * bd::INSET_X - 2.0 * bd::PADDING_X).max(1.0);
    let galley = paint::layout(
        &ctx,
        &theme::BANNER_TEXT,
        text,
        bd::FOREGROUND,
        max_w,
        Align::Center,
    );
    let rect = banner_rect(card, galley.rect.height());
    // The banner takes the clicks over its area: a chip or button under it
    // never fires (its own Dismiss, added later, sits on top).
    let _ = ui.allocate_rect(rect, Sense::CLICK);
    let painter = ui.painter();
    painter.rect_filled(rect, theme::corner(bd::RADIUS), bd::FILL);
    painter.rect_stroke(
        rect,
        theme::corner(bd::RADIUS),
        paint::stroke(bd::BORDER, bd::BORDER_COLOR, ppp),
        StrokeKind::Inside,
    );
    // The name tab, 13 pt above the top edge.
    let tab_text = paint::layout_line(&ctx, &theme::PANEL_TAB, BANNER_TAB, bd::TAB_FOREGROUND);
    let tab = Rect::from_min_size(
        pos2(rect.left() + bd::TAB_LEFT, rect.top() - bd::TAB_RISE),
        vec2(
            tab_text.rect.width() + 2.0 * bd::TAB_PADDING_X,
            tab_text.rect.height(),
        ),
    );
    painter.rect_filled(tab, theme::corner(bd::TAB_RADIUS), bd::TAB_FILL);
    painter.rect_stroke(
        tab,
        theme::corner(bd::TAB_RADIUS),
        paint::stroke(1.0, bd::TAB_BORDER_COLOR, ppp),
        StrokeKind::Inside,
    );
    let tab_rect = Rect::from_min_size(
        pos2(tab.left() + bd::TAB_PADDING_X, tab.top()),
        tab_text.rect.size(),
    );
    widgets::text_node_colored(ui, tab_rect, tab_text, Align2::LEFT_TOP, bd::TAB_FOREGROUND);
    // The text, centred.
    let trect = Rect::from_min_size(
        pos2(
            rect.left() + bd::PADDING_X,
            rect.top() + bd::PADDING_TOP + bd::TEXT_GAP_TOP,
        ),
        vec2(max_w, galley.rect.height()),
    );
    let text_bottom = trect.bottom();
    widgets::text_node_colored(ui, trect, galley, Align2::CENTER_TOP, bd::FOREGROUND);
    // Dismiss, centred.
    let look = TextButtonLook::banner_ghost();
    let size = widgets::text_button_size(&ctx, &look, DISMISS);
    let brect = Rect::from_min_size(
        pos2(
            rect.center().x - size.x / 2.0,
            text_bottom + bd::TEXT_GAP_BOTTOM,
        ),
        size,
    );
    let dismissed = widgets::text_button(ui, &look, DISMISS, Some(brect)).clicked();
    // The ▾ centred on the bottom edge.
    let c = bd::CHEVRON_SIZE;
    let chev = Rect::from_center_size(pos2(rect.center().x, rect.bottom()), vec2(c, c));
    symbols::paint_symbol(
        ui.painter(),
        chev,
        Symbol::ChevronDown,
        bd::TAB_BORDER_COLOR,
        ppp,
    );
    dismissed
}
