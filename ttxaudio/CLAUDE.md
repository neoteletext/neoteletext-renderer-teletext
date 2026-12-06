# ttxaudio

Synthesizers, a drum machine and effects rendered to samples in whole
numbers, and the `ttxaudio` command that plays them from MIDI files and
recordings. MIT. Its requirements, decisions and work owed are rdm records
(DEC-7891 made the repository); nothing here keeps a list of them.

## Layout

- `crates/ttxaudio-devices`: the devices. `no_std`, no allocation, no
  dependencies, integer arithmetic only. Each family is a feature; its MIDI
  interface (`midi::Instrument`), its patch and bank packers and checkers,
  and its settings table (`PARAMETERS`, with `parameter`,
  `set_parameter` and `setting_messages`, the messages that set one
  setting while it plays) are public. Other programs pin it at a commit.
  Every setting has a unit and the panel section of the real device it
  sits in (`midi::Unit`, `PatchField::group`), whether it is settable while
  playing and whether it is inert, its priority (`midi::Priority`) and its
  integer law where its document states one (`midi::Law`), and each family's
  `default_value` reads its default from the default patch, its one home.
- `crates/ttxaudio`: the command, standard library only. `smf`, `syx`,
  `wav` and `score` read outside files; `devices` names the devices and
  prepares them; `render` plays them.
- `docs/design/`: each device's design document, cut to the device
  (`SOURCES.tsv` says where each came from); the code cites their clauses
  (`S7-28`, `MIDI-9`, `EFX-3`) and file names. Documents in
  `synthesizer-reference/` (manuals, papers, measurements) are cited by
  their path in that repository.
- `fuzz/`: a fuzz target for every reader, a workspace of its own on the
  nightly pinned in `scripts/tools.sh`.

## Rules

- **Stands alone.** Nothing in the tree names the project the devices came
  from; the commit gate refuses it.
- **Libraries.** Only `cpal`, `midir`, `flacenc`, `claxon`, `rubato` and
  `lexopt` are approved (DEC-7891), and only for the command; the devices
  take none. `libfuzzer-sys` is used in `fuzz/` alone, as the owner
  approved (DEC-7900). Ask before adding any other. Take nothing from GPL code
  (Dexed and DawDreamer among them).
- **Outside input** (MIDI, `.syx`, WAV, patch files, arguments) is
  untrusted: every length is checked against the bytes present and every
  allocation bounded by a named constant, and every crate root that reads
  it denies the panicking lints (`scripts/check.sh` keeps the list
  identical). Every reader has a fuzz target.
- **Inputs are local files and standard input**, never addresses fetched.
- **Settings are `name=value`**, never positional; a setting's name is its
  identity, and a controller number only one way of sending it.
- **Equality with the engine.** `crates/ttxaudio/tests/engine_equality.rs`
  holds each family's render as the engine made it; a change of sound
  changes the reference on purpose, with its reason in the commit.
- **Gates:** `scripts/check.sh commit | push | full`, run by the hooks in
  `.githooks` (`git config core.hooksPath .githooks`); never bypass them.
  `scripts/tools.sh` installs the pinned tools into `tools/`.
- **Builds** run under `nice -n 10` with `CARGO_BUILD_JOBS=8`; delete
  incremental caches when a long session ends.
- Never credit an AI in commits, code or documents.
