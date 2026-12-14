#!/usr/bin/env bash
# Every local gate (decision 4 of IMPLEMENTATION-LOG.md; tiers, row 96):
# the engine's own steps, on the gate machinery every neoteletext
# repository shares (scripts/gate.sh, copied from neoteletext-common;
# DEVELOPMENT.md section 9 there).
#   scripts/check.sh commit  formatting, Clippy and the no-panic lint lists:
#                            the code compiles clean, on what is staged
#   scripts/check.sh push    the tests, the desktop audio profile, the
#                            architecture and rule checks, the
#                            documentation and the fonts: a push of
#                            livedevelopment
#   scripts/check.sh full    the amd64 target builds, the Opus oracle,
#                            release tests, Rosetta, machete, deny, and on
#                            the Linux host (NEOTELETEXT_REMOTE) alongside
#                            the x86_64 Linux tests, every target
#                            (scripts/build-targets.sh), size, coverage and
#                            fuzzing (NEOTELETEXT_FUZZ_SECONDS each): a push
#                            to main. The tools scripts/tools.sh pins are
#                            refused, here and on the host, before it starts
set -euo pipefail
cd "$(dirname "$0")/.."

# The Linux host of the neoteletext full gates (DEVELOPMENT.md section 12).
linux_host="${NEOTELETEXT_REMOTE:-foundintelquiet4060}"
# Every file is the engine, its checks or the documents they trace.
readonly CHECKED_PATHS=(.)

. scripts/gate.sh

. scripts/tools.sh

# The full gate's tools, here and on the Linux host: a missing one fails before
# anything long starts, not an hour in. The host's copy of the repository has a
# tools/ of its own, which the copy to it leaves alone.
check_full_tools() {
    local missing
    missing="$(tools_out_of_date)"
    [[ -z "$missing" ]] || fail "tools missing or at another version here; run scripts/tools.sh to install them:
$missing"
    need_host
    rsync --relative --no-times --checksum scripts/tools.sh rust-toolchain.toml "$(host_path neoteletext-check/)"
    missing="$(on_host '. ~/.cargo/env && cd neoteletext-check && . scripts/tools.sh && tools_out_of_date')"
    [[ -z "$missing" ]] || fail "tools missing or at another version on $linux_host; run scripts/tools.sh in ~/neoteletext-check there to install them:
$missing"
}

# The audio profile with PCM16 out and the encoder in, and the test of REQ-AUD-001
# that needs both.
readonly AUDIO_WITHOUT_PCM16="idl,opus,encode"
readonly PCM16_OUT_TEST="without_pcm16_a_pcm_sound_is_unsupported_and_skipped"

# DEVELOPMENT.md section 6 (REQ-SEC-003): every crate root reads input from
# outside its process, and each carries one no-panic lint list, the same
# in all of them.
readonly NO_PANIC_ROOTS=(crates/neoteletext-core/src/lib.rs crates/neoteletext-formats/src/lib.rs
    crates/neoteletext-slicer/src/lib.rs crates/neoteletext-web/src/lib.rs crates/neoteletext-image/src/lib.rs
    crates/neoteletext-audio/src/lib.rs crates/neoteletext-audio-mix/src/lib.rs crates/neoteletext-opus/src/lib.rs
    crates/neoteletext-audio-devices/src/lib.rs crates/neoteletext-audio-instruments/src/lib.rs
    crates/neoteletext-audio-cli/src/lib.rs crates/neoteletext-audio-cli/src/main.rs
    crates/neoteletext-input/src/lib.rs crates/neoteletext-rules/src/lib.rs
    crates/neoteletext-http3/src/lib.rs crates/neoteletext-local-access/src/lib.rs
    crates/neoteletext-transport/src/lib.rs crates/neoteletext-qrkeyboard/src/lib.rs
    crates/neoteletext-app/src/lib.rs crates/neoteletext-cli/src/lib.rs
    crates/neoteletext-cli/src/main.rs crates/neoteletext-picture/src/lib.rs
    crates/neoteletext-picture-cli/src/main.rs)

