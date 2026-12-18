//! The main screen (UX-DR5): five regions filled in reading order, each a
//! scoped `Ui` over its rect (never egui panels). The status strip shows
//! the brand and the three LEDs (Story 4.5); the gamepad region shows the
//! gamepad panel (the compact grid below 1280 pt, Story 4.9), with the
//! gate's inline hint under the legend while the gamepad is blocked (Story
//! 4.6, 4.8); the bottom
//! bar shows Listen (Story 5.11), STOP and the safety note, its Play slots
//! reserved and empty (Story 4.7); the song panel and the note view show
//! the loaded song or the empty state (Story 5.7). Below 1280 pt the song
//! region can be the 48 pt song rail instead of the panel (Story 5.12).

use egui::{Rect, Stroke, Ui, UiBuilder, pos2};

use super::gamepad::Variant;
use super::gamepad::{self, PadInput, PadView, TextHeights};
use super::layout::{RegionId, regions, regions_with, song_rail_shown};
use super::note_view::{self, NoteViewOutput};
use super::song_panel::{self, SongPanelOutput};
use super::song_rail::{self, RailItem, RailOutput};
use super::{bottom_bar, paint, status_strip, theme};
use crate::gating::Gate;
use crate::leds::Leds;
use crate::song::Song;

/// Draws the main screen over `ui.max_rect()`, the status strip showing
/// `leds` and the gamepad region the pad of `pad` (its hint from
/// `gate.gamepad` when `pad.hint` is not set by the caller). The status
/// region comes first, so its LEDs are first in the tab order; the bottom
/// bar comes last, so STOP is last.
pub fn show(ui: &mut Ui, leds: &Leds, gate: &Gate, pad: &PadView) -> MainOutput {
    show_with(ui, leds, gate, pad, &SongView::default())
}

/// What the song panel and the note view show (Story 5.7).
#[derive(Clone, Copy, Debug, Default)]
pub struct SongView<'a> {
    pub song: Option<&'a Song>,
    /// The banner up, if any (Story 5.7, 6.6).
    pub banner: Option<note_view::BannerView<'a>>,
    /// The end-of-song card up, if any (Story 6.7).
    pub end_card: Option<super::end_card::EndCardView<'a>>,
    /// A file hovers the window.
    pub hovering: bool,
    /// The mapping profile is a user copy.
    pub custom_profile: bool,
    /// The Roll's data, view and the shared cursor (Story 5.8).
    pub roll: Option<&'a crate::ui::roll::RollSong>,
    pub view: crate::ui::roll::RollView,
    pub cursor_us: u64,
    /// The transpose and tempo last asked for, and the BPM draft (Story
    /// 5.10).
    pub settings: crate::song::Settings,
    pub bpm_draft: Option<crate::ui::song_panel::BpmDraft>,
    /// The PC preview (Story 5.11).
    pub preview: PreviewView<'a>,
    /// Play from cursor (Story 6.2).
    pub play_cursor: bottom_bar::PlayButtonView<'a>,
    /// Play from start (Story 6.1).
    pub play_start: bottom_bar::PlayButtonView<'a>,
    /// The owner collapsed the song panel (Story 5.12): the rail shows
    /// below 1280 pt, the full panel from 1280 pt up.
    pub rail_collapsed: bool,
    /// The control to focus in this frame: in the panel, the one a rail
    /// icon stands for (`Chevron`: the collapse chevron); on the rail,
    /// `Chevron` is the expand chevron.
    pub focus: Option<RailItem>,
    /// A countdown runs or a play is not idle (Story 6.4 D8): the song
    /// panel is drawn disabled.
    pub locked: bool,
    /// STOP's live look (Story 6.4 D7).
    pub stop_live: bool,
    /// The countdown overlay over the note-view card, while one runs
    /// (Story 6.4 D6).
    pub countdown: Option<super::countdown::CountdownView>,
    /// The play's song position while a play is not idle (Story 6.5): the
    /// playhead and the header time, and the Roll follows it.
    pub play_head_us: Option<u64>,
    /// The Settings gear is disabled (while a play is not idle, Story 6.5).
    pub gear_locked: bool,
}

