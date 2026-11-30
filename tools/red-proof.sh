#!/usr/bin/env bash
# Red proofs for the Rust tests of app/ (E4-A3, retro action E5-A1).
#
# A red proof shows that a new or changed test can fail: break the code the
# test guards, run the test, see it fail at an assertion, put the code back.
# This script does it the same way every time, with the lessons of Epic 5:
#   - a mutation is an exact text replacement that must match exactly once
#     (a pattern copied from unformatted source matches nothing and is an
#     error, not a silent no-op);
#   - the named tests must be green before the mutation (baseline), so a red
#     result means something;
#   - only a test failure counts as red. A compile error, no matching test,
#     a crashed test binary, or a panic that is not an assertion (unwrap on
#     None, index out of bounds, overflow, unreachable!, todo!) does not
#     (5.12). A panic can be accepted on purpose with --accept-panic;
#   - every touched file is restored byte for byte with a fresh mtime, so
#     cargo rebuilds it and the next run never reuses the mutated build
#     (5.11); the restore also runs on Ctrl-C or any error;
#   - every .rs file of the repo (tracked or untracked, not ignored) is
#     checksummed before and after the run; a difference means the tree
#     changed during the run (an edit by hand) and the run is not trusted
#     (5.13);
#   - "-old" rows: --swap REV:PATH puts an older version of a file (usually
#     the test file at HEAD) in place during the run, to show that the old
#     test missed the mutation (expect green) or also caught it.
# A red proof that cannot go red (a race, an unobservable order) is not
# forced through this script: declare it with its reason and an alternative
# (E5-A3).
#
# Usage:
#   tools/red-proof.sh [GLOBAL...] PROOF...       one proof
#   tools/red-proof.sh [GLOBAL...] --spec FILE    every `proof PROOF...` line
#                                                 of FILE (bash syntax)
# PROOF options:
#   --id ID              name of the proof in the report (required)
#   --file PATH          file to mutate, relative to the repo root; starts a
#                        new mutation (repeatable: several mutations, also in
#                        the same file, are applied in order)
#   --old TEXT           exact text to replace in the last --file (must
#                        occur exactly once; use $'...' for newlines)
#   --new TEXT           replacement text (may be empty)
#   --swap REV:PATH      put PATH as it is in git revision REV in place
#                        during the run (repeatable; "-old" rows)
#   --test NAME          test name filter passed to libtest (repeatable,
#                        required); at least one test must match
#   --exact              match test names exactly (libtest --exact)
#   -p, --package PKG    cargo package (cargo test -p PKG)
#   --test-target NAME   integration test target (cargo test --test NAME)
#   --lib                only the library unit tests (cargo test --lib)
#   --expect red|green|any
#                        expected result with the mutation (default red);
#                        green is for "-old" rows that show a missed mutation
#   --accept-panic       count a non-assertion panic as red for this proof
# GLOBAL options:
#   --cargo-dir DIR      Cargo workspace, relative to the repo root (default
#                        app)
#   --repo DIR           repository root (default: the git top level of the
#                        current directory)
#   --no-baseline        skip the green run before each mutation
#   --log FILE           full cargo output (default: a new file in $TMPDIR,
#                        printed at the end)
#   -h, --help           this text
#
# Example (a Debug Log row; the spec file holds one `proof ...` line per row):
#   tools/red-proof.sh --id R1 -p ocb-core --test c44_timing_rejects_zero \
#     --file app/core/src/timing.rs --old 'if min_press_ms == 0 {' \
#     --new 'if false {'
#   tools/red-proof.sh --id R1-old --swap HEAD:app/core/tests/timing.rs \
#     --expect any ...same mutation...
#
# The tree may be dirty (red proofs run before the story is committed); the
# script only touches the files named by --file and --swap, and restores
# them. Only one run per repository at a time (a lock in the git directory).
#
# Output: one line per proof, then a Markdown table for the story's Debug
# Log. Results: RED, GREEN, PANIC (failed at a non-assertion panic), COMPILE
# (build error), NOTESTS (no test matched), CRASH (test binary died), ERROR
# (bad spec, baseline not green, ...).
# Exit: 0 every proof gave its expected result; 1 at least one did not;
#       2 usage or setup error; 3 the tree did not come back as it was
#       (restore failed or a .rs file changed during the run).
#
# Needs bash (3.2 is enough), git, perl, cmp, and sha256sum or shasum.
# Self-test: tools/red-proof-selftest.sh.

