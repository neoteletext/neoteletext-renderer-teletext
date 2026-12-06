ttxaudio's design document for the effect path its effects share, as designed on 4 December 2026.

Carried from the device design document of 4 December 2026 (source commit ad429e1), cut to the device.

# The effect path: how a sound reaches an echo, a reverb or a vocoder, and comes back

**Status.** A design proposal, 4 December 2026, recorded in rdm as DEC-7769, which waits for the owner's ruling. It is TODO-7019 step 5 and DEC-7018 item 5 step 3. It replaces the earlier proposal DEC-7022, keeping that proposal's mixer taps and changing how they are bounded (REQ-7743). The three effects that run on this path are designed in `synthesizer-reference/echo/design.md` (DEC-7770), `reverb/design.md` (DEC-7771) and `vocoder/design.md` (DEC-7772). The writers' briefs are in `synthesizer-reference/provenance/briefs/` (`effect-path.md`, `echo.md`, `reverb.md`, `vocoder.md`).

**What was read.** rdm: DEC-7017, DEC-7018, DEC-7022, DEC-7030, REQ-6936, TODO-6949, DEC-6924 item 10, DEC-6410 item 2, DEC-7605, REQ-6535 version 9, REQ-7743, REQ-7747, TODO-7019. The engine at `livedevelopment` `6c561c03` and its branch `effect-path` at `e7397149` (`crates/ttxaudio-devices/src/analog/`). `midi-architecture.md` (MIDI-9, MIDI-78 to MIDI-83).

---

## 1. Terms

| Term | Meaning here |
|---|---|
| Audio channel | One of four channels, 0 to 3; each is one voice of the mixer. |
| Source | Whatever plays on an audio channel. |
| Effect | It makes its samples from the samples of other audio channels. Three are designed: `tapeecho`, `hallreverb` and `bandvocoder`. |
| Tap | What one voice gave the mix over the last pulled block, after its gain and ducking. |
| Send, input level | How much of one audio channel an effect hears, 0 to 127. |
| Return | The effect's own output, mixed as the voice of its own audio channel. |
| Insert, take | An effect that replaces the direct sound of the channels it names in its take mask, as an insert effect replaces what it processes. |

---

## 2. The model

```
 channel 0: a stream (speech) ────────────┬──────────────────── direct path ──┐
 channel 1: a local synth7                ├──┬───────────────── direct path ──┤
                                          │  │                                 │
                          taps, one block late                                 │
                                          ▼  ▼                                 │
 channel 2: tapeecho     inputs: 0 at 40, 1 at 90 ──► echo ──── return ────────┤
                                                       │                       │
                                          taps ────────┘                       │
                                             ▼                                 ▼
 channel 3: hallreverb   inputs: 1 at 60, 2 at 100 ──► reverb ── return ──► sum ──► master, limiter, device
```

1. **An effect is a voice.** An effect occupies one of the four audio channels, and is started, stopped, faded and ducked as any voice is. Nothing new is needed for its return: its output is the voice of its channel, mixed at the channel's gain, with the channel's fades and ducking, then the master volume, the mute, the limiter (REQ-6933 where built) and the device.
2. **An effect hears the channels numbered below its own.** Each sample of the effect's block is computed from the taps of the channels below it, each scaled by its input level, one pulled block late (at most 128 samples, 2.67 milliseconds). A chain is made by numbering: an echo on channel 2 feeding a reverb on channel 3 is "echo into reverb". The rule's reason is the format's, not a limit on authors: a loop between effects would sound one pulled block late at every pass, so its timing would be the host's block length, which differs between hosts. Ordering by channel number defines it exactly with no loss of what can be built on four channels.
3. **Send and insert are one mechanism.** With an empty take mask, the effect is a send: the sources are heard direct, and the effect's return is added. With channel `n` in the take mask, channel `n`'s direct path is left out of the sum by as much as the effect's gain stands at, so the effect's own gain ramp crossfades the dry source out and the processed sound in as it starts, and back as it stops. The source still plays and is still in the taps. A vocoder normally takes both its modulator and its carrier; an echo used as an insert takes its source and sets its own mix (section 3).
4. **Every source is a source.** Not carried: it concerns the host application's layer, not the device.

5. **No microphone.** The vocoder's modulator is another channel's sound: a stream or sound file of speech, a sung or spoken sample, a drum loop, or a synthesizer.

---

## 3. Send levels, the return and the mix: the common controllers

An effect's settings are MIDI control changes. These controllers are common to every effect family and are defined here; each family's own controllers start at 102 (DEC-7770, DEC-7771, DEC-7772). Every number follows MIDI-78: 20 to 25 are coarse controllers MIDI 1.0 leaves undefined (MIDI 1.0 4.2 Table III), used as single controllers of 128 values, so their fine partners 52 to 57 are never used; 7, 120, 121 and 123 keep MIDI-9's common meaning.

