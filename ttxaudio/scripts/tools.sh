#!/usr/bin/env bash
# The repository's pinned development tools, installed into tools/ (ignored
# by git) so that nothing is installed for the whole machine. The check
# script sources this file for the versions and refuses any other.
#   scripts/tools.sh          install whatever is missing or at another version
#   . scripts/tools.sh        define the versions and put tools/bin on PATH
set -euo pipefail

tools_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/tools"

# cargo-fuzz, built from its crate as crates.io published it, checked
# against this SHA-256 before anything of it is built; cargo install
# --locked then uses the crate's own lockfile.
readonly FUZZ_VERSION="0.13.2"
readonly FUZZ_SHA256="5acfd01930e49823e58c30dd8012d3338a620377d7c7d4cc140ca4b2169400e2"
# libFuzzer needs a nightly compiler; this one is pinned by date.
readonly FUZZ_NIGHTLY="nightly-2026-10-01"
# Where crates.io serves a published crate.
readonly CRATE_DOWNLOADS="https://static.crates.io/crates"

export PATH="$tools_root/bin:$PATH"

# Prints each tool that is missing or not at its pinned version.
tools_out_of_date() {
    if [[ ! -x "$tools_root/bin/cargo-fuzz" ]] || ! cargo-fuzz --version 2>/dev/null | grep -qF "$FUZZ_VERSION"; then
        printf 'cargo-fuzz %s\n' "$FUZZ_VERSION"
    fi
    # grep reads to the end: stopping at the match would break the pipe
    # rustup still writes to.
    if ! rustup toolchain list | grep "^$FUZZ_NIGHTLY" >/dev/null; then
        printf '%s\n' "$FUZZ_NIGHTLY"
    fi
}

sha256_of() {
    if command -v sha256sum >/dev/null; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

install_cargo_fuzz() {
    local work found
    mkdir -p "$tools_root"
    # Outside the repository: a crate unpacked inside the workspace would be
    # refused as a package that is not one of its members.
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' RETURN
    curl --proto '=https' --tlsv1.2 --silent --show-error --fail --location \
        --output "$work/cargo-fuzz.crate" "$CRATE_DOWNLOADS/cargo-fuzz/cargo-fuzz-$FUZZ_VERSION.crate"
    found="$(sha256_of "$work/cargo-fuzz.crate")"
    if [[ "$found" != "$FUZZ_SHA256" ]]; then
        printf 'cargo-fuzz %s: the download has SHA-256 %s, not the %s recorded in scripts/tools.sh\n' \
            "$FUZZ_VERSION" "$found" "$FUZZ_SHA256" >&2
        return 1
    fi
    tar -xzf "$work/cargo-fuzz.crate" -C "$work"
    cargo install --quiet --locked --root "$tools_root" --path "$work/cargo-fuzz-$FUZZ_VERSION"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    if [[ -x "$tools_root/bin/cargo-fuzz" ]] && cargo-fuzz --version 2>/dev/null | grep -qF "$FUZZ_VERSION"; then
        printf 'cargo-fuzz %s: installed\n' "$FUZZ_VERSION"
    else
        printf 'cargo-fuzz %s: installing\n' "$FUZZ_VERSION"
        install_cargo_fuzz
    fi
    rustup toolchain install --profile minimal --component clippy "$FUZZ_NIGHTLY"
fi
