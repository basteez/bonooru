//! The theme: every design token of the `DESIGN.md` frontmatter sections
//! `colors`, `rounded`, `spacing` and `typography` (UX-DR1). This module is
//! the single source: no other module writes a colour hex, a token size or a
//! font size. `tests/design_tokens.rs` (G.3) compares the tables below with
//! the `DESIGN.md` frontmatter both ways.

use egui::{Color32, CornerRadius, FontFamily, FontId, RichText, Stroke, Visuals};

/// A colour token: its `DESIGN.md` name, its unmultiplied `0xRRGGBBAA`
/// value as written there, and the `Color32` built from it.
///
/// The test compares `rgba` (exact) rather than the premultiplied `Color32`,
/// which can map two different low-alpha hexes to the same value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorToken {
    pub name: &'static str,
    pub rgba: u32,
    pub color: Color32,
}

/// `0xRRGGBBAA` (unmultiplied, as in `DESIGN.md`) to `Color32`, the same as
/// `Color32::from_rgba_unmultiplied`.
#[must_use]
pub const fn rgba(hex: u32) -> Color32 {
    let [r, g, b, a] = hex.to_be_bytes();
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

/// One literal per token: the constant and the table entry come from it.
macro_rules! color_tokens {
    ($($(#[$doc:meta])* $konst:ident = $name:literal $hex:literal;)*) => {
        $( $(#[$doc])* pub const $konst: Color32 = rgba($hex); )*

        const COLOR_TOKENS: &[ColorToken] = &[
            $( ColorToken { name: $name, rgba: $hex, color: $konst }, )*
        ];
    };
}

color_tokens! {
    // Frame and panels (dark, warm).
    FRAME = "frame" 0x16110cff;
    PANEL = "panel" 0x1c150fff;
    PANEL_RAISED = "panel-raised" 0x221a13ff;
    WELL = "well" 0x2a1e13ff;
    CONTROL = "control" 0x56402aff;
    RULE = "rule" 0x3a2a1bff;
    RULE_STRONG = "rule-strong" 0x4a3826ff;
    RIM = "rim" 0xa37a3eff;
    RIM_SOFT = "rim-soft" 0xa37a3e66;
    TEXT = "text" 0xf3e3bdff;
    TEXT_MUTED = "text-muted" 0xc4a676ff;
    // Parchment card.
    PARCHMENT = "parchment" 0xecdcb2ff;
    PARCHMENT_LANE_ALT = "parchment-lane-alt" 0xe4d2a5ff;
    PARCHMENT_HEADER = "parchment-header" 0xe2cf9fff;
    PARCHMENT_HEADER_ALT = "parchment-header-alt" 0xd9c491ff;
    PARCHMENT_RULER = "parchment-ruler" 0xdcc794ff;
    PARCHMENT_RULE = "parchment-rule" 0xd8c595ff;
    PARCHMENT_GRID = "parchment-grid" 0xb59a63ff;
    INK = "ink" 0x2b2015ff;
    INK_SOFT = "ink-soft" 0x6e5132ff;
    INK_RULER = "ink-ruler" 0x4a3520ff;
    BRACKET = "bracket" 0x7a5a33ff;
    NOTE = "note" 0x5b3d22ff;
    // Accent: amber glow.
    AMBER = "amber" 0xf0b43cff;
    AMBER_GLOW = "amber-glow" 0xf0b43c66;
    AMBER_WASH = "amber-wash" 0xf0b43c22;
    /// Confirmed by the owner 2026-11-27 (UX Open Question 7, Story 4.1 AC 11).
    AMBER_INK = "amber-ink" 0x8a5a12ff;
    // Ember.
    EMBER = "ember" 0xb8432fff;
    EMBER_WASH = "ember-wash" 0xb8432f2e;
    EMBER_TEXT = "ember-text" 0xf2a58fff;
    ON_EMBER = "on-ember" 0xfff4e0ff;
    STOP_IDLE_FILL = "stop-idle-fill" 0x3a1712ff;
    STOP_IDLE_TEXT = "stop-idle-text" 0xe3a597ff;
    // Out-of-range zone.
    OUT_OF_RANGE_ZONE = "out-of-range-zone" 0xcfc6b4ff;
    OUT_OF_RANGE_INK = "out-of-range-ink" 0x55504aff;
    OUT_OF_RANGE_NOTE = "out-of-range-note" 0xb9b0a0ff;
    // Status.
    STATUS_OK = "status-ok" 0x8fd16fff;
    /// Confirmed by the owner 2026-11-27 (UX Open Question 7).
    STATUS_WARNING = "status-warning" 0xf08a4bff;
    /// Confirmed by the owner 2026-11-27 (UX Open Question 7).
    STATUS_ERROR = "status-error" 0xef6a55ff;
    /// Confirmed by the owner 2026-11-27 (UX Open Question 7).
    STATUS_UNKNOWN = "status-unknown" 0x9a8a72ff;
    // Overlays.
    BANNER_FILL = "banner-fill" 0x1c1610e0;
    BANNER_BORDER = "banner-border" 0xe9dcbc66;
    VEIL = "veil" 0x16110ccc;
    /// Confirmed by the owner 2026-11-27 (UX Open Question 7).
    SCRIM = "scrim" 0x0b0806b3;
}

/// Every colour token in `DESIGN.md` order.
#[must_use]
pub fn color_tokens() -> &'static [ColorToken] {
    COLOR_TOKENS
}

/// `rounded` tokens, in points.
pub mod rounded {
    pub const XS: f32 = 2.0;
    pub const SM: f32 = 4.0;
    pub const MD: f32 = 6.0;
    pub const LG: f32 = 8.0;
    pub const XL: f32 = 12.0;
    /// Kept as the token value; [`super::corner`] clamps it to 255 because
    /// egui's `CornerRadius` stores `u8` (any radius ≥ half the shorter side
    /// draws a pill anyway).
    pub const FULL: f32 = 9999.0;
}

/// Every `rounded` token by its `DESIGN.md` name.
#[must_use]
pub fn rounded_tokens() -> &'static [(&'static str, f32)] {
    use rounded::*;
    &[
        ("xs", XS),
        ("sm", SM),
        ("md", MD),
        ("lg", LG),
        ("xl", XL),
        ("full", FULL),
    ]
}

/// `spacing` tokens, in points: the scale `S1`..`S6` and the named sizes.
pub mod spacing {
    pub const S1: f32 = 4.0;
    pub const S2: f32 = 8.0;
    pub const S3: f32 = 12.0;
    pub const S4: f32 = 16.0;
    pub const S5: f32 = 24.0;
    pub const S6: f32 = 32.0;
    pub const STATUS_STRIP_HEIGHT: f32 = 44.0;
    pub const BOTTOM_BAR_HEIGHT: f32 = 88.0;
    pub const SONG_PANEL_WIDTH: f32 = 260.0;
    pub const GAMEPAD_PANEL_WIDTH: f32 = 300.0;
    pub const GAMEPAD_COMPACT_WIDTH: f32 = 200.0;
    pub const SONG_RAIL_WIDTH: f32 = 48.0;
    pub const CARD_INSET: f32 = 6.0;
    pub const NOTE_VIEW_HEADER_HEIGHT: f32 = 40.0;
    pub const RULER_HEIGHT: f32 = 22.0;
    pub const LANE_HEIGHT: f32 = 21.0;
    pub const LANE_HEIGHT_MIN: f32 = 18.0;
    pub const LANE_HEADER_WIDTH: f32 = 96.0;
    pub const OUT_OF_RANGE_ZONE_HEIGHT: f32 = 30.0;
    pub const OUT_OF_RANGE_ZONE_COLLAPSED: f32 = 6.0;
    pub const SPLIT_DIVIDER_HEIGHT: f32 = 6.0;
    pub const NOTE_BAR_HEIGHT: f32 = 15.0;
    pub const BIG_BUTTON_HEIGHT: f32 = 60.0;
    pub const BIG_BUTTON_MIN_WIDTH: f32 = 190.0;
    pub const CORNER_BRACKET_SIZE: f32 = 22.0;
    pub const WIZARD_LIST_WIDTH: f32 = 280.0;
    pub const ORB_ICON_SIZE: f32 = 22.0;
    pub const FOCUS_RING_WIDTH: f32 = 2.0;
    pub const FOCUS_RING_OFFSET: f32 = 2.0;
}

/// Every `spacing` token by its `DESIGN.md` name.
#[must_use]
pub fn spacing_tokens() -> &'static [(&'static str, f32)] {
    use spacing::*;
    &[
        ("1", S1),
        ("2", S2),
        ("3", S3),
        ("4", S4),
        ("5", S5),
        ("6", S6),
        ("status-strip-height", STATUS_STRIP_HEIGHT),
        ("bottom-bar-height", BOTTOM_BAR_HEIGHT),
        ("song-panel-width", SONG_PANEL_WIDTH),
        ("gamepad-panel-width", GAMEPAD_PANEL_WIDTH),
        ("gamepad-compact-width", GAMEPAD_COMPACT_WIDTH),
        ("song-rail-width", SONG_RAIL_WIDTH),
        ("card-inset", CARD_INSET),
        ("note-view-header-height", NOTE_VIEW_HEADER_HEIGHT),
        ("ruler-height", RULER_HEIGHT),
        ("lane-height", LANE_HEIGHT),
        ("lane-height-min", LANE_HEIGHT_MIN),
        ("lane-header-width", LANE_HEADER_WIDTH),
        ("out-of-range-zone-height", OUT_OF_RANGE_ZONE_HEIGHT),
        ("out-of-range-zone-collapsed", OUT_OF_RANGE_ZONE_COLLAPSED),
        ("split-divider-height", SPLIT_DIVIDER_HEIGHT),
        ("note-bar-height", NOTE_BAR_HEIGHT),
        ("big-button-height", BIG_BUTTON_HEIGHT),
        ("big-button-min-width", BIG_BUTTON_MIN_WIDTH),
        ("corner-bracket-size", CORNER_BRACKET_SIZE),
        ("wizard-list-width", WIZARD_LIST_WIDTH),
        ("orb-icon-size", ORB_ICON_SIZE),
        ("focus-ring-width", FOCUS_RING_WIDTH),
        ("focus-ring-offset", FOCUS_RING_OFFSET),
    ]
}

