//! G.3: the theme module and the `DESIGN.md` frontmatter hold the same
//! tokens (UX-DR1). Reads the frontmatter between the first two `---` lines,
//! parses `colors`, `rounded`, `spacing` and `typography` with a small line
//! parser (no YAML crate) and compares both ways: a token missing on either
//! side, or a different value, fails with the token's name.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use ocb_app::ui::theme::{self, Family};

fn design_md() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/DESIGN.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The frontmatter lines between the first two `---`.
fn frontmatter(doc: &str) -> Vec<&str> {
    let mut lines = doc.lines();
    assert_eq!(lines.next(), Some("---"), "DESIGN.md has no frontmatter");
    lines.take_while(|l| *l != "---").collect()
}

/// Strips a `# comment` that is outside quotes, then surrounding quotes.
fn value(raw: &str) -> String {
    let raw = raw.trim();
    if let Some(q) = raw.chars().next().filter(|c| *c == '\'' || *c == '"') {
        let rest = &raw[1..];
        let end = rest
            .find(q)
            .unwrap_or_else(|| panic!("unclosed quote: {raw}"));
        return rest[..end].to_owned();
    }
    raw.split('#').next().unwrap().trim().to_owned()
}

fn key(raw: &str) -> String {
    value(raw)
}

/// One top-level section: its two-space keys with their value (flat
/// sections) or with their four-space fields (typography).
#[derive(Debug, Default)]
struct Section {
    flat: BTreeMap<String, String>,
    nested: BTreeMap<String, BTreeMap<String, String>>,
}

/// Parses one top-level section. Fails loudly on any shape the comparison
/// would not see: a duplicate key or field, an indentation other than two
/// (key) or four (field) spaces, a field without a parent.
fn section(lines: &[&str], name: &str) -> Result<Section, String> {
    let start = lines
        .iter()
        .position(|l| *l == format!("{name}:"))
        .ok_or_else(|| format!("no `{name}:` section"))?;
    let mut out = Section::default();
    let mut current: Option<String> = None;
    for line in &lines[start + 1..] {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            break; // next top-level key
        }
        let indent = line.len() - line.trim_start().len();
        let (k, v) = line
            .trim()
            .split_once(':')
            .ok_or_else(|| format!("{name}: bad line: {line}"))?;
        match indent {
            4 => {
                let parent = current
                    .clone()
                    .ok_or_else(|| format!("{name}: field without a group: {line}"))?;
                let group = out.nested.entry(parent.clone()).or_default();
                if group.insert(key(k), value(v)).is_some() {
                    return Err(format!("{name}.{parent}: duplicate field `{}`", key(k)));
                }
            }
            2 => {
                let k = key(k);
                let v = value(v);
                if out.flat.contains_key(&k) || out.nested.contains_key(&k) {
                    return Err(format!("{name}: duplicate key `{k}`"));
                }
                if v.is_empty() {
                    out.nested.insert(k.clone(), BTreeMap::new());
                    current = Some(k);
                } else {
                    out.flat.insert(k, v);
                    current = None;
                }
            }
            _ => {
                return Err(format!(
                    "{name}: unsupported indentation ({indent}): {line}"
                ));
            }
        }
    }
    Ok(out)
}

/// A section of `key: value` tokens only (colors, rounded, spacing): a
/// nested group (or a value the parser reads as empty, such as an unquoted
/// `#hex`) is an error, never silently skipped.
fn flat_section(lines: &[&str], name: &str) -> Result<BTreeMap<String, String>, String> {
    let s = section(lines, name)?;
    if let Some(k) = s.nested.keys().next() {
        return Err(format!(
            "{name}.{k}: nested group or empty value, not a token"
        ));
    }
    Ok(s.flat)
}

/// A section of groups only (typography, components): a one-line entry is
/// an error.
fn grouped_section(
    lines: &[&str],
    name: &str,
) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    let s = section(lines, name)?;
    if let Some(k) = s.flat.keys().next() {
        return Err(format!(
            "{name}.{k}: one-line entry, expected a group of fields"
        ));
    }
    Ok(s.nested)
}

fn px(v: &str, token: &str) -> f32 {
    v.strip_suffix("px")
        .unwrap_or_else(|| panic!("{token}: `{v}` is not px"))
        .parse()
        .unwrap_or_else(|e| panic!("{token}: {e}"))
}

fn num(v: &str, token: &str) -> f32 {
    v.parse().unwrap_or_else(|e| panic!("{token}: `{v}`: {e}"))
}

fn hex(v: &str, token: &str) -> u32 {
    let h = v
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("{token}: `{v}` is not a hex"));
    let full = match h.len() {
        6 => format!("{h}ff"),
        8 => h.to_owned(),
        _ => panic!("{token}: `{v}` is not 6 or 8 hex digits"),
    };
    u32::from_str_radix(&full, 16).unwrap_or_else(|e| panic!("{token}: {e}"))
}

/// Compares the key sets both ways; returns the error lines.
fn missing<'a>(
    what: &str,
    design: impl IntoIterator<Item = &'a String>,
    theme: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let design: Vec<&str> = design.into_iter().map(String::as_str).collect();
    let theme: Vec<&str> = theme.into_iter().collect();
    let mut errs = Vec::new();
    for d in &design {
        if !theme.contains(d) {
            errs.push(format!("{what}.{d}: in DESIGN.md, missing in theme"));
        }
    }
    for t in &theme {
        if !design.contains(t) {
            errs.push(format!("{what}.{t}: in theme, missing in DESIGN.md"));
        }
    }
    errs
}

fn report(errs: &[String]) {
    assert!(errs.is_empty(), "token mismatch:\n  {}", errs.join("\n  "));
}

#[test]
fn g3_colors() {
    let doc = design_md();
    let lines = frontmatter(&doc);
    let flat = flat_section(&lines, "colors").unwrap_or_else(|e| panic!("{e}"));
    let tokens = theme::color_tokens();
    let mut errs = missing("colors", flat.keys(), tokens.iter().map(|t| t.name));
    for t in tokens {
        if let Some(v) = flat.get(t.name) {
            let want = hex(v, t.name);
            if want != t.rgba {
                errs.push(format!(
                    "colors.{}: DESIGN.md #{want:08x}, theme #{:08x}",
                    t.name, t.rgba
                ));
            }
            // AC 3: the constant is `Color32::from_rgba_unmultiplied` of the hex.
            let [r, g, b, a] = t.rgba.to_be_bytes();
            assert_eq!(
                t.color,
                egui::Color32::from_rgba_unmultiplied(r, g, b, a),
                "{}",
                t.name
            );
        }
    }
    report(&errs);
}

