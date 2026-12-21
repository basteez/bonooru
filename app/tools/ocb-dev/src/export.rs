//! `ocb-dev export <score.txt> [options]` (Story 7.1, FR-05c, AD-15): writes
//! the timeline the app would send for a text score and settings, in the
//! `Timeline::to_csv` format the streamer plays, as the ground truth of a
//! timing test. No port, no hardware. The build is the core's
//! (`ocb_core::pipeline::build`), the one the app runs (D2).
//!
//! The output starts with one `# ocb-dev export: …` comment (score file,
//! profile, settings, app version), then the compiled timeline exactly as
//! the app's `to_csv` writes it. The summary goes to stderr.

use std::path::{Path, PathBuf};

use ocb_core::pipeline::{self, BuildSettings, Compiled, SHIFT_MAX, TEMPO_DEFAULT};
use ocb_core::profile::{self, Profile};
use ocb_core::score::text;
use ocb_core::version::APP_VERSION;

/// The bundled profile (the app's default, `app/profiles/`).
pub const BUNDLED_PROFILE: &str = include_str!("../../../profiles/oot-switch2-1.1.1.toml");
/// Its file name, for the header line.
pub const BUNDLED_PROFILE_FILE: &str = "oot-switch2-1.1.1.toml";

/// The tempo range and step, % (the app's, UX-DR17).
pub const TEMPO_MIN: u16 = 50;
pub const TEMPO_MAX: u16 = 150;
pub const TEMPO_STEP: u16 = 5;