/// Component sizes from `DESIGN.md` `components` that screens draw
/// directly (checked against `DESIGN.md` by G.3).
pub mod components {
    /// `components.status-led.size`.
    pub const STATUS_LED_SIZE: f32 = 11.0;

    /// `components.status-led` spacing (Story 4.5, lifted from
    /// `mockups/key-empty-state.html`: `.leds{gap:20px}`,
    /// `.led{gap:7px;padding:2px 4px}`).
    pub mod status_led {
        /// Between two LEDs (padding included).
        pub const GAP: f32 = 20.0;
        /// Symbol right edge to label left edge.
        pub const SYMBOL_GAP: f32 = 7.0;
        /// Label right edge to detail left edge (the same flex `gap`).
        pub const DETAIL_GAP: f32 = 7.0;
        /// Vertical padding inside the focusable LED box.
        pub const PADDING_Y: f32 = 2.0;
        /// Horizontal padding inside the focusable LED box.
        pub const PADDING_X: f32 = 4.0;
    }

    /// `components.status-strip` spacing (Story 4.5, lifted from
    /// `mockups/key-empty-state.html`: `.status{padding:0 16px;gap:28px}`).
    pub mod status_strip {
        /// Left inner padding before the brand, and right of the gear
        /// (Story 5.13).
        pub const PADDING_X: f32 = 16.0;
        /// The gear (Settings) button and its painted icon (Story 5.13).
        pub const GEAR: f32 = 24.0;
        pub const GEAR_ICON: f32 = 18.0;
        pub const GEAR_COLOR: egui::Color32 = super::super::TEXT_MUTED;
        pub const GEAR_ACTIVE: egui::Color32 = super::super::AMBER;
        /// Brand right edge to the first LED's left edge.
        pub const BRAND_GAP: f32 = 28.0;
    }

    /// `components.inline-hint` placement (Story 4.6): the hint sits this
    /// far inside its region's left, right and top edges until the gamepad
    /// exists (the mock's panel padding, `mockups/key-dialogs.html`
    /// `.right{padding:10px}`); Story 4.8 moves it under the pad.
    pub mod inline_hint {
        /// Inset from the region's left, right and top edges.
        pub const INSET: f32 = 10.0;
    }

    /// `components.gamepad-panel` layout (Story 4.8, lifted from
    /// `mockups/key-empty-state.html`: `.right{padding:10px}`,
    /// `.sub{margin:4px 0}`, `.padwrap{margin:6px 0}`,
    /// `.ihint{margin-top:8px}`, the 280 × 200 pad svg).
    pub mod gamepad_panel {
        /// Inner padding of the gamepad region.
        pub const PADDING: f32 = 10.0;
        /// Above and below the caption.
        pub const CAPTION_GAP: f32 = 4.0;
        /// Above and below the pad.
        pub const PAD_MARGIN: f32 = 6.0;
        /// Legend bottom to the inline hint's top.
        pub const HINT_GAP: f32 = 8.0;
        /// The pad's width.
        pub const PAD_WIDTH: f32 = 280.0;
        /// The pad's height.
        pub const PAD_HEIGHT: f32 = 200.0;
    }

    /// `components.gamepad-legend` (Story 4.8, mock `.legend`).
    pub mod gamepad_legend {
        /// Vertical padding of a row.
        pub const ROW_PADDING_Y: f32 = 3.0;
        /// Horizontal padding of a row.
        pub const ROW_PADDING_X: f32 = 4.0;
        /// The divider under each row (`1px {colors.well}`).
        pub const DIVIDER_WIDTH: f32 = 1.0;
        /// The divider colour.
        pub const DIVIDER: egui::Color32 = super::super::WELL;
        /// The control names' colour.
        pub const NAME: egui::Color32 = super::super::PARCHMENT;
        /// The keys' colour.
        pub const KEYS: egui::Color32 = super::super::TEXT;
    }

    /// `components.gamepad-stick` (Story 4.8 AC 5).
    pub mod gamepad_stick {
        /// Pointer travel from the well centre for full deflection (the
        /// well radius).
        pub const FULL_DEFLECTION: f32 = 17.0;
    }

    /// `components.gamepad-body`.
    pub mod gamepad_body {
        /// Fill.
        pub const FILL: egui::Color32 = super::super::RULE;
        /// Outline width.
        pub const BORDER: f32 = 1.5;
        /// Outline colour.
        pub const BORDER_COLOR: egui::Color32 = super::super::RIM;
    }

    /// `components.gamepad-control`.
    pub mod gamepad_control {
        /// Fill.
        pub const FILL: egui::Color32 = super::super::CONTROL;
        /// Border width.
        pub const BORDER: f32 = 1.0;
        /// Border colour.
        pub const BORDER_COLOR: egui::Color32 = super::super::RIM;
        /// The wells (sticks, D-pad, ABXY).
        pub const WELL: egui::Color32 = super::super::WELL;
        /// Letters and symbols on the controls.
        pub const FOREGROUND: egui::Color32 = super::super::TEXT;
        /// The shortest press a click sends, ms (`gamepad::TAP_MIN_US`).
        pub const TAP_MIN_MS: f32 = 50.0;
    }

    /// `components.gamepad-key-chip`.
    pub mod gamepad_key_chip {
        /// Fill.
        pub const FILL: egui::Color32 = super::super::WELL;
        /// Border width.
        pub const BORDER: f32 = 1.0;
        /// Border colour.
        pub const BORDER_COLOR: egui::Color32 = super::super::RIM;
        /// Text colour.
        pub const FOREGROUND: egui::Color32 = super::super::TEXT;
        /// Corner radius.
        pub const RADIUS: f32 = 3.0;
        /// Height (and the width of a one-letter chip).
        pub const SIZE: f32 = 13.0;
    }

    /// `components.gamepad-panel-focused` (Story 4.9, DESIGN.md › Virtual
    /// gamepad › Focused; mock `.gfocus{box-shadow:inset 0 0 0 2px amber,
    /// inset 0 0 22px #f0b43c40}`): the inset ring and the stacked inset
    /// wash strokes, each [`WASH_STEP`] wide, `amber-wash` with its alpha
    /// fading inward.
    pub mod gamepad_panel_focused {
        /// The inset ring's width.
        pub const RING_WIDTH: f32 = 2.0;
        /// The ring's colour.
        pub const RING: egui::Color32 = super::super::AMBER;
        /// How many stacked wash strokes.
        pub const WASH_STEPS: usize = 6;
        /// Each wash stroke's width.
        pub const WASH_STEP: f32 = 3.0;
        /// The wash colour (alpha scaled per stroke).
        pub const WASH: egui::Color32 = super::super::AMBER_WASH;
    }

    /// `components.gamepad-compact` (Story 4.9, UX-DR6): the 200 pt
    /// variant's button grid and caption.
    pub mod gamepad_compact {
        /// The button grid's width.
        pub const GRID_WIDTH: f32 = 180.0;
        /// The button grid's height.
        pub const GRID_HEIGHT: f32 = 124.0;
        /// The caption wraps in at most this many lines.
        pub const CAPTION_LINES: usize = 2;
    }

    /// `components.chip-keys-active` (Story 4.9, mock `.ph em`).
    pub mod chip_keys_active {
        /// Fill.
        pub const FILL: egui::Color32 = super::super::AMBER;
        /// Text colour.
        pub const FOREGROUND: egui::Color32 = super::super::INK;
        /// Left and right padding.
        pub const PADDING_X: f32 = 8.0;
        /// Top and bottom padding.
        pub const PADDING_Y: f32 = 1.0;
        /// The chip's bottom sits this far above the tab underline.
        pub const GAP_BOTTOM: f32 = 3.0;
        /// Corner radius (`rounded.full`).
        pub const RADIUS: f32 = super::super::rounded::FULL;
    }

    /// `components.chip-locked` (Story 6.5, mock `.cd-pad .locked`): the
    /// chip while the gamepad is a live view. Same padding as the
    /// keys-active chip, so both chips are one size.
    pub mod chip_locked {
        /// Fill.
        pub const FILL: egui::Color32 = super::super::WELL;
        /// Text colour.
        pub const FOREGROUND: egui::Color32 = super::super::TEXT_MUTED;
        /// Border colour.
        pub const BORDER: egui::Color32 = super::super::RULE_STRONG;
        /// Border width.
        pub const BORDER_WIDTH: f32 = 1.0;
        /// Left and right padding.
        pub const PADDING_X: f32 = 8.0;
        /// Top and bottom padding.
        pub const PADDING_Y: f32 = 1.0;
        /// Corner radius (`rounded.full`).
        pub const RADIUS: f32 = super::super::rounded::FULL;
    }

