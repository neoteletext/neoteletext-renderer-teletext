# ttxaudio

Software synthesizers, a drum machine and effects, played from the
command line: a MIDI file in, a WAV file out.

Every device is computed in whole numbers, sample by sample, at 48,000
samples a second, so the same input makes the same file, bit for bit, on
every computer.

| Device | What it is |
|---|---|
| `synth6581`, `synth8580` | 8-bit home computer sound chip, both revisions |
| `synth7` | six-operator FM synthesizer; reads DX7 `.syx` voices and banks |
| `synth106`, `synth60` | six-voice analogue polysynth with chorus |
| `synthd` | three-oscillator analogue monosynth |
| `synth53`, `synth52`, `synth51` | five-voice analogue polysynth with poly-mod |
| `synth8` | eight-voice analogue polysynth, split or layered |
| `synth80` | eight-voice two-channel analogue polysynth with presets |
| `synth303` | bass line synthesizer with accent and slide |
| `synth808` | analogue drum machine |
| `tapeecho`, `hallreverb`, `bandvocoder` | effects |

```sh
cargo build --release
target/release/ttxaudio list
target/release/ttxaudio describe synth303
target/release/ttxaudio render synth303 bassline.mid --set cutoff=40 -o bass.wav
target/release/ttxaudio render synth7 song.mid --patch bank.syx --program 3 -o song.wav
target/release/ttxaudio effect tapeecho vocal.wav --set time=375 -o echo.wav
target/release/ttxaudio help render
```

`describe` lists every setting under the section of the real
instrument's panel it sits on, with its range, its unit and its default;
`describe DEVICE --json` gives the same as data. Most settings are a
knob's position, 0 to 127, which the device's own curve turns into hertz
or seconds; the curves are in each device's design document in
`docs/design/`.

The devices are the `no_std` library `crates/ttxaudio-devices`: no
allocation, no floating point, no dependencies. The command is
`crates/ttxaudio`, which uses the standard library alone.

Licence: MIT (`LICENSE`); the synth7's envelope and operator tables are
translated from Apache-2.0 code (`CREDITS.md`).