fn compare_sizes(section_name: &str, theme_tokens: &[(&'static str, f32)]) {
    let doc = design_md();
    let lines = frontmatter(&doc);
    let flat = flat_section(&lines, section_name).unwrap_or_else(|e| panic!("{e}"));
    let mut errs = missing(
        section_name,
        flat.keys(),
        theme_tokens.iter().map(|(n, _)| *n),
    );
    for (name, val) in theme_tokens {
        if let Some(v) = flat.get(*name) {
            let want = px(v, name);
            if want != *val {
                errs.push(format!(
                    "{section_name}.{name}: DESIGN.md {want}, theme {val}"
                ));
            }
        }
    }
    report(&errs);
}

#[test]
fn g3_rounded() {
    compare_sizes("rounded", theme::rounded_tokens());
}

#[test]
fn g3_spacing() {
    compare_sizes("spacing", theme::spacing_tokens());
}

#[test]
fn g3_typography() {
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "typography").unwrap_or_else(|e| panic!("{e}"));
    let tokens = theme::typography_tokens();
    let mut errs = missing("typography", groups.keys(), tokens.iter().map(|(n, _)| *n));
    for (name, style) in tokens {
        let Some(fields) = groups.get(*name) else {
            continue;
        };
        if *name == "code" {
            // Named exception: `typography.code` is a note, not fields
            // ("egui bundled monospace (Hack, ...); size 13px").
            let note = fields.get("note").map_or("", String::as_str);
            assert!(
                note.contains("Hack") && note.contains("13px"),
                "typography.code note: {note}"
            );
            assert_eq!(style.family, Family::Code, "typography.code family");
            assert_eq!(style.size, 13.0, "typography.code size");
            continue;
        }
        let field = |f: &str| fields.get(f).map(String::as_str);
        let mut check = |what: &str, design: Option<String>, ours: String| {
            let design = design.unwrap_or_else(|| "-".to_owned());
            if design != ours {
                errs.push(format!(
                    "typography.{name}.{what}: DESIGN.md {design}, theme {ours}"
                ));
            }
        };
        check(
            "fontFamily",
            field("fontFamily").map(str::to_owned),
            style.family.design_name().to_owned(),
        );
        check(
            "fontSize",
            field("fontSize").map(|v| px(v, name).to_string()),
            style.size.to_string(),
        );
        check(
            "fontWeight",
            field("fontWeight").map(|v| num(v, name).to_string()),
            style.weight.to_string(),
        );
        check(
            "lineHeight",
            field("lineHeight").map(|v| num(v, name).to_string()),
            style
                .line_height
                .map_or_else(|| "-".to_owned(), |f| f.to_string()),
        );
        let em = field("letterSpacing").map_or(0.0, |v| {
            num(
                v.strip_suffix("em")
                    .unwrap_or_else(|| panic!("{name}: `{v}` is not em")),
                name,
            )
        });
        check(
            "letterSpacing",
            Some(em.to_string()),
            style.letter_spacing_em.to_string(),
        );
        let known = [
            "fontFamily",
            "fontSize",
            "fontWeight",
            "lineHeight",
            "letterSpacing",
        ];
        for f in fields.keys() {
            if !known.contains(&f.as_str()) {
                errs.push(format!("typography.{name}.{f}: field unknown to the theme"));
            }
        }
    }
    report(&errs);
}

/// Component sizes the screens draw from `theme::components`: the LED size,
/// the corner-bracket inset, the disabled-button opacity and every
/// `components.modal-dialog` size, compared both ways for the modal group
/// (a px key without a constant, or a constant without a key, fails naming
/// it; the group's colour and typography references are not sizes).
#[test]
fn g3_component_sizes() {
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let mut errs = Vec::new();
    let eq = |errs: &mut Vec<String>, what: &str, design: f32, ours: f32| {
        if design != ours {
            errs.push(format!(
                "components.{what}: DESIGN.md {design}, theme {ours}"
            ));
        }
    };
    eq(
        &mut errs,
        "status-led.size",
        px(&field("status-led", "size"), "status-led.size"),
        theme::components::STATUS_LED_SIZE,
    );
    // Story 4.5: the strip and LED spacing lifted from the mock.
    use theme::components::{
        big_button, bottom_bar, inline_hint, safety_note, status_led, status_strip,
    };
    for (group, key, ours) in [
        // Story 4.6: the hint's inset in its region.
        ("inline-hint", "inset", inline_hint::INSET),
        // Story 4.7: the bottom bar, its big buttons and the safety note.
        ("bottom-bar", "padding-x", bottom_bar::PADDING_X),
        ("bottom-bar", "gap", bottom_bar::GAP),
        ("big-button", "padding-x", big_button::PADDING_X),
        ("big-button", "icon-size", big_button::ICON_SIZE),
        ("big-button", "icon-gap", big_button::ICON_GAP),
        ("safety-note", "padding-right", safety_note::PADDING_RIGHT),
        ("status-led", "gap", status_led::GAP),
        ("status-led", "symbol-gap", status_led::SYMBOL_GAP),
        ("status-led", "detail-gap", status_led::DETAIL_GAP),
        ("status-strip", "padding-x", status_strip::PADDING_X),
        ("status-strip", "brand-gap", status_strip::BRAND_GAP),
    ] {
        let what = format!("{group}.{key}");
        eq(&mut errs, &what, px(&field(group, key), &what), ours);
    }
    // Story 4.7: plain-number opacities.
    for (group, key, ours) in [
        ("big-button", "sub-opacity", big_button::SUB_OPACITY),
        (
            "safety-note",
            "second-line-opacity",
            safety_note::SECOND_LINE_OPACITY,
        ),
        (
            "button-stop-idle",
            "opacity",
            theme::components::STOP_IDLE_OPACITY,
        ),
    ] {
        let what = format!("{group}.{key}");
        eq(&mut errs, &what, num(&field(group, key), &what), ours);
    }
    // Story 4.7 eye check: the button state layer.
    {
        use theme::components::state_layer as sl;
        for (key, ours) in [
            ("hover-amount", sl::HOVER_AMOUNT),
            ("pressed-amount", sl::PRESSED_AMOUNT),
        ] {
            let what = format!("state-layer.{key}");
            eq(
                &mut errs,
                &what,
                num(&field("state-layer", key), &what),
                ours,
            );
        }
        let toward = field("state-layer", "hover-toward");
        let name = toward
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("state-layer.hover-toward: `{toward}`"));
        let design = theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("state-layer.hover-toward: no colour `{name}`"))
            .color;
        if design != sl::HOVER_TOWARD {
            errs.push(format!(
                "components.state-layer.hover-toward: DESIGN.md {toward}, theme differs"
            ));
        }
        let pressed = field("state-layer", "pressed-toward");
        let rgba = hex(&pressed, "state-layer.pressed-toward");
        let [r, g, b, a] = rgba.to_be_bytes();
        if egui::Color32::from_rgba_unmultiplied(r, g, b, a) != sl::PRESSED_TOWARD {
            errs.push(format!(
                "components.state-layer.pressed-toward: DESIGN.md {pressed}, theme differs"
            ));
        }
    }
    if field("safety-note", "typography") != "{typography.safety-note}" {
        errs.push("components.safety-note.typography: not {typography.safety-note}".to_owned());
    }
    let padding = field("status-led", "padding");
    let (py, px_) = padding
        .split_once(' ')
        .unwrap_or_else(|| panic!("status-led.padding: `{padding}` is not `<y>px <x>px`"));
    eq(
        &mut errs,
        "status-led.padding y",
        px(py, "status-led.padding"),
        status_led::PADDING_Y,
    );
    eq(
        &mut errs,
        "status-led.padding x",
        px(px_, "status-led.padding"),
        status_led::PADDING_X,
    );
    eq(
        &mut errs,
        "corner-bracket.inset",
        px(&field("corner-bracket", "inset"), "corner-bracket.inset"),
        theme::components::CORNER_BRACKET_INSET,
    );
    // `button-disabled` (owner decision 2026-11-27): colour references
    // `'{colors.<name>}'` (the border `'<w>px {colors.<name>}'`) must name
    // the token whose colour the theme constant holds.
    let colour = |key: &str, v: &str| -> egui::Color32 {
        let name = v
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("button-disabled.{key}: `{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("button-disabled.{key}: no colour `{name}`"))
            .color
    };
    for (key, ours) in [
        ("background", theme::components::BUTTON_DISABLED_FILL),
        ("foreground", theme::components::BUTTON_DISABLED_TEXT),
    ] {
        let v = field("button-disabled", key);
        if colour(key, &v) != ours {
            errs.push(format!(
                "components.button-disabled.{key}: DESIGN.md {v}, theme {ours:?}"
            ));
        }
    }
    let border = field("button-disabled", "border");
    let (w, c) = border
        .split_once(' ')
        .unwrap_or_else(|| panic!("button-disabled.border: `{border}`"));
    eq(
        &mut errs,
        "button-disabled.border width",
        px(w, "button-disabled.border"),
        theme::components::BUTTON_DISABLED_BORDER_WIDTH,
    );
    if colour("border", c) != theme::components::BUTTON_DISABLED_BORDER {
        errs.push(format!(
            "components.button-disabled.border: DESIGN.md {c}, theme differs"
        ));
    }
    let modal = groups
        .get("modal-dialog")
        .expect("components.modal-dialog in DESIGN.md");
    let design_px: BTreeMap<&String, &String> =
        modal.iter().filter(|(_, v)| v.ends_with("px")).collect();
    let ours = theme::components::modal_dialog_tokens();
    errs.extend(missing(
        "components.modal-dialog",
        design_px.keys().copied(),
        ours.iter().map(|(n, _)| *n),
    ));
    for (name, val) in ours {
        if let Some(v) = design_px.get(&(*name).to_owned()) {
            eq(
                &mut errs,
                &format!("modal-dialog.{name}"),
                px(v, name),
                *val,
            );
        }
    }
    report(&errs);
}

