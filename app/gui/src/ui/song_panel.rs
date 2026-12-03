//! The song panel (Story 5.7, UX-DR14, UX-DR15, UX-DR47): the "Song" tab,
//! the file row (♪ + the file name, or "No song loaded", and the Open…
//! pill), the track picker for a MIDI file and the footer hint. Story 5.10
//! adds the transpose and tempo controls under the picker. Story 5.12 adds
//! the collapse chevron at the tab row's right end (compact windows only)
//! and the stable ids the song rail focuses.

use egui::{Align2, Id, Rect, Ui, UiBuilder, pos2, vec2};

use super::paint;
use super::song_rail::{self, RailItem};
use super::symbols::{self, Symbol};
use super::theme::{self, components::panel_tab, components::song_panel as sp};
use super::widgets::{self, TextButtonLook};
use crate::song::{self, Settings, Song, SongEdit};

/// What the panel shows.
#[derive(Clone, Copy, Debug)]
pub struct SongPanelView<'a> {
    pub song: Option<&'a Song>,
    /// The mapping profile is a user copy (D8: "Custom"), else the bundled
    /// default ("Default").
    pub custom_profile: bool,
    /// The transpose and tempo last asked for (Story 5.10).
    pub settings: Settings,
    /// The official-song groups the Roll draws (Story 5.10 AC 3).
    pub songs: usize,
    /// The BPM field's text while it is edited (D6).
    pub bpm_draft: Option<BpmDraft>,
    /// The content is compact: the tab row shows the collapse chevron
    /// (Story 5.12 AC 1, 2).
    pub compact: bool,
    /// Focus this control in this frame (Story 5.12 AC 4): the one a rail
    /// icon stands for, or the collapse chevron for the expand chevron.
    pub focus: Option<RailItem>,
    /// A countdown runs or a play is not idle (Story 6.4 D8): everything
    /// after the collapse chevron is drawn disabled (egui's fade, no widget
    /// interacts or takes the focus); the chevron still works.
    pub locked: bool,
}

/// What the panel reports for the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SongPanelOutput {
    /// The Open… pill was activated.
    pub open: bool,
    /// A track-picker row was chosen.
    pub track: Option<usize>,
    /// A transpose or tempo control asked for this edit (Story 5.10).
    pub edit: Option<SongEdit>,
    /// The BPM field's text while it has the focus, else `None`.
    pub bpm_draft: Option<BpmDraft>,
    /// The collapse chevron was activated (Story 5.12).
    pub collapse: bool,
    /// The keyboard focus is on a widget inside the panel at the end of the
    /// frame (a collapse then moves it to the rail's expand chevron).
    pub focus_inside: bool,
}

/// The collapse chevron's id (Story 5.12).
#[must_use]
pub fn collapse_id() -> Id {
    Id::unique("song-panel-collapse")
}

/// The Open… pill's id (Story 5.12 D6).
#[must_use]
pub fn open_pill_id() -> Id {
    Id::unique("song-panel-open")
}

/// The track picker's id (Story 5.12 D6).
#[must_use]
pub fn track_picker_id() -> Id {
    Id::unique("song-panel-track")
}

/// The collapse chevron's rect for the tab `tab` in the panel's inner rect
/// `inner`: 24 × 24 pt at the inner right edge, centred on the tab.
#[must_use]
pub fn collapse_rect(inner: Rect, tab: Rect) -> Rect {
    use super::theme::components::song_rail as sr;
    Rect::from_min_size(
        pos2(
            inner.right() - sr::CHEVRON,
            tab.center().y - sr::CHEVRON / 2.0,
        ),
        vec2(sr::CHEVRON, sr::CHEVRON),
    )
}

/// The BPM field's text while it is edited (Story 5.10 D6): digits only,
/// at most 4 (a base of 667 BPM and up reaches 1,000 at 150 %; review
/// 2026-11-29), empty allowed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BpmDraft {
    pub value: Option<u16>,
}

impl BpmDraft {
    /// The draft from the field's text (digits kept, at most 4).
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let digits: String = text
            .chars()
            .filter(char::is_ascii_digit)
            .take(BPM_DIGITS)
            .collect();
        Self {
            value: digits.parse().ok(),
        }
    }

    /// The text the field shows.
    #[must_use]
    pub fn text(self) -> String {
        self.value.map_or_else(String::new, |v| v.to_string())
    }
}

