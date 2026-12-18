//! Themed widgets: the thin layer that turns a painting helper into one
//! accessible node (Story 4.3, Story 4.2 decision "basic", G.10). Each
//! widget calls `Response::widget_info` with the closest `egui::Role`; the
//! painting itself comes from `ui::paint` and `ui::symbols`.

use egui::{Align, Align2, Color32, Rect, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2};

use super::bottom_bar::PlayButtonView;
use super::paint::{self, ButtonState};
use super::symbols::{self, Symbol};
use super::theme::{self, TypeStyle};

/// The look of a themed [`button`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// `amber` fill, `ink` text, amber glow.
    Primary,
    /// `well` fill, 1 pt `rim` border, `text`.
    Ghost,
}

/// The size of a themed button with `label` (and a leading icon).
#[must_use]
pub fn button_size(ui: &Ui, label: &str, icon: bool) -> egui::Vec2 {
    use theme::components::modal_dialog::{ACTION_HEIGHT, ACTION_PADDING_X};
    let text = paint::layout_line(ui.ctx(), &theme::BUTTON_MD, label, Color32::PLACEHOLDER);
    let icon_w = if icon {
        theme::BUTTON_MD.size + theme::spacing::S2
    } else {
        0.0
    };
    vec2(
        text.rect.width() + icon_w + 2.0 * ACTION_PADDING_X,
        ACTION_HEIGHT,
    )
}

/// A themed dialog-size button (AC 10): 34 pt high, 18 pt side padding,
/// text in `button-md`, radius `rounded.lg`. Primary has the 12 pt amber
/// glow; disabled (primary or ghost alike, owner decision 2026-11-27) is
/// neutral: `button-disabled` fill, 1 pt neutral border, label in
/// `button-disabled.foreground`, no glow, no amber; it is neither clickable
/// nor focusable. Enabled, it shows the pointer states of
/// `components.state-layer` (hover lightens, pressed darkens the fill and
/// border; label, glow and ring unchanged); disabled shows none. Paints the
/// focus ring and is one `Role::Button` node named `label`.
///
/// Disabled means `enabled == false` or a disabled parent `Ui`: the look,
/// the sense and the AccessKit state all follow that one effective state,
/// and the token opacity is the only fade (egui's own `disabled_alpha` fade
/// of a disabled parent is undone).
pub fn button(
    ui: &mut Ui,
    kind: ButtonKind,
    label: &str,
    enabled: bool,
    icon: Option<Symbol>,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let size = button_size(ui, label, icon.is_some());
    // A disabled button senses nothing: not clickable, not focusable. No
    // `add_enabled_ui` here, so egui adds no fade of its own.
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        // A disabled parent `Ui` has faded its painter by egui's
        // `disabled_alpha` (once per `Ui::disable`, i.e. per disabled
        // scope); undo that so the token opacity below is the only fade.
        let mut faded = ui.painter().clone();
        if !ui.is_enabled() {
            let disabled = ui.visuals().disabled_alpha().max(f32::EPSILON);
            faded.set_opacity((faded.opacity() / disabled).min(1.0));
        }
        let state = ButtonState::of(&resp, enabled);
        paint_button(ui, &faded, rect, kind, label, enabled, icon, state);
    }
    paint::paint_focus_ring(ui, &resp, theme::rounded::LG, false);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    resp
}

/// A [`button`]'s look in a given pointer state, painted only (no sense,
/// no node, never focusable): the gallery's state samples (Story 4.7).
pub fn button_preview(
    ui: &mut Ui,
    kind: ButtonKind,
    label: &str,
    enabled: bool,
    state: ButtonState,
) -> Rect {
    let size = button_size(ui, label, false);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().clone();
    let state = if enabled { state } else { ButtonState::Idle };
    paint_button(ui, &painter, rect, kind, label, enabled, None, state);
    rect
}

#[allow(clippy::too_many_arguments)]
fn paint_button(
    ui: &Ui,
    painter: &egui::Painter,
    rect: Rect,
    kind: ButtonKind,
    label: &str,
    enabled: bool,
    icon: Option<Symbol>,
    state: ButtonState,
) {
    let ppp = ui.ctx().pixels_per_point();
    use theme::components::{
        BUTTON_DISABLED_BORDER, BUTTON_DISABLED_BORDER_WIDTH, BUTTON_DISABLED_FILL,
        BUTTON_DISABLED_TEXT,
    };
    let radius = theme::rounded::LG;
    // Disabled: one neutral look for both kinds (no amber, no glow, no
    // hover or pressed change).
    let (fill, text_color, border) = match (kind, enabled) {
        (ButtonKind::Primary, true) => (theme::AMBER, theme::INK, None),
        (ButtonKind::Ghost, true) => (theme::WELL, theme::TEXT, Some((1.0, theme::RIM))),
        (_, false) => (
            BUTTON_DISABLED_FILL,
            BUTTON_DISABLED_TEXT,
            Some((BUTTON_DISABLED_BORDER_WIDTH, BUTTON_DISABLED_BORDER)),
        ),
    };
    if kind == ButtonKind::Primary && enabled {
        paint::paint_glow(
            painter,
            rect,
            radius,
            theme::glow::MODAL_PRIMARY,
            theme::AMBER_GLOW,
        );
    }
    painter.rect_filled(rect, theme::corner(radius), state.tint(fill));
    if let Some((width, color)) = border {
        painter.rect_stroke(
            rect,
            theme::corner(radius),
            paint::stroke(width, state.tint(color), ppp),
            StrokeKind::Inside,
        );
    }
    let galley = paint::layout_line(ui.ctx(), &theme::BUTTON_MD, label, text_color);
    let content_w = rect.width() - 2.0 * theme::components::modal_dialog::ACTION_PADDING_X;
    let mut x = rect.center().x - content_w / 2.0;
    if let Some(symbol) = icon {
        let side = theme::BUTTON_MD.size;
        let icon_rect = Rect::from_min_size(
            egui::pos2(x, rect.center().y - side / 2.0),
            vec2(side, side),
        );
        symbols::paint_symbol(painter, icon_rect, symbol, text_color, ppp);
        x += side + theme::spacing::S2;
    }
    let y = rect.center().y - galley.rect.height() / 2.0;
    painter.galley(egui::pos2(x, y), galley, text_color);
}