/// Story 4.8: the gamepad panel, legend, stick, body, control and key-chip
/// tokens the pad draws with, every field compared (sizes as px or plain
/// numbers, colours as `{colors.<name>}` references, widths from
/// `'<w>px {colors.<name>}'`), and `gamepad::TAP_MIN_US` from
/// `gamepad-control.tap-min-ms`.
#[test]
fn g3_gamepad_tokens() {
    use theme::components::{
        gamepad_body as body, gamepad_control as ctl, gamepad_key_chip as chip,
        gamepad_legend as leg, gamepad_panel as panel, gamepad_stick as stick,
    };
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |what: &str, v: &str| -> egui::Color32 {
        let name = v
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("{what}: `{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("{what}: no colour `{name}`"))
            .color
    };
    let border = |what: &str, v: &str| -> (f32, egui::Color32) {
        let (w, c) = v
            .split_once(' ')
            .unwrap_or_else(|| panic!("{what}: `{v}` is not `<w>px <colour>`"));
        (px(w, what), colour(what, c))
    };
    let mut errs = Vec::new();
    fn eq(errs: &mut Vec<String>, what: String, design: f32, ours: f32) {
        if design != ours {
            errs.push(format!(
                "components.{what}: DESIGN.md {design}, theme {ours}"
            ));
        }
    }
    for (key, ours) in [
        ("padding", panel::PADDING),
        ("caption-gap", panel::CAPTION_GAP),
        ("pad-margin", panel::PAD_MARGIN),
        ("hint-gap", panel::HINT_GAP),
        ("pad-width", panel::PAD_WIDTH),
        ("pad-height", panel::PAD_HEIGHT),
    ] {
        eq(
            &mut errs,
            format!("gamepad-panel.{key}"),
            px(&field("gamepad-panel", key), key),
            ours,
        );
    }
    assert_eq!(
        groups.get("gamepad-panel").map(BTreeMap::len),
        Some(6),
        "every gamepad-panel field has a constant"
    );
    for (key, ours) in [
        ("row-padding-y", leg::ROW_PADDING_Y),
        ("row-padding-x", leg::ROW_PADDING_X),
    ] {
        eq(
            &mut errs,
            format!("gamepad-legend.{key}"),
            px(&field("gamepad-legend", key), key),
            ours,
        );
    }
    let (w, c) = border(
        "gamepad-legend.divider",
        &field("gamepad-legend", "divider"),
    );
    eq(
        &mut errs,
        "gamepad-legend.divider width".to_owned(),
        w,
        leg::DIVIDER_WIDTH,
    );
    let mut cerr = Vec::new();
    for (what, design, ours) in [
        ("gamepad-legend.divider", c, leg::DIVIDER),
        (
            "gamepad-legend.name",
            colour("name", &field("gamepad-legend", "name")),
            leg::NAME,
        ),
        (
            "gamepad-legend.keys",
            colour("keys", &field("gamepad-legend", "keys")),
            leg::KEYS,
        ),
        (
            "gamepad-body.background",
            colour("body", &field("gamepad-body", "background")),
            body::FILL,
        ),
        (
            "gamepad-control.background",
            colour("control", &field("gamepad-control", "background")),
            ctl::FILL,
        ),
        (
            "gamepad-control.well",
            colour("well", &field("gamepad-control", "well")),
            ctl::WELL,
        ),
        (
            "gamepad-control.foreground",
            colour("fg", &field("gamepad-control", "foreground")),
            ctl::FOREGROUND,
        ),
        (
            "gamepad-key-chip.background",
            colour("chip", &field("gamepad-key-chip", "background")),
            chip::FILL,
        ),
        (
            "gamepad-key-chip.foreground",
            colour("chip fg", &field("gamepad-key-chip", "foreground")),
            chip::FOREGROUND,
        ),
    ] {
        if design != ours {
            cerr.push(format!(
                "components.{what}: DESIGN.md {design:?}, theme {ours:?}"
            ));
        }
    }
    errs.extend(cerr);
    assert_eq!(field("gamepad-legend", "typography"), "{typography.small}");
    assert_eq!(
        field("gamepad-legend", "name-typography"),
        "{typography.legend-name}"
    );
    eq(
        &mut errs,
        "gamepad-stick.full-deflection".to_owned(),
        px(
            &field("gamepad-stick", "full-deflection"),
            "full-deflection",
        ),
        stick::FULL_DEFLECTION,
    );
    for (group, w_ours, c_ours) in [
        ("gamepad-body", body::BORDER, body::BORDER_COLOR),
        ("gamepad-control", ctl::BORDER, ctl::BORDER_COLOR),
        ("gamepad-key-chip", chip::BORDER, chip::BORDER_COLOR),
    ] {
        let (w, c) = border(group, &field(group, "border"));
        eq(&mut errs, format!("{group}.border width"), w, w_ours);
        if c != c_ours {
            errs.push(format!("components.{group}.border colour differs"));
        }
    }
    eq(
        &mut errs,
        "gamepad-key-chip.radius".to_owned(),
        px(&field("gamepad-key-chip", "radius"), "radius"),
        chip::RADIUS,
    );
    eq(
        &mut errs,
        "gamepad-key-chip.size".to_owned(),
        px(&field("gamepad-key-chip", "size"), "size"),
        chip::SIZE,
    );
    assert_eq!(
        field("gamepad-key-chip", "typography"),
        "{typography.key-chip}"
    );
    let tap = num(&field("gamepad-control", "tap-min-ms"), "tap-min-ms");
    eq(
        &mut errs,
        "gamepad-control.tap-min-ms".to_owned(),
        tap,
        ctl::TAP_MIN_MS,
    );
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let tap_us = (ctl::TAP_MIN_MS * 1000.0) as u64;
    if tap_us != ocb_app::gamepad::TAP_MIN_US {
        errs.push(format!(
            "gamepad::TAP_MIN_US {} differs from tap-min-ms {}",
            ocb_app::gamepad::TAP_MIN_US,
            ctl::TAP_MIN_MS
        ));
    }
    report(&errs);
}

/// Story 4.9: the focused panel's ring and wash, the compact variant's grid
/// and caption, and the "Keys active" chip, every field compared (sizes as
/// px or plain numbers, colours as `{colors.<name>}` references), and
/// `spacing.gamepad-compact-width` no longer an assumption.
#[test]
fn g3_gamepad_focus_and_compact_tokens() {
    use theme::components::{
        chip_keys_active as chip, gamepad_compact as compact, gamepad_panel_focused as focused,
    };
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    let mut errs = Vec::new();
    let mut eq = |what: &str, design: f32, ours: f32| {
        if design != ours {
            errs.push(format!(
                "components.{what}: DESIGN.md {design}, theme {ours}"
            ));
        }
    };
    let f = "gamepad-panel-focused";
    eq(
        "gamepad-panel-focused.ring-width",
        px(&field(f, "ring-width"), "ring-width"),
        focused::RING_WIDTH,
    );
    #[allow(clippy::cast_precision_loss)]
    let steps = focused::WASH_STEPS as f32;
    eq(
        "gamepad-panel-focused.wash-steps",
        num(&field(f, "wash-steps"), "wash-steps"),
        steps,
    );
    eq(
        "gamepad-panel-focused.wash-step",
        px(&field(f, "wash-step"), "wash-step"),
        focused::WASH_STEP,
    );
    assert_eq!(field(f, "ring"), "inset 2px {colors.amber}");
    assert_eq!(focused::RING, theme::AMBER);
    assert!(field(f, "glow").contains("{colors.amber-wash}"));
    assert_eq!(focused::WASH, theme::AMBER_WASH);
    let c = "gamepad-compact";
    eq(
        "gamepad-compact.grid-width",
        px(&field(c, "grid-width"), "grid-width"),
        compact::GRID_WIDTH,
    );
    eq(
        "gamepad-compact.grid-height",
        px(&field(c, "grid-height"), "grid-height"),
        compact::GRID_HEIGHT,
    );
    #[allow(clippy::cast_precision_loss)]
    let lines_n = compact::CAPTION_LINES as f32;
    eq(
        "gamepad-compact.caption-lines",
        num(&field(c, "caption-lines"), "caption-lines"),
        lines_n,
    );
    assert_eq!(groups.get(c).map(BTreeMap::len), Some(3));
    let k = "chip-keys-active";
    for (key, ours) in [
        ("padding-x", chip::PADDING_X),
        ("padding-y", chip::PADDING_Y),
        ("gap-bottom", chip::GAP_BOTTOM),
    ] {
        eq(&format!("{k}.{key}"), px(&field(k, key), key), ours);
    }
    assert_eq!(field(k, "typography"), "{typography.chip}");
    assert_eq!(field(k, "radius"), "{rounded.full}");
    assert_eq!(chip::RADIUS, theme::rounded::FULL);
    assert_eq!(colour(&field(k, "background")), chip::FILL);
    assert_eq!(colour(&field(k, "foreground")), chip::FOREGROUND);
    report(&errs);
    // The compact width is a confirmed token now (Story 4.9, Open
    // questions 9): no `[ASSUMPTION]` mark on its line.
    let line = lines
        .iter()
        .find(|l| l.trim_start().starts_with("gamepad-compact-width:"))
        .expect("spacing.gamepad-compact-width");
    assert!(!line.contains("[ASSUMPTION]"), "{line}");
}

/// The blur `<n>` of a glow string written `Shadow blur <n>px ...`, if any.
fn shadow_blur(glow: &str) -> Option<u8> {
    let rest = glow.strip_prefix("Shadow blur ")?;
    let n = rest.split("px").next()?;
    Some(n.parse().unwrap_or_else(|e| panic!("glow `{glow}`: {e}")))
}

/// Every `components.*.glow` string that names `Shadow blur <n>px` has a
/// `theme::glow` constant with the same blur, and every constant has its
/// string (Story 4.3 AC 2, AC 14). Glow strings without a Shadow blur (a bare
/// colour reference, `'none'`, the gamepad panel's inset wash) are not blur
/// tokens and are skipped by name below, so a new kind of glow string fails
/// until it is listed.
#[test]
fn g3_glow_tokens() {
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let errs = glow_mismatches(&groups, theme::glow_tokens());
    report(&errs);
}

/// Components whose `glow` string is not a Shadow blur.
const GLOW_WITHOUT_BLUR: &[&str] = &[
    "note-bar-selected",
    "gamepad-panel-focused",
    "button-disabled",
];

fn glow_mismatches(
    groups: &BTreeMap<String, BTreeMap<String, String>>,
    ours: &[(&str, u8)],
) -> Vec<String> {
    let mut design = BTreeMap::new();
    let mut errs = Vec::new();
    for (name, fields) in groups {
        let Some(glow) = fields.get("glow") else {
            continue;
        };
        match shadow_blur(glow) {
            Some(n) => {
                design.insert(name.clone(), n);
            }
            None if GLOW_WITHOUT_BLUR.contains(&name.as_str()) => {}
            None => errs.push(format!(
                "components.{name}.glow: `{glow}` is neither a Shadow blur nor listed as one without"
            )),
        }
    }
    errs.extend(missing("glow", design.keys(), ours.iter().map(|(n, _)| *n)));
    for (name, blur) in ours {
        if let Some(n) = design.get(*name)
            && n != blur
        {
            errs.push(format!("glow.{name}: DESIGN.md blur {n}px, theme {blur}"));
        }
    }
    errs
}

/// The glow comparison fails on a changed blur, on a blur string without a
/// constant and on a constant without a string.
#[test]
fn g3_glow_self_test() {
    let group = |glow: &str| {
        let mut g = BTreeMap::new();
        g.insert("glow".to_owned(), glow.to_owned());
        g
    };
    let mut groups = BTreeMap::new();
    groups.insert("a".to_owned(), group("Shadow blur 8px, same hue"));
    groups.insert("button-disabled".to_owned(), group("none"));
    assert!(glow_mismatches(&groups, &[("a", 8)]).is_empty());
    let changed = glow_mismatches(&groups, &[("a", 9)]);
    assert!(
        changed[0].starts_with("glow.a: DESIGN.md blur 8px"),
        "{changed:?}"
    );
    let no_constant = glow_mismatches(&groups, &[]);
    assert!(
        no_constant[0].starts_with("glow.a: in DESIGN.md"),
        "{no_constant:?}"
    );
    let no_string = glow_mismatches(&groups, &[("a", 8), ("b", 3)]);
    assert!(
        no_string[0].starts_with("glow.b: in theme"),
        "{no_string:?}"
    );
    groups.insert("c".to_owned(), group("soft halo"));
    let unknown = glow_mismatches(&groups, &[("a", 8)]);
    assert!(unknown[0].contains("components.c.glow"), "{unknown:?}");
}

/// The parser itself: a comment after a quoted hex is stripped, a `#`
/// inside quotes is kept, nested fields land under their parent.
#[test]
fn g3_parser_self_test() {
    let lines = [
        "colors:",
        "  # a comment line",
        "  a: '#112233'   # [ASSUMPTION] note",
        "  b: '#11223344'",
        "typography:",
        "  t:",
        "    fontSize: 13px",
        "    fontWeight: '700'",
        "rounded:",
        "  '1': 4px",
    ];
    let c = flat_section(&lines, "colors").unwrap();
    assert_eq!(c.len(), 2);
    assert_eq!(hex(&c["a"], "a"), 0x1122_33ff);
    assert_eq!(hex(&c["b"], "b"), 0x1122_3344);
    let t = grouped_section(&lines, "typography").unwrap();
    assert_eq!(t["t"]["fontWeight"], "700");
    assert_eq!(flat_section(&lines, "rounded").unwrap()["1"], "4px");
}

/// Shapes the comparison would not see fail loudly (review finding 7).
#[test]
fn g3_parser_rejects_unknown_shapes() {
    let cases: &[(&[&str], &str, &str)] = &[
        // A nested group inside a flat section.
        (
            &["colors:", "  a: '#112233'", "  group:", "    b: '#445566'"],
            "colors",
            "colors.group: nested group",
        ),
        // An unquoted hex reads as empty (YAML comment) and is not a token.
        (
            &["colors:", "  a: #112233"],
            "colors",
            "colors.a: nested group or empty value",
        ),
        // A duplicate key.
        (
            &["colors:", "  a: '#112233'", "  a: '#445566'"],
            "colors",
            "colors: duplicate key `a`",
        ),
        // A one-line typography entry.
        (
            &[
                "typography:",
                "  t:",
                "    fontSize: 13px",
                "  inline: 13px",
            ],
            "typography",
            "typography.inline: one-line entry",
        ),
        // A duplicate typography field.
        (
            &[
                "typography:",
                "  t:",
                "    fontSize: 13px",
                "    fontSize: 14px",
            ],
            "typography",
            "typography.t: duplicate field `fontSize`",
        ),
        // A deeper nesting level.
        (
            &["typography:", "  t:", "    font:", "      size: 13px"],
            "typography",
            "typography: unsupported indentation (6)",
        ),
    ];
    for (lines, name, want) in cases {
        let got = if *name == "typography" {
            grouped_section(lines, name).map(|_| ())
        } else {
            flat_section(lines, name).map(|_| ())
        };
        let err = got.expect_err(&format!("accepted: {lines:?}"));
        assert!(
            err.starts_with(want),
            "{lines:?}: got `{err}`, want `{want}...`"
        );
    }
}

/// Story 5.7: the drop zone, track picker, button-small, panel tab, banner
/// and banner name tab constants against `DESIGN.md`'s fields (colours as
/// `{colors.<name>}`, radii as `{rounded.<name>}` or px, borders as
/// `<w>px [dashed ]{colors.<name>}`).
#[test]
fn g3_song_tokens() {
    use theme::components::{
        banner_dialogue as bd, button_small as bs, drop_zone as dz, panel_tab as pt,
        track_picker as tp,
    };
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    let radius = |v: &str| -> f32 {
        let first = v.split_whitespace().next().unwrap();
        match first
            .strip_prefix("{rounded.")
            .and_then(|r| r.strip_suffix('}'))
        {
            Some(n) => {
                theme::rounded_tokens()
                    .iter()
                    .find(|(k, _)| *k == n)
                    .unwrap_or_else(|| panic!("no rounded `{n}`"))
                    .1
            }
            None => px(first, v),
        }
    };
    // `<w>px [dashed ]{colors.x}`.
    let border = |v: &str| -> (f32, egui::Color32) {
        let mut parts = v.split_whitespace();
        let w = px(parts.next().unwrap(), v);
        let c = parts.last().unwrap();
        (w, colour(c))
    };
    let mut errs: Vec<String> = Vec::new();
    let mut f32_eq = |what: &str, design: f32, ours: f32| {
        if design != ours {
            errs.push(format!("{what}: DESIGN.md {design}, theme {ours}"));
        }
    };
    let (w, c) = border(&field("drop-zone", "border"));
    assert!(field("drop-zone", "border").contains("dashed"));
    f32_eq("drop-zone.border width", w, dz::BORDER);
    f32_eq(
        "drop-zone.radius",
        radius(&field("drop-zone", "radius")),
        dz::RADIUS,
    );
    let (w2, c2) = border(&field("track-picker", "border"));
    f32_eq("track-picker.border width", w2, tp::BORDER);
    f32_eq(
        "track-picker.radius",
        radius(&field("track-picker", "radius")),
        tp::RADIUS,
    );
    f32_eq(
        "track-picker.min-height",
        px(&field("track-picker", "min-height"), "min-height"),
        tp::MIN_HEIGHT,
    );
    let (w3, c3) = border(&field("button-small", "border"));
    f32_eq("button-small.border width", w3, bs::BORDER);
    f32_eq(
        "button-small.radius",
        radius(&field("button-small", "radius")),
        bs::RADIUS,
    );
    f32_eq(
        "panel-tab.radius",
        radius(&field("panel-tab", "radius")),
        pt::RADIUS,
    );
    let (w4, c4) = border(&field("panel-tab", "underline"));
    f32_eq("panel-tab.underline width", w4, pt::UNDERLINE);
    let (w5, c5) = border(&field("banner-dialogue", "border"));
    f32_eq("banner-dialogue.border width", w5, bd::BORDER);
    f32_eq(
        "banner-dialogue.radius",
        radius(&field("banner-dialogue", "radius")),
        bd::RADIUS,
    );
    f32_eq(
        "banner-name-tab.radius",
        radius(&field("banner-name-tab", "radius")),
        bd::TAB_RADIUS,
    );
    let (_, c6) = border(&field("banner-name-tab", "border"));
    for (what, design, ours) in [
        ("drop-zone.border", c, dz::BORDER_COLOR),
        ("track-picker.border", c2, tp::BORDER_COLOR),
        (
            "track-picker.background",
            colour(&field("track-picker", "background")),
            tp::FILL,
        ),
        (
            "track-picker.caret",
            colour(&field("track-picker", "caret")),
            tp::CARET,
        ),
        ("button-small.border", c3, bs::BORDER_COLOR),
        (
            "button-small.foreground",
            colour(&field("button-small", "foreground")),
            bs::FOREGROUND,
        ),
        (
            "panel-tab.background",
            colour(&field("panel-tab", "background")),
            pt::FILL,
        ),
        (
            "panel-tab.foreground",
            colour(&field("panel-tab", "foreground")),
            pt::FOREGROUND,
        ),
        ("panel-tab.underline", c4, pt::UNDERLINE_COLOR),
        ("banner-dialogue.border", c5, bd::BORDER_COLOR),
        (
            "banner-dialogue.background",
            colour(&field("banner-dialogue", "background")),
            bd::FILL,
        ),
        (
            "banner-dialogue.foreground",
            colour(&field("banner-dialogue", "foreground")),
            bd::FOREGROUND,
        ),
        (
            "banner-name-tab.background",
            colour(&field("banner-name-tab", "background")),
            bd::TAB_FILL,
        ),
        ("banner-name-tab.border", c6, bd::TAB_BORDER_COLOR),
        (
            "banner-name-tab.foreground",
            colour(&field("banner-name-tab", "foreground")),
            bd::TAB_FOREGROUND,
        ),
    ] {
        if design != ours {
            errs.push(format!(
                "components.{what}: DESIGN.md {design:?}, theme {ours:?}"
            ));
        }
    }
    // Typography references.
    assert_eq!(field("panel-tab", "typography"), "{typography.panel-tab}");
    assert_eq!(
        field("banner-dialogue", "typography"),
        "{typography.banner-text}"
    );
    assert_eq!(
        field("banner-name-tab", "typography"),
        "{typography.panel-tab}"
    );
    report(&errs);
}

/// Story 6.6 (G.3, AC 8): the banner's primary action, action gap and
/// "Details" link against `DESIGN.md`'s `banner-dialogue` fields and the
/// mock (`.bb.p`, `.b-actions`, `.details`).
#[test]
fn g3_banner_action_tokens() {
    use theme::components::banner_dialogue as bd;
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |key: &str| -> String {
        groups
            .get("banner-dialogue")
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.banner-dialogue.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    let mut errs: Vec<String> = Vec::new();
    for (what, design, ours) in [
        (
            "primary-background",
            colour(&field("primary-background")),
            bd::PRIMARY_FILL,
        ),
        (
            "primary-foreground",
            colour(&field("primary-foreground")),
            bd::PRIMARY_FOREGROUND,
        ),
        (
            "details-foreground",
            colour(&field("details-foreground")),
            bd::DETAILS_COLOR,
        ),
    ] {
        if design != ours {
            errs.push(format!(
                "banner-dialogue.{what}: DESIGN.md {design:?}, theme {ours:?}"
            ));
        }
    }
    for (what, design, ours) in [
        (
            "action-gap",
            px(&field("action-gap"), "action-gap"),
            bd::ACTION_GAP,
        ),
        (
            "details-size",
            px(&field("details-size"), "details-size"),
            bd::DETAILS_SIZE,
        ),
        (
            "details-underline-offset",
            px(
                &field("details-underline-offset"),
                "details-underline-offset",
            ),
            bd::DETAILS_UNDERLINE_OFFSET,
        ),
    ] {
        if design != ours {
            errs.push(format!(
                "banner-dialogue.{what}: DESIGN.md {design}, theme {ours}"
            ));
        }
    }
    // The mock's `.bb.p`: the ghost's geometry, `button-md`.
    let look = ocb_app::ui::widgets::TextButtonLook::banner_primary();
    assert_eq!(look.fill, Some(bd::PRIMARY_FILL));
    assert_eq!(look.foreground, bd::PRIMARY_FOREGROUND);
    assert_eq!(look.border, None);
    assert_eq!(look.height, Some(32.0));
    assert_eq!(look.padding_x, 16.0);
    assert_eq!(look.radius, theme::rounded::MD);
    assert_eq!(look.style, theme::BUTTON_MD);
    assert_eq!(theme::BANNER_LINK.size, 13.0);
    report(&errs);
}

/// Story 5.8: the Roll's components against `DESIGN.md` (segmented toggle,
/// lane, lane header, note bar, playhead).
#[test]
fn g3_roll_tokens() {
    use theme::components::{
        lane, lane_header as lh, note_bar as nb, playhead as ph, segmented_toggle as st,
    };
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    let named = |v: &str, prefix: &str, table: &[(&str, f32)]| -> f32 {
        let n = v
            .trim()
            .strip_prefix(prefix)
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a {prefix} reference"));
        table
            .iter()
            .find(|(k, _)| *k == n)
            .unwrap_or_else(|| panic!("no `{n}`"))
            .1
    };
    let border = |v: &str| -> (f32, egui::Color32) {
        let mut parts = v.split_whitespace();
        let w = px(parts.next().unwrap(), v);
        (w, colour(parts.last().unwrap()))
    };
    let rounded = theme::rounded_tokens();
    let spacing = theme::spacing_tokens();
    assert_eq!(
        border(&field("segmented-toggle", "border")),
        (st::BORDER, st::BORDER_COLOR)
    );
    assert_eq!(
        colour(&field("segmented-toggle", "active-background")),
        st::ACTIVE_FILL
    );
    assert_eq!(
        colour(&field("segmented-toggle", "active-foreground")),
        st::ACTIVE_FG
    );
    assert_eq!(
        named(&field("segmented-toggle", "radius"), "{rounded.", rounded),
        st::RADIUS
    );
    assert_eq!(colour(&field("lane", "background")), lane::FILL);
    assert_eq!(
        colour(&field("lane", "background-accidental")),
        lane::FILL_ACCIDENTAL
    );
    assert_eq!(
        border(&field("lane", "separator")),
        (lane::SEPARATOR, lane::SEPARATOR_COLOR)
    );
    assert_eq!(
        named(&field("lane", "height"), "{spacing.", spacing),
        theme::spacing::LANE_HEIGHT
    );
    assert_eq!(colour(&field("lane-header", "background")), lh::FILL);
    assert_eq!(
        colour(&field("lane-header", "background-accidental")),
        lh::FILL_ACCIDENTAL
    );
    assert_eq!(
        colour(&field("lane-header", "fingering-color")),
        lh::FINGERING_COLOR
    );
    assert_eq!(
        named(&field("lane-header", "width"), "{spacing.", spacing),
        theme::spacing::LANE_HEADER_WIDTH
    );
    assert_eq!(colour(&field("note-bar", "background")), nb::FILL);
    assert_eq!(
        border(&field("note-bar", "border")),
        (nb::BORDER, nb::BORDER_COLOR)
    );
    assert_eq!(
        named(&field("note-bar", "radius"), "{rounded.", rounded),
        nb::RADIUS
    );
    assert_eq!(
        named(&field("note-bar", "height"), "{spacing.", spacing),
        theme::spacing::NOTE_BAR_HEIGHT
    );
    assert_eq!(colour(&field("playhead", "color")), ph::COLOR);
    assert_eq!(px(&field("playhead", "width"), "playhead.width"), ph::WIDTH);
}

/// Story 5.9: the out-of-range zone, ghost note, fold target and the
/// official-song group and label against `DESIGN.md`.
#[test]
fn g3_fit_tokens() {
    use theme::components::{
        fold_target as ft, ghost_note as gn, official_song_group as og, official_song_label as ol,
        out_of_range_zone as oz,
    };
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    let named = |v: &str, prefix: &str, table: &[(&str, f32)]| -> f32 {
        let n = v
            .trim()
            .strip_prefix(prefix)
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a {prefix} reference"));
        table
            .iter()
            .find(|(k, _)| *k == n)
            .unwrap_or_else(|| panic!("no `{n}`"))
            .1
    };
    let border = |v: &str| -> (f32, egui::Color32) {
        let mut parts = v.split_whitespace();
        let w = px(parts.next().unwrap(), v);
        (w, colour(parts.last().unwrap()))
    };
    let rounded = theme::rounded_tokens();
    let spacing = theme::spacing_tokens();
    assert_eq!(colour(&field("out-of-range-zone", "background")), oz::FILL);
    assert_eq!(colour(&field("out-of-range-zone", "label")), oz::LABEL);
    assert!(field("out-of-range-zone", "divider").contains("dashed"));
    assert_eq!(
        border(&field("out-of-range-zone", "divider")),
        (oz::DIVIDER, oz::DIVIDER_COLOR)
    );
    assert_eq!(
        named(&field("out-of-range-zone", "height"), "{spacing.", spacing),
        theme::spacing::OUT_OF_RANGE_ZONE_HEIGHT
    );
    assert_eq!(
        named(
            &field("out-of-range-zone", "height-collapsed"),
            "{spacing.",
            spacing
        ),
        theme::spacing::OUT_OF_RANGE_ZONE_COLLAPSED
    );
    assert_eq!(colour(&field("ghost-note", "background")), gn::FILL);
    assert!(field("ghost-note", "border").contains("dashed"));
    assert_eq!(
        border(&field("ghost-note", "border")),
        (gn::BORDER, gn::BORDER_COLOR)
    );
    assert_eq!(
        named(&field("ghost-note", "radius"), "{rounded.", rounded),
        gn::RADIUS
    );
    assert_eq!(
        field("fold-target", "background").trim_matches('\''),
        "none"
    );
    assert_eq!(
        border(&field("fold-target", "border")),
        (ft::BORDER, ft::BORDER_COLOR)
    );
    assert_eq!(
        named(&field("fold-target", "radius"), "{rounded.", rounded),
        ft::RADIUS
    );
    assert_eq!(
        colour(&field("official-song-group", "background")),
        og::FILL
    );
    assert!(field("official-song-group", "border").contains("dashed"));
    assert_eq!(
        border(&field("official-song-group", "border")),
        (og::BORDER, og::BORDER_COLOR)
    );
    assert_eq!(
        named(
            &field("official-song-group", "radius"),
            "{rounded.",
            rounded
        ),
        og::RADIUS
    );
    assert_eq!(
        colour(&field("official-song-group", "note-fill")),
        og::NOTE_FILL
    );
    assert_eq!(
        colour(&field("official-song-label", "background")),
        ol::FILL
    );
    assert_eq!(colour(&field("official-song-label", "foreground")), ol::FG);
    assert_eq!(
        named(
            &field("official-song-label", "radius"),
            "{rounded.",
            rounded
        ),
        ol::RADIUS
    );
}

/// Story 5.10: the stepper buttons, the auto chip and the fit warning
/// against `DESIGN.md`.
#[test]
fn g3_song_control_tokens() {
    use theme::components::{
        chip_auto as ca, fit_warning as fw, stepper_button as sb, stepper_button_active as sa,
    };
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    let rounded = |v: &str| -> f32 {
        let n = v
            .trim()
            .strip_prefix("{rounded.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}`"));
        theme::rounded_tokens()
            .iter()
            .find(|(k, _)| *k == n)
            .unwrap()
            .1
    };
    let border = |v: &str| -> (f32, egui::Color32) {
        let mut parts = v.split_whitespace();
        let w = px(parts.next().unwrap(), v);
        (w, colour(parts.last().unwrap()))
    };
    assert_eq!(colour(&field("stepper-button", "background")), sb::FILL);
    assert_eq!(
        border(&field("stepper-button", "border")),
        (sb::BORDER, sb::BORDER_COLOR)
    );
    assert_eq!(rounded(&field("stepper-button", "radius")), sb::RADIUS);
    assert_eq!(px(&field("stepper-button", "height"), "height"), sb::HEIGHT);
    assert_eq!(
        colour(&field("stepper-button-active", "background")),
        sa::FILL
    );
    assert_eq!(
        colour(&field("stepper-button-active", "foreground")),
        sa::FG
    );
    assert!(field("stepper-button-active", "glow").contains("{colors.amber-glow}"));
    assert_eq!(colour(&field("chip-auto", "background")), ca::FILL);
    assert_eq!(colour(&field("chip-auto", "foreground")), ca::FG);
    assert_eq!(rounded(&field("chip-auto", "radius")), ca::RADIUS);
    assert_eq!(colour(&field("fit-warning", "background")), fw::FILL);
    assert_eq!(
        border(&field("fit-warning", "border-left")),
        (fw::BORDER_LEFT, fw::BORDER_COLOR)
    );
    assert_eq!(colour(&field("fit-warning", "foreground")), fw::FG);
}

/// G.3 (Story 5.11): the Listen button and its icon match `DESIGN.md`'s
/// `button-listen`, `fairy-orb-icon` and `button-disabled`.
#[test]
fn g3_listen_tokens() {
    use theme::components::{button_listen as bl, listen_icon as li};
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    let rounded = |v: &str| -> f32 {
        let n = v
            .trim()
            .strip_prefix("{rounded.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}`"));
        theme::rounded_tokens()
            .iter()
            .find(|(k, _)| *k == n)
            .unwrap()
            .1
    };
    let border = |v: &str| -> (f32, egui::Color32) {
        let mut parts = v.split_whitespace();
        let w = px(parts.next().unwrap(), v);
        (w, colour(parts.last().unwrap()))
    };
    // Story 6.1: `components.button-play-secondary` (Play from start).
    {
        use theme::components::button_play_secondary as bp;
        assert_eq!(
            colour(&field("button-play-secondary", "background")),
            bp::FILL
        );
        assert_eq!(
            border(&field("button-play-secondary", "border")),
            (bp::BORDER, bp::BORDER_COLOR)
        );
        assert_eq!(
            colour(&field("button-play-secondary", "foreground")),
            bp::FG
        );
        assert_eq!(
            rounded(&field("button-play-secondary", "radius")),
            bp::RADIUS
        );
        assert!((bp::DISABLED_OPACITY - bl::DISABLED_OPACITY).abs() < f32::EPSILON);
    }
    // Story 6.2: `components.button-play-primary` (Play from cursor).
    {
        use theme::components::button_play_primary as bp;
        assert_eq!(
            colour(&field("button-play-primary", "background")),
            bp::FILL
        );
        assert_eq!(colour(&field("button-play-primary", "foreground")), bp::FG);
        assert_eq!(rounded(&field("button-play-primary", "radius")), bp::RADIUS);
        let glow = field("button-play-primary", "glow");
        assert_eq!(
            colour(glow.split_whitespace().last().unwrap()),
            bp::GLOW_COLOR
        );
        assert!((bp::DISABLED_OPACITY - bl::DISABLED_OPACITY).abs() < f32::EPSILON);
    }
    assert_eq!(colour(&field("button-listen", "background")), bl::FILL);
    assert_eq!(
        border(&field("button-listen", "border")),
        (bl::BORDER, bl::BORDER_COLOR)
    );
    assert_eq!(colour(&field("button-listen", "foreground")), bl::FG);
    assert_eq!(rounded(&field("button-listen", "radius")), bl::RADIUS);
    assert_eq!(
        field("fairy-orb-icon", "size"),
        "'{spacing.orb-icon-size}'".trim_matches('\'')
    );
    assert!((li::SIZE - theme::spacing::ORB_ICON_SIZE).abs() < f32::EPSILON);
    assert_eq!(colour(&field("fairy-orb-icon", "core")), li::CORE_COLOR);
    assert!(field("fairy-orb-icon", "glow").contains("{colors.amber}"));
    assert_eq!(li::GLOW_COLOR, theme::AMBER);
    let wings = field("fairy-orb-icon", "wings");
    assert!(wings.contains("one pair") && wings.contains("{colors.text}"));
    assert!(wings.contains("85 %") && wings.contains("22 %"));
    assert_eq!(li::WING_COLOR, theme::TEXT);
    assert!((li::WING_STROKE_OPACITY - 0.85).abs() < f32::EPSILON);
    assert!((li::WING_FILL_OPACITY - 0.22).abs() < f32::EPSILON);
    assert!(field("fairy-orb-icon", "sparkle").contains("{colors.amber}"));
    assert_eq!(li::SPARKLE_COLOR, theme::AMBER);
    assert_eq!(li::SPARKLES.len(), 2);
    assert_eq!(
        colour(&field("button-disabled", "background")),
        theme::PANEL_RAISED
    );
    assert_eq!(
        border(&field("button-disabled", "border")),
        (1.0, theme::RULE_STRONG)
    );
}

