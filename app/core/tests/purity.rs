//! C.4: the `ocb-core` purity gate (AD-18, Story 3.2 D10). The core has no
//! GUI, no threads, no I/O, no clocks, no `unsafe` and no printing; its
//! `[dependencies]` name only `toml` and `serde`, exactly pinned (Story 5.1
//! D1; empty until then, Story 3.2 D2). Checked on the real tree and, as a self-test,
//! on fixtures (each bad fixture must produce the hit it names, the good one
//! passes), like the firmware gates F.13, F.18 and F.30.
//!
//! The scan works on a token stream (identifiers, `::`, single characters),
//! so whitespace, line breaks and grouped imports do not hide anything
//! (review fix of Story 3.2). Three rules:
//! - banned identifiers anywhere (comments and strings are not exempt);
//! - banned macros (`name!`);
//! - every `std`, `core` or `alloc` root must be followed by `::` and an
//!   allowed module, or by `::{` (whose contents the other rules see);
//!   `std as …`, `use std;` and a disallowed module (`std::fs`) are hits;
//!   the bare word in prose is not.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::{Path, PathBuf};

/// Identifiers that name I/O, threads, processes, clocks or FFI.
const BANNED_WORDS: &[&str] = &[
    "fs",
    "io",
    "net",
    "os",
    "thread",
    "spawn",
    "mpsc",
    "process",
    "Command",
    "File",
    "env", // `env!` (compile-time, from build.rs) is allowed
    "Instant",
    "SystemTime",
    "stdin",
    "stdout",
    "stderr",
    "unsafe",
    "extern",
    "asm",
];

/// Macros that print or read files or the environment at build time.
const BANNED_MACROS: &[&str] = &[
    "print",
    "println",
    "eprint",
    "eprintln",
    "dbg",
    "include",
    "include_bytes",
    "include_str",
    "option_env",
];

/// The only modules a `std` / `core` / `alloc` path may name.
const ALLOWED_MODULES: &[&str] = &[
    "fmt",
    "error",
    "collections",
    "vec",
    "string",
    "boxed",
    "borrow",
    "ops",
    "convert",
    "iter",
    "cmp",
    "num",
    "mem",
    "array",
    "slice",
    "str",
    "char",
    "hash",
    "marker",
    "default",
    "option",
    "result",
];

const ROOTS: &[&str] = &["std", "core", "alloc"];

/// The only runtime dependencies the core may have, each with an exact `=`
/// pin (Story 5.1 D1: the `profile` module parses TOML with `toml` +
/// `serde`, both pure: no I/O, threads or clocks).
const ALLOWED_RUNTIME: &[&str] = &["toml", "serde", "midly"];

/// Allowed crates whose default features would break purity: they must
/// say `default-features = false` and list exactly these features (Story
/// 5.3: midly's `std` adds file access, `parallel` rayon threads).
const PINNED_FEATURES: &[(&str, &str)] = &[("midly", "[\"alloc\"]")];

/// One runtime dependency as the manifest spells it.
#[derive(Debug, Default)]
struct RuntimeDep {
    line: usize,
    versions: Vec<String>,
    bad_keys: Vec<String>,
    no_defaults: bool,
    features: Vec<String>,
}

/// Crates the core must never depend on, in any dependency table.
const BANNED_CRATES: &[&str] = &["egui", "eframe", "serialport"];

fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c.is_ascii_alphanumeric() || c == '_' {
            let mut id = String::from(c);
            while let Some(&n) = chars.peek() {
                if n.is_ascii_alphanumeric() || n == '_' {
                    id.push(n);
                    chars.next();
                } else {
                    break;
                }
            }
            out.push(id);
        } else if c == ':' && chars.peek() == Some(&':') {
            chars.next();
            out.push("::".to_owned());
        } else {
            out.push(c.to_string());
        }
    }
    out
}

