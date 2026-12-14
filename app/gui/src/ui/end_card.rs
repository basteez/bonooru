//! The end-of-song card (Story 6.7, UX-DR46; DESIGN.md › End-of-song card,
//! mock `.endcard`): over the note-view card only, after the banner. A
//! parchment card (`components.end-card`: about 440 pt wide, `rounded.lg`,
//! a `card-inset` Frame ring, the four corner brackets), its title "You
//! played <song>!" in `card-title` (the song name in `amber-ink`), the
//! detail line in `small` `ink-soft`, then Play again (ink fill) and Close
//! (ink outline), centred. Not modal: no scrim, no focus taken; Tab reaches
//! its buttons. It reports its actions with its seq, and whether the
//! pointer is over it (its timer pauses then; the timer itself runs in
//! `App::logic`, E4-A5). It makes no sound.

use egui::text::LayoutJob;
use egui::{Align, Align2, FontSelection, Rect, Sense, Ui, pos2, vec2};

use super::theme::{self, components::end_card as ec};
use super::widgets::{self, TextButtonLook};
use super::{paint, widgets::text_button_size};
use crate::endcard::{CLOSE, PLAY_AGAIN, TITLE_PREFIX, TITLE_SUFFIX};

/// What the card shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndCardView<'a> {
    /// The card's seq, reported back with its actions (E5-A4).
    pub seq: u64,
    /// The song's display name.
    pub song: &'a str,
    /// The detail line.
    pub detail: &'a str,
}

/// What the card reports for the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EndCardOutput {
    /// Play again was activated (the card's seq).
    pub again: Option<u64>,
    /// Close was activated (the card's seq).
    pub close: Option<u64>,
    /// The pointer is over the card (not under another layer).
    pub hovered: bool,
}

/// The id of the card's area (the click blocker and its AccessKit node).
#[must_use]
pub fn card_id() -> egui::Id {
    egui::Id::unique("end-card")
}

/// The id of Play again.
#[must_use]
pub fn again_id() -> egui::Id {
    egui::Id::unique("end-card-again")
}

/// The id of Close.
#[must_use]
pub fn close_id() -> egui::Id {
    egui::Id::unique("end-card-close")
}

/// The card's width in a note-view card `note_card` wide: [`ec::WIDTH`],
/// never wider than the note view minus its ring on both sides.
#[must_use]
pub fn width(note_card: Rect) -> f32 {
    ec::WIDTH.min(note_card.width() - 2.0 * ec::RING).max(1.0)
}

/// The card's rect for a title `title_h` high: centred horizontally on
/// `note_card`, its centre at [`ec::TOP_FRACTION`] of the card's height,
/// kept inside the note view with its ring.
#[must_use]
pub fn card_rect(note_card: Rect, title_h: f32) -> Rect {
    let w = width(note_card);
    let h = ec::PADDING_TOP
        + title_h
        + ec::TITLE_GAP
        + ec::DETAIL_HEIGHT
        + ec::DETAIL_GAP
        + theme::components::parchment_button::HEIGHT
        + ec::PADDING_BOTTOM;
    let cy = note_card.top() + note_card.height() * ec::TOP_FRACTION;
    let top = (cy - h / 2.0)
        .min(note_card.bottom() - ec::RING - h)
        .max(note_card.top() + ec::RING)
        .round();
    let left = (note_card.center().x - w / 2.0).round();
    Rect::from_min_size(pos2(left, top), vec2(w, h))
}

/// The title as one galley in two colours ("You played " and "!" in ink,
/// the song in `amber-ink`), wrapped at `wrap` and centred.
#[must_use]
pub fn title_galley(ctx: &egui::Context, song: &str, wrap: f32) -> std::sync::Arc<egui::Galley> {
    let style = ctx.global_style();
    let mut job = LayoutJob::default();
    for (text, color) in [
        (TITLE_PREFIX, ec::FOREGROUND),
        (song, ec::SONG_NAME),
        (TITLE_SUFFIX, ec::FOREGROUND),
    ] {
        theme::rich(&theme::CARD_TITLE, text)
            .color(color)
            .append_to(&mut job, &style, FontSelection::Default, Align::Min);
    }
    job.wrap = egui::text::TextWrapping::wrap_at_width(wrap);
    job.halign = Align::Center;
    ctx.fonts_mut(|f| f.layout_job(job))
}

/// Draws the card over `note_card` (after the note view and its banner).
pub fn show(ui: &mut Ui, note_card: Rect, view: &EndCardView<'_>) -> EndCardOutput {
    let mut out = EndCardOutput::default();
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    let inner = (width(note_card) - 2.0 * ec::PADDING_X).max(1.0);
    let title = title_galley(&ctx, view.song, inner);
    let title_h = ec::TITLE_HEIGHT.max(title.rect.height().ceil());
    let rect = card_rect(note_card, title_h);
    // The card takes the clicks over its area (and its ring): the Roll
    // under it never gets them; its buttons sit on top.
    let ring = rect.expand(ec::RING);
    let area = ui.interact(ring, card_id(), Sense::CLICK);
    let title_text = title.text().to_owned();
    area.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, &title_text));
    out.hovered = ui.rect_contains_pointer(ring);
    let painter = ui.painter().clone();
    painter.rect_filled(ring, theme::corner(ec::RADIUS + ec::RING), ec::RING_COLOR);
    painter.rect_filled(rect, theme::corner(ec::RADIUS), ec::FILL);
    paint::paint_corner_brackets(&painter, rect, theme::BRACKET, ppp);
    let mut y = rect.top() + ec::PADDING_TOP;
    let trect = Rect::from_min_size(pos2(rect.left() + ec::PADDING_X, y), vec2(inner, title_h));
    widgets::text_node_colored(ui, trect, title, Align2::CENTER_TOP, ec::FOREGROUND);
    y += title_h + ec::TITLE_GAP;
    let detail = paint::layout(
        &ctx,
        &theme::SMALL,
        view.detail,
        ec::DETAIL,
        inner,
        Align::Center,
    );
    let drect = Rect::from_min_size(
        pos2(rect.left() + ec::PADDING_X, y),
        vec2(inner, ec::DETAIL_HEIGHT),
    );
    widgets::text_node_colored(ui, drect, detail, Align2::CENTER_TOP, ec::DETAIL);
    y += ec::DETAIL_HEIGHT + ec::DETAIL_GAP;
    let ink = TextButtonLook::parchment_ink();
    let outline = TextButtonLook::parchment_outline();
    let again = text_button_size(&ctx, &ink, PLAY_AGAIN);
    let close = text_button_size(&ctx, &outline, CLOSE);
    let mut x = (rect.center().x - (again.x + ec::BUTTON_GAP + close.x) / 2.0).round();
    let arect = Rect::from_min_size(pos2(x, y), again);
    if widgets::text_button_with_id(ui, &ink, PLAY_AGAIN, arect, again_id()).clicked() {
        out.again = Some(view.seq);
    }
    x = arect.right() + ec::BUTTON_GAP;
    let crect = Rect::from_min_size(pos2(x, y), close);
    if widgets::text_button_with_id(ui, &outline, CLOSE, crect, close_id()).clicked() {
        out.close = Some(view.seq);
    }
    out
}