/// Story 5.12: `components.song-rail` (background, icon, icon-active,
/// width) and `components.collapsible-header.chevron` against the theme.
#[test]
fn g3_song_rail_tokens() {
    use theme::components::{collapsible_header as ch, song_rail as sr};
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    assert_eq!(colour(&field("song-rail", "background")), sr::FILL);
    assert_eq!(colour(&field("song-rail", "icon")), sr::ICON);
    assert_eq!(colour(&field("song-rail", "icon-active")), sr::ICON_ACTIVE);
    assert_eq!(field("song-rail", "width"), "{spacing.song-rail-width}");
    assert_eq!(sr::WIDTH, 48.0);
    assert_eq!(colour(&field("collapsible-header", "chevron")), ch::CHEVRON);
    assert_eq!(
        colour(&field("collapsible-header", "foreground")),
        ch::FOREGROUND
    );
    assert_eq!(sr::CHEVRON_COLOR, ch::CHEVRON);
    // The prose geometry (DESIGN.md › Song rail): literals, not the
    // constants under test.
    assert_eq!(
        (sr::PADDING_TOP, sr::CHEVRON, sr::CHEVRON_ICON, sr::GAP),
        (12.0, 24.0, 10.0, 12.0)
    );
    assert_eq!(
        (sr::BUTTON, sr::BUTTON_GAP, sr::ICON_SIZE, sr::RADIUS),
        (36.0, 8.0, 20.0, 6.0)
    );
    assert_eq!(sr::RADIUS, theme::rounded::MD);
    assert_eq!(sr::DISABLED_OPACITY, 0.45);
}