check_no_panic_lists() {
    local first="" root list listed
    for root in "${NO_PANIC_ROOTS[@]}"; do
        [[ -f "$root" ]] || { echo "$root is listed in NO_PANIC_ROOTS but does not exist" >&2; return 1; }
        list="$(sed -n '/^#!\[deny(/,/^)\]/p' "$root")"
        [[ -n "$list" ]] || { echo "$root has no #![deny(...)] list" >&2; return 1; }
        if [[ -z "$first" ]]; then
            first="$list"
        elif [[ "$list" != "$first" ]]; then
            echo "$root's #![deny(...)] list differs from ${NO_PANIC_ROOTS[0]}'s" >&2
            return 1
        fi
    done
    # A new crate root must be listed, so that none escapes the check.
    for root in crates/*/src/lib.rs crates/*/src/main.rs crates/*/src/bin/*.rs; do
        [[ -f "$root" ]] || continue
        listed=no
        for named in "${NO_PANIC_ROOTS[@]}"; do
            [[ "$named" == "$root" ]] && listed=yes
        done
        [[ "$listed" == yes ]] || { echo "$root is a crate root missing from NO_PANIC_ROOTS" >&2; return 1; }
    done
    echo "ok: ${#NO_PANIC_ROOTS[@]} crate roots carry the same list"
}


# REQ-7488 item 3 (the browser's DEC-7470 item 3): clippy.toml forbids every
# direct way to resolve a name or open an outgoing socket, and these are the
# files allowed one at their site, each with its number of allowances, as
# reviewed. A new allowance, or one gone, fails the gate until this list is
# changed with it.
readonly NETWORK_ALLOWANCES=(
    # The system connector: the resolver, the TCP connect, the UDP bind
    # and connect (REQ-7488 item 2).
    "crates/neoteletext-transport/src/reach.rs 4"
    # The sandbox probe, which connects to prove it cannot (REQ-SEC-017).
    "crates/neoteletext-app/src/sandbox.rs 1"
    # Test clients and played servers on this computer.
    "crates/neoteletext-transport/src/tests.rs 1"
    "crates/neoteletext-transport/src/quic/tests.rs 6"
    "crates/neoteletext-cli/tests/web.rs 2"
)

check_network_allowances() {
    local found expected
    found="$(git grep -c -E 'clippy::disallowed_(methods|types)' -- '*.rs' | tr ':' ' ' | sort)"
    expected="$(printf '%s\n' "${NETWORK_ALLOWANCES[@]}" | sort)"
    if [[ "$found" != "$expected" ]]; then
        echo "the sites allowed to resolve or connect differ from NETWORK_ALLOWANCES (expected, then found):" >&2
        diff <(echo "$expected") <(echo "$found") >&2 || true
        return 1
    fi
    echo "ok: ${#NETWORK_ALLOWANCES[@]} files hold the reviewed network allowances"
}

# DEC-1726 item 5: the owner expects to change the entry file's name and the
# link scheme, and documents name them literally, so they must say what the
# constants say.
check_document_names() {
    local entry_file link_scheme named
    entry_file="$(sed -n 's/^pub const SETTINGS_FILE: &str = "\(.*\)";$/\1/p' crates/neoteletext-web/src/channel.rs)"
    link_scheme="$(sed -n 's/^pub const LINK_SCHEME: &str = "\(.*\)";$/\1/p' crates/neoteletext-core/src/consts/link.rs)"
    [[ -n "$entry_file" && -n "$link_scheme" ]] || { echo "the constants were not found" >&2; return 1; }
    grep -qF "\`$link_scheme\`" docs/user-guide.md || { echo "docs/user-guide.md does not name $link_scheme" >&2; return 1; }
    grep -qF "$entry_file\`" docs/user-guide.md || { echo "docs/user-guide.md does not name $entry_file" >&2; return 1; }
    # The generated document marks a name as code with a tag, not a backtick.
    grep -qF "<code>$link_scheme" "$common/PROTOCOL.html" || { echo "$common/PROTOCOL.html does not name $link_scheme" >&2; return 1; }
    grep -qF "$entry_file</code>" "$common/PROTOCOL.html" || { echo "$common/PROTOCOL.html does not name $entry_file" >&2; return 1; }
    echo "ok: the documents name $entry_file and $link_scheme"
}

# The language design document was carried into rdm and deleted on
# 3 November 2026 (decisions DEC-601 to DEC-606, REQ-2160); a reference to it
# sends a reader nowhere. The pattern cannot match itself, as a bracket
# stands where the name's last letter would be. The dated record of the
# reorganisation of 24 October 2026 keeps its mentions as history.
# The language and character-set documents carried into rdm and deleted on
# 3 November 2026, so rdm is the one source on languages and character sets.
readonly LANGUAGE_DESIGN_NAME='(^|[^-A-Za-z0-9_])(language[s]|character-sets-and-font[s]|notes-language[s])\.md'
readonly LANGUAGE_DESIGN_HISTORY='docs/spec/design/reorganisation-2026-10-24.md'
# page-rules.md RULE-57 (REQ-6608): every limit of a page's rule table is
# one named constant of crates/neoteletext-rules/src/limits.rs, used by
# name. No other tracked file may state one of those figures as a literal
# beside the constant's name: a line outside that crate that holds a
# limit's name and its value, written with or without separators, fails.
# The one line let be is the engine core's own `MAX_CYCLE_PERIOD`: the core
# has no dependency (REQ-GEN-017), so it cannot use the rule table's
# constant, and crates/neoteletext-cli/src/operations.rs, where both are
# linked, asserts the two equal.
check_rule_limits() {
    local limits=crates/neoteletext-rules/src/limits.rs name value number hits found=0
    while read -r name; do
        value="$(sed -n "s/^pub const $name: [a-z0-9]* = \([0-9_]*\);\$/\1/p" "$limits" | tr -d _)"
        [[ -n "$value" ]] || { echo "$limits does not define $name as a literal" >&2; return 1; }
        # The value's digits, with a comma or an underscore allowed between,
        # standing alone: no digit, letter, underscore or point beside them.
        number="(^|[^0-9A-Za-z_.])$(sed 's/./&[_,]?/g; s/\[_,\]?$//' <<<"$value")([^0-9A-Za-z_]|\$)"
        # Each line that names the limit, as `file:line:text`; the figure is
        # looked for in the text alone.
        hits="$(git grep -n -w -e "$name" -- . ':!crates/neoteletext-rules' | awk -v number="$number" '{
            if ($0 ~ /^crates\/neoteletext-core\/src\/limits.rs:[0-9]*:pub const MAX_CYCLE_PERIOD: /) next
            text = $0
            sub(/^[^:]*:[0-9]*:/, "", text)
            # The number that begins a row of a Markdown table is the
            # row'"'"'s own, no figure of a limit.
            sub(/^\| *[0-9]+ *\|/, "", text)
            if (text ~ number) print
        }' || true)"
        if [[ -n "$hits" ]]; then
            echo "$name is stated as the literal $value outside $limits:" >&2
            echo "$hits" >&2
            found=1
        fi
    done < <(sed -n '/^pub const RULE_57:/,/^];/s/^    ("\([A-Z_0-9]*\)".*/\1/p' "$limits"; echo TICKS_PER_SECOND)
    [[ "$found" == 0 ]] || return 1
    echo "ok: no file outside crates/neoteletext-rules states a limit of RULE-57 as a literal"
}