/// A standalone painted symbol (AC 8): `size` × `size`, one `Role::Image`
/// node named `name` in plain words. A name containing one of the 12 symbol
/// characters is a bug (debug assertion): a screen reader would read the
/// glyph, not its meaning.
pub fn symbol(ui: &mut Ui, symbol: Symbol, size: f32, color: Color32, name: &str) -> Response {
    debug_assert!(
        !symbols::has_glyph(name),
        "symbol name `{name}` must be plain words, not a glyph"
    );
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        symbols::paint_symbol(
            ui.painter(),
            rect,
            symbol,
            color,
            ui.ctx().pixels_per_point(),
        );
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, name));
    resp
}

/// A time (or any short numeric text) in fixed-width digit cells (AC 7):
/// one `Role::Label` node named `text`, painted in `text` colour.
pub fn time(ui: &mut Ui, text: &str, style: &TypeStyle) -> Response {
    let size = paint::digits_size(ui.ctx(), style, text);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        paint::paint_digits(ui.painter(), rect.min, text, style, theme::TEXT);
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    resp
}

/// Text painted in a box of its own size, one `Role::Label` node named with
/// the text. `galley` is laid out by the caller (e.g. centred with
/// [`paint::layout`]); `rect` is where its box goes.
pub fn text_node(
    ui: &mut Ui,
    rect: Rect,
    galley: std::sync::Arc<egui::Galley>,
    align: Align2,
) -> Response {
    text_node_colored(ui, rect, galley, align, theme::TEXT)
}

/// [`text_node`] whose galley's placeholder colour (sections laid out with
/// `Color32::PLACEHOLDER`) paints in `color`, e.g. the `parchment` brand
/// of the status strip (Story 4.5).
pub fn text_node_colored(
    ui: &mut Ui,
    rect: Rect,
    galley: std::sync::Arc<egui::Galley>,
    align: Align2,
    color: Color32,
) -> Response {
    let resp = ui.allocate_rect(rect, Sense::hover());
    let text = galley.text().to_owned();
    let pos =
        align.align_size_within_rect(galley.rect.size(), rect).min - galley.rect.min.to_vec2();
    ui.painter().galley(pos, galley, color);
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    resp
}

/// An `inline-hint` (Story 4.6, UX-DR38): `text` in `typography.small`,
/// `text-muted`, left-aligned at `rect.min` and wrapped to `rect`'s width.
/// One `Role::Label` node named with the text, not focusable. Never outside
/// `rect` (Story 4.8, 4.6 finding 15): a text taller than `rect` is clipped
/// to it, and the node's rect is the text box intersected with `rect`. Story
/// 4.8 draws it under the gamepad's legend for every gate reason.
pub fn inline_hint(ui: &mut Ui, rect: Rect, text: &str) -> Response {
    let galley = paint::layout(
        ui.ctx(),
        &theme::SMALL,
        text,
        theme::TEXT_MUTED,
        rect.width(),
        Align::Min,
    );
    let box_rect =
        Rect::from_min_size(rect.min, vec2(rect.width(), galley.rect.height())).intersect(rect);
    let resp = ui.allocate_rect(box_rect, Sense::hover());
    let label = galley.text().to_owned();
    let pos = rect.min - galley.rect.min.to_vec2();
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(pos, galley, theme::TEXT_MUTED);
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, &label));
    resp
}

/// STOP, idle look (`button-stop-idle`, Story 4.7): `stop-idle-fill`, 1 pt
/// `ember` border, radius `rounded.xl`, the painted ■ (16 pt box, no node)
/// at 22 pt from the left, 12 pt gap, then "STOP" (`button-lg`) over "Esc"
/// (`button-lg-sub` at 85 %), the block vertically centred; everything at
/// 75 % opacity, no glow; hover and pressed tint the fill and border
/// (`components.state-layer`, before the 75 %). Always enabled; focusable, clicked by a click,
/// Enter with focus or an AccessKit click (Space never reaches it: the
/// frame start consumes it, `ui::keyboard`). The focus ring is painted at full
/// opacity. One `Role::Button` node "Stop" with the description "Esc stops
/// at any time.". Story 6.4: with `live` (a countdown runs or a play is
/// not idle) the `button-stop-live` look instead (ember fill, on-ember
/// foreground, the ember glow, no border, no fade); same id and node.
pub fn stop_button(ui: &mut Ui, rect: Rect, live: bool) -> Response {
    use crate::stop::{STOP_A11Y_DESCRIPTION, STOP_A11Y_NAME};
    let resp = ui.interact(rect, super::bottom_bar::stop_id(), Sense::click());
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, true);
        if live {
            paint_stop_live(ui, rect, state);
        } else {
            paint_stop(ui, rect, state);
        }
    }
    paint::paint_focus_ring(ui, &resp, theme::rounded::XL, false);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, STOP_A11Y_NAME));
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_description(STOP_A11Y_DESCRIPTION));
    resp
}

/// STOP's idle look in a given pointer state over `rect`, painted only (no
/// sense, no node, never focusable): the gallery's state samples.
pub fn stop_button_preview(ui: &mut Ui, rect: Rect, state: ButtonState) {
    paint_stop(ui, rect, state);
}

/// STOP's live look in a given pointer state over `rect`, painted only:
/// the gallery's sample (Story 6.4).
pub fn stop_button_live_preview(ui: &mut Ui, rect: Rect, state: ButtonState) {
    paint_stop_live(ui, rect, state);
}

/// STOP's live look (`button-stop-live`, Story 6.4) in `state`: the ember
/// glow, the ember fill tinted by the state layer, the ■ and the labels in
/// `on-ember`, the sub-line at 85 %; no border, no fade.
fn paint_stop_live(ui: &Ui, rect: Rect, state: ButtonState) {
    use crate::stop::{STOP_LABEL, STOP_SUB};
    use theme::components::big_button::{ICON_GAP, ICON_SIZE, PADDING_X, SUB_OPACITY};
    use theme::components::button_stop_live as live;
    let painter = ui.painter();
    let ppp = ui.ctx().pixels_per_point();
    paint::paint_glow(
        painter,
        rect,
        live::RADIUS,
        theme::glow::STOP_LIVE,
        live::GLOW_COLOR,
    );
    painter.rect_filled(rect, theme::corner(live::RADIUS), state.tint(live::FILL));
    let icon = Rect::from_min_size(
        egui::pos2(rect.left() + PADDING_X, rect.center().y - ICON_SIZE / 2.0),
        vec2(ICON_SIZE, ICON_SIZE),
    );
    symbols::paint_symbol(painter, icon, Symbol::Stop, live::FG, ppp);
    let sub_color = live::FG.gamma_multiply(SUB_OPACITY);
    let label = paint::layout_line(ui.ctx(), &theme::BUTTON_LG, STOP_LABEL, live::FG);
    let sub = paint::layout_line(ui.ctx(), &theme::BUTTON_LG_SUB, STOP_SUB, sub_color);
    let x = icon.right() + ICON_GAP;
    let block_h = label.rect.height() + sub.rect.height();
    let top = rect.center().y - block_h / 2.0;
    let label_h = label.rect.height();
    painter.galley(egui::pos2(x, top), label, live::FG);
    painter.galley(egui::pos2(x, top + label_h), sub, sub_color);
}