/// Story 5.13: `components.collapsible-header` (typography),
/// `components.settings-field` (label, explanation, input) and the gear's
/// colours against the theme; the prose geometry of the Settings modal and
/// the gear as literals, not the constants under test.
#[test]
fn g3_settings_tokens() {
    use theme::components::{
        collapsible_header as ch, modal_dialog as md, settings_field as sf, settings_modal as sm,
        status_strip as ss,
    };
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .clone()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    assert_eq!(
        field("collapsible-header", "typography"),
        "{typography.label}"
    );
    assert_eq!(ch::STYLE, theme::LABEL);
    assert_eq!(
        colour(&field("collapsible-header", "foreground")),
        ch::FOREGROUND
    );
    assert_eq!(field("settings-field", "label"), "{typography.body-strong}");
    assert_eq!(sf::LABEL, theme::BODY_STRONG);
    assert_eq!(
        colour(&field("settings-field", "explanation")),
        sf::EXPLANATION
    );
    assert_eq!(
        field("settings-field", "input"),
        "{components.stepper-button}"
    );
    assert_eq!(field("modal-dialog", "width"), "460px");
    assert_eq!(md::WIDTH, 460.0);
    // The gear: text-muted, amber when active (as the song rail's icons).
    assert_eq!(ss::GEAR_COLOR, theme::TEXT_MUTED);
    assert_eq!(ss::GEAR_ACTIVE, theme::AMBER);
    assert_eq!((ss::GEAR, ss::GEAR_ICON, ss::PADDING_X), (24.0, 18.0, 16.0));
    // The prose geometry (DESIGN.md › Settings modal).
    assert_eq!(
        (sm::STEPPER, sm::STEPPER_GAP, sm::VALUE_WIDTH, sm::CLOSE),
        (28.0, 6.0, 80.0, 24.0)
    );
    assert_eq!(
        (sm::ROW_GAP, sm::SECTION_GAP, sm::WINDOW_MARGIN),
        (14.0, 16.0, 24.0)
    );
    assert_eq!((ch::HEIGHT, ch::CHEVRON_ICON, ch::GAP), (28.0, 10.0, 8.0));
}