    /// `components.gamepad-control-lit` (Story 6.5): a control the playing
    /// song presses.
    pub mod gamepad_control_lit {
        /// Fill.
        pub const FILL: egui::Color32 = super::super::AMBER;
        /// Letters and symbols.
        pub const FOREGROUND: egui::Color32 = super::super::INK;
        /// The glow colour (blur: `glow::GAMEPAD_LIT`).
        pub const GLOW: egui::Color32 = super::super::AMBER_GLOW;
    }

    /// `components.bottom-bar` layout (Story 4.7, lifted from
    /// `mockups/key-empty-state.html`: `.bottom{gap:14px;padding:0 16px}`).
    pub mod bottom_bar {
        /// Left and right inner padding.
        pub const PADDING_X: f32 = 16.0;
        /// Between two elements (slots, the safety note, STOP).
        pub const GAP: f32 = 14.0;
    }

    /// `components.big-button` content (Story 4.7, lifted from
    /// `mockups/key-empty-state.html`: `.big{padding:0 22px;gap:12px}`, the
    /// 16 × 16 symbol svg, `.big small{opacity:.85}`).
    pub mod big_button {
        /// Left (and right) padding of the content.
        pub const PADDING_X: f32 = 22.0;
        /// The painted symbol's box side.
        pub const ICON_SIZE: f32 = 16.0;
        /// Symbol right edge to the text block's left edge.
        pub const ICON_GAP: f32 = 12.0;
        /// The sub-line's opacity relative to the label.
        pub const SUB_OPACITY: f32 = 0.85;
    }

    /// `components.safety-note` (Story 4.7, lifted from
    /// `mockups/key-empty-state.html`: `.safety{padding-right:6px}`,
    /// `.safety span{opacity:.7}`).
    pub mod safety_note {
        /// Space between the note's right edge and its area's right edge.
        pub const PADDING_RIGHT: f32 = 6.0;
        /// The second line's opacity.
        pub const SECOND_LINE_OPACITY: f32 = 0.7;
    }

    /// `components.button-stop-idle.opacity`: the whole idle STOP is drawn
    /// at this opacity (the focus ring is not).
    pub const STOP_IDLE_OPACITY: f32 = 0.75;

    /// `components.state-layer` (Story 4.7 owner eye check): how an enabled
    /// button's fill and border change under the pointer. Hover mixes them
    /// toward `colors.text` by [`state_layer::HOVER_AMOUNT`], pressed toward
    /// black by [`state_layer::PRESSED_AMOUNT`] (gamma-space mix,
    /// `Color32::lerp_to_gamma`); the label, glow and focus ring do not
    /// change; a disabled button shows neither.
    pub mod state_layer {
        /// The hover mix target (`colors.text`).
        pub const HOVER_TOWARD: egui::Color32 = super::super::TEXT;
        /// The hover mix amount.
        pub const HOVER_AMOUNT: f32 = 0.10;
        /// The pressed mix target (black).
        pub const PRESSED_TOWARD: egui::Color32 = egui::Color32::BLACK;
        /// The pressed mix amount.
        pub const PRESSED_AMOUNT: f32 = 0.20;
    }

    /// `components.tooltip.border` width, in points.
    pub const TOOLTIP_BORDER_WIDTH: f32 = 1.0;
    /// Tooltip padding (`mockups/key-empty-state.html` `.tip{padding:8px
    /// 11px}`): vertical, horizontal.
    pub const TOOLTIP_PADDING: (f32, f32) = (8.0, 11.0);
    /// Space above a tooltip's fix line (`.tip .fix{margin-top:2px}`).
    pub const TOOLTIP_FIX_GAP: f32 = 2.0;
    /// `components.corner-bracket.inset`: the bracket box sits this far
    /// inside the card corner on both axes (Story 4.3).
    pub const CORNER_BRACKET_INSET: f32 = 4.0;
    /// `components.button-disabled.background` = `colors.panel-raised`: a
    /// disabled button (primary or ghost) is neutral, never amber (owner
    /// decision 2026-11-27); no glow.
    pub const BUTTON_DISABLED_FILL: egui::Color32 = super::PANEL_RAISED;
    /// `components.button-disabled.border` = `1px {colors.rule-strong}`: the
    /// neutral border that separates the button from a `panel-raised`
    /// surface.
    pub const BUTTON_DISABLED_BORDER: egui::Color32 = super::RULE_STRONG;
    /// The width of `components.button-disabled.border`, in points.
    pub const BUTTON_DISABLED_BORDER_WIDTH: f32 = 1.0;
    /// `components.button-disabled.foreground` = `colors.text-muted`
    /// (G.6: ≥ 3:1 on the fill over every surface).
    pub const BUTTON_DISABLED_TEXT: egui::Color32 = super::TEXT_MUTED;

    /// `components.modal-dialog` sizes (Story 4.3, from
    /// `mockups/key-dialogs.html`).
    pub mod modal_dialog {
        /// Default outer width (frame stroke included).
        pub const WIDTH: f32 = 460.0;
        /// Smallest outer width a dialog may ask for.
        pub const MIN_WIDTH: f32 = 440.0;
        pub const PADDING_Y: f32 = 20.0;
        pub const PADDING_X: f32 = 26.0;
        pub const FLOURISH_WIDTH: f32 = 220.0;
        pub const FLOURISH_HEIGHT: f32 = 14.0;
        pub const FLOURISH_MARGIN_TOP: f32 = 6.0;
        pub const FLOURISH_MARGIN_BOTTOM: f32 = 10.0;
        pub const ROW_PADDING_Y: f32 = 7.0;
        pub const ROW_GAP: f32 = 12.0;
        /// Side of the checklist diamond (a square turned 45°).
        pub const BULLET_SIZE: f32 = 9.0;
        pub const CHECKLIST_MARGIN_BOTTOM: f32 = 14.0;
        pub const TEXT_MARGIN_BOTTOM: f32 = 16.0;
        pub const ACTION_HEIGHT: f32 = 34.0;
        pub const ACTION_PADDING_X: f32 = 18.0;
        pub const ACTION_GAP: f32 = 10.0;
    }

