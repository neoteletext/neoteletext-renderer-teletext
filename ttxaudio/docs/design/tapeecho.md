ttxaudio's design document for tapeecho.

Carried from the device design document of 6 December 2026 (source commit 4092109), cut to the device.

# tapeecho: the programming interface

**Purpose.** This document specifies how tapeecho, ttxaudio's tape-style echo with its optional spring, is set up and controlled: the controllers it takes and the law of each, its values at the start, what it does with every other message, the memory it takes, how it falls silent, what is read of it, and the figures its build is held to. It is the basis for implementing tapeecho's part of the effect path.

**Scope.** tapeecho only. What every effect shares (the input levels from the lower audio channels, the take mask, the mix, the return level, controllers 120, 121 and 123, their arithmetic and their bounds) is `effects.md` in this folder, cited as EFX-n; the block and the common behaviours of every synthesizer are `midi-architecture.md`, cited as MIDI-n. How the echo works inside (the tape equation, the record path, wow and flutter, the spring's loop) is the design's, `synthesizer-reference/echo/design.md` (DEC-7770), cited as "the design"; this document states what can be seen and relied on.

**Status.** Written on 5 December 2026 from the engine as built and merged on its branch `effects` (`crates/ttxaudio-devices/src/effects/tapeecho/`), by the session that integrated it (TODO-7019 step 8; the build's departures and own choices are recorded in rdm with the build's other decisions, its provenance in DEC-7803). Every requirement states what that code does and names the tests that hold it. The owner has not yet ruled on DEC-7770, nor listened.

**The spring's two conditions until 5 November 2031** (DEC-7770 version 3; a non-lawyer's reading of US 8,391,504, not legal advice): the spring stays one dispersive all-pass loop (no second loop or path, no high-frequency path, no coupling, no second train of chirps), and its code and documents describe it as a dispersive all-pass loop, not as the emulation of identified propagation modes of a spring. It is built behind its own feature, `spring`.

---

## 1. Sources

| Short name here | File | What it is used for |
|---|---|---|
| **The design** | `synthesizer-reference/echo/design.md` | The tape, the record path, wow, flutter and inertia, the controls' laws and defaults (its section 6), the spring (section 8), the memory (section 9), silence (section 10) and the validation figures (section 11). |
| **DEC-7770** | rdm | The proposal and its patent searches. |
| **The path** | `effects.md` in this folder | Everything every effect shares, cited as EFX-n. |
| **tapeecho's source** | the engine's `crates/ttxaudio-devices/src/effects/tapeecho/` (`mod.rs`, `tape.rs`, `record.rs`, `motion.rs`, `spring.rs`, `tables.rs`) and `effects/interface.rs`, as merged on 5 December 2026 | What is built; each constant names its source. |

No web page was fetched and no reference program was opened for this document.

## 2. Terms

- **Time.** The delay of head 4 at the tape's nominal speed; heads 1 to 3 are at one, two and three quarters of it.
- **Tape length.** The longest time the tape holds, chosen in the setup; it sizes the echo's memory.
- **Inertia.** How slowly the tape's speed follows a change of the time, so that what is on the tape bends in pitch and returns.
- **The spring.** An optional dispersive all-pass loop fed by the input and the heads.

## 3. Requirements

**TE-1. Codec and family.** tapeecho MUST be an effect, built behind the instruments crate's feature `tapeecho` (and its spring behind `spring`).

**TE-2. Messages taken.** tapeecho MUST take the common controllers of EFX-3, the time's pair 27 and 59 and its own single controllers 102 to 119, on every MIDI channel, every value 0 to 127. Note on and off, pitch bend, program change, every other controller and any value above 127 are passed over and change no sample.
- Tests: `effects_path.rs` (a value above 127 and controller 122 passed over, every other controller reaching the kernel) and `tapeecho_storage.rs` `the_tape_length_is_fixed_at_the_start`.