set -u

usage() {
    sed -n '/^# Usage:/,/^# Self-test:/p' "$0" | sed 's/^# \{0,1\}//'
}

die() {
    echo "red-proof: $*" >&2
    exit 2
}

# ---------------------------------------------------------------- globals --

repo=""
cargo_dir="app"
baseline=1
log_file=""
spec=""
proof_args=()

tmp=""
lock_dir=""
keep_tmp=0
integrity_failed=0
# Files currently replaced; parallel arrays (bash 3.2 has no maps).
r_path=()
r_backup=()
r_written=()

total=0
as_expected=0
report_rows=()

# ---------------------------------------------------------------- restore --

restore_all() {
    local i path backup written
    i=0
    while [ "$i" -lt "${#r_path[@]}" ]; do
        path="${r_path[$i]}"
        backup="${r_backup[$i]}"
        written="${r_written[$i]}"
        if [ -n "$written" ] && [ -f "$written" ] && ! cmp -s "$written" "$repo/$path"; then
            # Someone edited the file during the run: keep their version.
            local saved="$tmp/edited-during-run.$i"
            cp "$repo/$path" "$saved" 2>/dev/null
            keep_tmp=1
            integrity_failed=1
            echo "red-proof: $path was edited during the run; that version is saved as $saved" >&2
        fi
        if cat "$backup" >"$repo/$path" && touch "$repo/$path" && cmp -s "$backup" "$repo/$path"; then
            :
        else
            keep_tmp=1
            integrity_failed=1
            echo "red-proof: could not restore $path; the original is in $backup" >&2
        fi
        i=$((i + 1))
    done
    r_path=()
    r_backup=()
    r_written=()
}

on_exit() {
    local rc=$?
    restore_all
    [ -n "$lock_dir" ] && rmdir "$lock_dir" 2>/dev/null
    if [ -n "$tmp" ]; then
        if [ "$keep_tmp" -eq 1 ]; then
            echo "red-proof: temporary files kept in $tmp" >&2
        else
            rm -rf "$tmp"
        fi
    fi
    if [ "$integrity_failed" -eq 1 ] && [ "$rc" -ne 2 ] && [ "$rc" -lt 128 ]; then
        rc=3
    fi
    exit "$rc"
}

# Remember a file before it is first changed; sets b_idx to its index
# (not printed: a command substitution would lose the array updates).
backup_file() {
    local path="$1" i=0
    while [ "$i" -lt "${#r_path[@]}" ]; do
        if [ "${r_path[$i]}" = "$path" ]; then
            b_idx=$i
            return 0
        fi
        i=$((i + 1))
    done
    cp "$repo/$path" "$tmp/backup.$i" || return 1
    r_path[$i]="$path"
    r_backup[$i]="$tmp/backup.$i"
    r_written[$i]=""
    b_idx=$i
}

# Record what the script wrote, to detect edits made during the run.
note_written() {
    local i="$1"
    cp "$repo/${r_path[$i]}" "$tmp/written.$i" && r_written[$i]="$tmp/written.$i"
}

# -------------------------------------------------------------- checksums --

# Every .rs file of the repo, tracked or untracked (not ignored), that
# exists on disk; one "hash  path" line each, sorted by path.
checksum_tree() {
    (
        cd "$repo" || exit 1
        git ls-files -z -co --exclude-standard -- '*.rs' |
            while IFS= read -r -d '' f; do
                [ -f "$f" ] && printf '%s\0' "$f"
            done |
            xargs -0 sh -c 'if command -v sha256sum >/dev/null 2>&1; then sha256sum "$@"; else shasum -a 256 "$@"; fi' sh |
            LC_ALL=C sort -k 2
    )
}