    /// Every `components.modal-dialog` size by its `DESIGN.md` key.
    #[must_use]
    pub fn modal_dialog_tokens() -> &'static [(&'static str, f32)] {
        use modal_dialog::*;
        &[
            ("width", WIDTH),
            ("min-width", MIN_WIDTH),
            ("padding-y", PADDING_Y),
            ("padding-x", PADDING_X),
            ("flourish-width", FLOURISH_WIDTH),
            ("flourish-height", FLOURISH_HEIGHT),
            ("flourish-margin-top", FLOURISH_MARGIN_TOP),
            ("flourish-margin-bottom", FLOURISH_MARGIN_BOTTOM),
            ("row-padding-y", ROW_PADDING_Y),
            ("row-gap", ROW_GAP),
            ("bullet-size", BULLET_SIZE),
            ("checklist-margin-bottom", CHECKLIST_MARGIN_BOTTOM),
            ("text-margin-bottom", TEXT_MARGIN_BOTTOM),
            ("action-height", ACTION_HEIGHT),
            ("action-padding-x", ACTION_PADDING_X),
            ("action-gap", ACTION_GAP),
        ]
    }

    /// `components.drop-zone` (Story 5.7, UX-DR47): the empty state's
    /// dashed box. Width, padding, the icon box and the gaps are lifted from
    /// `mockups/key-empty-state.html` (`.empty`, `.drop`, `.grp`, `.chips`).
    pub mod drop_zone {
        /// `2px dashed {colors.parchment-grid}`.
        pub const BORDER: f32 = 2.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::PARCHMENT_GRID;
        /// The border while a file hovers the window (UX-DR48).
        pub const BORDER_HOVER: egui::Color32 = super::super::AMBER_INK;
        pub const RADIUS: f32 = super::super::rounded::XL;
        /// Dash and gap of the 2 pt dashed line (a CSS `dashed` border is
        /// about 3 × its width per dash).
        pub const DASH: f32 = 6.0;
        pub const DASH_GAP: f32 = 4.0;
        pub const WIDTH: f32 = 470.0;
        pub const PADDING_TOP: f32 = 24.0;
        pub const PADDING_X: f32 = 40.0;
        pub const PADDING_BOTTOM: f32 = 26.0;
        /// The painted drop icon's box (an arrow into a tray).
        pub const ICON_WIDTH: f32 = 40.0;
        pub const ICON_HEIGHT: f32 = 34.0;
        pub const ICON_STROKE: f32 = 2.2;
        pub const ICON_COLOR: egui::Color32 = super::super::INK_SOFT;
        pub const TITLE_GAP_TOP: f32 = 8.0;
        pub const TITLE_GAP_BOTTOM: f32 = 14.0;
        /// Between the drop zone and the examples group (`.empty{gap}`).
        pub const STACK_GAP: f32 = 22.0;
        /// Under the group label (`.gl2{margin-bottom}`).
        pub const LABEL_GAP: f32 = 6.0;
    }

    /// `components.drop-outline` (Story 5.7 D5, a draft: the UX gives no
    /// token): outside the empty state, a hovering file outlines the whole
    /// note-view card with the drop zone's stroke in `amber-ink`, inset
    /// `card-inset`.
    pub mod drop_outline {
        pub const WIDTH: f32 = super::drop_zone::BORDER;
        pub const COLOR: egui::Color32 = super::super::AMBER_INK;
        pub const INSET: f32 = super::super::spacing::CARD_INSET;
    }

    /// The example chips (Story 5.7, UX-DR47; `.chips span` in the mock):
    /// `ink` text in a 1 pt `note` pill.
    pub mod example_chip {
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::NOTE;
        pub const FOREGROUND: egui::Color32 = super::super::INK;
        pub const RADIUS: f32 = super::super::rounded::FULL;
        pub const PADDING_Y: f32 = 3.0;
        pub const PADDING_X: f32 = 12.0;
        pub const GAP: f32 = 8.0;
    }

    /// The parchment buttons of the empty state (`.pb` in the mock): the
    /// ink fill (Open…) and the ink outline (Epic 9's New song).
    pub mod parchment_button {
        pub const HEIGHT: f32 = 32.0;
        pub const PADDING_X: f32 = 16.0;
        pub const RADIUS: f32 = super::super::rounded::MD;
        pub const FILL: egui::Color32 = super::super::INK;
        pub const FOREGROUND: egui::Color32 = super::super::PARCHMENT;
        pub const BORDER: f32 = 1.0;
    }

    /// `components.button-small` (the song panel's Open… pill; padding from
    /// `.pill` in the mock).
    pub mod button_small {
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::RIM;
        pub const FOREGROUND: egui::Color32 = super::super::AMBER;
        pub const RADIUS: f32 = super::super::rounded::XL;
        pub const PADDING_Y: f32 = 3.0;
        pub const PADDING_X: f32 = 11.0;
    }

    /// `components.checkbox` (Story 6.3, "Don't ask again" on the readiness
    /// confirm; `.cbox` in `mockups/key-dialogs.html`): a 14 pt `well` box
    /// with a 1 pt `rim` border and `rounded.xs`, the amber check, the
    /// label in `text-muted` 8 pt from the box.
    pub mod checkbox {
        /// The box side (`box: '14px {colors.well}'`).
        pub const BOX: f32 = 14.0;
        pub const FILL: egui::Color32 = super::super::WELL;
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::RIM;
        pub const RADIUS: f32 = super::super::rounded::XS;
        /// The check: two stroked segments in amber.
        pub const CHECK: egui::Color32 = super::super::AMBER;
        pub const CHECK_WIDTH: f32 = 1.5;
        /// The check's three points, as fractions of the box (x, y).
        pub const CHECK_POINTS: [(f32, f32); 3] = [(0.22, 0.52), (0.42, 0.72), (0.78, 0.30)];
        /// From the box to the label (`.cbox{gap:8px}`).
        pub const GAP: f32 = 8.0;
        pub const LABEL: egui::Color32 = super::super::TEXT_MUTED;
        /// `.cbox{font-size:13.5px}`: `typography.body` (13.5 pt).
        pub const LABEL_STYLE: super::super::TypeStyle = super::super::BODY;
    }

    /// `components.panel-tab` (padding from `.ph span.tab` in the mock).
    pub mod panel_tab {
        pub const FILL: egui::Color32 = super::super::PARCHMENT;
        pub const FOREGROUND: egui::Color32 = super::super::INK;
        /// Top corners only.
        pub const RADIUS: f32 = super::super::rounded::SM;
        pub const UNDERLINE: f32 = 1.0;
        pub const UNDERLINE_COLOR: egui::Color32 = super::super::RIM;
        pub const PADDING_TOP: f32 = 2.0;
        pub const PADDING_X: f32 = 14.0;
    }

    /// The song panel's layout (`.left`, `.file`, `.lbl`, `.phint` in the
    /// mock).
    pub mod song_panel {
        pub const PADDING_Y: f32 = 12.0;
        pub const PADDING_X: f32 = 14.0;
        /// Above the file row.
        pub const FILE_GAP: f32 = 8.0;
        /// Around a label (`.lbl{margin:12px 0 4px}`).
        pub const LABEL_GAP_TOP: f32 = 12.0;
        pub const LABEL_GAP_BOTTOM: f32 = 4.0;
        /// The footer hint, from the panel's bottom-left corner.
        pub const HINT_BOTTOM: f32 = 12.0;
        pub const HINT_OPACITY: f32 = 0.75;
        /// Between ♪ and the file name.
        pub const NOTE_GAP: f32 = 6.0;
    }

    /// `components.collapsible-header` (Story 5.12 uses its chevron colour
    /// for the song panel's collapse and expand chevrons; Story 5.13 draws
    /// the Settings modal's Advanced header). The geometry is prose (no
    /// mock): a full-width row, the painted chevron, then the uppercase
    /// label.
    pub mod collapsible_header {
        pub const FOREGROUND: egui::Color32 = super::super::TEXT_MUTED;
        pub const CHEVRON: egui::Color32 = super::super::AMBER;
        /// `typography.label`.
        pub const STYLE: super::super::TypeStyle = super::super::LABEL;
        /// The row's height (the focus ring's box).
        pub const HEIGHT: f32 = 28.0;
        /// The painted chevron's box, and from it to the label.
        pub const CHEVRON_ICON: f32 = 10.0;
        pub const GAP: f32 = 8.0;
        /// The label's whole-point line height (11.5 pt / 700, G.1).
        pub const TEXT_HEIGHT: f32 = 16.0;
        /// The state tint and focus ring corner (`rounded.sm`).
        pub const RADIUS: f32 = super::super::rounded::SM;
    }

    /// `components.settings-field` (Story 5.13): a mapping-profile field
    /// in the Settings modal: the label in `body-strong`, a muted `small`
    /// explanation under it, a stepper (`stepper-button`) on the right.
    pub mod settings_field {
        /// `typography.body-strong`.
        pub const LABEL: super::super::TypeStyle = super::super::BODY_STRONG;
        pub const LABEL_COLOR: egui::Color32 = super::super::TEXT;
        /// `colors.text-muted`, in `typography.small`.
        pub const EXPLANATION: egui::Color32 = super::super::TEXT_MUTED;
        pub const EXPLANATION_STYLE: super::super::TypeStyle = super::super::SMALL;
    }

    /// The Settings modal's layout (Story 5.13; `DESIGN.md` › Settings
    /// modal, prose only, no mock): plain rows, label left, control right.
    pub mod settings_modal {
        /// Between two rows.
        pub const ROW_GAP: f32 = 14.0;
        /// From a label to its explanation.
        pub const EXPLANATION_GAP: f32 = 2.0;
        /// From the text column to the stepper.
        pub const COLUMN_GAP: f32 = 12.0;
        /// The stepper buttons (`stepper-button`, 28 × 28) and the gap to
        /// the value.
        pub const STEPPER: f32 = 28.0;
        pub const STEPPER_GAP: f32 = 6.0;
        /// The value cell: fixed, so the steppers do not move.
        pub const VALUE_WIDTH: f32 = 80.0;
        /// Above the Advanced header, and under it when open.
        pub const SECTION_GAP: f32 = 16.0;
        /// The × close button and its painted cross.
        pub const CLOSE: f32 = 24.0;
        pub const CLOSE_ICON: f32 = 12.0;
        /// Between "Reset to defaults" and "Open profile file", and above
        /// them.
        pub const ACTION_GAP: f32 = 10.0;
        /// The modal keeps this far from the window's top and bottom; a
        /// taller body scrolls.
        pub const WINDOW_MARGIN: f32 = 24.0;
        /// Whole-point line heights (G.1): `body`, `body-strong`, `small`.
        pub const BODY_HEIGHT: f32 = 20.0;
        pub const LABEL_HEIGHT: f32 = 19.0;
        pub const SMALL_HEIGHT: f32 = 18.0;
    }

    /// `components.song-rail` (Story 5.12, UX-DR19): the collapsed song
    /// panel, a 48 pt column. Colours and width from `DESIGN.md`; the
    /// geometry is specified there in prose (no mock, like the compact
    /// gamepad).
    pub mod song_rail {
        /// The column's fill (the song region's own background).
        pub const FILL: egui::Color32 = super::super::PANEL;
        pub const ICON: egui::Color32 = super::super::TEXT_MUTED;
        /// The icon while hovered, pressed or focused.
        pub const ICON_ACTIVE: egui::Color32 = super::super::AMBER;
        pub const WIDTH: f32 = super::super::spacing::SONG_RAIL_WIDTH;
        /// From the region's top to the expand chevron.
        pub const PADDING_TOP: f32 = 12.0;
        /// The expand and collapse chevrons: button side, painted triangle
        /// box, colour (`collapsible-header.chevron`).
        pub const CHEVRON: f32 = 24.0;
        pub const CHEVRON_ICON: f32 = 10.0;
        pub const CHEVRON_COLOR: egui::Color32 = super::collapsible_header::CHEVRON;
        /// Between the chevron and the first icon button.
        pub const GAP: f32 = 12.0;
        /// The icon buttons: side, gap between them, icon box.
        pub const BUTTON: f32 = 36.0;
        pub const BUTTON_GAP: f32 = 8.0;
        pub const ICON_SIZE: f32 = 20.0;
        /// The buttons' state tint and focus ring corner (`rounded.md`).
        pub const RADIUS: f32 = super::super::rounded::MD;
        /// `button-disabled`.
        pub const DISABLED_OPACITY: f32 = 0.45;
    }

    /// `components.track-picker` (padding from `.select` in the mock).
    pub mod track_picker {
        pub const FILL: egui::Color32 = super::super::WELL;
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::RIM;
        pub const RADIUS: f32 = super::super::rounded::MD;
        pub const CARET: egui::Color32 = super::super::AMBER;
        pub const MIN_HEIGHT: f32 = 34.0;
        pub const PADDING_Y: f32 = 4.0;
        pub const PADDING_X: f32 = 10.0;
        pub const CARET_SIZE: f32 = 10.0;
    }

    /// `components.banner-dialogue` and `banner-name-tab` (geometry from
    /// `.banner`, `.who`, `.bb.g` in the mock).
    pub mod banner_dialogue {
        pub const FILL: egui::Color32 = super::super::BANNER_FILL;
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::BANNER_BORDER;
        pub const RADIUS: f32 = super::super::rounded::MD;
        pub const FOREGROUND: egui::Color32 = super::super::TEXT;
        pub const INSET_X: f32 = 24.0;
        pub const INSET_BOTTOM: f32 = 18.0;
        pub const PADDING_TOP: f32 = 20.0;
        pub const PADDING_X: f32 = 20.0;
        pub const PADDING_BOTTOM: f32 = 18.0;
        /// Between the text and the actions (`.banner p{margin:2px 0 12px}`).
        pub const TEXT_GAP_TOP: f32 = 2.0;
        pub const TEXT_GAP_BOTTOM: f32 = 12.0;
        /// The name tab: 13 pt above the banner's top edge, 16 pt in.
        pub const TAB_RISE: f32 = 13.0;
        pub const TAB_LEFT: f32 = 16.0;
        pub const TAB_PADDING_X: f32 = 12.0;
        pub const TAB_FILL: egui::Color32 = super::super::PANEL_RAISED;
        pub const TAB_BORDER_COLOR: egui::Color32 = super::super::RIM;
        pub const TAB_FOREGROUND: egui::Color32 = super::super::PARCHMENT;
        pub const TAB_RADIUS: f32 = 3.0;
        /// The ghost action (`.bb.g`): 32 pt high, 1 pt `#f3e3bd80`.
        pub const ACTION_HEIGHT: f32 = 32.0;
        pub const ACTION_PADDING_X: f32 = 16.0;
        pub const ACTION_RADIUS: f32 = super::super::rounded::MD;
        pub const GHOST_BORDER: egui::Color32 = super::super::rgba(0xf3e3_bd80);
        /// The primary action (`.bb.p`, Story 6.6: Resume): `parchment`
        /// fill, `ink` text, no border; same height, padding and radius.
        pub const PRIMARY_FILL: egui::Color32 = super::super::PARCHMENT;
        pub const PRIMARY_FOREGROUND: egui::Color32 = super::super::INK;
        /// Between the actions (`.b-actions{gap:10px}`), centred as a group.
        pub const ACTION_GAP: f32 = 10.0;
        /// The "Details" link (`.b-actions .details`): 13 pt, `text-muted`,
        /// underlined 3 pt under the baseline, at the action row's right
        /// end inside the padding; `amber` while hovered or focused.
        pub const DETAILS_SIZE: f32 = 13.0;
        pub const DETAILS_COLOR: egui::Color32 = super::super::TEXT_MUTED;
        pub const DETAILS_HOT_COLOR: egui::Color32 = super::super::AMBER;
        pub const DETAILS_UNDERLINE_OFFSET: f32 = 3.0;
        pub const DETAILS_UNDERLINE: f32 = 1.0;
        /// The link's line height for the layout (a whole number at least
        /// the galley's height at pixel densities 1–2).
        pub const DETAILS_HEIGHT: f32 = 18.0;
        /// The ▾ on the bottom edge.
        pub const CHEVRON_SIZE: f32 = 12.0;
    }

    /// The note-view header (`.ch`, `.tbtn`, `.time`, `.dim` in the mock).
    pub mod note_view_header {
        pub const FILL: egui::Color32 = super::super::PARCHMENT_HEADER;
        pub const RULE: egui::Color32 = super::super::PARCHMENT_GRID;
        pub const PADDING_X: f32 = 30.0;
        pub const TRANSPORT_BUTTON: f32 = 26.0;
        pub const TRANSPORT_GAP: f32 = 6.0;
        pub const TIME_GAP: f32 = 4.0;
        /// The transport with no song (and until Epic 6 plays).
        pub const DIM_OPACITY: f32 = 0.45;
    }

    /// `components.segmented-toggle` (Story 5.8): the Roll / Staff toggle,
    /// mock `.seg` (padding 3/14, 13 px / 600).
    pub mod segmented_toggle {
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::INK;
        pub const ACTIVE_FILL: egui::Color32 = super::super::INK;
        pub const ACTIVE_FG: egui::Color32 = super::super::PARCHMENT;
        pub const FG: egui::Color32 = super::super::INK;
        pub const RADIUS: f32 = super::super::rounded::XL;
        pub const PADDING_Y: f32 = 3.0;
        pub const PADDING_X: f32 = 14.0;
        /// A disabled segment (Staff until Epic 9): `button-disabled`.
        pub const DISABLED_OPACITY: f32 = 0.45;
    }

    /// The header's "Preview · PC only" (mock `.pv`: 12 px, 75 %).
    pub mod preview_label {
        pub const COLOR: egui::Color32 = super::super::INK;
        pub const OPACITY: f32 = 0.75;
        /// The mock's `.ch` gap between header groups.
        pub const GROUP_GAP: f32 = 14.0;
    }

    /// The Roll's ruler (Story 5.8, `DESIGN.md:716`; sizes from the Hybrid
    /// roll in `mockups/key-dialogs.html`, a draft where DESIGN.md is
    /// silent).
    pub mod ruler {
        pub const FILL: egui::Color32 = super::super::PARCHMENT_RULER;
        pub const TICK: egui::Color32 = super::super::INK_RULER;
        pub const CORNER_FILL: egui::Color32 = super::super::PARCHMENT_HEADER;
        pub const CORNER_LABEL: &str = "note \u{b7} input";
        pub const CORNER_LABEL_COLOR: egui::Color32 = super::super::INK_SOFT;
        pub const CORNER_LABEL_X: f32 = 10.0;
        /// A beat tick: 4 pt at the ruler's bottom, 60 %.
        pub const BEAT_TICK: f32 = 4.0;
        pub const BEAT_OPACITY: f32 = 0.6;
        /// A labelled tick (every 2 s): 8 pt, full.
        pub const LONG_TICK: f32 = 8.0;
        pub const LABEL_X: f32 = 3.0;
        pub const LABEL_TOP: f32 = 3.0;
        /// The vertical grid at every drawn beat: 1 pt `parchment-grid`, 55 %.
        pub const GRID: egui::Color32 = super::super::PARCHMENT_GRID;
        pub const GRID_OPACITY: f32 = 0.55;
    }

    /// `components.lane`.
    pub mod lane {
        pub const FILL: egui::Color32 = super::super::PARCHMENT;
        pub const FILL_ACCIDENTAL: egui::Color32 = super::super::PARCHMENT_LANE_ALT;
        pub const SEPARATOR: f32 = 1.0;
        pub const SEPARATOR_COLOR: egui::Color32 = super::super::PARCHMENT_RULE;
    }

    /// `components.lane-header`; insets from the mock (name 8 pt in,
    /// fingering 6 pt from the right).
    pub mod lane_header {
        pub const FILL: egui::Color32 = super::super::PARCHMENT_HEADER;
        pub const FILL_ACCIDENTAL: egui::Color32 = super::super::PARCHMENT_HEADER_ALT;
        pub const NAME_COLOR: egui::Color32 = super::super::INK;
        pub const FINGERING_COLOR: egui::Color32 = super::super::INK_SOFT;
        pub const NAME_X: f32 = 8.0;
        pub const FINGERING_RIGHT: f32 = 6.0;
    }

    /// `components.note-bar`.
    pub mod note_bar {
        pub const FILL: egui::Color32 = super::super::NOTE;
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::INK;
        pub const RADIUS: f32 = super::super::rounded::SM;
        /// Gap above and below a bar in its lane (D4: 3 pt at 21 pt lanes).
        pub const MARGIN_Y: f32 = 3.0;
        /// Inset at each end (the mock's 1 px gap between notes).
        pub const INSET_X: f32 = 1.0;
        pub const MIN_WIDTH: f32 = 3.0;
    }

    /// `components.out-of-range-zone` (Story 5.9).
    pub mod out_of_range_zone {
        pub const FILL: egui::Color32 = super::super::OUT_OF_RANGE_ZONE;
        pub const LABEL: egui::Color32 = super::super::OUT_OF_RANGE_INK;
        pub const DIVIDER: f32 = 1.0;
        pub const DIVIDER_COLOR: egui::Color32 = super::super::PARCHMENT_GRID;
        pub const DIVIDER_DASH: f32 = 4.0;
        pub const DIVIDER_GAP: f32 = 3.0;
        pub const LABEL_X: f32 = 8.0;
    }

    /// `components.ghost-note`; sizes from direction 3 (a draft where
    /// DESIGN.md is silent).
    pub mod ghost_note {
        pub const FILL: egui::Color32 = super::super::OUT_OF_RANGE_NOTE;
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::OUT_OF_RANGE_INK;
        pub const RADIUS: f32 = super::super::rounded::SM;
        pub const DASH: f32 = 2.0;
        pub const DASH_GAP: f32 = 2.0;
        pub const HEIGHT: f32 = 16.0;
        /// From the zone's outer edge (top zone: its top).
        pub const INSET_Y: f32 = 7.0;
        pub const LABEL_GAP: f32 = 5.0;
        pub const LABEL_COLOR: egui::Color32 = super::super::OUT_OF_RANGE_INK;
        /// A label closer than this to the previous one is skipped (D4).
        pub const LABEL_SKIP_GAP: f32 = 12.0;
    }

    /// `components.fold-target`.
    pub mod fold_target {
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::OUT_OF_RANGE_INK;
        pub const RADIUS: f32 = super::super::rounded::SM;
        pub const DASH: f32 = 3.0;
        pub const DASH_GAP: f32 = 2.0;
    }

    /// The dashed leader from a ghost to its fold target (`DESIGN.md:720`:
    /// 70 %).
    pub mod leader {
        pub const COLOR: egui::Color32 = super::super::OUT_OF_RANGE_INK;
        pub const OPACITY: f32 = 0.7;
        pub const WIDTH: f32 = 1.0;
        pub const DASH: f32 = 2.0;
        pub const DASH_GAP: f32 = 3.0;
    }

    /// `components.official-song-group` (Story 5.9).
    pub mod official_song_group {
        pub const FILL: egui::Color32 = super::super::EMBER_WASH;
        pub const BORDER: f32 = 1.6;
        pub const BORDER_COLOR: egui::Color32 = super::super::EMBER;
        pub const RADIUS: f32 = super::super::rounded::LG;
        pub const NOTE_FILL: egui::Color32 = super::super::EMBER;
        pub const DASH: f32 = 5.0;
        pub const DASH_GAP: f32 = 3.0;
        /// Around the notes' union (D6).
        pub const PAD_X: f32 = 5.0;
        pub const PAD_Y: f32 = 7.0;
    }

    /// `components.official-song-label`; the tab's size from direction 3.
    pub mod official_song_label {
        pub const FILL: egui::Color32 = super::super::EMBER;
        pub const FG: egui::Color32 = super::super::ON_EMBER;
        pub const RADIUS: f32 = super::super::rounded::SM;
        pub const HEIGHT: f32 = 18.0;
        pub const PADDING_X: f32 = 7.0;
        /// Between the tab and the group.
        pub const GAP: f32 = 1.0;
    }

    /// `components.stepper-button` (Story 5.10; mock `.steps span`,
    /// `.sbtn`).
    pub mod stepper_button {
        pub const FILL: egui::Color32 = super::super::WELL;
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::RULE_STRONG;
        pub const RADIUS: f32 = super::super::rounded::MD;
        pub const HEIGHT: f32 = 28.0;
        pub const FG: egui::Color32 = super::super::TEXT;
        /// Between buttons in a row (`.steps{gap:4px}`).
        pub const GAP: f32 = 4.0;
        /// Under the value row (`.steps{margin-top:6px}`).
        pub const ROW_GAP: f32 = 6.0;
        /// `button-disabled`.
        pub const DISABLED_OPACITY: f32 = 0.45;
        /// The tempo row's square buttons (`.sbtn` 28×28) and gaps.
        pub const SQUARE: f32 = 28.0;
        pub const TEMPO_GAP: f32 = 6.0;
        /// The Reset button's side padding (D4, draft).
        pub const PADDING_X: f32 = 10.0;
    }

    /// `components.stepper-button-active`.
    pub mod stepper_button_active {
        pub const FILL: egui::Color32 = super::super::AMBER;
        pub const FG: egui::Color32 = super::super::INK;
        pub const GLOW: egui::Color32 = super::super::AMBER_GLOW;
    }

    /// `components.chip-auto` (mock `.auto`: padding 1/7).
    pub mod chip_auto {
        pub const FILL: egui::Color32 = super::super::AMBER_WASH;
        pub const FG: egui::Color32 = super::super::AMBER;
        pub const RADIUS: f32 = super::super::rounded::LG;
        pub const PADDING_X: f32 = 7.0;
        pub const PADDING_Y: f32 = 1.0;
        /// From the value (`.stepper{gap:8px}`).
        pub const GAP: f32 = 8.0;
    }

    /// `components.fit-warning` (mock `.warn`: padding 5/8, 600).
    pub mod fit_warning {
        pub const FILL: egui::Color32 = super::super::EMBER_WASH;
        pub const BORDER_LEFT: f32 = 3.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::EMBER;
        pub const FG: egui::Color32 = super::super::EMBER_TEXT;
        pub const PADDING_X: f32 = 8.0;
        pub const PADDING_Y: f32 = 5.0;
        /// Under the fit summary.
        pub const GAP: f32 = 6.0;
    }

    /// The tempo row's BPM field (mock `.bpm u`).
    pub mod bpm_field {
        pub const FILL: egui::Color32 = super::super::WELL;
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::RIM;
        pub const RADIUS: f32 = super::super::rounded::SM;
        pub const WIDTH: f32 = 44.0;
        pub const PADDING_X: f32 = 6.0;
        pub const PADDING_Y: f32 = 3.0;
        /// After the "BPM" caption.
        pub const GAP: f32 = 4.0;
        pub const FG: egui::Color32 = super::super::TEXT;
        pub const CAPTION: egui::Color32 = super::super::TEXT_MUTED;
    }

    /// The song panel's Story 5.10 blocks (mock `.fit{margin-top:8px}`).
    pub mod song_controls {
        pub const SUMMARY_GAP: f32 = 8.0;
        pub const SUMMARY_BOLD: egui::Color32 = super::super::TEXT;
        pub const SUMMARY_FG: egui::Color32 = egui::Color32::from_rgb(0xe2, 0xd0, 0xa8);
        pub const VALUE_MIN_WIDTH: f32 = 48.0;
        pub const TOO_SHORT: egui::Color32 = super::super::STATUS_ERROR;
        pub const TOO_SHORT_GAP: f32 = 4.0;
    }

    /// `components.playhead`; the handle from `DESIGN.md:716`.
    pub mod playhead {
        pub const COLOR: egui::Color32 = super::super::EMBER;
        pub const WIDTH: f32 = 2.0;
        pub const HANDLE_WIDTH: f32 = 12.0;
    }

    /// `components.button-listen` (Story 5.11, UX-DR33): the secondary big
    /// button (`.big.secondary` in the mocks).
    pub mod button_listen {
        pub const FILL: egui::Color32 = super::super::WELL;
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::RIM;
        pub const FG: egui::Color32 = super::super::TEXT;
        pub const RADIUS: f32 = super::super::rounded::XL;
        /// `button-disabled`: drawn at this opacity, no glow.
        pub const DISABLED_OPACITY: f32 = 0.45;
    }

    /// `components.button-stop-live` (Story 6.4, DESIGN.md:442–446): STOP
    /// during a countdown or a play: ember fill, on-ember foreground, no
    /// border, no fade, the ember glow (blur `glow::STOP_LIVE`).
    pub mod button_stop_live {
        pub const FILL: egui::Color32 = super::super::EMBER;
        pub const FG: egui::Color32 = super::super::ON_EMBER;
        pub const GLOW_COLOR: egui::Color32 = super::super::EMBER;
        pub const RADIUS: f32 = super::super::rounded::XL;
    }

    /// The countdown overlay (Story 6.4, DESIGN.md:472–479, :740; mock
    /// direction 3 `.cd-veil`, `.cd-num`, `.cd-sub`).
    pub mod countdown {
        use super::super::{Family, TypeStyle};
        /// `countdown-veil`: `veil` (80 %) over the note-view card.
        pub const VEIL: egui::Color32 = super::super::VEIL;
        /// The card's corner radius (the veil follows it).
        pub const RADIUS: f32 = super::super::rounded::XL;
        /// `countdown-numeral`: cream (`text`).
        pub const NUMERAL: egui::Color32 = super::super::TEXT;
        /// Its outline: `frame`, 2 pt, drawn as 8 offset copies.
        pub const OUTLINE: egui::Color32 = super::super::FRAME;
        pub const OUTLINE_WIDTH: f32 = 2.0;
        pub const OUTLINE_COPIES: usize = 8;
        /// The soft amber halo behind the numeral (`amber-glow`), a CSS
        /// blur of 24 px as the mock's `.cd-num` text-shadow.
        pub const HALO: egui::Color32 = super::super::AMBER_GLOW;
        pub const HALO_BLUR: u8 = 24;
        /// The halo rect: the numeral's ink bounds grown by this.
        pub const HALO_PAD: f32 = 10.0;
        /// The sub-line, 4 pt under the numeral (`.cd-sub{margin-top:4px}`):
        /// 14 pt semibold cream.
        pub const SUB_GAP: f32 = 4.0;
        pub const SUB_STYLE: TypeStyle = TypeStyle::new(Family::Body, 14.0, 600.0);
        pub const SUB: egui::Color32 = super::super::TEXT;
    }

    /// `components.end-card` (Story 6.7, UX-DR46; DESIGN.md:485–491, :748;
    /// mock `.endcard`, `.pb.ink`, `.pb.out`): a parchment card about 440
    /// pt wide, `rounded.lg`, a `card-inset` Frame ring, the four corner
    /// brackets; centred on the note view horizontally, its centre at 52 %
    /// of the card's height.
    pub mod end_card {
        pub const WIDTH: f32 = 440.0;
        pub const FILL: egui::Color32 = super::super::PARCHMENT;
        pub const FOREGROUND: egui::Color32 = super::super::INK;
        pub const SONG_NAME: egui::Color32 = super::super::AMBER_INK;
        pub const DETAIL: egui::Color32 = super::super::INK_SOFT;
        pub const RADIUS: f32 = super::super::rounded::LG;
        /// The Frame ring around it (`box-shadow: 0 0 0 6px var(--frame)`).
        pub const RING: f32 = super::super::spacing::CARD_INSET;
        pub const RING_COLOR: egui::Color32 = super::super::FRAME;
        /// The centre's height in the note-view card (`top: 52%`).
        pub const TOP_FRACTION: f32 = 0.52;
        /// `padding: 24px 30px 20px`.
        pub const PADDING_TOP: f32 = 24.0;
        pub const PADDING_X: f32 = 30.0;
        pub const PADDING_BOTTOM: f32 = 20.0;
        /// The title's line (`card-title` 24 pt × 1.2, whole points, G.28).
        pub const TITLE_HEIGHT: f32 = 29.0;
        /// `h4 { margin-bottom: 4px }`.
        pub const TITLE_GAP: f32 = 4.0;
        /// The detail line (`small`, 12.5 pt; whole points, G.28).
        pub const DETAIL_HEIGHT: f32 = 18.0;
        /// `.d { margin-bottom: 16px }`.
        pub const DETAIL_GAP: f32 = 16.0;
        /// Between Play again and Close (`.pb { margin: 0 5px }`); the
        /// buttons are the parchment pair (`parchment_button`: ink fill,
        /// ink outline), as on the empty state.
        pub const BUTTON_GAP: f32 = 10.0;
    }

    /// `components.button-play-primary` (Story 6.2, UX-DR39): Play from
    /// cursor, the primary big button (`.big.primary` in the mocks).
    pub mod button_play_primary {
        pub const FILL: egui::Color32 = super::super::AMBER;
        pub const FG: egui::Color32 = super::super::INK;
        pub const RADIUS: f32 = super::super::rounded::XL;
        /// `components.button-play-primary.glow` colour (blur:
        /// `glow::PLAY_PRIMARY`).
        pub const GLOW_COLOR: egui::Color32 = super::super::AMBER_GLOW;
        /// `button-disabled`: drawn at this opacity, no glow.
        pub const DISABLED_OPACITY: f32 = 0.45;
    }

    /// `components.button-play-secondary` (Story 6.1, UX-DR39): Play from
    /// start, the secondary big button (`.big.secondary` in the mocks).
    pub mod button_play_secondary {
        pub const FILL: egui::Color32 = super::super::WELL;
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::RIM;
        pub const FG: egui::Color32 = super::super::TEXT;
        pub const RADIUS: f32 = super::super::rounded::XL;
        /// `button-disabled`: drawn at this opacity, no glow.
        pub const DISABLED_OPACITY: f32 = 0.45;
    }

    /// The Listen icon (`components.fairy-orb-icon`, `DESIGN.md:420–425,
    /// 734`), in its 22 pt box: the geometry of
    /// `mockups/key-editor-staff.html:348`.
    pub mod listen_icon {
        pub const SIZE: f32 = super::super::spacing::ORB_ICON_SIZE;
        /// The cream core: centre and radius.
        pub const CORE: (f32, f32, f32) = (11.0, 12.0, 3.4);
        pub const CORE_COLOR: egui::Color32 = super::super::ON_EMBER;
        /// The amber glow behind it: centre, radius, opacity.
        pub const GLOW: (f32, f32, f32) = (11.0, 12.0, 5.5);
        pub const GLOW_OPACITY: f32 = 0.75;
        pub const GLOW_COLOR: egui::Color32 = super::super::AMBER;
        /// One pair of wings: the left one's centre (the right one mirrors
        /// it), radii and tilt (degrees, the left one tilted up-left).
        pub const WING: (f32, f32) = (6.6, 7.4);
        pub const WING_RX: f32 = 4.6;
        pub const WING_RY: f32 = 2.5;
        pub const WING_TILT: f32 = 35.0;
        pub const WING_COLOR: egui::Color32 = super::super::TEXT;
        pub const WING_FILL_OPACITY: f32 = 0.22;
        pub const WING_STROKE_OPACITY: f32 = 0.85;
        pub const WING_STROKE: f32 = 1.0;
        /// Points on each wing's outline.
        pub const WING_POINTS: usize = 24;
        /// Two sparkle dots trailing below-left: centre, radius, opacity.
        pub const SPARKLES: [(f32, f32, f32, f32); 2] =
            [(5.2, 17.2, 1.0, 1.0), (2.8, 19.6, 0.7, 0.7)];
        pub const SPARKLE_COLOR: egui::Color32 = super::super::AMBER;
    }

    /// The note-view header's audio failure line (Story 5.11 D7, draft): a
    /// 3 pt ember bar, the message in ink, then Retry.
    pub mod header_error {
        /// After the time readout.
        pub const GAP: f32 = 12.0;
        pub const BAR_WIDTH: f32 = 3.0;
        pub const BAR_COLOR: egui::Color32 = super::super::EMBER;
        /// Bar to text.
        pub const BAR_GAP: f32 = 6.0;
        pub const FG: egui::Color32 = super::super::INK;
        /// Text to Retry.
        pub const RETRY_GAP: f32 = 8.0;
    }

    /// The Retry pill in the header (D7, draft): ink outline, ink text.
    pub mod retry_pill {
        pub const BORDER: f32 = 1.0;
        pub const BORDER_COLOR: egui::Color32 = super::super::INK;
        pub const FG: egui::Color32 = super::super::INK;
        pub const RADIUS: f32 = super::super::rounded::FULL;
        pub const PADDING_X: f32 = 10.0;
        pub const PADDING_Y: f32 = 2.0;
    }
}