/// The usage text of the subcommand.
pub const USAGE: &str = "usage: ocb-dev export <score.txt> [--profile <path>] [--tempo <pct>]
                      [--transpose <n|auto>] [--from-ms <ms>] [-o <out.csv>]
  score.txt    a text score (app/examples/*.txt, a test piece)
  --profile    a mapping profile (default: the bundled oot-switch2-1.1.1.toml)
  --tempo      50 to 150, step 5 (default 100)
  --transpose  -24 to 24, or auto (default auto)
  --from-ms    Play from cursor at this song time, ms (default: from the start)
  -o           the output file (default: stdout)
exit: 0 written, 2 usage, file or score error";

/// The parsed command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub score: PathBuf,
    pub profile: Option<PathBuf>,
    pub settings: BuildSettings,
    pub from_ms: Option<u64>,
    pub out: Option<PathBuf>,
}

fn value<'a>(it: &mut impl Iterator<Item = &'a String>, flag: &str) -> Result<&'a str, String> {
    it.next()
        .map(String::as_str)
        .ok_or_else(|| format!("{flag} needs a value"))
}

/// Parses the arguments after `export`.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut score = None;
    let mut profile = None;
    let mut tempo: Option<u16> = None;
    let mut transpose: Option<Option<i8>> = None;
    let mut from_ms = None;
    let mut out = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--profile" => {
                if profile.is_some() {
                    return Err("--profile given twice".to_owned());
                }
                profile = Some(PathBuf::from(value(&mut it, arg)?));
            }
            "--tempo" => {
                if tempo.is_some() {
                    return Err("--tempo given twice".to_owned());
                }
                let v = value(&mut it, arg)?;
                let pct: u16 = v
                    .parse()
                    .map_err(|_| format!("--tempo {v:?} is not a number"))?;
                if !(TEMPO_MIN..=TEMPO_MAX).contains(&pct) || !pct.is_multiple_of(TEMPO_STEP) {
                    return Err(format!(
                        "--tempo {pct} is out of range ({TEMPO_MIN} to {TEMPO_MAX}, step {TEMPO_STEP})"
                    ));
                }
                tempo = Some(pct);
            }
            "--transpose" => {
                if transpose.is_some() {
                    return Err("--transpose given twice".to_owned());
                }
                let v = value(&mut it, arg)?;
                transpose = Some(if v == "auto" {
                    None
                } else {
                    let n: i8 = v
                        .parse()
                        .map_err(|_| format!("--transpose {v:?} is not a number or auto"))?;
                    if !(-SHIFT_MAX..=SHIFT_MAX).contains(&n) {
                        return Err(format!(
                            "--transpose {n} is out of range (-{SHIFT_MAX} to {SHIFT_MAX})"
                        ));
                    }
                    Some(n)
                });
            }
            "--from-ms" => {
                if from_ms.is_some() {
                    return Err("--from-ms given twice".to_owned());
                }
                let v = value(&mut it, arg)?;
                from_ms = Some(
                    v.parse::<u64>()
                        .map_err(|_| format!("--from-ms {v:?} is not a number"))?,
                );
            }
            "-o" => {
                if out.is_some() {
                    return Err("-o given twice".to_owned());
                }
                out = Some(PathBuf::from(value(&mut it, arg)?));
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option {other}"));
            }
            other => {
                if score.is_some() {
                    return Err(format!("one score only (extra argument {other:?})"));
                }
                score = Some(PathBuf::from(other));
            }
        }
    }
    let score = score.ok_or_else(|| "no score file".to_owned())?;
    Ok(Options {
        score,
        profile,
        settings: BuildSettings {
            tempo_pct: tempo.unwrap_or(TEMPO_DEFAULT),
            transpose: transpose.unwrap_or(None),
        },
        from_ms,
        out,
    })
}

/// An export: the file text and the stderr summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    /// The header line, then [`Export::body`].
    pub csv: String,
    /// The compiled timeline's `to_csv`, byte for byte what the app builds.
    pub body: String,
    /// The summary lines (stderr).
    pub summary: String,
}

/// `+3`, `-5`, `0`, `auto`.
fn shift_text(t: Option<i8>) -> String {
    match t {
        None => "auto".to_owned(),
        Some(v) if v > 0 => format!("+{v}"),
        Some(v) => v.to_string(),
    }
}

/// `m:ss.mmm`.
fn duration_text(us: u64) -> String {
    let ms = us / 1000;
    format!("{}:{:02}.{:03}", ms / 60_000, (ms / 1000) % 60, ms % 1000)
}

/// A name for the header: the file name only (no path).
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Exports `source` (a text score named `score_name`) with `profile`
/// (named `profile_name` in the header): the app's build, then Play from
/// cursor at `from_ms` when given (as the app: a cursor at or before the
/// first note plays from the start).
pub fn export(
    score_name: &str,
    source: &str,
    profile_name: &str,
    profile: &Profile,
    settings: BuildSettings,
    from_ms: Option<u64>,
) -> Result<Export, String> {
    // Notepad's UTF-8 BOM, as the app (song::from_bytes).
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let parsed = text::parse(source);
    if let Some(e) = parsed.errors.first() {
        return Err(format!(
            "{score_name}: line {} col {}: {} {}",
            e.line, e.col_start, e.message, e.fix
        ));
    }
    if parsed.score.notes.is_empty() {
        return Err(format!("{score_name}: no notes"));
    }
    let built = pipeline::build(&parsed.score, settings, profile);
    let from_us = from_ms.map_or(0, |ms| ms.saturating_mul(1000));
    let compiled: Compiled = if from_us == 0 {
        built.compiled
    } else {
        let start = pipeline::play_start_us(&built.fit, from_us);
        if start == 0 {
            let any_after = built.fit.notes.iter().any(|n| {
                n.pitch.is_some()
                    && n.status != pipeline::FitStatus::Dropped
                    && n.start_us >= from_us
            });
            if !any_after {
                return Err(format!(
                    "{score_name}: --from-ms {} is after the last note",
                    from_us / 1000
                ));
            }
            built.compiled
        } else {
            pipeline::from_cursor(&built.fit, start, profile).ok_or_else(|| {
                format!(
                    "{score_name}: --from-ms {} is after the last note",
                    from_us / 1000
                )
            })?
        }
    };
    let body = compiled.timeline.to_csv();
    let header = format!(
        "# ocb-dev export: score={score_name} profile={profile_name} tempo={} transpose={} shift={} from_ms={} version={APP_VERSION}\n",
        settings.tempo_pct,
        shift_text(settings.transpose),
        built.fit.shift,
        from_ms.unwrap_or(0),
    );
    let r = &compiled.report;
    let mut repressed = r.repressed.clone();
    repressed.sort_unstable();
    repressed.dedup();
    let duration = compiled
        .timeline
        .events
        .last()
        .map_or(0, |e| u64::from(e.t_us));
    let songs: Vec<String> = r.songs.iter().map(|s| s.title.clone()).collect();
    let summary = format!(
        "ocb-dev export {score_name}: played={} too_short={} repressed={} dropped={} beyond_limit={} official_songs={}{} duration={}\n",
        r.played,
        r.too_short.len(),
        repressed.len(),
        r.dropped,
        r.beyond_limit.len(),
        r.songs.len(),
        if songs.is_empty() {
            String::new()
        } else {
            format!(" ({})", songs.join(", "))
        },
        duration_text(duration),
    );
    Ok(Export {
        csv: format!("{header}{body}"),
        body,
        summary,
    })
}

/// The bundled profile, parsed.
pub fn bundled_profile() -> Result<Profile, String> {
    profile::parse(BUNDLED_PROFILE).map_err(|e| format!("bundled profile: {e}"))
}

/// Runs the subcommand: Ok(()) when written, Err(message) for exit 2.
pub fn run(args: &[String]) -> Result<(), String> {
    let opts = parse_args(args)?;
    let (profile_name, profile) = match &opts.profile {
        None => (
            format!("bundled:{BUNDLED_PROFILE_FILE}"),
            bundled_profile()?,
        ),
        Some(path) => {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let p = profile::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            (file_name(path), p)
        }
    };
    let source = std::fs::read_to_string(&opts.score)
        .map_err(|e| format!("{}: {e}", opts.score.display()))?;
    let out = export(
        &file_name(&opts.score),
        &source,
        &profile_name,
        &profile,
        opts.settings,
        opts.from_ms,
    )?;
    match &opts.out {
        None => print!("{}", out.csv),
        Some(path) => {
            std::fs::write(path, &out.csv).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    eprint!("{}", out.summary);
    Ok(())
}