/// Story 6.3: `components.checkbox`, every field compared both ways (the
/// box size and fill from `box: '14px {colors.well}'`, the border width and
/// colour, the check colour, the radius, the label colour); the gap, check
/// width and points are from the mock (`.cbox{gap:8px}`) and D5.
#[test]
fn g3_checkbox_tokens() {
    use theme::components::checkbox as cb;
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let g = groups
        .get("checkbox")
        .expect("components.checkbox in DESIGN.md");
    let keys: Vec<&str> = g.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["border", "box", "check", "label", "radius"],
        "every field has a constant"
    );
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    let pair = |v: &str| -> (f32, egui::Color32) {
        let (w, c) = v.split_once(' ').unwrap_or_else(|| panic!("`{v}`"));
        (px(w, v), colour(c))
    };
    assert_eq!(pair(&g["box"]), (cb::BOX, cb::FILL), "checkbox.box");
    assert_eq!(
        pair(&g["border"]),
        (cb::BORDER, cb::BORDER_COLOR),
        "checkbox.border"
    );
    assert_eq!(colour(&g["check"]), cb::CHECK, "checkbox.check");
    assert_eq!(colour(&g["label"]), cb::LABEL, "checkbox.label");
    let radius = g["radius"]
        .strip_prefix("{rounded.")
        .and_then(|r| r.strip_suffix('}'))
        .expect("checkbox.radius is a rounded reference");
    let r = theme::rounded_tokens()
        .iter()
        .find(|(n, _)| *n == radius)
        .expect("rounded token")
        .1;
    assert_eq!(r, cb::RADIUS, "checkbox.radius");
    assert_eq!((cb::GAP, cb::CHECK_WIDTH), (8.0, 1.5));
    assert_eq!(
        cb::LABEL_STYLE,
        theme::BODY,
        "13.5 pt (`.cbox{{font-size:13.5px}}`)"
    );
}