/// Glow blur values: the `<n>` of every `components.*.glow` string written
/// `Shadow blur <n>px` in `DESIGN.md`. They are CSS `box-shadow` blur radii
/// (as in the mocks); `ui::paint::paint_glow` converts them to epaint's
/// feather width (`paint::feather_from_css_blur`, owner eye check
/// 2026-11-27). `u8` like `Shadow.blur`.
pub mod glow {
    /// `components.status-led.glow`.
    pub const STATUS_LED: u8 = 8;
    /// `components.stepper-button-active.glow`.
    pub const STEPPER_ACTIVE: u8 = 10;
    /// `components.button-play-primary.glow`.
    pub const PLAY_PRIMARY: u8 = 16;
    /// `components.button-stop-live.glow`.
    pub const STOP_LIVE: u8 = 18;
    /// `components.fairy-orb-icon.glow`.
    pub const ORB: u8 = 8;
    /// `components.modal-dialog.glow` (the primary action button).
    pub const MODAL_PRIMARY: u8 = 12;
    /// `components.gamepad-control-lit.glow` (Story 6.5; the mock's
    /// `stdDeviation=3`, σ = n / 2).
    pub const GAMEPAD_LIT: u8 = 6;
}

/// Every glow constant by the `DESIGN.md` component that names it.
#[must_use]
pub fn glow_tokens() -> &'static [(&'static str, u8)] {
    use glow::*;
    &[
        ("status-led", STATUS_LED),
        ("stepper-button-active", STEPPER_ACTIVE),
        ("button-play-primary", PLAY_PRIMARY),
        ("button-stop-live", STOP_LIVE),
        ("fairy-orb-icon", ORB),
        ("modal-dialog", MODAL_PRIMARY),
        ("gamepad-control-lit", GAMEPAD_LIT),
    ]
}