/// The BPM field's longest entry.
pub const BPM_DIGITS: usize = 4;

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
    /// The transpose value (`value-lg` 24 pt / 700).
    pub const VALUE_LG: f32 = 34.0;
    /// The tempo value (`value-md` 17 pt / 700).
    pub const VALUE_MD: f32 = 24.0;
    /// The auto chip's text (11.5 pt / 700).
    pub const CHIP: f32 = 16.0;
    /// One line of `small` (12.5 pt): the summary, the warning, the BPM
    /// caption, too-short.
    pub const SMALL: f32 = 18.0;
    /// The BPM field's text (14 pt / 700).
    pub const BPM: f32 = 20.0;
}

/// The transpose buttons: label (also the node name), shift delta; the
/// fifth is Auto (UX-DR16).
pub const STEPS: [(&str, i8); 4] = [
    ("\u{2212}12", -12),
    ("\u{2212}1", -1),
    ("+1", 1),
    ("+12", 12),
];
pub const AUTO: &str = "Auto";
pub const TRANSPOSE: &str = "Transpose";
pub const TEMPO: &str = "Tempo";
pub const DECREASE_TEMPO: &str = "Decrease tempo";
pub const INCREASE_TEMPO: &str = "Increase tempo";
pub const RESET_TEMPO: &str = "Reset tempo";
pub const RESET: &str = "Reset";
pub const BPM: &str = "BPM";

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
    // The collapse chevron (Story 5.12): compact windows only, after the
    // tab text and before the Open… pill in the tab order.
    if view.compact {
        use super::theme::components::song_rail as sr;
        let resp = widgets::icon_button(
            ui,
            collapse_rect(inner, tab),
            collapse_id(),
            &widgets::IconButton {
                symbol: Symbol::TriangleLeft,
                icon: sr::CHEVRON_ICON,
                idle: sr::CHEVRON_COLOR,
                active: sr::CHEVRON_COLOR,
                name: song_rail::COLLAPSE,
                tooltip: None,
                enabled: true,
            },
        );
        if view.focus == Some(RailItem::Chevron) {
            resp.request_focus();
        }
        out.collapse = resp.clicked();
    }
    if view.locked {
        ui.disable();
    }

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
    let pill_resp = widgets::text_button_with_id(ui, &pill, OPEN, pill_rect, open_pill_id());
    if view.focus == Some(RailItem::Open) {
        pill_resp.request_focus();
    }
    out.open = pill_resp.clicked();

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
        let bottom = ui
            .scope_builder(
                UiBuilder::new().max_rect(picker_rect).id_salt("track"),
                |ui| {
                    let (resp, chosen) = widgets::track_picker(
                        ui,
                        track_picker_id(),
                        inner.width(),
                        &rows,
                        song.track,
                    );
                    if view.focus == Some(RailItem::Track) {
                        resp.request_focus();
                    }
                    out.track = chosen;
                    resp.rect.bottom()
                },
            )
            .inner;
        y = bottom;
    }
    if let Some(song) = view.song {
        controls(ui, inner, y, song, view, &mut out);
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
    out.focus_inside = ctx
        .memory(egui::Memory::focused)
        .and_then(|id| ctx.read_response(id))
        .is_some_and(|r| rect.contains(r.rect.center()));
    out
}

/// A label ("TRANSPOSE", "TEMPO") at `y` after the 12 pt gap; returns the
/// y under it and its 4 pt gap.
fn label(ui: &mut Ui, x: f32, y: f32, text: &str) -> f32 {
    let y = y + sp::LABEL_GAP_TOP;
    let galley = paint::layout_line(
        ui.ctx(),
        &theme::LABEL,
        &text.to_uppercase(),
        theme::TEXT_MUTED,
    );
    let r = Rect::from_min_size(pos2(x, y), vec2(galley.rect.width().ceil(), heights::LABEL));
    widgets::text_node_colored(ui, r, galley, Align2::LEFT_TOP, theme::TEXT_MUTED);
    y + heights::LABEL + sp::LABEL_GAP_BOTTOM
}

