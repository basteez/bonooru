//! The song rail (Story 5.12, UX-DR19, `components.song-rail`): the song
//! panel collapsed to a 48 pt column below 1280 pt. From the top: the
//! expand chevron, then four icon buttons (Open, Track, Transpose, Tempo)
//! whose tooltips carry the current values. Clicking one expands the panel
//! and focuses that control there (the app does it on the next frame).
//! Specified in `DESIGN.md` without a mock, like the compact gamepad.

use egui::{Id, Rect, Ui, pos2, vec2};

use super::song_panel::NO_SONG;
use super::symbols::Symbol;
use super::theme::components::song_rail as sr;
use super::widgets::{self, IconButton};
use crate::song::{self, Settings, Song};

/// What the rail and the collapse chevron can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RailItem {
    /// The expand chevron (focus goes to the panel's collapse chevron).
    Chevron,
    /// Open (focus goes to the Open… pill; no file dialog).
    Open,
    /// Track (focus goes to the track picker).
    Track,
    /// Transpose (focus goes to the "Auto" stepper button).
    Transpose,
    /// Tempo (focus goes to the BPM field).
    Tempo,
}

impl RailItem {
    /// The four icon buttons, top to bottom.
    pub const BUTTONS: [Self; 4] = [Self::Open, Self::Track, Self::Transpose, Self::Tempo];

    /// The node name (words only).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Chevron => EXPAND,
            Self::Open => "Open",
            Self::Track => "Track",
            Self::Transpose => "Transpose",
            Self::Tempo => "Tempo",
        }
    }

    const fn symbol(self) -> Symbol {
        match self {
            Self::Chevron => Symbol::TriangleRight,
            Self::Open => Symbol::Folder,
            Self::Track => Symbol::Tracks,
            Self::Transpose => Symbol::Transpose,
            Self::Tempo => Symbol::Metronome,
        }
    }
}

/// The expand chevron's node name.
pub const EXPAND: &str = "Expand song panel";
/// The panel's collapse chevron's node name.
pub const COLLAPSE: &str = "Collapse song panel";
/// Why Track, Transpose and Tempo are off with no song.
pub const NEEDS_SONG: &str = "Load a song first.";
/// The Track tooltip's value when the song names no track (never "Track: "
/// with nothing after it).
pub const NO_TRACK: &str = "none";
/// Why Track is off for a text score.
pub const ONE_TRACK: &str = "A text score has one track.";

/// What the rail shows.
#[derive(Clone, Copy, Debug, Default)]
pub struct RailView<'a> {
    pub song: Option<&'a Song>,
    /// The transpose and tempo last asked for.
    pub settings: Settings,
    /// Focus the expand chevron in this frame (the panel was collapsed with
    /// the focus inside it).
    pub focus_chevron: bool,
}

/// What the rail reports for the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RailOutput {
    /// The chevron or an icon was activated: expand, then focus its target.
    pub expand: Option<RailItem>,
}

/// The rail's rects in the song region `rect` (a pure function, G.39): the
/// expand chevron 12 pt from the top, then the four buttons 12 pt under it,
/// 8 pt apart, all centred in the column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailLayout {
    pub chevron: Rect,
    pub buttons: [Rect; 4],
}

/// The layout of the rail in `rect`.
#[must_use]
pub fn layout(rect: Rect) -> RailLayout {
    let cx = rect.center().x;
    let chevron = Rect::from_center_size(
        pos2(cx, rect.top() + sr::PADDING_TOP + sr::CHEVRON / 2.0),
        vec2(sr::CHEVRON, sr::CHEVRON),
    );
    let first = chevron.bottom() + sr::GAP;
    let buttons = std::array::from_fn(|i| {
        Rect::from_min_size(
            pos2(
                cx - sr::BUTTON / 2.0,
                first + i as f32 * (sr::BUTTON + sr::BUTTON_GAP),
            ),
            vec2(sr::BUTTON, sr::BUTTON),
        )
    });
    RailLayout { chevron, buttons }
}

/// The expand chevron's id.
#[must_use]
pub fn expand_id() -> Id {
    Id::unique("song-rail-expand")
}

/// An icon button's id.
#[must_use]
pub fn button_id(item: RailItem) -> Id {
    Id::unique(("song-rail", item.name()))
}

/// Whether `item` can be clicked for `view`, and its tooltip (the value,
/// or why it is off).
#[must_use]
pub fn state(item: RailItem, view: &RailView<'_>) -> (bool, String) {
    let Some(song) = view.song else {
        return match item {
            RailItem::Chevron => (true, EXPAND.to_owned()),
            RailItem::Open => (true, NO_SONG.to_owned()),
            _ => (false, NEEDS_SONG.to_owned()),
        };
    };
    let s = view.settings;
    match item {
        RailItem::Chevron => (true, EXPAND.to_owned()),
        RailItem::Open => (true, song.file.clone()),
        RailItem::Track if song.rows.is_empty() => (false, ONE_TRACK.to_owned()),
        RailItem::Track => (
            true,
            format!(
                "Track: {}",
                song.track_label()
                    .filter(|l| !l.trim().is_empty())
                    .unwrap_or_else(|| NO_TRACK.to_owned())
            ),
        ),
        RailItem::Transpose => {
            let shift = s.transpose.unwrap_or(song.fit.auto_shift);
            let auto = if s.transpose.is_none() { " (auto)" } else { "" };
            (
                true,
                format!("Transpose: {}{auto}", song::transpose_text(shift)),
            )
        }
        RailItem::Tempo => (
            true,
            format!(
                "Tempo: {} % \u{b7} {} BPM",
                s.tempo_pct,
                song::bpm_for(song.base.tempo_bpm, s.tempo_pct)
            ),
        ),
    }
}

/// Draws the rail over `rect` (the song region, already filled with
/// `panel`).
pub fn show(ui: &mut Ui, rect: Rect, view: &RailView<'_>) -> RailOutput {
    let mut out = RailOutput::default();
    let lay = layout(rect);
    let chevron = widgets::icon_button(
        ui,
        lay.chevron,
        expand_id(),
        &IconButton {
            symbol: RailItem::Chevron.symbol(),
            icon: sr::CHEVRON_ICON,
            idle: sr::CHEVRON_COLOR,
            active: sr::CHEVRON_COLOR,
            name: EXPAND,
            tooltip: None,
            enabled: true,
        },
    );
    if view.focus_chevron {
        chevron.request_focus();
    }
    if chevron.clicked() {
        out.expand = Some(RailItem::Chevron);
    }
    for (item, r) in RailItem::BUTTONS.iter().zip(lay.buttons) {
        let (enabled, tip) = state(*item, view);
        let resp = widgets::icon_button(
            ui,
            r,
            button_id(*item),
            &IconButton {
                symbol: item.symbol(),
                icon: sr::ICON_SIZE,
                idle: sr::ICON,
                active: sr::ICON_ACTIVE,
                name: item.name(),
                tooltip: Some(&tip),
                enabled,
            },
        );
        if enabled && resp.clicked() {
            out.expand = Some(*item);
        }
    }
    out
}