/// STOP's idle look (`button-stop-idle`) in `state`: fill and border tinted
/// by the state layer, then everything at 75 %.
fn paint_stop(ui: &Ui, rect: Rect, state: ButtonState) {
    use crate::stop::{STOP_LABEL, STOP_SUB};
    use theme::components::big_button::{ICON_GAP, ICON_SIZE, PADDING_X, SUB_OPACITY};
    let mut faded = ui.painter().clone();
    faded.multiply_opacity(theme::components::STOP_IDLE_OPACITY);
    let painter = &faded;
    let ppp = ui.ctx().pixels_per_point();
    let radius = theme::corner(theme::rounded::XL);
    painter.rect_filled(rect, radius, state.tint(theme::STOP_IDLE_FILL));
    painter.rect_stroke(
        rect,
        radius,
        paint::stroke(1.0, state.tint(theme::EMBER), ppp),
        StrokeKind::Inside,
    );
    let icon = Rect::from_min_size(
        egui::pos2(rect.left() + PADDING_X, rect.center().y - ICON_SIZE / 2.0),
        vec2(ICON_SIZE, ICON_SIZE),
    );
    symbols::paint_symbol(painter, icon, Symbol::Stop, theme::STOP_IDLE_TEXT, ppp);
    let sub_color = theme::STOP_IDLE_TEXT.gamma_multiply(SUB_OPACITY);
    let label = paint::layout_line(
        ui.ctx(),
        &theme::BUTTON_LG,
        STOP_LABEL,
        theme::STOP_IDLE_TEXT,
    );
    let sub = paint::layout_line(ui.ctx(), &theme::BUTTON_LG_SUB, STOP_SUB, sub_color);
    let x = icon.right() + ICON_GAP;
    let block_h = label.rect.height() + sub.rect.height();
    let top = rect.center().y - block_h / 2.0;
    let label_h = label.rect.height();
    painter.galley(egui::pos2(x, top), label, theme::STOP_IDLE_TEXT);
    painter.galley(egui::pos2(x, top + label_h), sub, sub_color);
}

/// The look of a [`text_button`] (Story 5.7): its text, fill, border,
/// size and focus ring.
#[derive(Clone, Copy, Debug)]
pub struct TextButtonLook {
    pub style: TypeStyle,
    pub foreground: Color32,
    pub fill: Option<Color32>,
    /// Width and colour of a 1 pt-style inside border.
    pub border: Option<(f32, Color32)>,
    pub radius: f32,
    pub padding_x: f32,
    /// A fixed height, else [`Self::text_height`] plus `padding_y` twice.
    pub height: Option<f32>,
    /// The text's line height for the layout: a fixed whole number at least
    /// the galley's height at every pixel density 1–2 (G.28), so nothing
    /// moves with the density (G.1).
    pub text_height: f32,
    pub padding_y: f32,
    /// The focus ring in `amber-ink` (on parchment) instead of `amber`.
    pub on_parchment: bool,
}

impl TextButtonLook {
    /// The empty state's Open… (`.pb.ink`): `ink` fill, `parchment` text.
    #[must_use]
    pub fn parchment_ink() -> Self {
        use theme::components::parchment_button as pb;
        Self {
            style: theme::BUTTON_MD,
            foreground: pb::FOREGROUND,
            fill: Some(pb::FILL),
            border: None,
            radius: pb::RADIUS,
            padding_x: pb::PADDING_X,
            height: Some(pb::HEIGHT),
            text_height: 20.0,
            padding_y: 0.0,
            on_parchment: true,
        }
    }

    /// The parchment pair's outline button (`.pb.out`, Story 6.7: the end
    /// card's Close): `ink` text in a 1 pt `ink` border, no fill; the
    /// geometry of [`Self::parchment_ink`].
    #[must_use]
    pub fn parchment_outline() -> Self {
        use theme::components::parchment_button as pb;
        Self {
            border: Some((pb::BORDER, pb::FILL)),
            fill: None,
            foreground: pb::FILL,
            ..Self::parchment_ink()
        }
    }

    /// An example chip (`.chips span`): `ink` text in a 1 pt `note` pill.
    #[must_use]
    pub fn example_chip() -> Self {
        use theme::components::example_chip as c;
        Self {
            style: theme::EXAMPLE_CHIP,
            foreground: c::FOREGROUND,
            fill: None,
            border: Some((c::BORDER, c::BORDER_COLOR)),
            radius: c::RADIUS,
            padding_x: c::PADDING_X,
            height: None,
            text_height: 19.0,
            padding_y: c::PADDING_Y,
            on_parchment: true,
        }
    }

    /// `components.button-small` (the song panel's Open… pill).
    #[must_use]
    pub fn button_small() -> Self {
        use theme::components::button_small as b;
        Self {
            style: theme::BUTTON_SMALL,
            foreground: b::FOREGROUND,
            fill: None,
            border: Some((b::BORDER, b::BORDER_COLOR)),
            radius: b::RADIUS,
            padding_x: b::PADDING_X,
            height: None,
            text_height: 18.0,
            padding_y: b::PADDING_Y,
            on_parchment: false,
        }
    }

    /// The header's Retry (Story 5.11 D7, draft): an ink-outline pill.
    #[must_use]
    pub fn retry_pill() -> Self {
        use theme::components::retry_pill as r;
        Self {
            style: theme::SMALL_STRONG,
            foreground: r::FG,
            fill: None,
            border: Some((r::BORDER, r::BORDER_COLOR)),
            radius: r::RADIUS,
            padding_x: r::PADDING_X,
            height: None,
            text_height: 18.0,
            padding_y: r::PADDING_Y,
            on_parchment: true,
        }
    }

