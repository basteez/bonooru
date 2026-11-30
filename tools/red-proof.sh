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
#     result means something; every --test filter must match a test;
#   - only an assertion failure counts as red (5.12): a panic located
#     exactly at an assert!/assert_eq!/assert_ne! call (debug_ and prop_
#     forms too) in test code (under tests/, or after #[cfg(test)]), a
#     proptest "Test failed: assertion ...", or a #[should_panic] test that
#     no longer panics. A compile error, no matching test, a crashed or
#     hung test binary, a known std panic (unwrap on None/Err, index out of
#     bounds, overflow, unreachable!, todo!) or any other panic (expect(),
#     also inside an assert, panic! in a helper, a panic or assert in the
#     code under test) is not. Such a panic can be accepted on purpose with
#     --accept-panic;
#   - every touched file is restored byte for byte with a fresh mtime, so
#     cargo rebuilds it and the next run never reuses the mutated build
#     (5.11); the restore also runs on Ctrl-C, TERM, HUP or any error, and
#     a hung test run is killed after --timeout;
#   - every .rs file of the repo (tracked or untracked, not ignored) is
#     checksummed before and after the run; a difference means the tree
#     changed during the run (an edit by hand) and the run is not trusted
#     (5.13);
#   - "-old" rows: --swap REV:PATH puts an older version of a file (usually
#     the test file at HEAD) in place during the run (baseline included),
#     to show that the old test missed the mutation (--expect green) or
#     also caught it (--expect red).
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
#                        (say why in the Debug Log)
# GLOBAL options:
#   --cargo-dir DIR      Cargo workspace root, relative to the repo root
#                        (default app); panic paths are read relative to it
#   --repo DIR           repository root (default: the git top level of the
#                        current directory)
#   --no-baseline        skip the green run before each mutation
#   --timeout SECS       kill a test run after SECS seconds, result TIMEOUT
#                        (default 900; 0 = none); the build before it has
#                        no timeout
#   --log FILE           full cargo output (default: a new file in $TMPDIR,
#                        printed at the end)
#   -h, --help           this text
#
# Example (a Debug Log row; the spec file holds one `proof ...` line per row):
#   tools/red-proof.sh --id R1 -p ocb-core --test c44_timing_rejects_zero \
#     --file app/core/src/timing.rs --old 'if min_press_ms == 0 {' \
#     --new 'if false {'
#   tools/red-proof.sh --id R1-old --swap HEAD:app/core/tests/timing.rs \
#     --expect green ...same mutation...
#
# The tree may be dirty (red proofs run before the story is committed); the
# script only touches the files named by --file and --swap, and restores
# them. cargo runs with --locked. Paths must be regular files inside the
# repo (not under .git, not symlinks). On Windows (Git Bash) a timed-out or
# interrupted test binary may keep running after the restore: the kill
# reaches only the cargo process there. Only one run per repository at a
# time (a lock in the git directory).
#
# Output: one line per proof, then a Markdown table for the story's Debug
# Log. Results: RED, GREEN, PANIC (failed at a non-assertion panic), COMPILE
# (build error), NOTESTS (a filter matched no test), CRASH (test binary
# died), TIMEOUT, ERROR (bad proof options, pattern not found, baseline not
# green, ...). A bad proof in a spec file is an ERROR row; the others run.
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
timeout_s=900
log_file=""
spec=""
proof_args=()