check_language_design_deleted() {
    local found status=0
    found="$(git grep --cached -nIE "$LANGUAGE_DESIGN_NAME" -- . ":(exclude,literal)$LANGUAGE_DESIGN_HISTORY")" || status=$?
    [[ "$status" -le 1 ]] || { echo "git grep failed looking for the deleted language design" >&2; return 1; }
    [[ -z "$found" ]] || { printf 'these name a deleted language or character-set document; cite the rdm record that holds it (DEC-601 to DEC-606, REQ-81 to REQ-85, REQ-95, REQ-2160, REQ-2180, REQ-2181, DOC-2182, DOC-2183):\n%s\n' "$found" >&2; return 1; }
    echo "ok: nothing names the deleted language and character-set documents"
}

# DEC-8236 (TODO-8237): every audio device is named by its own name, in
# lower case, and no file names a maker or a product outside DEC-8236 item
# 4's places: a citation line, the licence and credit files, and the lines
# below, which carry a citation without a word the check knows. Each is a
# notice of the files translated from music-synthesizer-for-android, which
# names the original's files and class, kept as the Apache-2.0 notice is.
# The check is neoteletext-common's gates/device-names.
readonly DEVICE_NAMES=(
    --file LICENSING.md
    --file CREDITS.md
    --line 'crates/neoteletext-audio-devices/src/synth7/msfa/note.rs:// This file was translated to Rust from dx7note.cc and dx7note.h of'
    --line 'crates/neoteletext-audio-devices/src/synth7/msfa/note.rs:// `Dx7Note` class is not here, since the note that holds the operators is'
    --line "crates/neoteletext-audio-devices/src/synth7/msfa/note.rs:// built on this crate's own sound kernel; what \`Dx7Note::init\` and"
    --line 'crates/neoteletext-audio-devices/src/synth7/msfa/note.rs:// `Dx7Note::compute` work out for a note is here as functions'
    --line 'crates/neoteletext-audio-devices/src/synth7/msfa/tables.rs:// This file was translated to Rust from freqlut.cc and dx7note.cc of'
    --line 'crates/neoteletext-audio-devices/tools/synth7_tables.py:print("// This file was translated to Rust from freqlut.cc and dx7note.cc of")'
)