/// The rule hits in `text` (deduplicated, in order of first appearance).
fn scan(text: &str) -> Vec<String> {
    let t = tokens(text);
    let mut hits: Vec<String> = Vec::new();
    let mut hit = |h: String| {
        if !hits.contains(&h) {
            hits.push(h);
        }
    };
    for (i, tok) in t.iter().enumerate() {
        let next = t.get(i + 1).map(String::as_str);
        let after = t.get(i + 2).map(String::as_str);
        if BANNED_WORDS.contains(&tok.as_str()) && !(tok == "env" && next == Some("!")) {
            hit(tok.clone());
        }
        if BANNED_MACROS.contains(&tok.as_str()) && next == Some("!") {
            hit(format!("{tok}!"));
        }
        if ROOTS.contains(&tok.as_str()) {
            // A root inside a longer path (`crate::std`) is not a root.
            let prev = i.checked_sub(1).and_then(|p| t.get(p)).map(String::as_str);
            if prev == Some("::") {
                continue;
            }
            match (next, after) {
                (Some("::"), Some("{")) => {}
                (Some("::"), Some(m)) if ALLOWED_MODULES.contains(&m) => {}
                (Some("::"), Some(m)) => hit(format!("{tok}::{m}")),
                (Some("as"), _) => hit(format!("{tok} as")),
                (n, _) if prev == Some("use") => hit(format!("use {tok}{}", n.unwrap_or(""))),
                // Prose ("the GUI-free core of …") is not a path.
                _ => {}
            }
        }
    }
    hits
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// A TOML table header, normalised: comment dropped, spaces and quotes
/// removed (`[ "dependencies" ] # x` → `dependencies`).
fn header(line: &str) -> Option<String> {
    let line = line.split('#').next().unwrap_or("").trim();
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    Some(
        inner
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'')
            .collect(),
    )
}

/// Keys that replace the registry pin or rename the crate: never allowed
/// on a runtime dependency.
const FORBIDDEN_DEP_KEYS: &[&str] = &[
    "package",
    "path",
    "git",
    "registry",
    "registry-index",
    "workspace",
    "branch",
    "tag",
    "rev",
];

/// `"=X.Y.Z"` (an optional `-pre` / `+build` suffix allowed): Cargo's only
/// exact requirement. `"=1"` means `>=1, <2`, so it is not exact.
fn exact_pin(v: &str) -> bool {
    let Some(inner) = v.strip_prefix("\"=").and_then(|v| v.strip_suffix('"')) else {
        return false;
    };
    let core = inner.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// The pairs of a dependency value: a string is `version`; an inline table
/// `{ k = v, … }` is split at top-level commas (arrays and strings kept).
fn dep_pairs(value: &str) -> Vec<(String, String)> {
    let v = value.trim();
    if v.starts_with('"') {
        return vec![("version".to_owned(), v.to_owned())];
    }
    let Some(inner) = v.strip_prefix('{').and_then(|v| v.strip_suffix('}')) else {
        return vec![("?".to_owned(), v.to_owned())];
    };
    let mut parts = Vec::new();
    let (mut depth, mut quoted, mut cur) = (0i32, false, String::new());
    for c in inner.chars() {
        match c {
            '"' => quoted = !quoted,
            '[' | '{' if !quoted => depth += 1,
            ']' | '}' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                parts.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    parts.push(cur);
    parts
        .iter()
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| {
            let k: String = k
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '"')
                .collect();
            (k, v.trim().to_owned())
        })
        .collect()
}

fn is_dep_table(name: &str) -> bool {
    name.split('.').any(|seg| seg.ends_with("dependencies"))
}

/// Problems in a crate manifest: anything in `[dependencies]` (or a dotted
/// `dependencies.*` key, or a target dependency table), and a banned crate
/// in any dependency table, dev and build included.
fn manifest_problems(toml: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut section = String::new();
    let mut runtime_deps: std::collections::BTreeMap<String, RuntimeDep> =
        std::collections::BTreeMap::new();
    for (i, raw) in toml.lines().enumerate() {
        if let Some(h) = header(raw) {
            if h.starts_with("target.") && is_dep_table(&h) {
                problems.push(format!("line {}: target dependency table [{h}]", i + 1));
            }
            section = h;
            continue;
        }
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let key: String = line
            .split('=')
            .next()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'')
            .collect();
        let runtime = section == "dependencies"
            || section.starts_with("dependencies.")
            || (section.is_empty() && key.starts_with("dependencies."));
        if runtime {
            // The crate and its key/value pairs: `[dependencies.toml]` +
            // `k = v`, `dependencies.toml.k = v`, `dependencies.toml = v`
            // or `toml = v` (v an inline string or table).
            let value = line.split_once('=').map_or("", |(_, v)| v.trim());
            let (krate, pairs) = if let Some(c) = section.strip_prefix("dependencies.") {
                (c.to_owned(), vec![(key.clone(), value.to_owned())])
            } else {
                let rest = key.strip_prefix("dependencies.").unwrap_or(&key);
                match rest.split_once('.') {
                    Some((c, sub)) => (c.to_owned(), vec![(sub.to_owned(), value.to_owned())]),
                    None => (rest.to_owned(), dep_pairs(value)),
                }
            };
            let e = runtime_deps.entry(krate).or_insert_with(|| RuntimeDep {
                line: i + 1,
                ..RuntimeDep::default()
            });
            for (k, v) in pairs {
                if k == "default-features" && v == "false" {
                    e.no_defaults = true;
                } else if k == "features" {
                    e.features
                        .push(v.chars().filter(|c| !c.is_whitespace()).collect());
                } else if k == "version" {
                    e.versions.push(v);
                } else if FORBIDDEN_DEP_KEYS.contains(&k.as_str()) {
                    e.bad_keys.push(k);
                }
            }
        }
        let in_dep_table = is_dep_table(&section) || key.contains("dependencies.");
        let crate_name = if section.is_empty() || !is_dep_table(&section) {
            key.rsplit('.').next().unwrap_or("").to_owned()
        } else {
            key.split('.').next().unwrap_or("").to_owned()
        };
        let table_crate = section.rsplit('.').next().unwrap_or("");
        if (in_dep_table && BANNED_CRATES.contains(&crate_name.as_str()))
            || (section.contains("dependencies.") && BANNED_CRATES.contains(&table_crate))
        {
            problems.push(format!("line {}: banned crate in `{line}`", i + 1));
        }
    }
    for (krate, d) in runtime_deps {
        let features_ok = match PINNED_FEATURES.iter().find(|(c, _)| *c == krate) {
            Some((_, want)) => d.no_defaults && d.features.len() == 1 && d.features[0] == *want,
            None => true,
        };
        let ok = ALLOWED_RUNTIME.contains(&krate.as_str())
            && features_ok
            && d.bad_keys.is_empty()
            && d.versions.len() == 1
            && d.versions.first().is_some_and(|v| exact_pin(v));
        if !ok {
            problems.push(format!(
                "line {}: runtime dependency `{krate}` (versions {:?}, keys {:?}, features {:?})",
                d.line, d.versions, d.bad_keys, d.features
            ));
        }
    }
    problems
}

