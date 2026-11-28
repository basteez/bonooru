//! The song panel (Story 5.7, UX-DR14, UX-DR15, UX-DR47): the "Song" tab,
//! the file row (♪ + the file name, or "No song loaded", and the Open…
//! pill), the track picker for a MIDI file and the footer hint. Story 5.10
//! adds the transpose and tempo controls under the picker.

use egui::{Align2, Rect, Ui, UiBuilder, pos2, vec2};

use super::paint;
use super::symbols::{self, Symbol};
use super::theme::{self, components::panel_tab, components::song_panel as sp};
use super::widgets::{self, TextButtonLook};
use crate::song::Song;

/// What the panel shows.
#[derive(Clone, Copy, Debug)]
pub struct SongPanelView<'a> {
    pub song: Option<&'a Song>,
    /// The mapping profile is a user copy (D8: "Custom"), else the bundled
    /// default ("Default").
    pub custom_profile: bool,
}

/// What the panel reports for the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SongPanelOutput {
    /// The Open… pill was activated.
    pub open: bool,
    /// A track-picker row was chosen.
    pub track: Option<usize>,
}

/// The footer hint (D8, `DESIGN.md:710` draft).
#[must_use]
pub fn hint_text(custom_profile: bool) -> &'static str {
    if custom_profile {
        "Mapping profile: Custom \u{b7} Switch 2"
    } else {
        "Mapping profile: Default \u{b7} Switch 2"
    }
}

/// The text of the empty file row.
pub const NO_SONG: &str = "No song loaded";
/// The Open… label (pill and empty state).
pub const OPEN: &str = "Open\u{2026}";

/// Fixed line heights for the layout (whole points, at least every
/// galley's height at pixel densities 1–2, G.28), so nothing moves with the
/// density (G.1).
pub mod heights {
    /// The tab label (`panel-tab`), as the gamepad panel's.
    pub const TAB: f32 = crate::ui::gamepad::TAB_TEXT_HEIGHT;
    /// The file row's text (`filename` or `body`).
    pub const FILE: f32 = 21.0;
    /// A label (`label`).
    pub const LABEL: f32 = 16.0;
    /// The footer hint.
    pub const HINT: f32 = 17.0;
}

