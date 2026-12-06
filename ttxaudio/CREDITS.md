# Credits

The devices here are written from the instruments' manuals, service notes
and datasheets, each cited by clause beside the code that follows it. The
works below are credited because something of them is in ttxaudio:
translated, or read as a check. Each entry says what it contributes, its
licence and how it is used.

## Translated

**music-synthesizer-for-android**: Google Inc.; Raph Levien,
<https://github.com/google/music-synthesizer-for-android>, commit `f67d41d`
- *What it solved:* how a Yamaha DX7 turns a patch's settings into sound
  over time: the operator envelopes with their rates and attack law, the
  pitch envelope, the LFO, keyboard and velocity scaling, output levels and
  operator frequencies, all measured from the instrument. They are
  translated to Rust as `crates/ttxaudio-devices/src/synth7/msfa/`
  (DEC-6420). The sound kernel, the rack and the patch reader beside them
  are ttxaudio's own.
- *Licence:* Apache-2.0. Its notice heads each translated file, which says
  what was changed, and its text is
  `crates/ttxaudio-devices/LICENSE-APACHE-2.0`; both must ship with every
  binary that contains the crate, the `ttxaudio` command included.

## Read, none of their code used

**mos6581 0.3.0**: Enzo Lombardi, <https://github.com/aovestdipaperino/mos6581>
- *What it gave:* its record of which public document supports which fact
  about the SID chip, read as a reading list for the SID emulator in
  `crates/ttxaudio-devices/src/synth6581/`, which is written from those
  documents and keeps the same practice of naming a source at every
  constant (DEC-6418).
- *Licence:* MIT or Apache-2.0. None of its code or constants is used.

**dx7 0.0.4**: Tyler Neely, <https://github.com/spacejam/dx7>, a port of the
FM engine of **Plaits**: Emilie Gillet, <https://github.com/pichenettes/eurorack>
- *What it gave:* a second reading of the DX7's packed patch layout and of
  the routing of its 32 algorithms, against which ttxaudio's own were
  checked (DEC-6410).
- *Licence:* MIT. None of its code is used.

## Used to build and test only

**libfuzzer-sys 0.4.10**: the rust-fuzz project,
<https://github.com/rust-fuzz/libfuzzer>, with LLVM's libFuzzer
- *What it provides:* the fuzzing of every reader, in `fuzz/`, a workspace
  of its own that nothing shipped links.
- *Licence:* "(MIT OR Apache-2.0) AND NCSA": the bindings MIT or
  Apache-2.0, the libFuzzer sources they build the University of
  Illinois/NCSA Open Source Licence (DEC-7900, approved by the owner for
  the fuzz folder alone).