/// What the preview controls show (Story 5.11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PreviewView<'a> {
    /// A preview can start (a song is loaded).
    pub allowed: bool,
    /// Nothing is starting, playing or stopping (▶ can start).
    pub idle: bool,
    /// It plays (the audio thread said so): ■ is on, Listen is toggled.
    pub playing: bool,
    /// The playhead while it plays (the audio clock).
    pub playhead_us: Option<u64>,
    /// The audio failure for the header line.
    pub error: Option<&'a str>,
}

/// [`show`] with the song panel and the note view's content (Story 5.7).
pub fn show_with(
    ui: &mut Ui,
    leds: &Leds,
    gate: &Gate,
    pad: &PadView,
    song: &SongView<'_>,
) -> MainOutput {
    let mut out = MainOutput::default();
    let content = ui.max_rect();
    ui.painter()
        .rect_filled(content, theme::corner(0.0), theme::FRAME);
    let r = regions_with(content, song.rail_collapsed);
    let rail = song_rail_shown(content, song.rail_collapsed);
    for (id, rect) in r.in_reading_order() {
        let card = r.note_card;
        ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt(id.name()), |ui| {
            paint_region(ui, id, rect, card);
            if id == RegionId::Status {
                out.status = status_strip::show_with(ui, rect, leds, !song.gear_locked);
            }
            if id == RegionId::Song && rail {
                out.rail = song_rail::show(
                    ui,
                    rect,
                    &song_rail::RailView {
                        song: song.song,
                        settings: song.settings,
                        focus_chevron: song.focus == Some(RailItem::Chevron),
                    },
                );
            } else if id == RegionId::Song {
                out.song_panel = song_panel::show(
                    ui,
                    rect,
                    &song_panel::SongPanelView {
                        song: song.song,
                        custom_profile: song.custom_profile,
                        settings: song.settings,
                        songs: song.roll.map_or(0, |r| r.groups.len()),
                        bpm_draft: song.bpm_draft,
                        compact: crate::ui::layout::is_compact(content),
                        focus: song.focus,
                        locked: song.locked,
                    },
                );
            }
            if id == RegionId::NoteView {
                out.note_view = note_view::show(
                    ui,
                    card,
                    &note_view::NoteViewView {
                        song: song.song,
                        hovering: song.hovering,
                        banner: song.banner,
                        roll: song.roll,
                        view: song.view,
                        cursor_us: song.cursor_us,
                        // The play's position wins (no preview runs while a
                        // play is not idle, Story 6.1 D12).
                        preview: PreviewView {
                            playhead_us: song.play_head_us.or(song.preview.playhead_us),
                            ..song.preview
                        },
                        end_card: song.end_card,
                    },
                );
                // Over the note view only, after it (on top in hit-testing).
                if let Some(cd) = song.countdown {
                    super::countdown::show(ui, card, &cd);
                }
            }
            if id == RegionId::Gamepad {
                let mut view = *pad;
                // The one compact threshold (review 2026-11-28).
                view.variant = Variant::for_content(content);
                view.enabled = view.enabled && gate.gamepad_enabled();
                if view.hint.is_none() {
                    view.hint = gate.gamepad.map(|b| b.gamepad_hint());
                }
                out.pad = gamepad::show(ui, rect, &view);
            }
            if id == RegionId::Bottom {
                let bar = bottom_bar::show(
                    ui,
                    rect,
                    &bottom_bar::BarView {
                        play_cursor: song.play_cursor,
                        play_start: song.play_start,
                        listen_enabled: song.preview.allowed,
                        listen_playing: song.preview.playing,
                        stop_live: song.stop_live,
                    },
                );
                out.stop_clicked = bar.stop_clicked;
                out.listen_clicked = bar.listen_clicked;
                out.play_start_clicked = bar.play_start_clicked;
                out.play_cursor_clicked = bar.play_cursor_clicked;
            }
        });
    }
    out
}