fn core_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn c4_real_tree_is_pure() {
    let mut files = Vec::new();
    rs_files(&core_dir().join("src"), &mut files);
    assert!(files.len() >= 8, "found only {} source files", files.len());
    let mut problems = Vec::new();
    for f in &files {
        for h in scan(&fs::read_to_string(f).unwrap()) {
            problems.push(format!("{}: `{h}`", f.display()));
        }
    }
    let manifest = fs::read_to_string(core_dir().join("Cargo.toml")).unwrap();
    problems.extend(manifest_problems(&manifest));
    assert!(
        problems.is_empty(),
        "ocb-core is not pure:\n{}",
        problems.join("\n")
    );
}

#[test]
fn c4_every_bad_fixture_gives_its_own_hit() {
    let dir = core_dir().join("tests/fixtures/purity/bad");
    let mut expected_hits = Vec::new();
    for e in fs::read_dir(&dir).unwrap().flatten() {
        let text = fs::read_to_string(e.path()).unwrap();
        let (first, code) = text.split_once('\n').unwrap();
        let want = first.strip_prefix("// expect: ").unwrap().trim().to_owned();
        let hits = scan(code);
        assert!(
            hits.contains(&want),
            "{}: expected hit `{want}`, got {hits:?}",
            e.path().display()
        );
        expected_hits.push(want);
    }
    // Every word and macro rule is proven by at least one fixture.
    for w in BANNED_WORDS {
        assert!(expected_hits.iter().any(|h| h == w), "no fixture for `{w}`");
    }
    for m in BANNED_MACROS {
        let h = format!("{m}!");
        assert!(expected_hits.contains(&h), "no fixture for `{h}`");
    }
    for root_rule in ["std as", "std::fs", "core::time"] {
        assert!(
            expected_hits.iter().any(|h| h == root_rule),
            "no fixture for `{root_rule}`"
        );
    }
}

#[test]
fn c4_good_fixture_passes() {
    let text = fs::read_to_string(core_dir().join("tests/fixtures/purity/good.rs.txt")).unwrap();
    assert_eq!(scan(&text), Vec::<String>::new());
    // Not hits: identifier boundaries, allowed modules, the compile-time env!.
    for ok in [
        "#![forbid(unsafe_code)]",
        "let my_fs = 1; let reprint = 2; let threads = 3;",
        "use std::fmt; use core::ops::Range; impl std::error::Error for X {}",
        "use std::{fmt, collections::BTreeMap};",
        "pub const V: &str = env!(\"OCB_APP_VERSION\");",
        "use crate::protocol::frame;",
        "//! the GUI-free core of the app, `ocb-core`",
    ] {
        assert_eq!(scan(ok), Vec::<String>::new(), "{ok}");
    }
}