# ----------------------------------------------------------------- cargo --

# run_tests LABEL: runs the current proof's tests; sets res_status,
# res_failed (failed test names) and res_msg (panic messages).
run_tests() {
    local label="$1" out="$tmp/out"
    local cmd=(cargo test --color never --no-fail-fast)
    [ -n "$p_package" ] && cmd+=(-p "$p_package")
    [ -n "$p_target" ] && cmd+=(--test "$p_target")
    [ "$p_lib" -eq 1 ] && cmd+=(--lib)
    cmd+=(--)
    [ "$p_exact" -eq 1 ] && cmd+=(--exact)
    cmd+=("${p_tests[@]}")

    {
        echo "===== [$p_id] $label: (cd $cargo_dir && ${cmd[*]})"
    } >>"$log_file"
    (cd "$repo/$cargo_dir" && "${cmd[@]}") >"$out" 2>&1
    local rc=$?
    cat "$out" >>"$log_file"
    echo "===== exit $rc" >>"$log_file"

    res_failed=$(sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' "$out" | tr '\n' ' ' | sed 's/ $//')
    # The message is the line after "panicked at ...:" (Rust 1.73+ format).
    res_msg=$(awk '/panicked at /{getline m; print m}' "$out" | LC_ALL=C sort -u)
    local passed failed ran
    passed=$(sed -n 's/^test result: [A-Za-z]*\. \([0-9][0-9]*\) passed; \([0-9][0-9]*\) failed;.*/\1/p' "$out" |
        awk '{s+=$1} END {print s+0}')
    failed=$(sed -n 's/^test result: [A-Za-z]*\. \([0-9][0-9]*\) passed; \([0-9][0-9]*\) failed;.*/\2/p' "$out" |
        awk '{s+=$1} END {print s+0}')
    ran=$((passed + failed))

    if grep -q 'could not compile\|^error\[E[0-9]*\]' "$out"; then
        res_status=COMPILE
    elif grep -q "process didn't exit successfully" "$out" && ! grep -q '^test result: FAILED' "$out"; then
        res_status=CRASH
    elif ! grep -q '^running [0-9][0-9]* tests\{0,1\}$' "$out"; then
        res_status=ERROR
        res_msg=$(grep '^error' "$out" | head -3)
    elif [ "$ran" -eq 0 ]; then
        res_status=NOTESTS
    elif [ "$failed" -eq 0 ] && [ "$rc" -eq 0 ]; then
        res_status=GREEN
    elif [ "$failed" -eq 0 ]; then
        res_status=CRASH
    elif [ -z "$res_msg" ]; then
        # A test that returned Err fails without a panic message.
        res_status=PANIC
    elif printf '%s\n' "$res_msg" | grep -v -q \
        -e 'called `Option::unwrap()` on a `None` value' \
        -e 'called `Result::unwrap()` on an `Err` value' \
        -e 'called `Option::unwrap_err' \
        -e 'called `Result::unwrap_err()` on an `Ok` value' \
        -e 'index out of bounds' \
        -e 'out of range for slice' \
        -e 'byte index .* is not a char boundary' \
        -e '^attempt to .* with overflow' \
        -e '^attempt to divide by zero' \
        -e '^attempt to calculate the remainder with a divisor of zero' \
        -e 'internal error: entered unreachable code' \
        -e '^not yet implemented' \
        -e '^not implemented' \
        -e 'already borrowed' \
        -e 'already mutably borrowed'; then
        # At least one message is not a known non-assertion panic: an
        # assert!/assert_eq!/assert_ne! (with or without a custom message),
        # a panic!, or an expect() message written by the test.
        res_status=RED
    else
        res_status=PANIC
    fi
}

# ---------------------------------------------------------------- proofs --

add_row() {
    # add_row ID EXPECTED RESULT VERDICT DETAIL
    report_rows+=("| $1 | $2 | $3 | $4 | $5 |")
}

run_proof() {
    p_id=""
    p_tests=()
    p_package=""
    p_target=""
    p_lib=0
    p_exact=0
    p_expect=red
    p_accept_panic=0
    local m_file=() m_old=() m_new=() m_has_old=() m_has_new=() swaps=()
    local n=-1

    while [ "$#" -gt 0 ]; do
        case "$1" in
            --id) [ "$#" -ge 2 ] || die "--id needs a value"; p_id="$2"; shift 2 ;;
            --file)
                [ "$#" -ge 2 ] || die "--file needs a value"
                n=$((n + 1)); m_file[$n]="$2"; m_old[$n]=""; m_new[$n]=""
                m_has_old[$n]=0; m_has_new[$n]=0; shift 2 ;;
            --old)
                [ "$#" -ge 2 ] || die "--old needs a value"
                [ "$n" -ge 0 ] || die "--old before any --file"
                m_old[$n]="$2"; m_has_old[$n]=1; shift 2 ;;
            --new)
                [ "$#" -ge 2 ] || die "--new needs a value"
                [ "$n" -ge 0 ] || die "--new before any --file"
                m_new[$n]="$2"; m_has_new[$n]=1; shift 2 ;;
            --swap) [ "$#" -ge 2 ] || die "--swap needs a value"; swaps+=("$2"); shift 2 ;;
            --test) [ "$#" -ge 2 ] || die "--test needs a value"; p_tests+=("$2"); shift 2 ;;
            --exact) p_exact=1; shift ;;
            -p | --package) [ "$#" -ge 2 ] || die "$1 needs a value"; p_package="$2"; shift 2 ;;
            --test-target) [ "$#" -ge 2 ] || die "--test-target needs a value"; p_target="$2"; shift 2 ;;
            --lib) p_lib=1; shift ;;
            --expect) [ "$#" -ge 2 ] || die "--expect needs a value"; p_expect="$2"; shift 2 ;;
            --accept-panic) p_accept_panic=1; shift ;;
            *) die "unknown proof option: $1 (see --help)" ;;
        esac
    done

    total=$((total + 1))
    [ -n "$p_id" ] || p_id="#$total"

    local err=""
    case "$p_expect" in red | green | any) ;; *) err="--expect must be red, green or any" ;; esac
    [ "${#p_tests[@]}" -gt 0 ] || err="no --test given"
    [ "$n" -ge 0 ] || [ "${#swaps[@]}" -gt 0 ] || err="nothing to change (no --file or --swap)"
    [ -n "$p_target" ] && [ "$p_lib" -eq 1 ] && err="--test-target and --lib exclude each other"
    local i=0 path
    while [ -z "$err" ] && [ "$i" -le "$n" ]; do
        path="${m_file[$i]}"
        if [ "${m_has_old[$i]}" -ne 1 ] || [ "${m_has_new[$i]}" -ne 1 ]; then
            err="--file $path needs --old and --new"
        elif [ -z "${m_old[$i]}" ]; then
            err="--old is empty for $path"
        elif [ "${m_old[$i]}" = "${m_new[$i]}" ]; then
            err="--old and --new are equal for $path"
        elif ! check_path "$path"; then
            err="$path: not a file of the repo (paths are relative to the repo root)"
        fi
        i=$((i + 1))
    done
    local s rev spath
    for s in ${swaps[@]+"${swaps[@]}"}; do
        [ -z "$err" ] || break
        rev="${s%%:*}"
        spath="${s#*:}"
        if [ "$rev" = "$s" ] || [ -z "$rev" ] || [ -z "$spath" ]; then
            err="--swap needs REV:PATH, got $s"
        elif ! check_path "$spath"; then
            err="$spath: not a file of the repo"
        elif ! git -C "$repo" cat-file -e "$rev:$spath" 2>/dev/null; then
            err="$rev:$spath does not exist in git"
        else
            i=0
            while [ "$i" -le "$n" ]; do
                [ "${m_file[$i]}" = "$spath" ] && err="$spath is both swapped and mutated"
                i=$((i + 1))
            done
        fi
    done
    if [ -n "$err" ]; then
        report "$p_expect" ERROR "$err"
        return
    fi

    if [ "$baseline" -eq 1 ]; then
        run_tests baseline
        if [ "$res_status" != GREEN ]; then
            report "$p_expect" ERROR "baseline is $res_status, not GREEN, before the mutation${res_failed:+ (failed: $res_failed)}"
            return
        fi
    fi

    # Apply: swaps first, then the mutations in order.
    for s in ${swaps[@]+"${swaps[@]}"}; do
        rev="${s%%:*}"
        spath="${s#*:}"
        backup_file "$spath" || { restore_all; report "$p_expect" ERROR "cannot back up $spath"; return; }
        if ! git -C "$repo" show "$rev:$spath" >"$tmp/swap" || ! cat "$tmp/swap" >"$repo/$spath"; then
            restore_all
            report "$p_expect" ERROR "cannot swap in $rev:$spath"
            return
        fi
        note_written "$b_idx"
    done
    i=0
    local prc
    while [ "$i" -le "$n" ]; do
        path="${m_file[$i]}"
        backup_file "$path" || { restore_all; report "$p_expect" ERROR "cannot back up $path"; return; }
        RP_OLD="${m_old[$i]}" RP_NEW="${m_new[$i]}" perl -e '
            my ($f) = @ARGV;
            local $/;
            open(my $h, "<:raw", $f) or exit 5;
            my $c = <$h>;
            close($h);
            my ($o, $n) = ($ENV{RP_OLD}, $ENV{RP_NEW});
            my $at = index($c, $o);
            exit 3 if $at < 0;
            exit 4 if index($c, $o, $at + 1) >= 0;
            substr($c, $at, length($o)) = $n;
            open($h, ">:raw", $f) or exit 5;
            print $h $c;
            close($h) or exit 5;
        ' "$repo/$path"
        prc=$?
        if [ "$prc" -ne 0 ]; then
            restore_all
            case "$prc" in
                3) err="--old text not found in $path (copy it from the formatted source)" ;;
                4) err="--old text occurs more than once in $path (add context)" ;;
                *) err="cannot mutate $path (perl exit $prc)" ;;
            esac
            report "$p_expect" ERROR "$err"
            return
        fi
        note_written "$b_idx"
        i=$((i + 1))
    done

    run_tests mutated
    restore_all

    local result="$res_status" detail=""
    [ -n "$res_failed" ] && detail="failed: $res_failed"
    if [ -n "$res_msg" ] && [ "$result" != GREEN ]; then
        local first
        first=$(printf '%s\n' "$res_msg" | head -1 | cut -c 1-160)
        detail="${detail:+$detail; }${first}"
    fi
    [ "$result" = PANIC ] && [ "$p_accept_panic" -eq 1 ] && detail="${detail:+$detail; }panic accepted"
    report "$p_expect" "$result" "$detail"
}