    /// The banner's ghost action (`.bb.g`).
    #[must_use]
    pub fn banner_ghost() -> Self {
        use theme::components::banner_dialogue as b;
        Self {
            style: theme::BUTTON_MD,
            foreground: b::FOREGROUND,
            fill: None,
            border: Some((1.0, b::GHOST_BORDER)),
            radius: b::ACTION_RADIUS,
            padding_x: b::ACTION_PADDING_X,
            height: Some(b::ACTION_HEIGHT),
            text_height: 20.0,
            padding_y: 0.0,
            on_parchment: false,
        }
    }

    /// The banner's primary action (`.bb.p`, Story 6.6: Resume):
    /// `parchment` fill, `ink` text, no border; the ghost's geometry.
    #[must_use]
    pub fn banner_primary() -> Self {
        use theme::components::banner_dialogue as b;
        Self {
            style: theme::BUTTON_MD,
            foreground: b::PRIMARY_FOREGROUND,
            fill: Some(b::PRIMARY_FILL),
            border: None,
            radius: b::ACTION_RADIUS,
            padding_x: b::ACTION_PADDING_X,
            height: Some(b::ACTION_HEIGHT),
            text_height: 20.0,
            padding_y: 0.0,
            on_parchment: false,
        }
    }
}

/// The size of a [`text_link`] with `label`.
#[must_use]
pub fn text_link_size(ctx: &egui::Context, label: &str) -> egui::Vec2 {
    use theme::components::banner_dialogue as bd;
    let galley = paint::layout_line(ctx, &theme::BANNER_LINK, label, Color32::PLACEHOLDER);
    vec2(galley.rect.width().ceil(), bd::DETAILS_HEIGHT)
}

/// A text link (Story 6.6: the banner's "Details", mock `.details`):
/// `label` in `typography` 13 pt at `rect` (its height centred), in
/// `text-muted`, `amber` while hovered or focused, underlined 1 pt
/// [`DETAILS_UNDERLINE_OFFSET`](theme::components::banner_dialogue::DETAILS_UNDERLINE_OFFSET)
/// under the baseline; focusable with the focus ring; one `Role::Link`
/// node named `label`.
pub fn text_link(ui: &mut Ui, rect: Rect, id: egui::Id, label: &str) -> Response {
    use theme::components::banner_dialogue as bd;
    let resp = ui.allocate_rect(rect, Sense::hover());
    let resp = ui.interact(resp.rect, id, Sense::click());
    if ui.is_rect_visible(rect) {
        let hot = resp.hovered() || resp.has_focus();
        let color = if hot {
            bd::DETAILS_HOT_COLOR
        } else {
            bd::DETAILS_COLOR
        };
        let galley = paint::layout_line(ui.ctx(), &theme::BANNER_LINK, label, color);
        let pos = egui::pos2(rect.left(), rect.center().y - galley.rect.height() / 2.0)
            - galley.rect.min.to_vec2();
        let baseline = galley
            .rows
            .first()
            .and_then(|r| r.row.glyphs.first().map(|g| r.pos.y + g.pos.y))
            .unwrap_or(galley.rect.height());
        let ppp = ui.ctx().pixels_per_point();
        let y = pos.y + baseline + bd::DETAILS_UNDERLINE_OFFSET;
        let x0 = pos.x + galley.rect.min.x;
        let x1 = x0 + galley.rect.width();
        ui.painter().galley(pos, galley, color);
        ui.painter().line_segment(
            [egui::pos2(x0, y), egui::pos2(x1, y)],
            paint::stroke(bd::DETAILS_UNDERLINE, color, ppp),
        );
    }
    paint::paint_focus_ring(ui, &resp, 2.0, false);
    resp.widget_info(|| WidgetInfo::labeled(Role::Link, true, label));
    resp
}

/// The size of a [`text_button`] with `label`.
#[must_use]
pub fn text_button_size(ctx: &egui::Context, look: &TextButtonLook, label: &str) -> egui::Vec2 {
    let galley = paint::layout_line(ctx, &look.style, label, Color32::PLACEHOLDER);
    let height = look
        .height
        .unwrap_or(look.text_height + 2.0 * look.padding_y);
    vec2(galley.rect.width().ceil() + 2.0 * look.padding_x, height)
}

/// A text button in `look` (Story 5.7): the pointer states of
/// `components.state-layer`, the focus ring, one `Role::Button` node named
/// `label`. Placed at `rect` when given, else allocated in the layout.
pub fn text_button(
    ui: &mut Ui,
    look: &TextButtonLook,
    label: &str,
    rect: Option<Rect>,
) -> Response {
    let size = text_button_size(ui.ctx(), look, label);
    let (rect, resp) = match rect {
        Some(r) => (r, ui.allocate_rect(r, Sense::click())),
        None => ui.allocate_exact_size(size, Sense::click()),
    };
    paint_text_button(ui, look, label, rect, resp, true)
}

/// [`text_button`] at `rect` with a stable `id` (Story 5.12: a control the
/// app can focus by id, like the song panel's Open… pill).
pub fn text_button_with_id(
    ui: &mut Ui,
    look: &TextButtonLook,
    label: &str,
    rect: Rect,
    id: egui::Id,
) -> Response {
    let resp = ui.allocate_rect(rect, Sense::hover());
    let resp = ui.interact(resp.rect, id, Sense::click());
    paint_text_button(ui, look, label, rect, resp, true)
}

/// [`text_button_with_id`] that can be disabled (Story 5.13: Reset to
/// defaults): disabled, it is drawn at 45 % (`button-disabled`), takes no
/// click and is not focusable (focus-safe, as [`stepper_button`]).
pub fn text_button_enabled(
    ui: &mut Ui,
    look: &TextButtonLook,
    label: &str,
    rect: Rect,
    id: egui::Id,
    enabled: bool,
) -> Response {
    let resp = ui.allocate_rect(rect, Sense::hover());
    let resp = ui.interact(resp.rect, id, button_sense(ui, id, enabled));
    paint_text_button(ui, look, label, rect, resp, enabled)
}

