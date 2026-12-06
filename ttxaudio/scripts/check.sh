#!/usr/bin/env bash
# The repository's one check script: every gate, in three tiers. The git
# hooks in .githooks run it (git config core.hooksPath .githooks).
#   scripts/check.sh commit   formatting, Clippy, the text checks (pre-commit)
#   scripts/check.sh push     the above, every test, each feature of the
#                             devices alone, the fuzz targets' Clippy (pre-push)
#   scripts/check.sh full     the above, the minimum Rust version, and every
#                             fuzz target for TTXAUDIO_FUZZ_SECONDS (default
#                             60) each (pre-push to main)
# Nothing is skipped: a step that cannot run fails the gate and says why.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/tools.sh

tier="${1:-commit}"
case "$tier" in commit | push | full) ;; *)
    echo "usage: scripts/check.sh commit | push | full" >&2
    exit 2
    ;;
esac

export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-8}"
started=$SECONDS
step() { printf '\n== %s\n' "$*"; }
fail() {
    printf 'check.sh %s FAILED: %s\n' "$tier" "$*" >&2
    exit 1
}

# The crate roots that read outside input deny every lint that would let
# input make them panic; the list is one, kept identical in each.
readonly NO_PANIC_ROOTS="crates/ttxaudio-devices/src/lib.rs crates/ttxaudio/src/lib.rs crates/ttxaudio/src/main.rs"
readonly NO_PANIC_LINTS="indexing_slicing string_slice unwrap_used expect_used panic arithmetic_side_effects unreachable todo unimplemented"

step "the tree is what is checked: nothing unstaged or untracked"
if [[ "$tier" == commit ]]; then
    if ! git diff --quiet || [[ -n "$(git ls-files --others --exclude-standard)" ]]; then
        git status --short >&2
        fail "unstaged or untracked changes: stage them or stash them, so that what passes is what is committed"
    fi
else
    if [[ -n "$(git status --porcelain)" ]]; then
        git status --short >&2
        fail "the tree is not clean: the push gates check the commit pushed"
    fi
fi

step "nothing names the project the devices came from"
if git grep -n -I -i -E 'neo ?teletext|teletext' -- . ':!scripts/check.sh'; then
    fail "these lines name it; the repository stands alone (DEC-7891)"
fi

step "every crate root that reads outside input denies the panicking lints"
for root in $NO_PANIC_ROOTS; do
    for lint in $NO_PANIC_LINTS; do
        grep -q "clippy::$lint\b" "$root" || fail "$root does not deny clippy::$lint"
    done
done

step "formatting"
cargo fmt --all --check || fail "run cargo fmt --all"

step "Clippy on every target and feature, warnings as errors"
cargo clippy --workspace --all-targets --all-features --quiet -- -D warnings || fail "Clippy"

if [[ "$tier" == commit ]]; then
    printf '\ncheck.sh commit passed in %ss\n' $((SECONDS - started))
    exit 0
fi

step "every test, release profile"
cargo test --workspace --all-features --release --quiet || fail "tests"

step "each feature of the devices alone, and none, builds clean"
for feature in "" synth6581 synth7 analog synth106 synthd synth53 synth8 synth80 synth303 synth808 effects tapeecho spring hallreverb bandvocoder interface; do
    cargo clippy -p ttxaudio-devices --no-default-features ${feature:+--features "$feature"} --quiet -- -D warnings ||
        fail "the devices with ${feature:-no feature} alone"
done

step "Clippy of the fuzz targets with the pinned nightly"
rustup toolchain list | grep "^$FUZZ_NIGHTLY" >/dev/null || fail "$FUZZ_NIGHTLY is not installed: run scripts/tools.sh"
(cd fuzz && cargo "+$FUZZ_NIGHTLY" clippy --all-targets --quiet -- -D warnings) || fail "Clippy of fuzz/"

if [[ "$tier" == push ]]; then
    printf '\ncheck.sh push passed in %ss\n' $((SECONDS - started))
    exit 0
fi

step "the minimum Rust version builds everything"
msrv="$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml).0"
rustup toolchain list | grep "^$msrv" >/dev/null || fail "Rust $msrv is not installed: rustup toolchain install --profile minimal $msrv"
cargo "+$msrv" check --workspace --all-features --all-targets --quiet || fail "Rust $msrv"

step "every fuzz target for ${TTXAUDIO_FUZZ_SECONDS:-60} seconds, with debug assertions"
[[ -n "$(tools_out_of_date)" ]] && fail "tools out of date: $(tools_out_of_date | tr '\n' ' ')- run scripts/tools.sh"
(
    cd fuzz
    cargo "+$FUZZ_NIGHTLY" fuzz build -a
    for target in $(cargo "+$FUZZ_NIGHTLY" fuzz list); do
        mkdir -p "corpus/$target" "regressions/$target"
        cargo "+$FUZZ_NIGHTLY" fuzz run -a "$target" "corpus/$target" "regressions/$target" -- \
            -max_total_time="${TTXAUDIO_FUZZ_SECONDS:-60}" -timeout=10 -rss_limit_mb=2048 || exit 1
    done
) || fail "fuzzing"

[[ -z "$(git status --porcelain)" ]] || fail "running the gate changed the tree"
printf '\ncheck.sh full passed in %ss\n' $((SECONDS - started))
