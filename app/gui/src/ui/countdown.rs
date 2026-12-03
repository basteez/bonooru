//! The countdown overlay (Story 6.4, UX-DR43; DESIGN.md › Countdown, mock
//! direction 3): over the note-view card only, the `countdown-veil`, the
//! numeral in `typography.countdown` (cream with a 2 pt `frame` outline of
//! 8 offset copies and a soft amber halo behind it) and the sub-line
//! "Starting from 0:12 · hands off the controller" 4 pt under it, the pair
//! centred in the card. The veil takes every click, drag and hover on the
//! card (never the focus); the scroll wheel still reaches the note view.

use egui::{Align2, Id, Rect, Sense, Ui, pos2, vec2};

use super::theme::{self, components::countdown as cd};
use super::{paint, widgets};

/// What the overlay shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountdownView {
    /// The numeral (`countdown_s`…1).
    pub numeral: u8,
    /// Where the Play starts, song µs (the sub-line).
    pub from_us: u64,
}

/// The veil's input blocker id.
#[must_use]
pub fn veil_id() -> Id {
    Id::unique("countdown-veil")
}

/// The 8 outline offsets of `width` (the compass directions).
#[must_use]
pub fn outline_offsets(width: f32) -> [egui::Vec2; cd::OUTLINE_COPIES] {
    [
        vec2(-width, 0.0),
        vec2(width, 0.0),
        vec2(0.0, -width),
        vec2(0.0, width),
        vec2(-width, -width),
        vec2(width, -width),
        vec2(-width, width),
        vec2(width, width),
    ]
}

/// Draws the overlay over `card` (the note-view card), after the note view.
pub fn show(ui: &mut Ui, card: Rect, view: &CountdownView) {
    // Clicks, drags and hovers on the card stop here (registered after the
    // note view, so on top); not focusable (no tab stop).
    let _ = ui.interact(card, veil_id(), Sense::CLICK | Sense::DRAG);
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    painter.rect_filled(card, theme::corner(cd::RADIUS), cd::VEIL);
    let numeral = paint::layout_line(
        &ctx,
        &theme::COUNTDOWN,
        &view.numeral.to_string(),
        cd::NUMERAL,
    );
    let sub = paint::layout_line(
        &ctx,
        &cd::SUB_STYLE,
        &crate::countdown::sub_line(view.from_us),
        cd::SUB,
    );
    let (nh, sh) = (numeral.rect.height(), sub.rect.height());
    let top = card.center().y - (nh + cd::SUB_GAP + sh) / 2.0;
    let num_rect = Rect::from_min_size(
        pos2(card.center().x - numeral.rect.width() / 2.0, top),
        numeral.rect.size(),
    );
    let sub_rect = Rect::from_min_size(
        pos2(
            card.center().x - sub.rect.width() / 2.0,
            num_rect.bottom() + cd::SUB_GAP,
        ),
        sub.rect.size(),
    );
    let pos = num_rect.min - numeral.rect.min.to_vec2();
    paint::paint_text_halo(
        &painter,
        paint::ink_rect(&numeral, pos),
        cd::HALO_PAD,
        cd::HALO_BLUR,
        cd::HALO,
    );
    for d in outline_offsets(cd::OUTLINE_WIDTH) {
        painter.galley_with_override_text_color(pos + d, numeral.clone(), cd::OUTLINE);
    }
    widgets::text_node_colored(ui, num_rect, numeral, Align2::LEFT_TOP, cd::NUMERAL);
    widgets::text_node_colored(ui, sub_rect, sub, Align2::LEFT_TOP, cd::SUB);
}