fn paint_text_button(
    ui: &Ui,
    look: &TextButtonLook,
    label: &str,
    rect: Rect,
    resp: Response,
    enabled: bool,
) -> Response {
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, enabled);
        let mut painter = ui.painter().clone();
        if !enabled {
            painter.set_opacity(theme::components::stepper_button::DISABLED_OPACITY);
        }
        let painter = &painter;
        let ppp = ui.ctx().pixels_per_point();
        let corner = theme::corner(look.radius);
        match look.fill {
            Some(fill) => {
                painter.rect_filled(rect, corner, state.tint(fill));
            }
            // An outline-only button shows the state layer as a faint wash.
            None if state != ButtonState::Idle => {
                painter.rect_filled(rect, corner, state.tint(Color32::TRANSPARENT));
            }
            None => {}
        }
        if let Some((width, color)) = look.border {
            painter.rect_stroke(
                rect,
                corner,
                paint::stroke(width, state.tint(color), ppp),
                StrokeKind::Inside,
            );
        }
        let galley = paint::layout_line(ui.ctx(), &look.style, label, look.foreground);
        let pos = rect.center() - galley.rect.size() / 2.0 - galley.rect.min.to_vec2();
        painter.galley(pos, galley, look.foreground);
    }
    paint::paint_focus_ring(ui, &resp, look.radius, look.on_parchment);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    resp
}

/// `components.stepper-button` (Story 5.10, UX-DR16/17): a `well` button
/// with a 13 pt label over `rect`; `active` draws it amber with its glow
/// (`stepper-button-active`); a disabled one is drawn at 45 %, takes no
/// click and is not focusable. One `Role::Button` node named `name`.
pub fn stepper_button(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    name: &str,
    active: bool,
    enabled: bool,
) -> Response {
    use theme::components::{stepper_button as sb, stepper_button_active as sa};
    // A button that turns disabled while it has the focus (+1 pressed from
    // the keyboard at +23) stays focusable until the focus moves on, so
    // the focus does not vanish (review 2026-11-29: egui drops the focus
    // of a widget that is no longer focusable).
    let id = ui.scope_id().with(("stepper", name));
    let sense = if enabled {
        Sense::click()
    } else if ui.memory(|m| m.has_focus(id)) {
        Sense::focusable_noninteractive()
    } else {
        Sense::hover()
    };
    let resp = ui.allocate_rect(rect, Sense::hover());
    let resp = ui.interact(resp.rect, id, sense);
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, enabled);
        let mut painter = ui.painter().clone();
        if !enabled {
            painter.set_opacity(sb::DISABLED_OPACITY);
        }
        let ppp = ui.ctx().pixels_per_point();
        let corner = theme::corner(sb::RADIUS);
        let (fill, fg) = if active {
            paint::paint_glow(
                &painter,
                rect,
                sb::RADIUS,
                theme::glow::STEPPER_ACTIVE,
                sa::GLOW,
            );
            (sa::FILL, sa::FG)
        } else {
            (sb::FILL, sb::FG)
        };
        painter.rect_filled(rect, corner, state.tint(fill));
        let border = if active { sa::FILL } else { sb::BORDER_COLOR };
        painter.rect_stroke(
            rect,
            corner,
            paint::stroke(sb::BORDER, state.tint(border), ppp),
            StrokeKind::Inside,
        );
        let galley = paint::layout_line(ui.ctx(), &theme::STEP_LABEL, label, fg);
        let pos = rect.center() - galley.rect.size() / 2.0 - galley.rect.min.to_vec2();
        painter.galley(pos.round(), galley, fg);
    }
    paint::paint_focus_ring(ui, &resp, sb::RADIUS, false);
    resp.widget_info(|| {
        if active {
            WidgetInfo::selected(Role::Button, enabled, true, name)
        } else {
            WidgetInfo::labeled(Role::Button, enabled, name)
        }
    });
    resp
}

/// `components.track-picker` (Story 5.7, UX-DR15): a 34 pt `well` box with
/// the chosen row's label and a painted amber caret; a click opens the
/// list of `rows` under it. One `Role::ComboBox` node named "Track" with
/// the chosen row as its value. Returns the box's response and the row
/// chosen in this frame, if any.
pub fn track_picker(
    ui: &mut Ui,
    id: egui::Id,
    width: f32,
    rows: &[String],
    selected: Option<usize>,
) -> (Response, Option<usize>) {
    use theme::components::track_picker as tp;
    let value = selected
        .and_then(|i| rows.get(i))
        .cloned()
        .unwrap_or_default();
    let text_w = (width - 2.0 * tp::PADDING_X - tp::CARET_SIZE - theme::spacing::S2).max(1.0);
    let galley = paint::layout(
        ui.ctx(),
        &theme::SMALL,
        &value,
        theme::TEXT,
        text_w,
        Align::Min,
    );
    let height = (galley.rect.height() + 2.0 * tp::PADDING_Y).max(tp::MIN_HEIGHT);
    // A stable id (Story 5.12: the rail's Track focuses it by id).
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let resp = ui.interact(rect, id, Sense::click());
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, true);
        let painter = ui.painter();
        let ppp = ui.ctx().pixels_per_point();
        painter.rect_filled(rect, theme::corner(tp::RADIUS), state.tint(tp::FILL));
        painter.rect_stroke(
            rect,
            theme::corner(tp::RADIUS),
            paint::stroke(tp::BORDER, tp::BORDER_COLOR, ppp),
            StrokeKind::Inside,
        );
        let pos = egui::pos2(
            rect.left() + tp::PADDING_X,
            rect.center().y - galley.rect.height() / 2.0,
        );
        painter.galley(pos, galley, theme::TEXT);
        let caret = Rect::from_center_size(
            egui::pos2(
                rect.right() - tp::PADDING_X - tp::CARET_SIZE / 2.0,
                rect.center().y,
            ),
            vec2(tp::CARET_SIZE, tp::CARET_SIZE),
        );
        symbols::paint_symbol(painter, caret, Symbol::ChevronDown, tp::CARET, ppp);
    }
    paint::paint_focus_ring(ui, &resp, tp::RADIUS, false);
    resp.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, "Track");
        info.current_text_value = Some(value.clone());
        info
    });
    let mut chosen = None;
    egui::Popup::menu(&resp)
        .width(width)
        .align(egui::RectAlign::BOTTOM_START)
        .show(|ui| {
            // A file with many tracks scrolls instead of running off screen.
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for (i, row) in rows.iter().enumerate() {
                        let label = theme::rich(&theme::SMALL, row.as_str()).color(theme::TEXT);
                        if ui
                            .add(egui::Button::selectable(selected == Some(i), label))
                            .clicked()
                        {
                            chosen = Some(i);
                        }
                    }
                });
        });
    (resp, chosen)
}

