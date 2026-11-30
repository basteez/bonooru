#!/usr/bin/env bash
# Self-test of tools/red-proof.sh (E5-A1) on a throwaway crate in a
# temporary git repository: a real red proof, a proof that stays green, a
# compile error, no matching test, a mistyped filter next to a good one, a
# non-assertion panic (unwrap, expect(); refused, then accepted), a
# #[should_panic] test, an "-old" row with --swap, a pattern that matches
# twice or not at all, a bad path, a spec file, the restore (same bytes,
# fresh mtime, the next run is green), a hung test (--timeout), TERM during
# a run, and the lock. The timeout and TERM checks are skipped on Windows
# (Git Bash cannot kill a native process group).
# The script runs under the same bash as this self-test ("$BASH"), so
# `/bin/bash tools/red-proof-selftest.sh` checks macOS bash 3.2.
#
# Usage: tools/red-proof-selftest.sh
# Exit:  0 every check passed, 1 otherwise. Needs cargo, git, perl.
set -u

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
toolchain="$here/../app/rust-toolchain.toml"
rp="$here/red-proof.sh"
work=$(mktemp -d "${TMPDIR:-/tmp}/red-proof-selftest.XXXXXX") || exit 1
trap 'rm -rf "$work"' EXIT
repo="$work/repo"
export CARGO_TARGET_DIR="$work/target"
fails=0

mkdir -p "$repo/src" "$repo/tests"
cd "$repo" || exit 1
git init -q .
git config user.email selftest@example.invalid
git config user.name selftest
git config core.autocrlf false
# The pinned toolchain of app/, whose panic message format the script reads.
[ -f "$toolchain" ] && cp "$toolchain" rust-toolchain.toml

cat >Cargo.toml <<'EOF'
[package]
name = "rpself"
version = "0.1.0"
edition = "2021"
publish = false

[workspace]
EOF
cat >src/lib.rs <<'EOF'
pub fn clamp_add(a: u8, b: u8) -> u8 {
    a.saturating_add(b)
}

pub fn half(x: u32) -> u32 {
    x / 2
}

pub fn lookup(i: usize) -> Option<u32> {
    [10, 20, 30].get(i).copied()
}

pub fn checked_div(a: u32, b: u32) -> u32 {
    if b == 0 {
        panic!("division by zero");
    }
    a / b
}

pub fn nap_ms() -> u64 {
    0
}

pub fn checked_sub(a: u32, b: u32) -> u32 {
    assert!(a >= b, "invariant");
    a - b
}

#[cfg(test)]
mod tests {
    #[test]
    fn adds() {
        assert_eq!(super::clamp_add(2, 3), 5);
    }

    #[test]
    fn saturates() {
        assert_eq!(super::clamp_add(250, 10), 255, "must saturate");
    }

    #[test]
    fn weak_half() {
        let _ = super::half(4);
    }

    #[test]
    fn lookup_second() {
        assert_eq!(super::lookup(1).unwrap(), 20);
    }

    #[test]
    fn lookup_third() {
        let v = super::lookup(2).expect("third entry");
        assert!(v > 0, "positive");
    }

    #[test]
    fn lookup_third_inline() {
        assert_eq!(super::lookup(2).expect("third entry inline"), 30);
    }

    #[test]
    fn subs() {
        assert_eq!(super::checked_sub(5, 3), 2);
    }

    #[test]
    #[should_panic(expected = "division by zero")]
    fn div_by_zero_panics() {
        super::checked_div(1, 0);
    }

    #[test]
    fn naps() {
        std::thread::sleep(std::time::Duration::from_millis(super::nap_ms()));
        assert!(super::nap_ms() < 1_000_000);
    }
}
EOF
# Committed version of the integration test: weak (misses the mutation).
cat >tests/it.rs <<'EOF'
#[test]
fn it_half() {
    assert!(rpself::half(4) <= 4);
}
EOF
printf 'target\n' >.gitignore
git add -A
git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit --no-verify -q -m init ||
    { echo "selftest: cannot commit the fixture" >&2; exit 1; }
# Working-tree version: strong.
cat >tests/it.rs <<'EOF'
#[test]
fn it_half() {
    assert_eq!(rpself::half(4), 2);
}
EOF

cargo build -q --tests 2>/dev/null || { echo "selftest: cannot build the fixture crate" >&2; exit 1; }

# check NAME WANT_EXIT GREP_PATTERN -- red-proof args...
check() {
    local name="$1" want="$2" pattern="$3"
    shift 4
    local out rc
    out=$("$BASH" "$rp" --repo "$repo" --cargo-dir . --log "$work/log" "$@" 2>&1)
    rc=$?
    if [ "$rc" -eq "$want" ] && printf '%s\n' "$out" | grep -q -- "$pattern"; then
        echo "ok   $name"
    else
        echo "FAIL $name (exit $rc, want $want, pattern: $pattern)"
        printf '%s\n' "$out" | sed 's/^/     /'
        fails=$((fails + 1))
    fi
}