commit_steps() {
    step "nothing names the deleted language and character-set documents (DEC-602)"
    check_language_design_deleted

    step "every device is named in lower case, and no maker or product outside DEC-8236 item 4's places (TODO-8237)"
    "$common/gates/device-names" "${DEVICE_NAMES[@]}"

    step "the wire vectors are neoteletext-common's table (DEC-1759 lesson 3)"
    cmp "$common/wire-vectors.tsv" crates/neoteletext-web/src/wire_vectors.tsv

    step "every workspace's Cargo.lock is current, so no build resolves anew (DEVELOPMENT.md section 7)"
    local workspace
    for workspace in . fuzz firmware/test-image; do
        (cd "$workspace" && cargo metadata --locked --format-version 1 >/dev/null)
    done

    step "rustfmt (REQ-GEN-006)"
    cargo fmt --all --check

    step "clippy, warnings as errors (REQ-GEN-006)"
    cargo clippy --workspace --all-targets --all-features -- -D warnings

    # The fuzz targets are a workspace of their own, which the clippy above
    # never reads. Built only by the full gate's fuzzing on the Linux host,
    # two targets stopped compiling and went through the commit and push
    # gates unseen (TODO-6855): a fuzz target is code, and compiles clean
    # on every commit like the rest.
    step "clippy of the fuzz workspace with its pinned nightly, warnings as errors: every fuzz target compiles (REQ-TST-040)"
    rustup toolchain list | grep "^$FUZZ_NIGHTLY" >/dev/null ||
        fail "the fuzz nightly $FUZZ_NIGHTLY is not installed, so this gate cannot run; run scripts/tools.sh to install it"
    (cd fuzz && cargo "+$FUZZ_NIGHTLY" clippy --all-targets --quiet -- -D warnings)

    step "the no-panic lint list is the same in every crate root (REQ-SEC-003, DEVELOPMENT.md section 6)"
    check_no_panic_lists

    step "only the reviewed sites may resolve a name or open an outgoing socket (REQ-7488)"
    check_network_allowances

    step "the documents name the entry file and the link scheme the code does (DEC-1726)"
    check_document_names

    step "no file outside neoteletext-rules states a limit of the page rule table as a literal (REQ-6608, RULE-57)"
    check_rule_limits

    step "appendix A of page-rules.md is the synthesizer families' PARAMETERS tables (REQ-6527, RULE-29)"
    NEOTELETEXT_COMMON="$common" cargo xtask check-appendix-a
}