/// Text in a box of its size at `pos` (top-left), one `Role::Label` node.
pub fn label_at(
    ui: &mut Ui,
    pos: egui::Pos2,
    style: &TypeStyle,
    text: &str,
    color: Color32,
) -> Response {
    let galley = paint::layout_line(ui.ctx(), style, text, color);
    let rect = Rect::from_min_size(pos, galley.rect.size());
    text_node_colored(ui, rect, galley, Align2::LEFT_TOP, color)
}

/// A focus-safe sense: click when enabled; a button that turns disabled
/// while it has the focus stays focusable until the focus moves on (egui
/// drops the focus of a widget that is no longer focusable); else hover.
fn button_sense(ui: &Ui, id: egui::Id, enabled: bool) -> Sense {
    if enabled {
        Sense::click()
    } else if ui.memory(|m| m.has_focus(id)) {
        Sense::focusable_noninteractive()
    } else {
        Sense::hover()
    }
}

/// Listen (Story 5.11, UX-DR33, `components.button-listen`): the secondary
/// big button over `rect`: `well` fill, 1 pt `rim` border, `rounded.xl`,
/// the Listen icon (22 pt) at 22 pt from the left, 12 pt gap, then
/// "Listen" (`button-lg`) over "on this PC" (`button-lg-sub` at 85 %).
/// Disabled (no song): `button-disabled` at 45 %, the icon without its
/// glow, no click, not focusable. The tooltip names what it does, or why
/// it is off. One `Role::Button` node "Listen" with the tooltip as its
/// description, toggled on while the preview plays.
pub fn listen_button(ui: &mut Ui, rect: Rect, enabled: bool, playing: bool) -> Response {
    use crate::preview::{LISTEN_LABEL, LISTEN_SUB, LISTEN_TOOLTIP, LISTEN_TOOLTIP_OFF};
    use theme::components::{big_button as bb, button_listen as bl};
    let id = super::bottom_bar::listen_id();
    let resp = ui.interact(rect, id, button_sense(ui, id, enabled));
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, enabled);
        let mut painter = ui.painter().clone();
        let (fill, border) = if enabled {
            (bl::FILL, bl::BORDER_COLOR)
        } else {
            painter.set_opacity(bl::DISABLED_OPACITY);
            (theme::PANEL_RAISED, theme::RULE_STRONG)
        };
        let ppp = ui.ctx().pixels_per_point();
        let corner = theme::corner(bl::RADIUS);
        painter.rect_filled(rect, corner, state.tint(fill));
        painter.rect_stroke(
            rect,
            corner,
            paint::stroke(bl::BORDER, state.tint(border), ppp),
            StrokeKind::Inside,
        );
        let size = theme::components::listen_icon::SIZE;
        let icon = Rect::from_min_size(
            egui::pos2(rect.left() + bb::PADDING_X, rect.center().y - size / 2.0),
            vec2(size, size),
        );
        paint::paint_listen_icon(&painter, icon, enabled, ppp);
        let fg = if enabled { bl::FG } else { theme::TEXT_MUTED };
        let sub_color = fg.gamma_multiply(bb::SUB_OPACITY);
        let label = paint::layout_line(ui.ctx(), &theme::BUTTON_LG, LISTEN_LABEL, fg);
        let sub = paint::layout_line(ui.ctx(), &theme::BUTTON_LG_SUB, LISTEN_SUB, sub_color);
        let x = icon.right() + bb::ICON_GAP;
        let label_h = label.rect.height();
        let top = rect.center().y - (label_h + sub.rect.height()) / 2.0;
        painter.galley(egui::pos2(x, top), label, fg);
        painter.galley(egui::pos2(x, top + label_h), sub, sub_color);
    }
    paint::paint_focus_ring(ui, &resp, bl::RADIUS, false);
    let tip = if enabled {
        LISTEN_TOOLTIP
    } else {
        LISTEN_TOOLTIP_OFF
    };
    resp.widget_info(|| {
        if playing {
            WidgetInfo::selected(Role::Button, enabled, true, LISTEN_LABEL)
        } else {
            WidgetInfo::labeled(Role::Button, enabled, LISTEN_LABEL)
        }
    });
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_description(tip));
    resp.on_hover_text(tip)
}

/// Play from cursor (Story 6.2, UX-DR39, `components.button-play-primary`):
/// the primary big button over `rect`: an amber glow behind it, `amber`
/// fill, no border, `rounded.xl`, the painted ▶ (16 pt box, no node) at
/// 22 pt from the left, 12 pt gap, then "Play from cursor" (`button-lg`)
/// over the start position (`button-lg-sub` at 85 %), all in `ink`.
/// Disabled: `button-disabled` at 45 %, no glow, no click, not focusable.
/// One `Role::Button` node "Play from cursor" with the tooltip as its
/// description and hover text.
pub fn play_cursor_button(ui: &mut Ui, rect: Rect, view: &PlayButtonView<'_>) -> Response {
    use theme::components::button_play_primary as bp;
    big_play_button(
        ui,
        rect,
        view,
        BigPlay {
            id: super::bottom_bar::play_cursor_id(),
            label: crate::play::PLAY_CURSOR_LABEL,
            symbol: Symbol::Play,
            fill: bp::FILL,
            border: None,
            fg: bp::FG,
            glow: Some(bp::GLOW_COLOR),
            radius: bp::RADIUS,
            disabled_opacity: bp::DISABLED_OPACITY,
        },
    )
}

/// Play from start (Story 6.1, UX-DR39, `components.button-play-secondary`):
/// the secondary big button over `rect`: `well` fill, 1 pt `rim` border,
/// `rounded.xl`, the painted ⏮ (16 pt box, no node) at 22 pt from the left,
/// 12 pt gap, then "Play from start" (`button-lg`) over "0:00"
/// (`button-lg-sub` at 85 %). Disabled: `button-disabled` at 45 %, no
/// click, not focusable. One `Role::Button` node "Play from start" with
/// the tooltip as its description and hover text.
pub fn play_start_button(ui: &mut Ui, rect: Rect, view: &PlayButtonView<'_>) -> Response {
    use theme::components::button_play_secondary as bp;
    big_play_button(
        ui,
        rect,
        view,
        BigPlay {
            id: super::bottom_bar::play_start_id(),
            label: crate::play::PLAY_START_LABEL,
            symbol: Symbol::ToStart,
            fill: bp::FILL,
            border: Some((bp::BORDER, bp::BORDER_COLOR)),
            fg: bp::FG,
            glow: None,
            radius: bp::RADIUS,
            disabled_opacity: bp::DISABLED_OPACITY,
        },
    )
}