tmp=""
lock_dir=""
child_pid=""
in_exit=0
pending_sig=""
backup_seq=0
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
    # No signal may cut a restore short (it is remembered and acted on
    # after the restore); restore in reverse order.
    if [ "$in_exit" -eq 0 ]; then
        trap 'pending_sig=130' INT
        trap 'pending_sig=143' TERM
        trap 'pending_sig=129' HUP
        trap 'pending_sig=131' QUIT
    fi
    i=$((${#r_path[@]} - 1))
    while [ "$i" -ge 0 ]; do
        path="${r_path[$i]}"
        backup="${r_backup[$i]}"
        written="${r_written[$i]}"
        if [ -n "$written" ] && [ -f "$written" ] && ! cmp -s "$written" "$repo/$path"; then
            # Someone edited the file during the run: save their version
            # before the original goes back; if that fails, leave the file.
            local saved="$tmp/edited-during-run.$i"
            keep_tmp=1
            integrity_failed=1
            if cp "$repo/$path" "$saved"; then
                echo "red-proof: $path was edited during the run; that version is saved as $saved" >&2
            else
                echo "red-proof: $path was edited during the run and could not be saved; left as it is, the original is in $backup" >&2
                i=$((i - 1))
                continue
            fi
        fi
        if cat "$backup" >"$repo/$path" && touch "$repo/$path" && cmp -s "$backup" "$repo/$path"; then
            :
        else
            keep_tmp=1
            integrity_failed=1
            echo "red-proof: could not restore $path; the original is in $backup" >&2
        fi
        i=$((i - 1))
    done
    r_path=()
    r_backup=()
    r_written=()
    if [ "$in_exit" -eq 0 ]; then
        trap 'exit 130' INT
        trap 'exit 143' TERM
        trap 'exit 129' HUP
        trap 'exit 131' QUIT
        [ -z "$pending_sig" ] || exit "$pending_sig"
    fi
}

on_exit() {
    local rc=$?
    in_exit=1
    trap '' INT TERM HUP QUIT
    if [ -n "$child_pid" ]; then
        # The test run is still going (Ctrl-C, TERM): stop it first.
        kill -TERM "$child_pid" 2>/dev/null
        wait "$child_pid" 2>/dev/null
        child_pid=""
    fi
    restore_all
    [ -n "$lock_dir" ] && rmdir "$lock_dir" 2>/dev/null
    if [ -n "$tmp" ]; then
        if [ "$keep_tmp" -eq 1 ]; then
            echo "red-proof: temporary files kept in $tmp" >&2
        else
            rm -rf "$tmp"
        fi
    fi
    # A tree that did not come back wins over every other exit code.
    [ "$integrity_failed" -eq 1 ] && rc=3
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
    backup_seq=$((backup_seq + 1))
    cp "$repo/$path" "$tmp/backup.$backup_seq" || return 1
    r_path[$i]="$path"
    r_backup[$i]="$tmp/backup.$backup_seq"
    r_written[$i]=""
    b_idx=$i
}

# Record what the script wrote, to detect edits made during the run.
note_written() {
    local i="$1"
    cp "$repo/${r_path[$i]}" "$tmp/written.$backup_seq.$i" && r_written[$i]="$tmp/written.$backup_seq.$i"
}

# -------------------------------------------------------------- checksums --

# Every .rs file of the repo, tracked or untracked (not ignored), that
# exists on disk; one "hash  path" line each, sorted by path.
checksum_tree() {
    (
        set -o pipefail
        cd "$repo" || exit 1
        git ls-files -z -co --exclude-standard -- '*.rs' |
            while IFS= read -r -d '' f; do
                if [ -f "$f" ]; then printf '%s\0' "$f"; fi
            done |
            xargs -0 sh -c 'if command -v sha256sum >/dev/null 2>&1; then sha256sum "$@"; else shasum -a 256 "$@"; fi' sh |
            LC_ALL=C sort -k 2
    )
}

# ----------------------------------------------------------------- cargo --

# run_wrapped TIMEOUT OUT CMD...: runs CMD in the cargo dir, output to OUT.
# In the background with `wait`, so a signal reaches the trap at once; the
# perl wrapper puts the run in its own process group, kills the whole group
# on timeout or TERM, and exits 124 on timeout (macOS has no `timeout`).
run_wrapped() {
    local t="$1" out="$2" rc
    shift 2
    (
        cd "$repo/$cargo_dir" || exit 2
        exec perl -e '
            my $t = shift;
            my $pid = fork();
            exit 2 unless defined $pid;
            if ($pid == 0) {
                setpgrp(0, 0);
                $SIG{INT} = $SIG{TERM} = "DEFAULT";
                exec(@ARGV) or exit 127;
            }
            my $stop = sub { kill("KILL", -$pid); kill("KILL", $pid); waitpid($pid, 0); exit($_[0]); };
            $SIG{TERM} = sub { $stop->(143) };
            $SIG{INT} = sub { $stop->(130) };
            $SIG{ALRM} = sub { $stop->(124) };
            alarm($t) if $t > 0;
            waitpid($pid, 0);
            exit($? & 127 ? 128 + ($? & 127) : $? >> 8);
        ' "$t" "$@"
    ) >"$out" 2>&1 &
    child_pid=$!
    wait "$child_pid"
    rc=$?
    child_pid=""
    return "$rc"
}

# run_tests LABEL: runs the current proof's tests; sets res_status,
# res_failed (failed test names) and res_msg (the first relevant message).
# Called before the restore, so panic locations point at the files as run.
run_tests() {
    local label="$1" out="$tmp/out"
    local sel=()
    [ -n "$p_package" ] && sel+=(-p "$p_package")
    [ -n "$p_target" ] && sel+=(--test "$p_target")
    [ "$p_lib" -eq 1 ] && sel+=(--lib)
    local build=(cargo test --locked --color never --no-run ${sel[@]+"${sel[@]}"})
    local cmd=(cargo test --locked --color never --no-fail-fast ${sel[@]+"${sel[@]}"} -- --format pretty)
    [ "$p_exact" -eq 1 ] && cmd+=(--exact)
    cmd+=("${p_tests[@]}")

    # Build first, without the timeout (a cold build can be long); the
    # timeout covers the test run only.
    echo "===== [$p_id] $label build: (cd $cargo_dir && ${build[*]})" >>"$log_file"
    run_wrapped 0 "$out" "${build[@]}"
    local rc=$?
    cat "$out" >>"$log_file"
    echo "===== exit $rc" >>"$log_file"
    res_failed=""
    if [ "$rc" -ne 0 ]; then
        if grep -q -e '^error: could not compile' -e '^error\[E[0-9]*\]' "$out"; then
            res_status=COMPILE
            res_msg=$(grep -m 1 -e '^error\[E[0-9]*\]' -e '^error: could not compile' "$out")
        else
            res_status=ERROR
            res_msg=$(grep -m 1 '^error' "$out")
            [ -n "$res_msg" ] || res_msg="cargo build exit $rc"
        fi
        return
    fi

    echo "===== [$p_id] $label: (cd $cargo_dir && ${cmd[*]})" >>"$log_file"
    run_wrapped "$timeout_s" "$out" "${cmd[@]}"
    rc=$?
    cat "$out" >>"$log_file"
    echo "===== exit $rc" >>"$log_file"

    # Test names as run; " - should panic" is libtest's suffix, not the name.
    sed -n -E 's/^test (.*) \.\.\. (ok|FAILED)$/\1/p' "$out" | sed 's/ - should panic$//' >"$tmp/names"
    res_failed=$(sed -n -E 's/^test (.*) \.\.\. FAILED$/\1/p' "$out" | sed 's/ - should panic$//' | tr '\n' ' ' | sed 's/ $//')
    res_msg=""
    local passed failed ran running results
    passed=$(sed -n 's/^test result: [A-Za-z]*\. \([0-9][0-9]*\) passed; \([0-9][0-9]*\) failed;.*/\1/p' "$out" |
        awk '{s+=$1} END {print s+0}')
    failed=$(sed -n 's/^test result: [A-Za-z]*\. \([0-9][0-9]*\) passed; \([0-9][0-9]*\) failed;.*/\2/p' "$out" |
        awk '{s+=$1} END {print s+0}')
    ran=$((passed + failed))
    running=$(grep -c -E '^running [0-9]+ tests?$' "$out")
    results=$(grep -c '^test result: ' "$out")

    # Every --test filter must match at least one test that ran (an ignored
    # test does not count): a typo next to a good filter must not pass
    # unnoticed.
    local f unmatched=""
    for f in "${p_tests[@]}"; do
        if [ "$p_exact" -eq 1 ]; then
            grep -q -x -F -e "$f" "$tmp/names" || unmatched="$f"
        else
            grep -q -F -e "$f" "$tmp/names" || unmatched="$f"
        fi
        [ -n "$unmatched" ] && break
    done

    if [ "$rc" -eq 124 ]; then
        res_status=TIMEOUT
        res_msg="no result after ${timeout_s} s (--timeout)"
    elif grep -q -e '^error: could not compile' -e '^error\[E[0-9]*\]' "$out"; then
        res_status=COMPILE
        res_msg=$(grep -m 1 -e '^error\[E[0-9]*\]' -e '^error: could not compile' "$out")
    elif [ "$running" -eq 0 ]; then
        res_status=ERROR
        res_msg=$(grep -m 1 '^error' "$out")
    elif [ "$results" -lt "$running" ]; then
        # A test binary started and never printed its result: it died.
        res_status=CRASH
        res_msg=$(grep -m 1 "process didn't exit successfully" "$out")
    elif [ "$ran" -eq 0 ]; then
        res_status=NOTESTS
    elif [ -n "$unmatched" ]; then
        res_status=NOTESTS
        res_msg="--test $unmatched matched no test"
    elif [ "$failed" -eq 0 ] && [ "$rc" -eq 0 ]; then
        res_status=GREEN
    elif [ "$failed" -eq 0 ]; then
        res_status=CRASH
    elif grep -q 'did not panic as expected' "$out"; then
        # A #[should_panic] test whose expected panic the mutation removed.
        res_status=RED
        res_msg="should_panic test did not panic as expected"
    else
        classify_panics "$out"
    fi
}

# classify_panics OUT: RED when at least one panic is an assertion in test
# code: the panic location (file:line:col) points exactly at an
# assert!/assert_eq!/assert_ne! call (debug_ and prop_ forms too; an
# unwrap or expect() inside the assert has its own column), the file is a
# test file (under tests/, or the line comes after #[cfg(test)]), and the
# message is not a known std panic. For a proptest "Test failed: <msg>"
# report, which wraps any panic of the body, <msg> must be an assertion
# message ("assertion ..."). Everything else is PANIC: an unwrap or
# expect() in the test, a panic! in a helper, a panic or assert in the code
# under test. Message format of Rust 1.73+: the line after
# "thread '...' panicked at <file>:<line>:<col>:".
classify_panics() {
    local out="$1" loc msg file rest ln col src text inner
    res_status=PANIC
    awk '/panicked at /{ loc = $0; sub(/.*panicked at /, "", loc); sub(/:$/, "", loc); m = ""; getline m; print loc "\t" m }' "$out" >"$tmp/panics"
    if [ ! -s "$tmp/panics" ]; then
        res_msg="failed without a panic (a test returning Err?)"
        return
    fi
    while IFS="$(printf '\t')" read -r loc msg; do
        [ -n "$res_msg" ] || res_msg="$msg (at $loc)"
        inner="${msg#Test failed: }"
        known_std_panic "$inner" && continue
        if [ "$inner" != "$msg" ]; then
            case "$inner" in
                assertion*)
                    res_status=RED
                    res_msg="$msg (at $loc)"
                    return
                    ;;
            esac
            continue
        fi
        file=$(printf '%s' "${loc%:*:*}" | tr '\\' '/')
        rest="${loc##*:}"
        col="$rest"
        rest="${loc%:*}"
        ln="${rest##*:}"
        case "$ln$col" in '' | *[!0-9]*) continue ;; esac
        src=""
        case "$file" in
            /* | [A-Za-z]:/*) src="$file" ;;
            *)
                if [ -f "$repo/$cargo_dir/$file" ]; then
                    src="$repo/$cargo_dir/$file"
                elif [ -f "$repo/$file" ]; then
                    src="$repo/$file"
                fi
                ;;
        esac
        [ -n "$src" ] && [ -f "$src" ] || continue
        # Test code: a tests/ directory, or after the first #[cfg(test)].
        case "/$file" in
            */tests/*) ;;
            *)
                local cfg
                cfg=$(grep -n -m 1 '#\[cfg(test)\]' "$src" | cut -d: -f1)
                [ -n "$cfg" ] && [ "$cfg" -lt "$ln" ] || continue
                ;;
        esac
        text=$(sed -n "${ln}p" "$src")
        [ "$col" -ge 1 ] || continue
        text="${text:$((col - 1))}"
        if printf '%s\n' "$text" | grep -q -E '^(debug_)?(prop_)?assert(_eq|_ne)?!'; then
            res_status=RED
            res_msg="$msg (at $loc)"
            return
        fi
    done <"$tmp/panics"
}

# known_std_panic MSG: true for std's own panic messages, never assertions.
known_std_panic() {
    printf '%s\n' "$1" | grep -q \
        -e 'called `Option::unwrap()` on a `None` value' \
        -e 'called `Option::unwrap_err' \
        -e 'called `Result::unwrap()` on an `Err` value' \
        -e 'called `Result::unwrap_err()` on an `Ok` value' \
        -e 'index out of bounds' \
        -e 'out of range for slice' \
        -e 'slice index starts at' \
        -e 'range start index' \
        -e 'range end index' \
        -e 'byte index .* is not a char boundary' \
        -e 'removal index (is' \
        -e 'insertion index (is' \
        -e 'swap_remove index (is' \
        -e 'capacity overflow' \
        -e 'overflow when .* durations' \
        -e '^attempt to .* with overflow' \
        -e '^attempt to divide by zero' \
        -e '^attempt to calculate the remainder with a divisor of zero' \
        -e 'internal error: entered unreachable code' \
        -e '^not yet implemented' \
        -e '^not implemented' \
        -e 'already borrowed' \
        -e 'already mutably borrowed'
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
    local n=-1 err=""

    while [ "$#" -gt 0 ] && [ -z "$err" ]; do
        case "$1" in
            --id | --file | --old | --new | --swap | --test | -p | --package | --test-target | --expect)
                if [ "$#" -lt 2 ]; then
                    err="$1 needs a value"
                    break
                fi
                case "$1" in
                    --id) p_id="$2" ;;
                    --file)
                        n=$((n + 1)); m_file[n]="$2"; m_old[n]=""; m_new[n]=""
                        m_has_old[n]=0; m_has_new[n]=0 ;;
                    --old | --new)
                        if [ "$n" -lt 0 ]; then
                            err="$1 before any --file"
                        elif [ "$1" = --old ]; then
                            m_old[n]="$2"; m_has_old[n]=1
                        else
                            m_new[n]="$2"; m_has_new[n]=1
                        fi ;;
                    --swap) swaps+=("$2") ;;
                    --test) p_tests+=("$2") ;;
                    -p | --package) p_package="$2" ;;
                    --test-target) p_target="$2" ;;
                    --expect) p_expect="$2" ;;
                esac
                shift 2 ;;
            --exact) p_exact=1; shift ;;
            --lib) p_lib=1; shift ;;
            --accept-panic) p_accept_panic=1; shift ;;
            *) err="unknown proof option: $1 (see --help)" ;;
        esac
    done

    total=$((total + 1))
    [ -n "$p_id" ] || p_id="#$total"
    if [ "$integrity_failed" -eq 1 ]; then
        report "$p_expect" ERROR "skipped: an earlier restore failed"
        return
    fi

    [ -n "$err" ] || case "$p_expect" in red | green | any) ;; *) err="--expect must be red, green or any" ;; esac
    [ -n "$err" ] || [ "${#p_tests[@]}" -gt 0 ] || err="no --test given"
    [ -n "$err" ] || [ "$n" -ge 0 ] || [ "${#swaps[@]}" -gt 0 ] || err="nothing to change (no --file or --swap)"
    [ -z "$err" ] && [ -n "$p_target" ] && [ "$p_lib" -eq 1 ] && err="--test-target and --lib exclude each other"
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
        else
            m_file[i]="$canon"
        fi
        i=$((i + 1))
    done
    local s rev spath c_swaps=()
    for s in ${swaps[@]+"${swaps[@]}"}; do
        [ -z "$err" ] || break
        rev="${s%%:*}"
        spath="${s#*:}"
        if [ "$rev" = "$s" ] || [ -z "$rev" ] || [ -z "$spath" ]; then
            err="--swap needs REV:PATH, got $s"
        elif ! check_path "$spath"; then
            err="$spath: not a file of the repo"
        elif ! git -C "$repo" cat-file -e "$rev:$canon" 2>/dev/null; then
            err="$rev:$canon does not exist in git"
        else
            c_swaps+=("$rev:$canon")
            i=0
            while [ "$i" -le "$n" ]; do
                [ "${m_file[$i]}" = "$canon" ] && err="$canon is both swapped and mutated"
                i=$((i + 1))
            done
        fi
    done
    if [ -n "$err" ]; then
        report "$p_expect" ERROR "$err"
        return
    fi

    # Swaps first ("-old" rows), so the baseline runs the swapped test
    # against the unmutated code; then the mutations in order.
    for s in ${c_swaps[@]+"${c_swaps[@]}"}; do
        rev="${s%%:*}"
        spath="${s#*:}"
        backup_file "$spath" || { restore_all; report "$p_expect" ERROR "cannot back up $spath"; return; }
        if ! git -C "$repo" cat-file --filters "$rev:$spath" >"$tmp/swap" || ! cat "$tmp/swap" >"$repo/$spath"; then
            restore_all
            report "$p_expect" ERROR "cannot swap in $rev:$spath"
            return
        fi
        note_written "$b_idx"
    done

    if [ "$baseline" -eq 1 ]; then
        run_tests baseline
        if [ "$res_status" != GREEN ]; then
            restore_all
            report "$p_expect" ERROR "baseline is $res_status, not GREEN, before the mutation${res_failed:+ (failed: $res_failed)}${res_msg:+ - $res_msg}"
            return
        fi
    fi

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
                3) err="--old text not found in $path (copy it from the formatted source; line endings must match)" ;;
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
        detail="${detail:+$detail; }$(printf '%s\n' "$res_msg" | head -1 | cut -c 1-200)"
    fi
    [ "$result" = PANIC ] && [ "$p_accept_panic" -eq 1 ] && detail="${detail:+$detail; }panic accepted"
    report "$p_expect" "$result" "$detail"
}

# A regular file (not a symlink) inside the repo, outside .git; sets canon
# to its canonical repo-relative path, so two spellings of one file (./a,
# a/./b, a symlinked directory) share one backup.
check_path() {
    local dir
    canon=""
    case "$1" in
        /* | ../* | */../* | *..) return 1 ;;
    esac
    [ -f "$repo/$1" ] && [ ! -L "$repo/$1" ] || return 1
    dir=$(cd "$repo/$(dirname "$1")" 2>/dev/null && pwd -P) || return 1
    case "$dir/" in
        "$repo"/) canon="$(basename "$1")" ;;
        "$repo"/*) canon="${dir#"$repo"/}/$(basename "$1")" ;;
        *) return 1 ;;
    esac
    case "/$canon" in */.git/*) canon=""; return 1 ;; esac
    return 0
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
    add_row "$(printf '%s' "$p_id" | sed 's/|/\\|/g')" "$expect" "$result" "$verdict" "$(printf '%s' "$detail" | sed 's/|/\\|/g')"
}

# The spec's command; always succeeds, so a failing top-level command in a
# spec (a typo like `prof`) is the only thing that trips the ERR trap.
proof() {
    run_proof "$@"
    return 0
}

# ------------------------------------------------------------------ main --

while [ "$#" -gt 0 ]; do
    case "$1" in
        -h | --help) usage; exit 0 ;;
        --cargo-dir) [ "$#" -ge 2 ] || die "--cargo-dir needs a value"; cargo_dir="$2"; shift 2 ;;
        --repo) [ "$#" -ge 2 ] || die "--repo needs a value"; repo="$2"; shift 2 ;;
        --no-baseline) baseline=0; shift ;;
        --timeout)
            [ "$#" -ge 2 ] || die "--timeout needs a value"
            case "$2" in '' | *[!0-9]*) die "--timeout takes whole seconds" ;; esac
            timeout_s="$2"; shift 2 ;;
        --log) [ "$#" -ge 2 ] || die "--log needs a value"; log_file="$2"; shift 2 ;;
        --spec) [ "$#" -ge 2 ] || die "--spec needs a value"; spec="$2"; shift 2 ;;
        --exact | --lib | --accept-panic) proof_args+=("$1"); shift ;;
        --id | --file | --old | --new | --swap | --test | -p | --package | --test-target | --expect)
            [ "$#" -ge 2 ] || die "$1 needs a value"
            proof_args+=("$1" "$2"); shift 2 ;;
        *) die "unknown option: $1 (see --help)" ;;
    esac
done

[ -n "$spec" ] && [ "${#proof_args[@]}" -gt 0 ] && die "use either --spec or proof options, not both"
[ -n "$spec" ] || [ "${#proof_args[@]}" -gt 0 ] || { usage >&2; exit 2; }
if [ -n "$spec" ]; then
    [ -f "$spec" ] || die "spec file not found: $spec"
    spec="$(cd "$(dirname "$spec")" && pwd)/$(basename "$spec")"
    # A broken spec must not silently drop proofs: no CR, valid syntax, and
    # every `proof` line must produce a row (checked after the run).
    if grep -q "$(printf '\r')" "$spec"; then
        die "spec has CR line endings: $spec"
    fi
    "$BASH" -n "$spec" || die "spec has a syntax error: $spec"
    spec_proofs=$(grep -c -E '^[[:space:]]*proof([[:space:]]|$)' "$spec")
fi

for tool in git perl cmp cargo; do
    command -v "$tool" >/dev/null 2>&1 || die "$tool not found"
done
command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 || die "sha256sum or shasum not found"

if [ -z "$repo" ]; then
    repo=$(git rev-parse --show-toplevel 2>/dev/null) || die "not inside a git repository (or use --repo)"
fi
repo=$(cd "$repo" 2>/dev/null && pwd -P) || die "repo not found: $repo"
git -C "$repo" rev-parse --git-dir >/dev/null 2>&1 || die "$repo is not a git repository"
cargo_real=$(cd "$repo/$cargo_dir" 2>/dev/null && pwd -P) || die "cargo dir not found: $repo/$cargo_dir"
case "$cargo_real/" in "$repo"/*) ;; *) die "cargo dir is outside the repo: $cargo_dir" ;; esac

git_dir=$(git -C "$repo" rev-parse --absolute-git-dir) || die "cannot find the git directory"
# No signal between taking the lock and arming the trap that removes it.
trap '' INT TERM HUP QUIT
if ! mkdir "$git_dir/red-proof.lock" 2>/dev/null; then
    die "another red-proof run holds $git_dir/red-proof.lock (remove it if no run is active)"
fi
lock_dir="$git_dir/red-proof.lock"
trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP
trap 'exit 131' QUIT

tmp_root="${TMPDIR:-/tmp}"
tmp_root="${tmp_root%/}"
tmp=$(mktemp -d "${tmp_root}/red-proof.XXXXXX") || die "mktemp failed"
if [ -z "$log_file" ]; then
    log_file=$(mktemp "${tmp_root}/red-proof-log.XXXXXX") || die "mktemp failed"
fi
: >"$log_file" || die "cannot write the log $log_file"

checksum_tree >"$tmp/before.sum" || die "checksum before the run failed"
[ -s "$tmp/before.sum" ] || die "no .rs file found to checksum in $repo"
# The spec is sourced into this shell: it must not move what on_exit uses.
readonly repo cargo_dir tmp lock_dir log_file baseline timeout_s

if [ -n "$spec" ]; then
    spec_err=0
    trap 'spec_err=1' ERR
    # shellcheck source=/dev/null
    . "$spec"
    [ "$?" -eq 0 ] || spec_err=1
    trap - ERR
    if [ "$spec_err" -ne 0 ] || [ "$total" -ne "$spec_proofs" ]; then
        echo "red-proof: the spec ran $total of its $spec_proofs proof lines and a command in it failed or was not found: a typo or a broken line?" >&2
        add_row "spec" "-" ERROR NO "ran $total of $spec_proofs proof lines"
        total=$((total + 1))
    fi
else
    run_proof "${proof_args[@]}"
fi

restore_all
if ! checksum_tree >"$tmp/after.sum"; then
    integrity_failed=1
    echo "red-proof: checksum after the run failed" >&2
fi
if ! cmp -s "$tmp/before.sum" "$tmp/after.sum"; then
    integrity_failed=1
    keep_tmp=1
    echo "red-proof: .rs files changed during the run (results not trusted):" >&2
    diff "$tmp/before.sum" "$tmp/after.sum" | sed -n 's/^[<>] [0-9a-f]* [ *]/  /p' | LC_ALL=C sort -u >&2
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