/// The three bundled type families (UX-DR2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Cormorant Garamond, egui family `Name("display")`.
    Display,
    /// Nunito Sans, egui `Proportional`.
    Body,
    /// Hack (egui `default_fonts`), egui `Monospace`.
    Code,
}

/// The egui family name of the display face (Cormorant Garamond first).
pub const DISPLAY_FAMILY_NAME: &str = "display";

impl Family {
    /// The `fontFamily` value of `DESIGN.md`.
    #[must_use]
    pub const fn design_name(self) -> &'static str {
        match self {
            Self::Display => "Cormorant Garamond",
            Self::Body => "Nunito Sans",
            Self::Code => "Hack",
        }
    }

    /// The egui font family the fonts module installs for it.
    #[must_use]
    pub fn egui_family(self) -> FontFamily {
        match self {
            Self::Display => FontFamily::Name(DISPLAY_FAMILY_NAME.into()),
            Self::Body => FontFamily::Proportional,
            Self::Code => FontFamily::Monospace,
        }
    }

    /// Whether the face has a `wght` axis (Hack is a static font).
    #[must_use]
    pub const fn is_variable(self) -> bool {
        !matches!(self, Self::Code)
    }
}

/// A typography token.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    pub family: Family,
    /// Points (`DESIGN.md` px = egui points).
    pub size: f32,
    /// The `wght` axis value.
    pub weight: f32,
    /// Line height as a factor of `size` (`DESIGN.md` `lineHeight`), if set.
    pub line_height: Option<f32>,
    /// Extra letter spacing in em (`DESIGN.md` `letterSpacing`), 0 if unset.
    pub letter_spacing_em: f32,
}