/// What the main screen reports for the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MainOutput {
    /// STOP was activated (click, Enter with focus, AccessKit click).
    pub stop_clicked: bool,
    /// Listen was activated (Story 5.11).
    pub listen_clicked: bool,
    /// Play from start was activated (Story 6.1).
    pub play_start_clicked: bool,
    /// Play from cursor was activated (Story 6.2).
    pub play_cursor_clicked: bool,
    /// What the pointer did on the gamepad.
    pub pad: PadInput,
    /// The song panel's Open… and track choice (Story 5.7).
    pub song_panel: SongPanelOutput,
    /// The note view's Open…, example chips and banner (Story 5.7).
    pub note_view: NoteViewOutput,
    /// The song rail's expand requests (Story 5.12).
    pub rail: RailOutput,
    /// The status strip's gear (Story 5.13).
    pub status: status_strip::StatusOutput,
}

/// Where the gamepad hint goes for the main-screen content rect `content`
/// (Story 4.8: 8 pt under the legend, `ui::gamepad::layout`; Story 4.9: 8
/// pt under the compact grid when the content is narrower than 1280 pt).
/// The song rail (Story 5.12) never moves the gamepad region, so the hint
/// does not depend on it.
#[must_use]
pub fn hint_rect(ctx: &egui::Context, content: Rect) -> Rect {
    gamepad::hint_rect(
        regions(content).gamepad,
        TextHeights::measure(ctx),
        Variant::for_content(content),
    )
}

/// A 1 pt bottom hairline snapped to physical pixels: returns the line's
/// centre `y` and its width in points. The width is a whole number of
/// pixels (`round(ppp)`, at least 1) and the line ends exactly on the pixel
/// boundary nearest to `bottom`, so both of its edges fall on pixel
/// boundaries.
#[must_use]
pub fn hairline(bottom: f32, ppp: f32) -> (f32, f32) {
    let px = ppp.round().max(1.0);
    let bottom_px = (bottom * ppp).round();
    ((bottom_px - px / 2.0) / ppp, px / ppp)
}

fn paint_region(ui: &Ui, id: RegionId, rect: Rect, card: Rect) {
    let painter = ui.painter();
    let square = theme::corner(0.0);
    match id {
        RegionId::Status => {
            painter.rect_filled(rect, square, theme::PANEL_RAISED);
            // components.status-strip: 1 pt rim-soft bottom hairline, inside
            // the strip, snapped to whole physical pixels (crisp at any ppp).
            let (y, width) = hairline(rect.bottom(), ui.ctx().pixels_per_point());
            painter.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(width, theme::RIM_SOFT),
            );
        }
        RegionId::Bottom => {
            painter.rect_filled(rect, square, theme::PANEL_RAISED);
        }
        RegionId::Song | RegionId::Gamepad => {
            painter.rect_filled(rect, square, theme::PANEL);
        }
        RegionId::NoteView => {
            painter.rect_filled(rect, square, theme::FRAME);
            painter.rect_filled(card, theme::corner(theme::rounded::XL), theme::PARCHMENT);
            // UX-DR4: the card's four corner brackets (Story 4.3).
            paint::paint_corner_brackets(
                painter,
                card,
                theme::BRACKET,
                ui.ctx().pixels_per_point(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::hairline;

    #[test]
    fn hairline_edges_fall_on_pixel_boundaries() {
        for ppp in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 3.0] {
            for bottom in [44.0_f32, 44.3, 100.5] {
                let (y, w) = hairline(bottom, ppp);
                for edge in [(y - w / 2.0) * ppp, (y + w / 2.0) * ppp] {
                    assert!(
                        (edge - edge.round()).abs() < 1e-3,
                        "ppp {ppp}, bottom {bottom}: edge at {edge} px"
                    );
                }
                assert!(w * ppp >= 1.0 - 1e-6, "at least one pixel wide");
                assert!(
                    (y + w / 2.0 - bottom).abs() * ppp <= 0.5 + 1e-3,
                    "ends at the strip bottom"
                );
            }
        }
    }
}