push_steps() {
    step "tests (REQ-TST-001)"
    cargo test --workspace --all-features --quiet

    # Decision E.131: the desktop builds compile PCM16 and IMA ADPCM out of the
    # audio profile and play Opus alone; microcontroller builds keep both, as the
    # workspace run above and scripts/build-targets.sh build them.
    step "the audio profile as the desktops build it: PCM16 and IMA ADPCM compiled out (decision E.131)"
    cargo clippy --quiet -p neoteletext-audio --all-targets --no-default-features --features idl,opus -- -D warnings
    cargo test --quiet -p neoteletext-audio --no-default-features --features idl,opus

    # tests/receiver.rs writes its sounds with the encoder, so the shape above
    # compiles it out, and with it the test REQ-AUD-001 names. The encoder brings
    # IMA ADPCM and leaves PCM16 out, so this shape holds that test.
    step "the audio profile without PCM16, with the encoder the receiver's tests need (REQ-AUD-001, decision E.131)"
    cargo clippy --quiet -p neoteletext-audio --all-targets --no-default-features --features "$AUDIO_WITHOUT_PCM16" -- -D warnings
    cargo test --quiet -p neoteletext-audio --no-default-features --features "$AUDIO_WITHOUT_PCM16" --test receiver
    local listed
    listed="$(cargo test --quiet -p neoteletext-audio --no-default-features --features "$AUDIO_WITHOUT_PCM16" --test receiver -- --list)"
    [[ "$listed" == *"$PCM16_OUT_TEST: test"* ]] || fail "$PCM16_OUT_TEST is compiled out of this shape, so no gate runs it"

    # DEVELOPMENT.md section 9.2: a pass says nothing of a test that is
    # ignored, so the gate says
    # which ones, each with what would make it run.
    step "the tests that have not run: each ignored test and its reason (DEVELOPMENT.md section 9.2)"
    git grep -n -A1 -F '#[ignore' -- 'crates/*.rs' 'xtask/*.rs'

    step "architecture and rule checks (REQ-ARCH-011, REQ-GEN-014, REQ-GEN-017, REQ-SEC-016)"
    cargo xtask check-layers
    cargo xtask check-constants
    cargo xtask check-io
    cargo xtask check-deps

    step "documentation, warnings as errors (REQ-DOC-001)"
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --quiet

    step "the compiled font: the Noto Teletext files match their recorded SHA-256 (REQ-FNT-001, REQ-FNT-012)"
    cargo xtask check-noto
    step "the misc-fixed font: its files match their recorded SHA-256, and the conversion is the original doubled (REQ-2223)"
    cargo xtask check-misc-fixed
    step "the Arabic-script tables are what scripts/arabic-sets.py writes, allocated append-only (REQ-2164, REQ-2166)"
    uv run scripts/arabic-sets.py --check
    uv run scripts/test_arabic_sets.py
    step "the font converter's drawing rules (REQ-2165)"
    uv run third_party/noto/test_convert.py
}

linux_steps() {
    step "x86_64 Linux tests on $linux_host"
    # Compared by content and written with the host's own times: with this
    # machine's times kept, a file edited here before the host's last build
    # looks older than that build, and Cargo reuses it.
    rsync -a --no-times --checksum --delete --exclude target --exclude /tools --exclude .git --exclude tmp --exclude tletxt.com \
        --exclude fuzz/corpus --exclude fuzz/artifacts ./ "$(host_path neoteletext-check/)"
    # The Opus oracle's streams seed the fuzzer, which reaches the decoder's deep paths only
    # from real packets; the corpus itself is the host's and is never sent back.
    opus_seeds="${NEOTELETEXT_CORPUS:-target}/opus-oracle/fuzz-seeds"
    if [ -d "$opus_seeds" ]; then
        on_host 'mkdir -p neoteletext-check/fuzz/corpus/opus_packets'
        rsync -a "$opus_seeds/" "$(host_path neoteletext-check/fuzz/corpus/opus_packets/)"
    fi
    on_host 'cd neoteletext-check && . ~/.cargo/env && cargo test --workspace --all-features --quiet'

    step "every target of REQ-GEN-015 on $linux_host"
    on_host 'cd neoteletext-check && scripts/build-targets.sh'

    step "linked Cortex-M0 test image on $linux_host: size and symbols (REQ-GEN-009, REQ-GEN-019)"
    on_host 'cd neoteletext-check && . ~/.cargo/env && cargo xtask size'

    step "core line coverage on $linux_host, at least 90% (REQ-TST-041)"
    on_host 'cd neoteletext-check && . ~/.cargo/env && . scripts/tools.sh && \
        cargo llvm-cov -p neoteletext-core --summary-only --fail-under-lines 90 > coverage.log 2>&1 \
            || { tail -40 coverage.log; exit 1; }; \
        grep -E "^TOTAL" coverage.log'

    seconds="${NEOTELETEXT_FUZZ_SECONDS:-20}"
    step "fuzzing on $linux_host, $seconds seconds per target, side by side, with overflow checks (REQ-TST-040, DEC-2384)"
    on_host "cd neoteletext-check && . ~/.cargo/env && . scripts/tools.sh && scripts/fuzz-all.sh $seconds $FUZZ_NIGHTLY"
}