impl TypeStyle {
    const fn new(family: Family, size: f32, weight: f32) -> Self {
        Self {
            family,
            size,
            weight,
            line_height: None,
            letter_spacing_em: 0.0,
        }
    }

    const fn lh(self, factor: f32) -> Self {
        Self {
            line_height: Some(factor),
            ..self
        }
    }

    const fn ls(self, em: f32) -> Self {
        Self {
            letter_spacing_em: em,
            ..self
        }
    }

    /// The egui font id (size + family).
    #[must_use]
    pub fn font_id(&self) -> FontId {
        FontId::new(self.size, self.family.egui_family())
    }

    /// Extra letter spacing in points (`em × size`).
    #[must_use]
    pub fn letter_spacing_pt(&self) -> f32 {
        self.letter_spacing_em * self.size
    }
}

use Family::{Body, Code, Display};

pub const BRAND: TypeStyle = TypeStyle::new(Display, 23.0, 700.0);
pub const DIALOG_TITLE: TypeStyle = TypeStyle::new(Display, 21.0, 700.0).lh(1.2);
pub const PANEL_TAB: TypeStyle = TypeStyle::new(Display, 16.0, 700.0);
pub const CARD_TITLE: TypeStyle = TypeStyle::new(Display, 24.0, 700.0).lh(1.2);
pub const COUNTDOWN: TypeStyle = TypeStyle::new(Display, 128.0, 700.0).lh(1.0);
pub const BODY: TypeStyle = TypeStyle::new(Body, 13.5, 400.0).lh(1.45);
pub const BODY_STRONG: TypeStyle = TypeStyle::new(Body, 13.5, 600.0);
pub const BANNER_TEXT: TypeStyle = TypeStyle::new(Body, 15.0, 400.0).lh(1.4);
/// Dialog body text and checklist rows (Story 4.3, from the mock).
pub const DIALOG_BODY: TypeStyle = TypeStyle::new(Body, 14.5, 400.0).lh(1.5);
pub const LABEL: TypeStyle = TypeStyle::new(Body, 11.5, 700.0).ls(0.06);
pub const SMALL: TypeStyle = TypeStyle::new(Body, 12.5, 400.0);
/// The banner's "Details" link (Story 6.6, mock `.details`: 13 px).
pub const BANNER_LINK: TypeStyle =
    TypeStyle::new(Body, components::banner_dialogue::DETAILS_SIZE, 400.0);