**TE-3. The controllers, their laws and their values at the start** (the design's section 6):

| Controller | Field | Law | At the start |
|---|---|---|---|
| 27, 59 | `time` | the 14-bit value in milliseconds (27 sets the seven high bits and clears the low seven, MIDI-75; 59 the low seven), held to at least 20 ms and at most the tape length | 500 ms |
| 102 | `feedback` | per cent, 0 to 120; 121 to 127 hold at 120 | 40 |
| 103 to 106 | `head_1` to `head_4` | each head's level, MIDI-82's square law | 0, 0, 0, 127 |
| 107 | `wow_depth` | 2.0 % × (v ÷ 127)² | 28: 0.097 % |
| 108 | `wow_rate` | 0.1 Hz × 50^(v ÷ 127) | 71: 0.89 Hz |
| 109 | `flutter_depth` | 0.5 % × (v ÷ 127)² | 31: 0.030 % |
| 110 | `flutter_rate` | 2 Hz × 15^(v ÷ 127) | 80: 11.0 Hz |
| 111 | `tone` | the loop's high cut, 1.5 to 16 kHz | 74: 6.0 kHz |
| 112 | `low_cut` | the loop's low cut, 20 Hz × 25^(v ÷ 127) | 55: 81 Hz |
| 113 | `drive` | the saturation's drive, 16^(v ÷ 127), 1 to 16 | 32: 2.0 |
| 114 | `hiss` | 0 off; otherwise −90 + 50 (v − 1) ÷ 126 dBFS | 0 |
| 115 | `inertia` | 4 s × (v ÷ 127)² shortening, 1.77 times it lengthening | 66: 1.08 s |
| 116 | `spring_level` | MIDI-82's square law; 0 leaves the spring idle | 0 |
| 117 | `spring_decay` | 0.4 + 0.5 v ÷ 127, applied negative | 76: 0.70 |
| 118 | `spring_length` | 30 + 50 v ÷ 127 ms | 65: 55.6 ms |
| 119 | `tape_length` | the setup only: 0.5 s × (v + 1), v held to 32 (16.5 s); a later 119 is passed over unless it names the same tape | 7: 4.0 s |

A setting given in the setup stands at once; given later, a level slews by MIDI-82, a filter or a rate moves over 5 ms (MIDI-83), and the time follows the inertia. In a build without the feature `spring`, controllers 116 to 118 are kept and change nothing.
- Tests: `tapeecho_figures.rs` (each figure at the laws' values, `the_tone_is_3_db_down_at_its_frequency` among them), `tapeecho_storage.rs` `the_tape_length_is_fixed_at_the_start`, and `effects_rules.rs` (the values at the start, the time's pair).

**TE-4. Head times.** With wow and flutter at 0 and the speed steady, an impulse MUST come from head `k` at `k ÷ 4` of the time, to within one sample, at times from 20 ms to 16 s; and so on a long tape with a short time after the tape coordinate has wrapped.
- Tests: `tapeecho_figures.rs` `each_head_plays_an_impulse_at_its_quarter_of_the_time_to_a_sample`, `through_the_path_head_4_is_the_time_and_one_pulled_block_late`; `tapeecho_storage.rs` `a_short_time_on_a_long_tape_keeps_its_heads_through_every_wrap`, `a_jump_between_the_longest_and_the_shortest_time_finds_the_heads`.

**TE-5. The tape equation.** When the time is halved with no inertia, what is on the tape MUST play at twice its pitch (±1 cent) until the tape recorded at the new speed reaches the head, then at its own pitch (±0.1 cent); with inertia the pitch glides and returns exactly.
- Tests: `tapeecho_figures.rs` `halving_the_time_doubles_the_pitch_for_a_pass_then_returns_it_exactly`, `under_inertia_the_pitch_rises_smoothly_and_returns_to_pitch`.

**TE-6. Wow and flutter.** The tape's speed MUST waver by the set depths at the set rates (±10 %), measured by demodulating the speed, not the pitch of a repeat.
- Tests: `tapeecho_figures.rs` `flutter_moves_the_speed_by_its_depth_at_its_rate`, `wow_moves_the_speed_by_its_depth_at_its_rate` (release build). Both hold section 5's formula, which peaks at 1.185 times the flutter depth, and wow's depth as √2 times the RMS of its whole deviation (DEC-7809 item 13).

**TE-7. Feedback, tone and saturation.** Successive repeats MUST fall by `20 log10(feedback)` (±0.3 dB) with the tone open; a −12 dBFS sine at drive 2 MUST match `tanh(2x) ÷ 2` (±0.3 dB) with aliased products more than 70 dB down; above 100 % feedback the loop MUST settle below full scale.
- Tests: `tapeecho_figures.rs` `each_repeat_falls_by_the_feedback`, `saturation_is_the_tanh_curve`, `saturation_folds_nothing_within_70_db`, `past_unity_feedback_the_loop_settles_below_full_scale`.

**TE-8. The spring** (feature `spring`). Its dispersive cascade's group delay MUST be 2.94 ms at 100 Hz and 32.2 ms at 3.5 kHz (±2 %); each low-frequency repeat falls by its decay; its repeats' spacing and its content above 4.5 kHz are held at what was measured, for the reasons the tests give.
- Tests: `tapeecho_spring.rs` `the_cascade_delays_low_frequencies_least_and_those_near_its_transition_most`, `each_repeat_falls_by_the_decay_at_200_hz`, `the_repeats_are_spaced_by_about_the_spring_length` and `above_the_transition_the_output_falls_by_its_low_pass_alone` (both held at what was measured, DEC-7809 items 11 and 12), `the_spring_takes_its_words_beside_the_tape`.

**TE-9. Exact silence and idle.** With feedback below 100 % and no input, the output MUST reach exact zero and the kernel go idle once a tape length (and the spring's loop) has passed with nothing written; idle, its output is zeros and it costs a check per block (EFX-11).
- Tests: `tapeecho_figures.rs` `a_stopped_input_ends_in_exact_silence_and_then_idle`; `tapeecho_spring.rs` `the_spring_ends_in_exact_silence_and_goes_idle`, `the_springs_own_output_reaches_exact_zero_once_it_rests`, `a_silent_spring_leaves_the_echo_idle`; `tapeecho_storage.rs` `hiss_keeps_the_echo_from_idling`.

**TE-10. Memory.** tapeecho's storage MUST be fixed at its start by the setup's tape length: cells of 16 bits for the tape length's samples times 1.025, rounded up to whole blocks of 64 and one block more, and one 32-bit word for each block's tape coordinate; with the feature `spring`, 4,454 words more for the spring. At the default 4 s that is 196,864 cells and 3,076 words. Storage of any other size MUST be refused (EFX-10).
- Tests: `tapeecho_storage.rs` `the_storage_is_the_tape_length_times_1_025_in_whole_blocks`, `the_longest_tape_is_well_within_the_effect_memory`, `storage_of_any_other_size_is_refused`; `tapeecho_spring.rs` `the_spring_takes_its_words_beside_the_tape`.

**TE-11. Controller 120.** All sound off MUST empty the tape and the spring behind the path's 5 ms fade.
- Tests: `effects_path.rs` (controller 120's fade and the kernel's clear, for every family).

**TE-12. The readable fields.** tapeecho's settings are read as its fields: the common fields 0 to 6, then `time` (milliseconds, 0 to 16,383, as given), `feedback` to `spring_length` as the controllers' values, and `tape_length`, the setup's value held to 32. tapeecho has no notes and no envelope; its meter is idle.

**TE-13. The shared cubic.** The echo reads its tape with the chorus's Catmull-Rom cubic (`analog::chorus::catmull_rom`), whose gain is at most one; the chorus's samples MUST be unchanged by the cubic's being shared.
- Tests: `analog_chorus.rs` `the_chorus_is_bit_for_bit_what_it_was_before_its_cubic_was_shared`.

**TE-14. Cost.** On the reference machine (oldvga, an Intel Core i3-4130), release with link-time optimisation, per 128-sample block with the path's own 3.2 µs: 13.5 µs at the defaults and 20.4 µs with four heads and hiss, against the design's ceiling of 25 µs; the spring 44.4 µs more against its ceiling of 80 (the writer's measures of 5 December 2026).

## 4. ttxaudio's own choices

The name; four equally spaced heads, head 4 alone by default; feedback to 120 %; the tape length as a setup setting; the time in milliseconds on a 14-bit pair; the saturation law and its 2× oversampling; hiss off; every default of TE-3. The build's own choices beyond the design (the tone filter at the output rate, the half-band filters' length, the ring's extra block, the bound on wow and flutter together, the heads read 17 samples nearer, the spring's shared history and block-wise cascade) are recorded with its decision in rdm.