/// The look of one Play big button.
struct BigPlay {
    id: egui::Id,
    label: &'static str,
    symbol: Symbol,
    fill: Color32,
    /// Width and colour of the enabled border (`None`: no border).
    border: Option<(f32, Color32)>,
    fg: Color32,
    /// The enabled glow colour (`components.button-play-primary.glow`).
    glow: Option<Color32>,
    radius: f32,
    disabled_opacity: f32,
}

/// A Play big button (Story 6.1, 6.2): enabled look from `look`, disabled
/// `button-disabled` (`panel-raised` fill, 1 pt `rule-strong`,
/// `text-muted`, everything at `disabled_opacity`, no glow).
fn big_play_button(ui: &mut Ui, rect: Rect, view: &PlayButtonView<'_>, look: BigPlay) -> Response {
    use theme::components::big_button as bb;
    let enabled = view.enabled;
    let resp = ui.interact(rect, look.id, button_sense(ui, look.id, enabled));
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, enabled);
        let mut painter = ui.painter().clone();
        let ppp = ui.ctx().pixels_per_point();
        let corner = theme::corner(look.radius);
        let (fill, border, fg) = if enabled {
            if let Some(glow) = look.glow {
                paint::paint_glow(&painter, rect, look.radius, theme::glow::PLAY_PRIMARY, glow);
            }
            (look.fill, look.border, look.fg)
        } else {
            painter.set_opacity(look.disabled_opacity);
            (
                theme::PANEL_RAISED,
                Some((1.0, theme::RULE_STRONG)),
                theme::TEXT_MUTED,
            )
        };
        painter.rect_filled(rect, corner, state.tint(fill));
        if let Some((width, color)) = border {
            painter.rect_stroke(
                rect,
                corner,
                paint::stroke(width, state.tint(color), ppp),
                StrokeKind::Inside,
            );
        }
        let icon = Rect::from_min_size(
            egui::pos2(
                rect.left() + bb::PADDING_X,
                rect.center().y - bb::ICON_SIZE / 2.0,
            ),
            vec2(bb::ICON_SIZE, bb::ICON_SIZE),
        );
        symbols::paint_symbol(&painter, icon, look.symbol, fg, ppp);
        let sub_color = fg.gamma_multiply(bb::SUB_OPACITY);
        let label = paint::layout_line(ui.ctx(), &theme::BUTTON_LG, look.label, fg);
        let sub = paint::layout_line(ui.ctx(), &theme::BUTTON_LG_SUB, view.sub, sub_color);
        let x = icon.right() + bb::ICON_GAP;
        let label_h = label.rect.height();
        let top = rect.center().y - (label_h + sub.rect.height()) / 2.0;
        painter.galley(egui::pos2(x, top), label, fg);
        painter.galley(egui::pos2(x, top + label_h), sub, sub_color);
    }
    paint::paint_focus_ring(ui, &resp, look.radius, false);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, look.label));
    let tip = view.tooltip.to_owned();
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_description(tip));
    resp.on_hover_text(view.tooltip)
}

/// A header transport button (Story 5.11, `components.transport-button`):
/// a 26 pt ink-outline circle at `rect` with the painted `symbol`. Enabled:
/// the parchment state tints and focus ring. Disabled: 45 %, no click, not
/// focusable. One `Role::Button` node named `name`.
pub fn transport_button(
    ui: &mut Ui,
    rect: Rect,
    symbol: Symbol,
    name: &str,
    enabled: bool,
) -> Response {
    use theme::components::note_view_header as hd;
    let id = ui.scope_id().with(("transport", name));
    let resp = ui.interact(rect, id, button_sense(ui, id, enabled));
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, enabled);
        let mut painter = ui.painter().clone();
        if !enabled {
            painter.set_opacity(hd::DIM_OPACITY);
        }
        let ppp = ui.ctx().pixels_per_point();
        let r = rect.width() / 2.0;
        if state != ButtonState::Idle {
            painter.circle_filled(rect.center(), r, state.tint(Color32::TRANSPARENT));
        }
        painter.circle_stroke(
            rect.center(),
            r - 0.5,
            paint::stroke(1.0, state.tint(theme::INK), ppp),
        );
        symbols::paint_symbol(
            &painter,
            Rect::from_center_size(rect.center(), vec2(10.0, 10.0)),
            symbol,
            theme::INK,
            ppp,
        );
    }
    paint::paint_focus_ring(ui, &resp, theme::rounded::FULL, true);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    resp
}

/// What an [`icon_button`] shows (Story 5.12: the song rail's buttons and
/// the collapse and expand chevrons).
#[derive(Clone, Copy, Debug)]
pub struct IconButton<'a> {
    pub symbol: Symbol,
    /// The painted symbol's box side.
    pub icon: f32,
    /// The symbol's colour when idle, and while hovered, pressed or
    /// focused.
    pub idle: Color32,
    pub active: Color32,
    /// The node name (words only).
    pub name: &'a str,
    /// Shown on hover and while the button has keyboard focus, and the
    /// node's description.
    pub tooltip: Option<&'a str>,
    pub enabled: bool,
}