/// Story 6.4: `components.button-stop-live`, `components.countdown-veil`
/// and `components.countdown-numeral` against the theme (the halo's blur,
/// the 8 copies and the sub-line style are from DESIGN.md:740 and the mock
/// `.cd-num` / `.cd-sub`).
#[test]
fn g3_stop_live_and_countdown_tokens() {
    use theme::components::{button_stop_live as live, countdown as cd};
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .trim_matches('\'')
            .to_owned()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    assert_eq!(colour(&field("button-stop-live", "background")), live::FILL);
    assert_eq!(colour(&field("button-stop-live", "foreground")), live::FG);
    let glow = field("button-stop-live", "glow");
    assert_eq!(
        colour(glow.split_whitespace().last().unwrap()),
        live::GLOW_COLOR
    );
    assert!(glow.contains(&format!("blur {}px", theme::glow::STOP_LIVE)));
    assert_eq!(field("button-stop-live", "radius"), "{rounded.xl}");
    assert!((live::RADIUS - theme::rounded::XL).abs() < f32::EPSILON);
    assert_eq!(colour(&field("countdown-veil", "background")), cd::VEIL);
    assert_eq!(colour(&field("countdown-numeral", "color")), cd::NUMERAL);
    assert_eq!(
        field("countdown-numeral", "typography"),
        "{typography.countdown}"
    );
    let outline = field("countdown-numeral", "outline");
    let (w, c) = outline.split_once(' ').unwrap();
    assert_eq!(
        (px(w, &outline), colour(c)),
        (cd::OUTLINE_WIDTH, cd::OUTLINE)
    );
    assert!(field("countdown-numeral", "halo").contains("{colors.amber-glow}"));
    assert_eq!(cd::HALO, theme::AMBER_GLOW);
    assert_eq!(cd::OUTLINE_COPIES, 8);
    assert_eq!((cd::HALO_BLUR, cd::SUB_GAP), (24, 4.0));
    assert_eq!(
        (cd::SUB_STYLE.size, cd::SUB_STYLE.weight),
        (14.0, 600.0),
        "14 px semibold"
    );
    assert_eq!(cd::SUB, theme::TEXT);
}