#[test]
fn c4_manifest_rules() {
    let clean = "[package]\nname = \"x\"\ndescription = \"no egui here\"\n\n[dependencies]\n# none\n\n[dev-dependencies]\nproptest = \"1\"\n";
    assert_eq!(manifest_problems(clean), Vec::<String>::new());
    // Story 5.1 D1: exactly `toml` and `serde` may be runtime deps, with
    // exact `=` pins, in every manifest spelling.
    for good in [
        "[dependencies]\ntoml = { version = \"=1.2.3\", default-features = false, features = [\"std\", \"parse\", \"serde\"] }\nserde = { version = \"=1.0.229\", features = [\"derive\"] }\n",
        "[dependencies]\ntoml = \"=1.2.3\"\n",
        "[dependencies.serde]\nversion = \"=1.0.229\"\nfeatures = [\"derive\"]\n",
        "dependencies.toml = \"=1.2.3\"\n[package]\n",
        "dependencies.toml.version = \"=1.2.3\"\n",
        "[dependencies]\ntoml = \"=1.2.3+spec-1.1.0\"\n",
        // Story 5.3 (owner decision 2026-11-28): midly, alloc only.
        "[dependencies]\nmidly = { version = \"=0.5.3\", default-features = false, features = [\"alloc\"] }\n",
    ] {
        assert_eq!(
            manifest_problems(good),
            Vec::<String>::new(),
            "flagged:\n{good}"
        );
    }
    for bad in [
        "[dependencies]\ncrc = \"3\"\n",
        "[dependencies] # runtime\ncrc = \"3\"\n",
        "[ dependencies ]\ncrc = \"3\"\n",
        "[\"dependencies\"]\ncrc = \"3\"\n",
        "[dependencies.crc]\nversion = \"3\"\n",
        "dependencies.crc = \"3\"\n[package]\n",
        "[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n",
        "[dev-dependencies]\negui = \"0.37\"\n",
        "[build-dependencies]\neframe = \"0.37\"\n",
        "[dev-dependencies.serialport]\nversion = \"4\"\n",
        // Story 5.1 D1: a third crate, an unpinned allowed crate, a target
        // table even for an allowed crate.
        "[dependencies]\ntoml = \"=1.2.3\"\nregex = \"=1.11.0\"\n",
        "[dependencies]\ntoml = \"1.2.3\"\n",
        "[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\n",
        "[dependencies.serde]\nversion = \"^1.0\"\n",
        "[dependencies.regex]\nversion = \"=1.11.0\"\n",
        "[target.'cfg(unix)'.dependencies]\ntoml = \"=1.2.3\"\n",
        "[dependencies.toml]\npath = \"../toml\"\n",
        "[dependencies]\ntoml = { path = \"../toml\" }\n",
        // Review 2026-11-28: renames, other sources, no or loose pins.
        "[dependencies]\ntoml = { package = \"regex\", version = \"=1.11.0\" }\n",
        "[dependencies]\ntoml = { version = \"=1.2.3\", path = \"../toml\" }\n",
        "[dependencies]\ntoml = { version = \"=1.2.3\", git = \"https://x\" }\n",
        "[dependencies]\ntoml = { version = \"=1.2.3\", registry = \"other\" }\n",
        "[dependencies.toml]\nversion = \"=1.2.3\"\npackage = \"regex\"\n",
        "[dependencies.toml]\nversion = \"=1.2.3\"\nregistry = \"other\"\n",
        "[dependencies.toml]\nworkspace = true\n",
        "[dependencies.toml]\nfeatures = [\"parse\"]\n",
        "[dependencies]\ntoml = \"=1\"\n",
        "[dependencies]\ntoml = \"=1.2\"\n",
        "[dependencies]\ntoml = { version = \"=1.2.3\", tag = \"v1\" }\n",
        "dependencies.toml.package = \"regex\"\ndependencies.toml.version = \"=1.2.3\"\n",
        // midly with its default features (rayon threads, file access).
        "[dependencies]\nmidly = \"=0.5.3\"\n",
        "[dependencies]\nmidly = { version = \"=0.5.3\", features = [\"alloc\"] }\n",
        // Review 2026-11-28: features back on by name.
        "[dependencies]\nmidly = { version = \"=0.5.3\", default-features = false, features = [\"std\", \"parallel\"] }\n",
        "[dependencies]\nmidly = { version = \"=0.5.3\", default-features = false, features = [\"alloc\", \"std\"] }\n",
        "[dependencies]\nmidly = { version = \"=0.5.3\", default-features = false }\n",
        "[dependencies.midly]\nversion = \"=0.5.3\"\ndefault-features = false\nfeatures = [\"parallel\"]\n",
    ] {
        assert!(!manifest_problems(bad).is_empty(), "not flagged:\n{bad}");
    }
}
