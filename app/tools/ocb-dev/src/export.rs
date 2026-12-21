//! `ocb-dev export <score.txt> [options]` (Story 7.1, FR-05c, AD-15): writes
//! the timeline the app would send for a text score and settings, in the
//! `Timeline::to_csv` format the streamer plays, as the ground truth of a
//! timing test. No port, no hardware. The build is the core's
//! (`ocb_core::pipeline::build`), the one the app runs (D2).
//!
//! The output starts with one `# ocb-dev export: …` comment (score file,
//! profile, settings, app version), then the compiled timeline exactly as
//! the app's `to_csv` writes it. The summary goes to stderr.

use std::io::Write;
use std::path::{Path, PathBuf};

use ocb_core::pipeline::{
    self, BuildSettings, Compiled, SHIFT_MAX, TEMPO_DEFAULT, TEMPO_MAX, TEMPO_MIN,
};
use ocb_core::profile::{self, Profile};
use ocb_core::score::text;
use ocb_core::version::APP_VERSION;

/// The bundled profile (the app's default, `app/profiles/`).
pub const BUNDLED_PROFILE: &str = include_str!("../../../profiles/oot-switch2-1.1.1.toml");
/// Its file name, for the header line.
pub const BUNDLED_PROFILE_FILE: &str = "oot-switch2-1.1.1.toml";

/// The usage text of the subcommand.
pub const USAGE: &str = "usage: ocb-dev export <score.txt> [--profile <path>] [--tempo <pct>]
                      [--transpose <n|auto>] [--from-ms <ms> | --from-us <us>]
                      [-o <out.csv>]
  score.txt    a text score (app/examples/*.txt, a test piece)
  --profile    a mapping profile (default: the bundled oot-switch2-1.1.1.toml)
  --tempo      a whole % from 50 to 150, as the app's slider or BPM field (default 100)
  --transpose  -24 to 24, or auto (default auto)
  --from-ms    Play from cursor at this song time, ms (default: from the start)
  --from-us    the same in µs, the app's cursor unit (its log's from_us)
  -o           the output file (default: stdout)
exit: 0 written, 2 usage, file or score error";

/// The parsed command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub score: PathBuf,
    pub profile: Option<PathBuf>,
    pub settings: BuildSettings,
    /// The Play from cursor song time, µs (`--from-ms` × 1000 or `--from-us`).
    pub from_us: Option<u64>,
    pub out: Option<PathBuf>,
}

/// The options that take a value (the next argument is that value).
const VALUE_FLAGS: [&str; 6] = [
    "--profile",
    "--tempo",
    "--transpose",
    "--from-ms",
    "--from-us",
    "-o",
];

fn value<'a>(it: &mut impl Iterator<Item = &'a String>, flag: &str) -> Result<&'a str, String> {
    match it.next().map(String::as_str) {
        // No value starts with `--`, and `-h` is the help option: a missing
        // value, not a file named so (review #2 R2-10).
        Some(v) if v.starts_with("--") || v == "-h" => {
            Err(format!("{flag} needs a value (got the option {v})"))
        }
        Some(v) => Ok(v),
        None => Err(format!("{flag} needs a value")),
    }
}

/// True when `-h` or `--help` is given as an option, not as an option's
/// value (review #2 R2-10).
pub fn wants_help(args: &[String]) -> bool {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == "-h" || arg == "--help" {
            return true;
        }
        if VALUE_FLAGS.contains(&arg.as_str()) {
            it.next();
        }
    }
    false
}

/// Parses the arguments after `export`.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut score = None;
    let mut profile = None;
    let mut tempo: Option<u16> = None;
    let mut transpose: Option<Option<i8>> = None;
    let mut from_us = None;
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
                if !(TEMPO_MIN..=TEMPO_MAX).contains(&pct) {
                    return Err(format!(
                        "--tempo {pct} is out of range ({TEMPO_MIN} to {TEMPO_MAX})"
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
            "--from-ms" | "--from-us" => {
                if from_us.is_some() {
                    return Err("one cursor only (--from-ms or --from-us, once)".to_owned());
                }
                let v = value(&mut it, arg)?;
                let n = v
                    .parse::<u64>()
                    .map_err(|_| format!("{arg} {v:?} is not a number"))?;
                from_us = Some(if arg == "--from-ms" {
                    n.saturating_mul(1000)
                } else {
                    n
                });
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
        from_us,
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
/// cursor at `from_us` (song µs) when given (as the app: a cursor at or
/// before the first note plays from the start). The header gives the cursor
/// asked for (`cursor_us`) and where the body starts (`start_us`, 0 for the
/// whole song).
pub fn export(
    score_name: &str,
    source: &str,
    profile_name: &str,
    profile: &Profile,
    settings: BuildSettings,
    from_us: Option<u64>,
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
    let cursor_us = from_us.unwrap_or(0);
    let after_last = || {
        format!(
            "{score_name}: the cursor {}.{:03} ms is after the last note",
            cursor_us / 1000,
            cursor_us % 1000
        )
    };
    let start = pipeline::play_start_us(&built.fit, cursor_us);
    if start == 0 && cursor_us > 0 {
        // 0 is also "no note left": the app then plays from the start, the
        // export refuses (AC 3), so a bench run never gets the wrong body.
        let any_after = built.fit.notes.iter().any(|n| {
            n.pitch.is_some() && n.status != pipeline::FitStatus::Dropped && n.start_us >= cursor_us
        });
        if !any_after {
            return Err(after_last());
        }
    }
    let compiled: Compiled = if start == 0 {
        built.compiled
    } else {
        // `play_start_us` returned the cursor, so a played note is left and
        // this is `Some`; the error is only a guard.
        pipeline::from_cursor(&built.fit, start, profile).ok_or_else(after_last)?
    };
    if compiled.report.played == 0 {
        // Review #2 R2-11: every note dropped by the fit (or refused) leaves
        // a timeline with only the END row; refused as "no notes" is.
        return Err(format!(
            "{score_name}: no note to play (dropped={} too_short={} beyond_limit={})",
            compiled.report.dropped,
            compiled.report.too_short.len(),
            compiled.report.beyond_limit.len()
        ));
    }
    let body = compiled.timeline.to_csv();
    let header = format!(
        "# ocb-dev export: score={score_name} profile={profile_name} tempo={} transpose={} shift={} cursor_us={cursor_us} start_us={start} version={APP_VERSION}\n",
        settings.tempo_pct,
        shift_text(settings.transpose),
        built.fit.shift,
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
    let mut summary = format!(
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
    if !r.too_short.is_empty() {
        // The app refuses such a play (`play::first_refusal`, and
        // `slice_too_short` from a cursor): a bench run on it measures a
        // timeline the app never sends.
        summary.push_str(&format!(
            "ocb-dev export {score_name}: warning: {} note(s) too short, the app would refuse this play\n",
            r.too_short.len()
        ));
    }
    Ok(Export {
        csv: format!("{header}{body}"),
        body,
        summary,
    })
}

/// Writes the export to stdout. A closed pipe (`ocb-dev export … | head`)
/// is an error (exit 2), not the panic of `print!` (review #3 L14).
pub fn write_stdout(w: &mut impl Write, csv: &str) -> Result<(), String> {
    w.write_all(csv.as_bytes())
        .and_then(|()| w.flush())
        .map_err(|e| format!("stdout: {e}"))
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
        opts.from_us,
    )?;
    match &opts.out {
        None => write_stdout(&mut std::io::stdout().lock(), &out.csv)?,
        Some(path) => {
            std::fs::write(path, &out.csv).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    eprint!("{}", out.summary);
    Ok(())
}