| Controller | Setting | Values and law | At start |
|---|---|---|---|
| 7 | Return level: a gain on the effect's output, before the channel's own gain | MIDI-82's square law and slew | 127 |
| 20, 21, 22, 23 | Input level from audio channel 0, 1, 2, 3 | MIDI-82's square law, `(v × v) ÷ (127 × 127)`, slewed by at most 1/256 of full a sample so that a change does not click (MIDI-83) | 0: an effect hears nothing until told what to hear |
| 24 | Take mask: bit `n` (value 1, 2, 4, 8) takes channel `n`'s direct path | 0 to 15; values above 15 keep their low four bits | 0: a send |
| 25 | Mix: the share of the processed sound in the effect's output, for an insert | `m = v ÷ 127`; dry gain `min(1, 2 (1 − m))`, wet gain `min(1, 2 m)`: both full at 64, so the middle keeps the source's level | 127: wet only, the right value for a send |
| 120 | All sound off: the effect's memory is emptied behind a 5 ms fade of its output | MIDI-9 | |
| 121 | Reset all controllers: as MIDI-9 and RP-015 say, an effect's settings are not reset; only the vocoder's sustain pedal and pitch bend are | MIDI-9 | |
| 123 | All notes off: the vocoder's own carrier releases its notes; the echo and the reverb have no notes | MIDI-9 | |

A level set for the effect's own channel or a higher one is kept and has no effect, since its taps are silence. The mix's dry path is the sum of the channels the effect takes, each at its input level: a send has no dry path (the source is heard directly), so mix only means something with a take mask.

**What is usually done.**

| Use | Channels | Settings |
|---|---|---|
| Echo on one sound | the sound on 0, `tapeecho` on 1 | 20 at 100; mix 127 |
| Everything in a hall | sounds on 0 to 2, `hallreverb` on 3 | 20, 21, 22 at about 70 each |
| An echo used as an insert on a stream | stream on 0, `tapeecho` on 1 | 20 at 127, take 1, mix 50 |
| Echo into reverb | sound on 0, `tapeecho` on 1, `hallreverb` on 2 | the echo: 20 at 100; the reverb: 20 at 60, 21 at 90 |
| Vocoder | speech on 0, `bandvocoder` on 1 with its own carrier played by notes | 20 at 127, take 1, modulator channel 0 |
| Vocoder with a synthesizer as carrier | speech on 0, synth on 1, `bandvocoder` on 2 | 20 and 21 at 127, take 3 |

---

## 4. How the audio profile names an effect and its settings

Not carried: it concerns the host application's layer, not the device.

---

## 5. The script API: `nt.effect`

Not carried: it concerns the host application's layer, not the device.

---

## 6. Mono or stereo: mono, with stereo-ready kernels

**Decided: the effects are mono in the mixer and at the output, as everything is today.**

- **Why.** The owner ruled mono (DEC-6410 item 2, "ok mono."); stereo is the owner's open question (DEC-6924 item 10 (ii), REQ-6934, REQ-6935), and this design does not reopen it. Of the three effects, the echo and the vocoder are mono devices by nature and lose nothing. The reverb loses width but not density, decay or colour: its mono output is a third orthogonal tap pattern of its tank (not left plus right, which would cancel half the lines), so it is as dense as either side.
- **Ready for stereo at no cost.** Each kernel computes, beside its mono output, a left and a right output from the same state when asked (the reverb from two further tap patterns, the echo by placing its heads, the vocoder by alternating bands).
- **What a listener should judge:** the reverb in mono against the same reverb heard in stereo through the render example, which writes both.

---

## 7. Where it runs: the instrument process

Not carried: it concerns the host application's layer, not the device.

---

## 8. Integer arithmetic

**Decided: integer, for all three effects, as the engine's rules require.** Floating point would not be better, for four measured or structural reasons:

1. **No subnormal stalls.** A decaying reverb or echo tail in floating point falls through the subnormal range, where x86 processors take a microcode assist on each operation (on the order of a hundred cycles). The usual cure is setting the processor's flush-to-zero flags, which safe Rust cannot do and the engine forbids unsafe code to do. Integer tails have no such range.
2. **Exact silence.** Products inside a loop round toward zero (Dattorro 1997 Part 1 section 1.3.4, p. 664: magnitude truncation "makes the reverberator output eventually go to absolute zero"), so every decay ends at exact zero, the kernel can tell it is idle exactly, and costs nothing until it hears something again.
3. **The same sound everywhere.** Integer kernels give the same samples on every processor and compiler, so a test compares whole renders bit for bit.
4. **Fast enough.** The integer stand-ins of section 9 cost 0.3 to 3.5 per cent of one core of the reference machine per effect. Floating point might be faster still with wide vectors, but no effect is near its budget.