/// Story 6.5: `chip-locked` and `gamepad-control-lit` from DESIGN.md (the
/// lit glow's blur is in `g3_glow_tokens`).
#[test]
fn g3_live_view_tokens() {
    use theme::components::{chip_locked as chip, gamepad_control_lit as lit};
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |group: &str, key: &str| -> String {
        groups
            .get(group)
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.{group}.{key} missing in DESIGN.md"))
            .trim_matches('\'')
            .to_owned()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .trim_matches('\'')
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    assert_eq!(colour(&field("chip-locked", "background")), chip::FILL);
    assert_eq!(
        colour(&field("chip-locked", "foreground")),
        chip::FOREGROUND
    );
    let border = field("chip-locked", "border");
    assert!(border.starts_with("1px "), "{border}");
    assert!((chip::BORDER_WIDTH - 1.0).abs() < f32::EPSILON);
    assert_eq!(
        colour(border.split_whitespace().last().unwrap()),
        chip::BORDER
    );
    assert_eq!(field("chip-locked", "radius"), "{rounded.full}");
    assert!((chip::RADIUS - theme::rounded::FULL).abs() < f32::EPSILON);
    assert_eq!(
        colour(&field("gamepad-control-lit", "background")),
        lit::FILL
    );
    assert_eq!(
        colour(&field("gamepad-control-lit", "foreground")),
        lit::FOREGROUND
    );
    let glow = field("gamepad-control-lit", "glow");
    assert_eq!(colour(glow.split_whitespace().last().unwrap()), lit::GLOW);
}

/// Story 6.7: `components.end-card` against the theme (DESIGN.md:485–491;
/// the width, the 52 % centre, the paddings and the gaps are from the mock
/// `.endcard`).
#[test]
fn g3_end_card_tokens() {
    use theme::components::end_card as ec;
    let doc = design_md();
    let lines = frontmatter(&doc);
    let groups = grouped_section(&lines, "components").unwrap_or_else(|e| panic!("{e}"));
    let field = |key: &str| -> String {
        groups
            .get("end-card")
            .and_then(|g| g.get(key))
            .unwrap_or_else(|| panic!("components.end-card.{key} missing in DESIGN.md"))
            .trim_matches('\'')
            .to_owned()
    };
    let colour = |v: &str| -> egui::Color32 {
        let name = v
            .trim()
            .strip_prefix("{colors.")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or_else(|| panic!("`{v}` is not a colour reference"));
        theme::color_tokens()
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no colour `{name}`"))
            .color
    };
    assert_eq!(colour(&field("background")), ec::FILL);
    assert_eq!(colour(&field("foreground")), ec::FOREGROUND);
    assert_eq!(colour(&field("song-name")), ec::SONG_NAME);
    assert_eq!(field("title"), "{typography.card-title}");
    assert_eq!(field("radius"), "{rounded.lg}");
    assert!((ec::RADIUS - theme::rounded::LG).abs() < f32::EPSILON);
    let ring = field("ring");
    let (w, c) = ring.split_once(' ').unwrap();
    assert_eq!(w, "{spacing.card-inset}");
    assert_eq!(colour(c), ec::RING_COLOR);
    assert!((ec::RING - theme::spacing::CARD_INSET).abs() < f32::EPSILON);
    assert_eq!(ec::DETAIL, theme::INK_SOFT, "`small` in ink-soft");
    assert_eq!(
        (ec::WIDTH, ec::TOP_FRACTION),
        (440.0, 0.52),
        "`.endcard{{width:440px;top:52%}}`"
    );
    assert_eq!(
        (ec::PADDING_TOP, ec::PADDING_X, ec::PADDING_BOTTOM),
        (24.0, 30.0, 20.0),
        "`padding:24px 30px 20px`"
    );
    assert_eq!(
        (ec::TITLE_GAP, ec::DETAIL_GAP, ec::BUTTON_GAP),
        (4.0, 16.0, 10.0),
        "h4 margin 4, .d margin 16, .pb margin 0 5"
    );
    assert_eq!(
        (theme::CARD_TITLE.size, theme::CARD_TITLE.weight),
        (24.0, 700.0)
    );
    assert_eq!(ec::TITLE_HEIGHT, 29.0, "24 pt × 1.2, whole points");
    assert!((theme::SMALL.size - 12.5).abs() < f32::EPSILON);
}