full_steps() {
    step "no_std crates on the amd64 bare-metal target (REQ-GEN-002)"
    cargo build --quiet --target x86_64-unknown-none \
        -p neoteletext-core -p neoteletext-formats -p neoteletext-slicer -p neoteletext-web -p neoteletext-image \
        -p neoteletext-audio -p neoteletext-audio-mix -p neoteletext-opus -p neoteletext-input \
        -p neoteletext-audio-devices -p neoteletext-audio-instruments -p neoteletext-rules -p neoteletext-http3

    step "each crate with no optional area and with each area alone (decision E.61)"
    cargo xtask features
    # Its builds' own target directory is tens of gigabytes, which nothing
    # after this step reads.
    rm -rf target/features

    step "linked test image on the amd64 bare-metal target: every build links (decision E.61)"
    cargo xtask size --target x86_64-unknown-none

    # REQ-AUD-023: libopus is downloaded, pinned by checksum and built on first use, then
    # cached in $NEOTELETEXT_CORPUS (or target/); a failed download or build fails the gate.
    step "the Opus decoder against libopus 1.5.2 fixed point, every stream bit for bit (REQ-AUD-023)"
    tests/oracles/run_opus.sh

    # REQ-TST-022: the files of the corpus that can be fetched are, once, and
    # the tests that read only those run. The other corpus tests stay ignored:
    # no machine holds their recordings (TODO-2081).
    step "the corpus tests whose recordings can be fetched, and the CLDR letter check (REQ-TST-012, REQ-TST-022, REQ-L25-010, REQ-82)"
    local corpus="${NEOTELETEXT_CORPUS:-$PWD/target/corpus}"
    NEOTELETEXT_CORPUS="$corpus" cargo xtask corpus
    NEOTELETEXT_CORPUS="$corpus" cargo test --quiet -p neoteletext-formats --test corpus -- \
        --ignored --exact national_option_order_matches_broadcast_languages
    NEOTELETEXT_CORPUS="$corpus" cargo test --quiet -p neoteletext-cli --test level25_corpus -- \
        --ignored --exact polish_letter_from_x26
    # REQ-82, DEC-2411, DEC-2443: every letter Unicode CLDR gives each
    # language is written by the page writer, or its refusal is listed.
    NEOTELETEXT_CORPUS="$corpus" cargo test --quiet -p neoteletext-formats --features std,tti,write-text \
        --test cldr -- --ignored --exact every_cldr_letter_is_written_or_its_refusal_listed

    step "release tests, including the exhaustive error-code tests"
    cargo test --workspace --all-features --release --quiet

    if [ "$(uname -s)" = "Darwin" ]; then
        step "x86_64-apple-darwin build and tests under Rosetta (iTerm2 target)"
        cargo test --workspace --all-features --quiet --target x86_64-apple-darwin
    fi

    # REQ-SEC-014: a dependency nothing uses is supply-chain risk for nothing.
    step "cargo-machete: no unused dependencies (REQ-SEC-014)"
    cargo machete

    step "cargo-deny: licences and advisories (REQ-GEN-017, REQ-SEC-014)"
    cargo deny check

    # The fuzz targets are a workspace of their own (fuzz/Cargo.toml says why),
    # with their own lockfile, which the main workspace's check never reads.
    step "cargo-deny: the fuzz workspace's licences and advisories (REQ-GEN-017, REQ-SEC-014)"
    cargo deny --config deny.toml --manifest-path fuzz/Cargo.toml check
}

if [[ "${1:-}" == full ]]; then check_full_tools; fi
gate_main "$@"