/// A transparent icon button over `rect` with a stable `id` (Story 5.12,
/// `components.song-rail`): the painted symbol centred, the dark state
/// tints on a transparent fill (`rounded.md`), the focus ring on dark.
/// Disabled: 45 %, no click, not focusable, the tooltip still on hover.
/// The 45 % is one solid colour (the idle colour blended over the rail's
/// `panel` fill), so overlapping parts of a symbol do not stack darker.
/// The tooltip shows on hover (egui's delay) and while the button has the
/// keyboard focus (no hover-only information). One `Role::Button` node.
pub fn icon_button(ui: &mut Ui, rect: Rect, id: egui::Id, b: &IconButton<'_>) -> Response {
    use theme::components::song_rail as sr;
    let resp = ui.interact(rect, id, button_sense(ui, id, b.enabled));
    let focused = resp.has_focus();
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, b.enabled);
        let painter = ui.painter();
        if state != ButtonState::Idle {
            painter.rect_filled(
                rect,
                theme::corner(sr::RADIUS),
                state.tint(Color32::TRANSPARENT),
            );
        }
        let color = if !b.enabled {
            sr::FILL.lerp_to_gamma(b.idle, sr::DISABLED_OPACITY)
        } else if state != ButtonState::Idle || focused {
            b.active
        } else {
            b.idle
        };
        let icon = Rect::from_center_size(rect.center(), vec2(b.icon, b.icon));
        symbols::paint_symbol(painter, icon, b.symbol, color, ui.ctx().pixels_per_point());
    }
    paint::paint_focus_ring(ui, &resp, sr::RADIUS, false);
    let (name, enabled) = (b.name, b.enabled);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    if let Some(tip) = b.tooltip {
        ui.ctx()
            .accesskit_node_builder(resp.id, |n| n.set_description(tip));
        let contents = |ui: &mut Ui| {
            ui.label(theme::rich(&theme::BODY, tip).color(theme::TEXT));
        };
        if focused {
            // A plain tooltip popup: unlike `Tooltip::show` it does not take
            // the layer's one tooltip slot, so other widgets' hover
            // tooltips still show while this button has the focus (review
            // 2026-11-29; as `status_strip::show_tooltip`).
            let _ = egui::Popup::from_response(&resp)
                .kind(egui::PopupKind::Tooltip)
                .gap(4.0)
                .width(ui.spacing().tooltip_width)
                .frame(theme::tooltip_frame())
                .show(contents);
        } else {
            let mut t = egui::Tooltip::for_widget(&resp);
            let open = egui::Tooltip::should_show_tooltip(&resp, true);
            t.popup = t.popup.open(open).frame(theme::tooltip_frame());
            let _ = t.show(contents);
        }
    }
    resp
}

/// `components.collapsible-header` (Story 5.13, the Settings modal's
/// Advanced): a full-width row over `rect` with a stable `id`: the amber
/// chevron (▸ collapsed, ▾ expanded), then `label` in uppercase
/// `typography.label` / `text-muted`; the dark state tints and focus ring.
/// One `Role::Button` node named `name` (words only) with the AccessKit
/// `expanded` state.
pub fn collapsible_header(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    label: &str,
    name: &str,
    expanded: bool,
) -> Response {
    use theme::components::collapsible_header as ch;
    let resp = ui.interact(rect, id, Sense::click());
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, true);
        let painter = ui.painter();
        if state != ButtonState::Idle {
            painter.rect_filled(
                rect,
                theme::corner(ch::RADIUS),
                state.tint(Color32::TRANSPARENT),
            );
        }
        let icon = Rect::from_center_size(
            egui::pos2(rect.left() + ch::CHEVRON_ICON / 2.0, rect.center().y),
            vec2(ch::CHEVRON_ICON, ch::CHEVRON_ICON),
        );
        let symbol = if expanded {
            Symbol::ChevronDown
        } else {
            Symbol::TriangleRight
        };
        symbols::paint_symbol(
            painter,
            icon,
            symbol,
            ch::CHEVRON,
            ui.ctx().pixels_per_point(),
        );
        let text = label.to_uppercase();
        let galley = paint::layout_line(ui.ctx(), &ch::STYLE, &text, ch::FOREGROUND);
        let pos = egui::pos2(
            icon.right() + ch::GAP,
            rect.center().y - galley.rect.height() / 2.0,
        ) - galley.rect.min.to_vec2();
        painter.galley(pos, galley, ch::FOREGROUND);
    }
    paint::paint_focus_ring(ui, &resp, ch::RADIUS, false);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_expanded(expanded));
    resp
}

/// The size of a [`checkbox`] with `label`: the box, the gap and the
/// label's width; the taller of the box and the label's line.
#[must_use]
pub fn checkbox_size(ctx: &egui::Context, label: &str) -> egui::Vec2 {
    use theme::components::checkbox as cb;
    let galley = paint::layout_line(ctx, &cb::LABEL_STYLE, label, cb::LABEL);
    vec2(
        cb::BOX + cb::GAP + galley.rect.width().ceil(),
        cb::BOX.max(galley.rect.height().ceil()),
    )
}

/// `components.checkbox` (Story 6.3, DESIGN Checkbox) over `rect` with a
/// stable `id`: the 14 pt `well` box (1 pt `rim` border, `rounded.xs`) at
/// the left, vertically centred, the amber check (two stroked segments)
/// when `checked`, then `label` in `text-muted` 8 pt from the box. The
/// whole rect takes the click (box or label); a focused checkbox is
/// clicked by Enter (egui), never by Space (the frame-start rule consumes
/// it). The caller toggles on `clicked()`. The shared state layer on the
/// box; the focus ring around the box. One `Role::CheckBox` node named
/// `label` with its toggled state.
pub fn checkbox(ui: &mut Ui, rect: Rect, id: egui::Id, label: &str, checked: bool) -> Response {
    use theme::components::checkbox as cb;
    let resp = ui.interact(rect, id, Sense::click());
    let boxr = Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - cb::BOX / 2.0),
        vec2(cb::BOX, cb::BOX),
    );
    if ui.is_rect_visible(rect) {
        let state = ButtonState::of(&resp, true);
        let painter = ui.painter();
        let ppp = ui.ctx().pixels_per_point();
        let corner = theme::corner(cb::RADIUS);
        painter.rect_filled(boxr, corner, state.tint(cb::FILL));
        painter.rect_stroke(
            boxr,
            corner,
            paint::stroke(cb::BORDER, state.tint(cb::BORDER_COLOR), ppp),
            StrokeKind::Inside,
        );
        if checked {
            let points: Vec<egui::Pos2> = cb::CHECK_POINTS
                .iter()
                .map(|&(x, y)| boxr.min + vec2(x * cb::BOX, y * cb::BOX))
                .collect();
            painter.add(egui::Shape::line(
                points,
                paint::stroke(cb::CHECK_WIDTH, cb::CHECK, ppp),
            ));
        }
        let galley = paint::layout_line(ui.ctx(), &cb::LABEL_STYLE, label, cb::LABEL);
        let pos = egui::pos2(
            boxr.right() + cb::GAP,
            rect.center().y - galley.rect.height() / 2.0,
        ) - galley.rect.min.to_vec2();
        painter.galley(pos.round(), galley, cb::LABEL);
    }
    if resp.has_focus() {
        paint::paint_focus_ring_around(ui, boxr, cb::RADIUS, false);
    }
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, checked, label));
    resp
}