check_path() {
    case "$1" in
        /* | ../* | */../* | *..) return 1 ;;
    esac
    [ -f "$repo/$1" ] && [ ! -L "$repo/$1" ]
}

# report EXPECTED RESULT DETAIL (uses p_id, p_accept_panic)
report() {
    local expect="$1" result="$2" detail="$3" verdict=NO
    case "$expect:$result" in
        red:RED | green:GREEN | any:RED | any:GREEN) verdict=ok ;;
        red:PANIC | any:PANIC) [ "$p_accept_panic" -eq 1 ] && verdict=ok ;;
    esac
    [ "$verdict" = ok ] && as_expected=$((as_expected + 1))
    printf '[%s] %s (expected %s) %s%s\n' "$p_id" "$result" "$expect" "$verdict" "${detail:+ - $detail}"
    add_row "$p_id" "$expect" "$result" "$verdict" "$(printf '%s' "$detail" | sed 's/|/\\|/g')"
}

proof() {
    run_proof "$@"
}

# ------------------------------------------------------------------ main --

while [ "$#" -gt 0 ]; do
    case "$1" in
        -h | --help) usage; exit 0 ;;
        --cargo-dir) [ "$#" -ge 2 ] || die "--cargo-dir needs a value"; cargo_dir="$2"; shift 2 ;;
        --repo) [ "$#" -ge 2 ] || die "--repo needs a value"; repo="$2"; shift 2 ;;
        --no-baseline) baseline=0; shift ;;
        --log) [ "$#" -ge 2 ] || die "--log needs a value"; log_file="$2"; shift 2 ;;
        --spec) [ "$#" -ge 2 ] || die "--spec needs a value"; spec="$2"; shift 2 ;;
        *)
            # Proof options; values are taken as they are.
            case "$1" in
                --exact | --lib | --accept-panic) proof_args+=("$1"); shift ;;
                *)
                    [ "$#" -ge 2 ] || die "$1 needs a value (or unknown option; see --help)"
                    proof_args+=("$1" "$2"); shift 2 ;;
            esac
            ;;
    esac
done

[ -n "$spec" ] && [ "${#proof_args[@]}" -gt 0 ] && die "use either --spec or proof options, not both"
[ -n "$spec" ] || [ "${#proof_args[@]}" -gt 0 ] || { usage >&2; exit 2; }
if [ -n "$spec" ]; then
    [ -f "$spec" ] || die "spec file not found: $spec"
    spec="$(cd "$(dirname "$spec")" && pwd)/$(basename "$spec")"
fi

for tool in git perl cmp cargo; do
    command -v "$tool" >/dev/null 2>&1 || die "$tool not found"
done
command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 || die "sha256sum or shasum not found"

if [ -z "$repo" ]; then
    repo=$(git rev-parse --show-toplevel 2>/dev/null) || die "not inside a git repository (or use --repo)"
fi
repo=$(cd "$repo" 2>/dev/null && pwd) || die "repo not found: $repo"
git -C "$repo" rev-parse --git-dir >/dev/null 2>&1 || die "$repo is not a git repository"
[ -d "$repo/$cargo_dir" ] || die "cargo dir not found: $repo/$cargo_dir"

git_dir=$(git -C "$repo" rev-parse --absolute-git-dir) || die "cannot find the git directory"
if ! mkdir "$git_dir/red-proof.lock" 2>/dev/null; then
    die "another red-proof run holds $git_dir/red-proof.lock (remove it if no run is active)"
fi
lock_dir="$git_dir/red-proof.lock"
trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

tmp_root="${TMPDIR:-/tmp}"
tmp_root="${tmp_root%/}"
tmp=$(mktemp -d "${tmp_root}/red-proof.XXXXXX") || die "mktemp failed"
if [ -z "$log_file" ]; then
    log_file=$(mktemp "${tmp_root}/red-proof-log.XXXXXX") || die "mktemp failed"
fi
: >"$log_file" || die "cannot write the log $log_file"

checksum_tree >"$tmp/before.sum" || die "checksum before the run failed"

if [ -n "$spec" ]; then
    # shellcheck source=/dev/null
    . "$spec"
else
    run_proof "${proof_args[@]}"
fi

restore_all
checksum_tree >"$tmp/after.sum" || integrity_failed=1
if ! cmp -s "$tmp/before.sum" "$tmp/after.sum"; then
    integrity_failed=1
    keep_tmp=1
    echo "red-proof: .rs files changed during the run (results not trusted):" >&2
    diff "$tmp/before.sum" "$tmp/after.sum" | sed -n 's/^[<>] [0-9a-f]*  /  /p' | LC_ALL=C sort -u >&2
fi

echo
echo "| Proof | Expected | Result | As expected | Detail |"
echo "|---|---|---|---|---|"
for row in ${report_rows[@]+"${report_rows[@]}"}; do
    echo "$row"
done
echo
echo "red-proof: $as_expected of $total proofs as expected; .rs checksums $([ "$integrity_failed" -eq 0 ] && echo matched || echo DIFFER); log: $log_file"

[ "$integrity_failed" -eq 0 ] || exit 3
[ "$as_expected" -eq "$total" ] || exit 1
exit 0