/// Draws the panel over `rect` (the song region).
pub fn show(ui: &mut Ui, rect: Rect, view: &SongPanelView<'_>) -> SongPanelOutput {
    let mut out = SongPanelOutput::default();
    let inner = Rect::from_min_max(
        pos2(rect.left() + sp::PADDING_X, rect.top() + sp::PADDING_Y),
        pos2(rect.right() - sp::PADDING_X, rect.bottom() - sp::PADDING_Y),
    );
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    // The tab: parchment, ink text, top corners rounded, over a 1 pt rim
    // underline across the panel.
    let tab_galley = paint::layout_line(&ctx, &theme::PANEL_TAB, "Song", panel_tab::FOREGROUND);
    let tab = Rect::from_min_size(
        inner.min,
        vec2(
            tab_galley.rect.width().ceil() + 2.0 * panel_tab::PADDING_X,
            heights::TAB + panel_tab::PADDING_TOP,
        ),
    );
    let r = theme::corner(panel_tab::RADIUS);
    ui.painter().rect_filled(
        tab,
        egui::CornerRadius { sw: 0, se: 0, ..r },
        panel_tab::FILL,
    );
    let underline_y = tab.bottom() + panel_tab::UNDERLINE / 2.0;
    ui.painter().line_segment(
        [
            pos2(inner.left(), underline_y),
            pos2(inner.right(), underline_y),
        ],
        paint::stroke(panel_tab::UNDERLINE, panel_tab::UNDERLINE_COLOR, ppp),
    );
    let text_rect = Rect::from_min_size(
        pos2(
            tab.left() + panel_tab::PADDING_X,
            tab.top() + panel_tab::PADDING_TOP,
        ),
        vec2(tab_galley.rect.width().ceil(), heights::TAB),
    );
    widgets::text_node_colored(
        ui,
        text_rect,
        tab_galley,
        Align2::LEFT_TOP,
        panel_tab::FOREGROUND,
    );

    // The file row: name (or "No song loaded") left, Open… pill right.
    let pill = TextButtonLook::button_small();
    let pill_size = widgets::text_button_size(&ctx, &pill, OPEN);
    let row_top = tab.bottom() + panel_tab::UNDERLINE + sp::FILE_GAP;
    let name_galley = match view.song {
        Some(s) => paint::layout_line(&ctx, &theme::FILENAME, &s.file, theme::PARCHMENT),
        None => paint::layout_line(&ctx, &theme::BODY, NO_SONG, theme::TEXT_MUTED),
    };
    let row_h = pill_size.y.max(heights::FILE);
    let pill_rect = Rect::from_min_size(
        pos2(
            inner.right() - pill_size.x,
            row_top + (row_h - pill_size.y) / 2.0,
        ),
        pill_size,
    );
    let mut x = inner.left();
    if view.song.is_some() {
        let side = theme::FILENAME.size;
        let note = Rect::from_min_size(pos2(x, row_top + (row_h - side) / 2.0), vec2(side, side));
        symbols::paint_symbol(ui.painter(), note, Symbol::Note, theme::PARCHMENT, ppp);
        x += side + sp::NOTE_GAP;
    }
    let name_w = (pill_rect.left() - theme::spacing::S2 - x).max(0.0);
    let name_rect = Rect::from_min_size(
        pos2(x, row_top + (row_h - name_galley.rect.height()) / 2.0),
        vec2(
            name_galley.rect.width().min(name_w),
            name_galley.rect.height(),
        ),
    );
    let color = if view.song.is_some() {
        theme::PARCHMENT
    } else {
        theme::TEXT_MUTED
    };
    ui.scope_builder(UiBuilder::new().max_rect(name_rect), |ui| {
        ui.set_clip_rect(name_rect.intersect(ui.clip_rect()));
        widgets::text_node_colored(ui, name_rect, name_galley, Align2::LEFT_TOP, color);
    });
    out.open = widgets::text_button(ui, &pill, OPEN, Some(pill_rect)).clicked();

    // The track picker (MIDI only).
    let mut y = row_top + row_h;
    if let Some(song) = view.song.filter(|s| !s.rows.is_empty()) {
        y += sp::LABEL_GAP_TOP;
        let label = paint::layout_line(&ctx, &theme::LABEL, "TRACK", theme::TEXT_MUTED);
        let lrect = Rect::from_min_size(
            pos2(inner.left(), y),
            vec2(label.rect.width().ceil(), heights::LABEL),
        );
        y += heights::LABEL + sp::LABEL_GAP_BOTTOM;
        widgets::text_node_colored(ui, lrect, label, Align2::LEFT_TOP, theme::TEXT_MUTED);
        let rows: Vec<String> = song.rows.iter().map(crate::song::Row::label).collect();
        let picker_rect =
            Rect::from_min_max(pos2(inner.left(), y), pos2(inner.right(), inner.bottom()));
        ui.scope_builder(
            UiBuilder::new().max_rect(picker_rect).id_salt("track"),
            |ui| {
                let (_, chosen) = widgets::track_picker(ui, inner.width(), &rows, song.track);
                out.track = chosen;
            },
        );
    }

    // The footer hint, 12 pt above the panel's bottom, 14 pt in.
    let hint = hint_text(view.custom_profile);
    let color = theme::TEXT_MUTED.gamma_multiply(sp::HINT_OPACITY);
    let galley = paint::layout_line(&ctx, &theme::PANEL_HINT, hint, color);
    let hrect = Rect::from_min_size(
        pos2(
            rect.left() + sp::PADDING_X,
            rect.bottom() - sp::HINT_BOTTOM - heights::HINT,
        ),
        vec2(galley.rect.width().ceil(), heights::HINT),
    );
    widgets::text_node_colored(ui, hrect, galley, Align2::LEFT_TOP, color);
    out
}