lib_before=$(cat src/lib.rs; printf x)
touch -t 200001010000 src/lib.rs
check "red proof" 0 '^\[R1\] RED (expected red) ok - failed: tests::saturates; assertion `left == right` failed: must saturate' -- \
    --id R1 --test saturates --file src/lib.rs --old 'a.saturating_add(b)' --new 'a.wrapping_add(b)'
lib_after=$(cat src/lib.rs; printf x)
if [ "$lib_before" = "$lib_after" ] && [ src/lib.rs -nt Cargo.toml ]; then
    echo "ok   restore: same bytes, fresh mtime"
else
    echo "FAIL restore: content or mtime not restored"
    fails=$((fails + 1))
fi
if cargo test -q --lib saturates >/dev/null 2>&1; then
    echo "ok   restore: next cargo test is green (no stale mutated build)"
else
    echo "FAIL restore: next cargo test is not green"
    fails=$((fails + 1))
fi

check "a test that stays green is flagged" 1 '^\[W1\] GREEN (expected red) NO' -- \
    --id W1 --test weak_half --file src/lib.rs --old 'x / 2' --new 'x / 3'
check "a compile error is not red" 1 '^\[C1\] COMPILE (expected red) NO' -- \
    --id C1 --test adds --file src/lib.rs --old 'a.saturating_add(b)' --new 'a.no_such_method(b)'
check "no matching test is not green" 1 '^\[N1\] ERROR (expected red) NO - baseline is NOTESTS' -- \
    --id N1 --test no_such_test --file src/lib.rs --old 'x / 2' --new 'x / 3'
check "no matching test without baseline" 1 '^\[N2\] NOTESTS (expected red) NO' -- \
    --no-baseline --id N2 --test no_such_test --file src/lib.rs --old 'x / 2' --new 'x / 3'
check "an unwrap panic is not red" 1 '^\[P1\] PANIC (expected red) NO' -- \
    --id P1 --test lookup_second --file src/lib.rs --old '[10, 20, 30]' --new '[10]'
check "an expect() panic is not red" 1 '^\[P3\] PANIC (expected red) NO.*third entry' -- \
    --id P3 --test lookup_third --file src/lib.rs --old '[10, 20, 30]' --new '[10, 20]'
check "an expect() inside an assert is not red" 1 '^\[P4\] PANIC (expected red) NO.*third entry inline' -- \
    --id P4 --test lookup_third_inline --file src/lib.rs --old '[10, 20, 30]' --new '[10, 20]'
check "an assert in the code under test is not red" 1 '^\[P5\] PANIC (expected red) NO.*invariant' -- \
    --id P5 --test subs --file src/lib.rs --old 'a >= b' --new 'a >= b + 10'
check "two spellings of one file share one backup" 0 '^\[A1\] RED (expected red) ok' -- \
    --id A1 --test saturates --file src/lib.rs --old 'a.saturating_add(b)' --new 'a.wrapping_add(b)' \
    --file ./src/lib.rs --old 'x / 2' --new 'x / 3'
check "should_panic test that no longer panics is red" 0 '^\[SP\] RED (expected red) ok - failed: tests::div_by_zero_panics;' -- \
    --id SP --test div_by_zero_panics --file src/lib.rs --old 'panic!("division by zero");' --new 'return 0;'
check "should_panic test with another panic is not red" 1 '^\[SP2\] PANIC (expected red) NO.*attempt to divide by zero' -- \
    --id SP2 --test div_by_zero_panics --file src/lib.rs --old 'if b == 0 {' --new 'if b == 99 {'
check "a mistyped filter next to a good one" 1 '^\[T1\] ERROR (expected red) NO - baseline is NOTESTS.*--test saturatez matched no test' -- \
    --id T1 --test saturates --test saturatez --file src/lib.rs --old 'a.saturating_add(b)' --new 'a.wrapping_add(b)'
check "--accept-panic" 0 '^\[P2\] PANIC (expected red) ok.*panic accepted' -- \
    --id P2 --accept-panic --test lookup_second --file src/lib.rs --old '[10, 20, 30]' --new '[10]'
check "pattern not found" 1 '^\[E1\] ERROR (expected red) NO - --old text not found' -- \
    --id E1 --test adds --file src/lib.rs --old 'x/2' --new 'x/3'
check "pattern found twice" 1 '^\[E2\] ERROR (expected red) NO - --old text occurs more than once' -- \
    --id E2 --test adds --file src/lib.rs --old 'pub fn' --new 'fn'
check "bad path refused" 1 '^\[E3\] ERROR (expected red) NO - ../x.rs: not a file' -- \
    --id E3 --test adds --file ../x.rs --old 'a' --new 'b'
check "new test red (integration target)" 0 '^\[S1\] RED (expected red) ok' -- \
    --id S1 --test-target it --test it_half --exact --file src/lib.rs --old 'x / 2' --new 'x / 3'
check "-old row: the committed test missed it" 0 '^\[S1-old\] GREEN (expected green) ok' -- \
    --id S1-old --expect green --swap HEAD:tests/it.rs --test-target it --test it_half \
    --file src/lib.rs --old 'x / 2' --new 'x / 3'