pub const FILENAME: TypeStyle = TypeStyle::new(Body, 15.0, 600.0);
pub const VALUE_LG: TypeStyle = TypeStyle::new(Body, 24.0, 700.0);
pub const VALUE_MD: TypeStyle = TypeStyle::new(Body, 17.0, 700.0);
pub const BUTTON_LG: TypeStyle = TypeStyle::new(Body, 17.0, 700.0).lh(1.1);
pub const BUTTON_LG_SUB: TypeStyle = TypeStyle::new(Body, 12.5, 400.0);
/// Dialog action buttons (Story 4.3, from the mock).
pub const BUTTON_MD: TypeStyle = TypeStyle::new(Body, 14.0, 700.0);
pub const LANE_NAME: TypeStyle = TypeStyle::new(Body, 12.0, 700.0);
pub const LANE_FINGERING: TypeStyle = TypeStyle::new(Body, 10.5, 400.0);
pub const RULER: TypeStyle = TypeStyle::new(Body, 10.5, 400.0);
pub const NOTE_LABEL: TypeStyle = TypeStyle::new(Body, 11.5, 700.0);
pub const GLYPH: TypeStyle = TypeStyle::new(Body, 10.5, 700.0);
pub const KEY_CHIP: TypeStyle = TypeStyle::new(Body, 10.0, 600.0);
/// The letters on the gamepad's controls (Story 4.8): `typography.key-chip`'s
/// family and size, bold (mock `.pb`: 10 px, 700). Not a `DESIGN.md` token:
/// the AC names it "key-chip-sized bold text".
pub const GAMEPAD_LETTER: TypeStyle = TypeStyle::new(Body, 10.0, 700.0);
/// The "Keys active" chip (Story 4.9, lifted from
/// `mockups/key-empty-state.html`: `.ph em{font-size:11.5px;font-weight:700}`).
pub const CHIP: TypeStyle = TypeStyle::new(Body, 11.5, 700.0);
/// The gamepad legend's control names (Story 4.8, lifted from
/// `mockups/key-empty-state.html`: `.legend b`).
pub const LEGEND_NAME: TypeStyle = TypeStyle::new(Body, 12.5, 600.0);
/// The bottom bar's safety note (Story 4.7, lifted from
/// `mockups/key-empty-state.html`: `.safety{font-size:13px;line-height:1.35}`).
pub const SAFETY_NOTE: TypeStyle = TypeStyle::new(Body, 13.0, 400.0).lh(1.35);
/// `typography.code` is a note in `DESIGN.md` ("Hack, size 13px",
/// confirmed by the owner 2026-11-27, UX Open Question 7). Hack is static: the
/// weight is its only weight, Regular.
pub const CODE: TypeStyle = TypeStyle::new(Code, 13.0, 400.0);
/// The song panel's Open… pill (Story 5.7, `.pill` in the mock).
pub const BUTTON_SMALL: TypeStyle = TypeStyle::new(Body, 12.5, 600.0);
/// The example chips (Story 5.7, `.chips span` in the mock).
pub const EXAMPLE_CHIP: TypeStyle = TypeStyle::new(Body, 13.0, 600.0);
/// "Drop a .mid or score here" (Story 5.7, `.drop .dt` in the mock).
pub const DROP_TITLE: TypeStyle = TypeStyle::new(Body, 17.0, 700.0);
/// The song panel's footer hint (Story 5.7, `.phint` in the mock).
pub const PANEL_HINT: TypeStyle = TypeStyle::new(Body, 12.0, 400.0);
/// The Roll / Staff toggle's segments (mock `.seg`, Story 5.8).
pub const SEGMENT: TypeStyle = TypeStyle::new(Body, 13.0, 600.0);
/// "Preview · PC only" (mock `.pv`, Story 5.8).
pub const PREVIEW_LABEL: TypeStyle = TypeStyle::new(Body, 12.0, 400.0);
/// A ghost note's label (`DESIGN.md:720`: 11 px semibold, Story 5.9).
pub const GHOST_LABEL: TypeStyle = TypeStyle::new(Body, 11.0, 600.0);
/// A stepper button's label (mock `.steps span`: 13 px / 600, Story 5.10).
pub const STEP_LABEL: TypeStyle = TypeStyle::new(Body, 13.0, 600.0);
/// The BPM field (mock `.bpm u`: 14 px / 700).
pub const BPM_VALUE: TypeStyle = TypeStyle::new(Body, 14.0, 700.0);
/// The fit summary's counts (`small` bold).
pub const SMALL_BOLD: TypeStyle = TypeStyle::new(Body, 12.5, 700.0);
/// The warning row (`.warn`: 12.5 px / 600).
pub const SMALL_STRONG: TypeStyle = TypeStyle::new(Body, 12.5, 600.0);

/// Every typography token by its `DESIGN.md` name.
#[must_use]
pub fn typography_tokens() -> &'static [(&'static str, TypeStyle)] {
    &[
        ("brand", BRAND),
        ("dialog-title", DIALOG_TITLE),
        ("panel-tab", PANEL_TAB),
        ("card-title", CARD_TITLE),
        ("countdown", COUNTDOWN),
        ("body", BODY),
        ("body-strong", BODY_STRONG),
        ("banner-text", BANNER_TEXT),
        ("dialog-body", DIALOG_BODY),
        ("label", LABEL),
        ("small", SMALL),
        ("filename", FILENAME),
        ("value-lg", VALUE_LG),
        ("value-md", VALUE_MD),
        ("button-lg", BUTTON_LG),
        ("button-lg-sub", BUTTON_LG_SUB),
        ("button-md", BUTTON_MD),
        ("lane-name", LANE_NAME),
        ("lane-fingering", LANE_FINGERING),
        ("ruler", RULER),
        ("note-label", NOTE_LABEL),
        ("glyph", GLYPH),
        ("key-chip", KEY_CHIP),
        ("chip", CHIP),
        ("legend-name", LEGEND_NAME),
        ("safety-note", SAFETY_NOTE),
        ("code", CODE),
    ]
}

/// A `CornerRadius` from a `rounded` token, clamped to egui's `u8` range.
#[must_use]
pub fn corner(radius: f32) -> CornerRadius {
    // Float-to-int `as` saturates anyway; the clamp states the intent.
    let r = radius.round().clamp(0.0, 255.0) as u8;
    CornerRadius::same(r)
}

/// Text in a typography token: family, size, `wght`, letter spacing and line
/// height. The weight always comes from the token (never `strong()`).
#[must_use]
pub fn rich(style: &TypeStyle, text: impl Into<String>) -> RichText {
    let mut t = RichText::new(text)
        .font(style.font_id())
        .extra_letter_spacing(style.letter_spacing_pt())
        .line_height(style.line_height.map(|f| f * style.size));
    if style.family.is_variable() {
        t = t.variation("wght", style.weight);
    }
    t
}

/// A label: uppercase, in the `label` token (0.06 em tracking).
#[must_use]
pub fn label(text: &str) -> RichText {
    rich(&LABEL, text.to_uppercase())
}

/// The frame of every themed tooltip (`components.tooltip`): `panel-raised`
/// fill, 1 pt `rim-soft` border, radius `rounded.md`, the mock's padding,
/// no shadow (like the dialog frame). egui's own tooltips would use the
/// window frame (`rim`, `rounded.lg`), so themed widgets pass this frame
/// to their tooltip explicitly (Story 4.5).
pub fn tooltip_frame() -> egui::Frame {
    let (y, x) = components::TOOLTIP_PADDING;
    egui::Frame::new()
        .fill(PANEL_RAISED)
        .stroke(Stroke::new(components::TOOLTIP_BORDER_WIDTH, RIM_SOFT))
        .corner_radius(corner(rounded::MD))
        .inner_margin(egui::Margin::symmetric(x as i8, y as i8))
}

/// The dark visuals from the tokens. egui's built-in widgets keep egui's own
/// focus look: the themed widgets of `ui::widgets` paint the token focus ring
/// (`ui::paint::paint_focus_ring`), and a story that first uses a built-in
/// widget (TextEdit in 9.2, ComboBox in 5.x) wraps it and calls the same
/// helper (Story 4.3 D8).
#[must_use]
pub fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.panel_fill = FRAME;
    v.window_fill = PANEL_RAISED;
    v.window_stroke = Stroke::new(1.0, RIM);
    v.window_corner_radius = corner(rounded::LG);
    v.extreme_bg_color = WELL;
    v.faint_bg_color = PANEL;
    v.widgets.noninteractive.fg_stroke.color = TEXT;
    v.selection.bg_fill = AMBER_WASH;
    v.selection.stroke = Stroke::new(1.0, AMBER);
    v.hyperlink_color = AMBER;
    v
}