/// The Story 5.10 blocks under the track picker (or the file row): the
/// transpose stepper with its auto chip and buttons, the fit summary, the
/// official-song warning, the tempo control with Reset and the BPM field,
/// and the too-short line.
fn controls(
    ui: &mut Ui,
    inner: Rect,
    y: f32,
    song: &Song,
    view: &SongPanelView<'_>,
    out: &mut SongPanelOutput,
) {
    use super::theme::components::{
        bpm_field as bf, chip_auto as ca, fit_warning as fw, song_controls as sc,
        stepper_button as sb,
    };
    use ocb_core::pipeline::SHIFT_MAX;
    let ctx = ui.ctx().clone();
    let x = inner.left();
    let settings = view.settings;
    // TRANSPOSE.
    let mut y = label(ui, x, y, TRANSPOSE);
    let shift = settings.transpose.unwrap_or(song.fit.auto_shift);
    let value = song::transpose_text(shift);
    let vg = paint::layout_line(&ctx, &theme::VALUE_LG, &value, theme::TEXT);
    let vr = Rect::from_min_size(pos2(x, y), vec2(vg.rect.width().ceil(), heights::VALUE_LG));
    widgets::text_node_colored(ui, vr, vg, Align2::LEFT_TOP, theme::TEXT);
    if shift == song.fit.auto_shift {
        let cg = paint::layout_line(&ctx, &theme::CHIP, "auto", ca::FG);
        let cw = cg.rect.width().ceil() + 2.0 * ca::PADDING_X;
        let ch = heights::CHIP + 2.0 * ca::PADDING_Y;
        // On the value's baseline: the chip's bottom near the value's.
        let cr = Rect::from_min_size(
            pos2(vr.right() + ca::GAP, (vr.bottom() - ch - 5.0).round()),
            vec2(cw, ch),
        );
        ui.painter()
            .rect_filled(cr, theme::corner(ca::RADIUS), ca::FILL);
        let tr = Rect::from_min_size(
            pos2(cr.left() + ca::PADDING_X, cr.top() + ca::PADDING_Y),
            vec2(cg.rect.width().ceil(), heights::CHIP),
        );
        widgets::text_node_colored(ui, tr, cg, Align2::LEFT_TOP, ca::FG);
    }
    y += heights::VALUE_LG + sb::ROW_GAP;
    // Five equal buttons across the width (AC 1; not floored, so Auto is
    // as wide as the others).
    let n = STEPS.len() as f32 + 1.0;
    let w = (inner.width() - sb::GAP * (n - 1.0)) / n;
    for (i, (text, delta)) in STEPS.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x + i as f32 * (w + sb::GAP), y), vec2(w, sb::HEIGHT));
        let to = i16::from(shift) + i16::from(*delta);
        let ok = (-i16::from(SHIFT_MAX)..=i16::from(SHIFT_MAX)).contains(&to);
        if widgets::stepper_button(ui, r, text, text, false, ok).clicked()
            && let Ok(to) = i8::try_from(to)
        {
            out.edit = Some(SongEdit::Transpose {
                from: settings.transpose,
                to: Some(to),
            });
        }
    }
    let ar = Rect::from_min_size(
        pos2(x + STEPS.len() as f32 * (w + sb::GAP), y),
        vec2(w, sb::HEIGHT),
    );
    let auto_on = settings.transpose.is_none();
    let auto = widgets::stepper_button(ui, ar, AUTO, AUTO, auto_on, true);
    if view.focus == Some(RailItem::Transpose) {
        auto.request_focus();
    }
    if auto.clicked() && !auto_on {
        out.edit = Some(SongEdit::Transpose {
            from: settings.transpose,
            to: None,
        });
    }
    y += sb::HEIGHT + sc::SUMMARY_GAP;
    // The fit summary, its counts bold. It wraps before a count, so a
    // count stays with its noun, and its node covers every line (review
    // 2026-11-29).
    let pieces = song::fit_summary(&song.fit, &song.compiled.report);
    let galleys: Vec<_> = pieces
        .iter()
        .map(|(text, bold)| {
            let (style, color) = if *bold {
                (&theme::SMALL_BOLD, sc::SUMMARY_BOLD)
            } else {
                (&theme::SMALL, sc::SUMMARY_FG)
            };
            (paint::layout_line(&ctx, style, text, color), color, *bold)
        })
        .collect();
    let mut placed = Vec::with_capacity(galleys.len());
    let (mut px, mut line) = (x, 0.0_f32);
    for (i, (g, color, bold)) in galleys.iter().enumerate() {
        if *bold {
            // A count and the pieces up to the next count move together.
            let chunk_w: f32 = galleys
                .iter()
                .skip(i)
                .enumerate()
                .take_while(|(k, p)| *k == 0 || !p.2)
                .map(|(_, p)| p.0.rect.width())
                .sum();
            if px + chunk_w > inner.right() && px > x {
                px = x;
                line += heights::SMALL;
            }
        }
        placed.push((pos2(px, y + line), g.clone(), *color));
        px += g.rect.width();
    }
    let summary_h = line + heights::SMALL;
    let summary_resp = ui.allocate_rect(
        Rect::from_min_size(pos2(x, y), vec2(inner.width(), summary_h)),
        egui::Sense::hover(),
    );
    let plain = song::plain(&pieces);
    summary_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &plain));
    for (pos, g, color) in placed {
        ui.painter().galley(pos, g, color);
    }
    y += summary_h;
    // The official-song warning.
    if view.songs > 0 {
        y += fw::GAP;
        let text = song::warning_text(view.songs);
        let wrap = inner.width() - fw::BORDER_LEFT - 2.0 * fw::PADDING_X;
        let g = paint::layout(
            &ctx,
            &theme::SMALL_STRONG,
            &text,
            fw::FG,
            wrap,
            egui::Align::Min,
        );
        let rows = g.rows.len().max(1) as f32;
        let r = Rect::from_min_size(
            pos2(x, y),
            vec2(inner.width(), rows * heights::SMALL + 2.0 * fw::PADDING_Y),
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
            vec2(wrap, rows * heights::SMALL),
        );
        widgets::text_node_colored(ui, tr, g, Align2::LEFT_TOP, fw::FG);
        y = r.bottom();
    }
    // TEMPO.
    let mut y = label(ui, x, y, TEMPO);
    let pct = settings.tempo_pct;
    let too_short = song.too_short_count();
    let row_mid = y + sb::SQUARE / 2.0;
    let minus = Rect::from_min_size(pos2(x, y), vec2(sb::SQUARE, sb::SQUARE));
    if widgets::stepper_button(
        ui,
        minus,
        "\u{2212}",
        DECREASE_TEMPO,
        false,
        pct > song::TEMPO_MIN,
    )
    .clicked()
    {
        out.edit = Some(SongEdit::Tempo {
            from: pct,
            to: pct.saturating_sub(song::TEMPO_STEP).max(song::TEMPO_MIN),
        });
    }
    let value = format!("{pct} %");
    let vcolor = if too_short > 0 {
        sc::TOO_SHORT
    } else {
        theme::TEXT
    };
    let vg = paint::layout_line(&ctx, &theme::VALUE_MD, &value, vcolor);
    let vw = vg.rect.width().ceil().max(sc::VALUE_MIN_WIDTH);
    let vr = Rect::from_min_size(
        pos2(
            minus.right() + sb::TEMPO_GAP,
            row_mid - heights::VALUE_MD / 2.0,
        ),
        vec2(vw, heights::VALUE_MD),
    );
    widgets::text_node_colored(ui, vr, vg, Align2::CENTER_TOP, vcolor);
    let plus = Rect::from_min_size(
        pos2(vr.right() + sb::TEMPO_GAP, y),
        vec2(sb::SQUARE, sb::SQUARE),
    );
    if widgets::stepper_button(ui, plus, "+", INCREASE_TEMPO, false, pct < song::TEMPO_MAX)
        .clicked()
    {
        out.edit = Some(SongEdit::Tempo {
            from: pct,
            to: (pct + song::TEMPO_STEP).min(song::TEMPO_MAX),
        });
    }
    let rg_w = paint::layout_line(&ctx, &theme::STEP_LABEL, RESET, theme::TEXT)
        .rect
        .width()
        .ceil();
    let reset = Rect::from_min_size(
        pos2(plus.right() + sb::TEMPO_GAP, y),
        vec2(rg_w + 2.0 * sb::PADDING_X, sb::SQUARE),
    );
    if widgets::stepper_button(
        ui,
        reset,
        RESET,
        RESET_TEMPO,
        false,
        pct != song::TEMPO_DEFAULT,
    )
    .clicked()
    {
        out.edit = Some(SongEdit::Tempo {
            from: pct,
            to: song::TEMPO_DEFAULT,
        });
    }
    // The BPM field with its caption: right-aligned on the tempo row when
    // it fits after Reset, else on a row of its own under it, from the
    // left edge (H.40: the 260 pt panel has no room for both).
    let field_h = heights::BPM + 2.0 * bf::PADDING_Y;
    let cap = paint::layout_line(&ctx, &theme::SMALL, BPM, bf::CAPTION);
    let cap_w = cap.rect.width().ceil();
    let group_w = cap_w + bf::GAP + bf::WIDTH;
    let fits = reset.right() + sb::TEMPO_GAP + group_w <= inner.right();
    let (group_left, bpm_mid) = if fits {
        (inner.right() - group_w, row_mid)
    } else {
        y += sb::SQUARE + sb::ROW_GAP;
        (x, y + sb::SQUARE / 2.0)
    };
    let cap_r = Rect::from_min_size(
        pos2(group_left, bpm_mid - heights::SMALL / 2.0),
        vec2(cap_w, heights::SMALL),
    );
    let field = Rect::from_min_size(
        pos2(cap_r.right() + bf::GAP, bpm_mid - field_h / 2.0),
        vec2(bf::WIDTH, field_h),
    );
    ui.painter().galley(cap_r.min, cap, bf::CAPTION);
    let ppp = ctx.pixels_per_point();
    ui.painter()
        .rect_filled(field, theme::corner(bf::RADIUS), bf::FILL);
    ui.painter().rect_stroke(
        field,
        theme::corner(bf::RADIUS),
        paint::stroke(bf::BORDER, bf::BORDER_COLOR, ppp),
        egui::StrokeKind::Inside,
    );
    let current = song::bpm_for(song.base.tempo_bpm, pct).to_string();
    let mut text = view
        .bpm_draft
        .map_or_else(|| current.clone(), BpmDraft::text);
    let edit_rect = field.shrink2(vec2(bf::PADDING_X, bf::PADDING_Y));
    let resp = ui
        .scope_builder(UiBuilder::new().max_rect(edit_rect).id_salt("bpm"), |ui| {
            ui.add_sized(
                edit_rect.size(),
                egui::TextEdit::singleline(&mut text)
                    .id_salt("bpm-field")
                    .frame(egui::Frame::NONE)
                    .font(theme::BPM_VALUE.font_id())
                    .text_color(bf::FG)
                    .char_limit(BPM_DIGITS)
                    .margin(vec2(0.0, 0.0)),
            )
        })
        .inner;
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(true, &current, &text, "");
        info.label = Some(BPM.to_owned());
        info.hint_text = None;
        info
    });
    if view.focus == Some(RailItem::Tempo) {
        resp.request_focus();
    }
    let draft = BpmDraft::from_text(&text);
    // Esc clears the focus too, but it is STOP, never a commit (E4-A5).
    let esc = super::keyboard::fresh_esc(&ctx);
    if resp.has_focus() {
        out.bpm_draft = Some(draft);
    } else if let Some(edit) = bpm_commit(
        resp.lost_focus(),
        view.bpm_draft.is_some(),
        esc,
        draft,
        song.base.tempo_bpm,
        pct,
    ) && out.edit.is_none()
    {
        // A stepper click in the same frame wins over the commit.
        out.edit = Some(edit);
    }
    y += sb::SQUARE;
    if too_short > 0 {
        y += sc::TOO_SHORT_GAP;
        let g = paint::layout_line(
            &ctx,
            &theme::SMALL,
            &song::too_short_text(too_short),
            sc::TOO_SHORT,
        );
        let r = Rect::from_min_size(pos2(x, y), vec2(g.rect.width().ceil(), heights::SMALL));
        widgets::text_node_colored(ui, r, g, Align2::LEFT_TOP, sc::TOO_SHORT);
        y += heights::SMALL;
    }
    // Notes the timeline cannot reach (a slowed long song).
    let beyond = song.beyond_count();
    if beyond > 0 {
        y += sc::TOO_SHORT_GAP;
        let g = paint::layout_line(
            &ctx,
            &theme::SMALL,
            &song::beyond_text(beyond),
            sc::TOO_SHORT,
        );
        let r = Rect::from_min_size(pos2(x, y), vec2(g.rect.width().ceil(), heights::SMALL));
        widgets::text_node_colored(ui, r, g, Align2::LEFT_TOP, sc::TOO_SHORT);
    }
}

/// The BPM field's commit (D6, review 2026-11-29): once, on the frame the
/// field loses the focus with a draft from the frame before (egui reports
/// the loss on two frames), never on Esc, and only for a valid entry (not
/// empty, not 0) that differs from the BPM shown, so focusing and leaving
/// the field changes nothing.
#[must_use]
pub fn bpm_commit(
    lost_focus: bool,
    had_draft: bool,
    esc: bool,
    draft: BpmDraft,
    base: u32,
    pct: u16,
) -> Option<SongEdit> {
    if !lost_focus || !had_draft || esc {
        return None;
    }
    let bpm = u32::from(draft.value.filter(|v| *v > 0)?);
    if bpm == song::bpm_for(base, pct) {
        return None;
    }
    let to = song::pct_for(base, bpm);
    (to != pct).then_some(SongEdit::Tempo { from: pct, to })
}