if grep -q 'assert_eq!(rpself::half(4), 2);' tests/it.rs; then
    echo "ok   restore: swapped file back to the working-tree version"
else
    echo "FAIL restore: swapped file not restored"
    fails=$((fails + 1))
fi

cat >"$work/spec.sh" <<'EOF'
proof --id B1 --test saturates --file src/lib.rs --old 'a.saturating_add(b)' --new 'a.wrapping_add(b)'
proof --id B2 --test adds --test saturates \
    --file src/lib.rs --old 'a.saturating_add(b)' --new 'a.saturating_sub(b)' \
    --file src/lib.rs --old 'x / 2' --new 'x / 3'
EOF
check "spec file, two mutations in one file" 0 '2 of 2 proofs as expected; .rs checksums matched' -- \
    --spec "$work/spec.sh"

git_dir=$(git rev-parse --absolute-git-dir)
mkdir "$git_dir/red-proof.lock"
check "lock refuses a second run" 2 'another red-proof run holds' -- \
    --id L1 --test adds --file src/lib.rs --old 'x / 2' --new 'x / 3'
rmdir "$git_dir/red-proof.lock"
check "usage error" 2 'unknown option: --bogus' -- --id U1 --bogus x --test adds
cat >"$work/bad-spec.sh" <<'EOF'
proof --id G1 --test saturates --file src/lib.rs --old 'a.saturating_add(b)' --new 'a.wrapping_add(b)'
proof --id G2 --tset adds --file src/lib.rs --old 'x / 2' --new 'x / 3'
EOF
check "a bad proof in a spec is an ERROR row, the rest runs" 1 '| G2 | red | ERROR | NO | unknown proof option: --tset' -- \
    --spec "$work/bad-spec.sh"
cat >"$work/typo-spec.sh" <<'EOF'
proof --id Y1 --test saturates --file src/lib.rs --old 'a.saturating_add(b)' --new 'a.wrapping_add(b)'
prof --id Y2 --test adds --file src/lib.rs --old 'x / 2' --new 'x / 3'
proof --id Y3 --test saturates --file src/lib.rs --old 'a.saturating_add(b)' --new 'a.wrapping_add(b)'
EOF
check "a mistyped proof line is not dropped silently" 1 'ran 2 of 2 proof lines\|the spec ran' -- \
    --spec "$work/typo-spec.sh"
printf 'proof --id Z1 --test adds --file src/lib.rs --old "x / 2" --new "x / 3\n' >"$work/broken-spec.sh"
check "a spec with a syntax error is refused" 2 'spec has a syntax error' -- --spec "$work/broken-spec.sh"

case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*)
        echo "skip timeout and TERM checks on Windows"
        ;;
    *)
        start=$(date +%s)
        check "a hung test is TIMEOUT, not red" 1 '^\[H1\] TIMEOUT (expected red) NO' -- \
            --timeout 10 --id H1 --test naps --file src/lib.rs --old $'u64 {\n    0\n}' --new $'u64 {\n    600_000\n}'
        if [ $(($(date +%s) - start)) -lt 60 ] && [ "$lib_before" = "$(cat src/lib.rs; printf x)" ]; then
            echo "ok   timeout: killed in time, file restored"
        else
            echo "FAIL timeout: too slow or file not restored"
            fails=$((fails + 1))
        fi

        "$BASH" "$rp" --repo "$repo" --cargo-dir . --log "$work/log" --id K1 --test naps \
            --file src/lib.rs --old $'u64 {\n    0\n}' --new $'u64 {\n    600_000\n}' >"$work/k1.out" 2>&1 &
        k1=$!
        n=0
        until grep -q '600_000' src/lib.rs 2>/dev/null || [ "$n" -ge 120 ]; do
            sleep 1
            n=$((n + 1))
        done
        sleep 3
        start=$(date +%s)
        kill -TERM "$k1"
        wait "$k1"
        k1_rc=$?
        if [ "$k1_rc" -eq 143 ] && [ $(($(date +%s) - start)) -lt 20 ] &&
            [ "$lib_before" = "$(cat src/lib.rs; printf x)" ] && [ ! -d "$(git rev-parse --absolute-git-dir)/red-proof.lock" ]; then
            echo "ok   TERM during a run: stopped at once, file restored, lock removed"
        else
            echo "FAIL TERM during a run (exit $k1_rc)"
            sed 's/^/     /' "$work/k1.out"
            fails=$((fails + 1))
        fi
        ;;
esac

if [ -n "$(git status --porcelain -- src)" ] || [ -d "$git_dir/red-proof.lock" ]; then
    echo "FAIL tree: src changed or lock left behind"
    git status --short
    fails=$((fails + 1))
else
    echo "ok   tree clean, no lock left"
fi

if [ "$fails" -eq 0 ]; then
    echo "red-proof self-test: all checks passed"
    exit 0
fi
echo "red-proof self-test: $fails check(s) failed"
exit 1