Formats: a tap sample is widened to `i32` with 8 fraction bits (full scale 2^23, inside `analog`'s `LEVEL` 2^24 and `LIMIT` 2^29), gains are Q28, products are 64-bit (`analog::fixed::mul_high` takes them whole on a 64-bit processor), and the crate gains one product that rounds toward zero, used on every path inside a loop.

---

## 9. The processor budget on oldvga

The reference machine is oldvga, an Intel Core i3-4130 (Haswell, 2013, 3.4 GHz, two cores, 3.3 GB of memory). A pulled block is 128 samples at 48,000 Hz: **2,667 microseconds**. On 4 December 2026 a throwaway benchmark of integer stand-ins for each design's inner loop (the same work per sample: the reads, interpolations, filters, matrix, saturator, oscillators and followers each design names; built release, default `x86-64` target), run on oldvga and twice for stability, gave:

| Effect, as designed | Measured on oldvga, per block | Share of one core | **Ceiling for the build** |
|---|---|---|---|
| `tapeecho`, four heads, the tape equation, 2× oversampled saturation | 8.2 µs | 0.31 % | 25 µs |
| its spring, 100 dispersive stages | 39.0 µs | 1.46 % | 80 µs |
| `hallreverb`, 16 lines, all modulated | 44.8 µs | 1.68 % | 90 µs |
| `bandvocoder`, 20 bands, its own carrier of 8 voices | 58.9 µs | 2.21 % | 120 µs |
| `bandvocoder`, 32 bands, the same carrier | 93.7 µs | 3.51 % | 190 µs |

The ceiling is about twice the stand-in, for what the stand-in leaves out (control-rate work, the idle check, the block's encoding). The build measures the real kernels on oldvga with the same method and reports them against these ceilings. The heaviest case, three effects (a 32-band vocoder, a reverb, an echo with its spring), measured 186 µs, 7 per cent of one core; its ceiling is 380 µs. An idle effect (silent inputs, empty memory) costs a check per block. The benchmark's source is kept in `synthesizer-reference/provenance/designs/effects-bench/`.

---

## 10. The bounds, each under REQ-7743

REQ-7743 allows a constraint only for containment, a real resource measured, the protection of someone else, or a format. This design adds these and no others:

| Bound | Value | REQ-7743 item and derivation |
|---|---|---|
| The four audio channels | 4 | Item 4: the channels, which effects share with every source |
| Hearing only lower channels | | Item 4 (section 2 item 2) |
| `MOST_EFFECT_BYTES`, the effect memory | 32 MiB | Item 2, memory: 1 per cent of oldvga's 3,290 MiB, rounded down to a power of two. A start that would pass it is refused and counted, and its sources play dry. Each effect's memory is fixed when it starts, by its family and its setup (the echo's tape length) |
| Each family's memory at start | echo 50,740 bytes (0.5 s of tape) to 1,674,340 bytes (16.5 s), 405,900 at the default 4 s, its spring 20,192 more; reverb 265,080 bytes; vocoder under 8 KiB of inline state | Item 2: derived in each design; the only bound on them is `MOST_EFFECT_BYTES` |
| Work per block | constant per effect for its band count and spring setting | Item 2, processor: section 9's measured ceilings |

**Removed by this design, for want of a REQ-7743 reason:** DEC-7022's `MOST_EFFECTS` (2 a view) and `MOST_EFFECT_VIEWS` (8), which counted things rather than measuring the resource; its `MOST_EFFECT_TAIL` (a silence guard that ended every tail after a fixed time), since tails now end at exact zero by arithmetic and an author who freezes a reverb or runs an echo into self-oscillation asked for sound that lasts, as a looped sound does; and its per-family caps `MOST_ECHO_SAMPLES` and `MOST_REVERB_BYTES`, which `MOST_EFFECT_BYTES` replaces.

---

## 11. Security

Not carried: it concerns the host application's layer, not the device.

---

## 12. What changes in existing records and code

Not carried: it concerns the host application's layer, not the device.

---

## 13. Order of work

Not carried: it concerns the host application's layer, not the device.

---

## 14. Choices made here, and what a listener should judge

**Low-stakes choices made by this design:** the controller numbers; the mix law; presets in the tools rather than the receiver; mono with stereo-ready kernels; integer arithmetic; `MOST_EFFECT_BYTES` at 32 MiB; no tail cap.

**A listener should judge:** whether the one block of input delay (2.67 ms per effect in a chain) is heard on an insert (it is not expected to be); the mix law's middle (both full); the reverb in mono against stereo.

**Open questions for the owner:**
1. Not carried: it concerns the host application's layer, not the device.
2. Whether stereo (DEC-6924 item 10 (ii)) is wanted now that effects exist; the reverb gains most from it.
