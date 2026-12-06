ttxaudio's design document for bandvocoder.

Carried from the device design document of 6 December 2026 (source commit 4092109), cut to the device.

# bandvocoder: the programming interface

**Purpose.** This document specifies how bandvocoder, ttxaudio's channel vocoder, is set up, played and controlled: the controllers it takes and the law of each, its values at the start, how its own carrier is played, what it does with every other message, how it falls silent, what is read of it, and the figures its build is held to. It is the basis for implementing bandvocoder's part of the effect path.

**Scope.** bandvocoder only. What every effect shares (the input levels from the lower audio channels, the take mask, the mix, the return level, controllers 120, 121 and 123, their arithmetic and their bounds) is `effects.md` in this folder, cited as EFX-n; the block and the common behaviours of every synthesizer are `midi-architecture.md`, cited as MIDI-n. How the vocoder works inside (its band filters, followers, unvoiced measure and carrier) is the design's, `synthesizer-reference/vocoder/design.md` (DEC-7772), cited as "the design"; this document states what can be seen and relied on.

**Status.** Written on 5 December 2026 from the engine as built and merged on its branch `effects` (`crates/ttxaudio-devices/src/effects/bandvocoder/`), by the session that integrated it (TODO-7019 step 8; the build's departures and own choices are recorded in rdm with the build's other decisions, its provenance in DEC-7805). Every requirement states what that code does and names the tests that hold it. The owner has not yet ruled on DEC-7772, nor listened. Mutable Instruments Warps (MIT) was read by the design for method only; nothing of it is translated.

**What drives it.** The modulator is another audio channel's sound below the vocoder (speech from a stream or a sound file, a sample, a synthesizer). The carrier is the vocoder's own eight-voice carrier, played by notes on its channel, or another lower channel's sound.

---

## 1. Sources

| Short name here | File | What it is used for |
|---|---|---|
| **The design** | `synthesizer-reference/vocoder/design.md` | The bands (its section 4), the followers (5), unvoiced sounds (6), the own carrier (7), the controls' laws and defaults (8), silence (10) and the validation figures (11). |
| **DEC-7772** | rdm | The proposal and its patent search. |
| **The path** | `effects.md` in this folder | Everything every effect shares, cited as EFX-n. |
| **bandvocoder's source** | the engine's `crates/ttxaudio-devices/src/effects/bandvocoder/` (`mod.rs`, `bank.rs`, `carrier.rs`, `tables.rs`) and `effects/interface.rs`, as merged on 5 December 2026 | What is built; each constant names its source. |

No web page was fetched and no reference program was opened for this document.

## 2. Terms

- **Modulator.** The sound whose spectrum the vocoder follows, normally speech.
- **Carrier.** The sound the modulator's spectrum is imposed on.
- **Band.** One of 8 to 32 fourth-order band-passes from 100 Hz to 8 kHz, the same in the analysis bank (on the modulator) and the synthesis bank (on the carrier).
- **Follower.** What measures a band's level: a rectifier and two one-poles.
- **Unvoiced measure.** A number from 0 to 1 saying how much of the modulator is hiss (an s, an f) rather than voice.

## 3. Requirements

**BV-1. Codec and family.** bandvocoder MUST be an effect, built behind the instruments crate's feature `bandvocoder`.

**BV-2. Messages taken.** bandvocoder MUST take the common controllers of EFX-3 and its own single controllers 102 to 114 on every MIDI channel, every value 0 to 127; note on and note off, pitch bend and controller 64 (sustain) play its own carrier; 121 resets the carrier's bend and sustain and no setting; 123 releases every note. Program change, every other controller and any value above 127 are passed over.
- Tests: `bandvocoder_carrier.rs` (notes, bend and the voices), `effects_path.rs` (a value above 127 and controller 122 passed over; 121 and 123 to 127 reaching the kernel).

**BV-3. The controllers, their laws and their values at the start** (the design's section 8):

| Controller | Field | Law | At the start |
|---|---|---|---|
| 102 | `modulator` | the modulator's audio channel, 0 to 3, below the vocoder's own; 4 and above: none | 0 |
| 103 | `carrier` | 0 to 3: that audio channel; 4 and above: the own carrier | 127: own |
| 104 | `bands` | 0 to 21: 8; 22 to 42: 12; 43 to 63: 16; 64 to 84: 20; 85 to 105: 24; 106 to 127: 32; a change crossfades through silence over 5 ms | 74: 20 |
| 105 | `release` | 0 to 126: 5 ms × 2^(v ÷ 14), at least 8 cycles of the band; 127: freeze | 36: 29.7 ms |
| 106 | `attack` | 0: auto (2 cycles of the band's centre, at least 1 ms); 1 to 127: 1 ms × 100^(v ÷ 127) | 0 |
| 107 | `formant_shift` | (v − 64) ÷ 64 octave | 64: none |
| 108 | `sensitivity` | 2^((v − 32) ÷ 16), the level held to +6 dB | 64: +12 dB |
| 109 | `sibilance` | MIDI-82's square law | 64 |
| 110 | `air` | MIDI-82's square law | 32 |
| 111 | `gate` | 0: off; otherwise −96 + v ÷ 2 dBFS | 24: −84 dBFS |
| 112 | `waveform` | the own carrier's: 0 to 63 sawtooth, 64 to 127 pulse | 0 |
| 113 | `detune` | the own carrier's ensemble detune, 30 × v ÷ 127 cents | 25: 5.9 cents |
| 114 | `carrier_noise` | the own carrier's noise, MIDI-82's square law | 0 |

A setting given in the setup stands at once; given later, it is smoothed so that it does not click (MIDI-83).
- Tests: `bandvocoder_bands.rs`, `bandvocoder_followers.rs`, `bandvocoder_voicing.rs` and `bandvocoder_carrier.rs` (each at the laws' values), `bandvocoder_silence.rs` `a_change_of_band_count_crossfades_through_silence`, and `effects_rules.rs` (the values at the start).

**BV-4. The bands.** For every band count and in both banks, each band's centre MUST be within 1 % of the design's, its edges −3 dB (±0.5 dB), and its attenuation at the neighbour's centre, an octave and two octaves away within the tolerances the tests hold; the bank summed with every second band inverted MUST be flat within the design's +1.2 to +2.9 dB (±0.5 dB).
- Tests: `bandvocoder_bands.rs` `every_band_of_every_count_meets_the_design_in_both_banks` (the attenuation table held to the design's filters carried through the digital warping, DEC-7810 item 8), `the_alternating_sum_of_every_count_is_flat`.

**BV-5. The followers.** A band's level MUST rise to 63 % in its attack time and fall to 37 % in its release time (±15 %) across the attack and release ranges; a level below the gate counts as zero; frozen (release 127), the levels hold.
- Tests: `bandvocoder_followers.rs` `the_follower_rises_and_falls_in_its_times_across_the_ranges`, `below_a_quarter_the_follower_settles_low_as_measured`, `an_attack_under_a_cycle_rises_with_the_sine_itself_as_measured`, `end_to_end_a_burst_rises_and_falls_later_than_the_follower_by_the_bands_own_filter`, `levels_below_the_gate_count_as_zero`, `frozen_levels_hold_for_ten_seconds_and_fall_once_released` (the held figures are DEC-7810 items 9 and 10).

**BV-6. The level law.** A full-scale sine at a band's centre as modulator, at sensitivity 32, MUST give that band unity gain (±0.5 dB); no band's gain exceeds +6 dB.
- Tests: `bandvocoder_followers.rs` `a_full_scale_sine_at_a_bands_centre_gives_that_band_unity`, `every_band_of_every_count_gives_unity_at_its_centre`, `the_top_band_at_six_samples_a_cycle_settles_by_its_phase_as_measured` (DEC-7810 item 11), `the_band_gain_is_held_to_six_decibels`.

**BV-7. Formant shift.** At 20 bands and value 96 (half an octave up), a modulator tone at band 8's centre MUST open synthesis bands 9 and 10 equally; the isolation from the other bands is held at what was measured.
- Tests: `bandvocoder_voicing.rs` `each_synthesis_band_takes_its_own_level_as_its_gain`, `a_shift_of_half_an_octave_opens_the_two_bands_above_by_their_levels` (bands 8 and 11 12.4 dB down, DEC-7810 item 12).

**BV-8. Unvoiced sounds.** Noise from 4 to 8 kHz MUST drive the unvoiced measure toward 1 and a 150 Hz sawtooth hold it at 0; with sibilance and air at 0, neither noise nor the modulator's top is in the output. The measure's rise time is held at what was measured.
- Tests: `bandvocoder_voicing.rs` `high_noise_drives_the_unvoiced_measure_to_one_and_a_sawtooth_holds_it_at_zero`, `a_sawtooth_holds_the_measure_at_zero_once_its_onset_has_passed`, `with_sibilance_and_air_at_zero_no_noise_and_no_modulator_comes_out` (the rise and the onset held at what was measured, DEC-7810 item 13).

**BV-9. The own carrier.** Eight voices, each two band-limited oscillators detuned by the ensemble amount; each note's pitch within 1 cent of equal temperament at A4 = 440 Hz, bent ±2 semitones; a ninth note takes a voice as the design states.
- Tests: `bandvocoder_carrier.rs` `each_note_is_within_a_cent_of_its_key`, `the_ensemble_detunes_the_two_oscillators_either_way`, `a_note_at_c7_holds_its_aliasing_more_than_sixty_decibels_down_below_20_khz` (above 20 kHz the 12th harmonic folds to 22.9 kHz at 39.6 dB down, DEC-7810 item 14), `eight_voices_sound_and_a_ninth_takes_the_oldest`, `a_ninth_note_takes_the_voice_released_longest_ago`.

**BV-10. The carrier channel.** When controller 103 names an audio channel below the vocoder's own that is not the modulator's, that channel's sound MUST be the carrier and notes are passed over; when it names the modulator's own channel, or a value of 4 or more, the own carrier MUST be the carrier and notes play it.
- Tests: `bandvocoder_carrier.rs` `a_carrier_naming_the_modulators_channel_is_the_own_carrier`.

**BV-11. Exact silence and idle.** A silent modulator MUST give exact zero within 20 release times; then, with no carrier voice sounding, the kernel is idle: its output is zeros and it costs a check per block (EFX-11).
- Tests: `bandvocoder_silence.rs` `a_silent_modulator_gives_exact_zero_within_twenty_release_times` (which failed before the stated tail gained two blocks, DEC-7810 item 5), `silent_inputs_and_no_note_leave_the_kernel_idle`.

**BV-12. Memory.** bandvocoder takes no storage of the caller's: every state is inline (about 11 KiB at 32 bands and eight voices). Storage of any other size than none MUST be refused (EFX-10).
- Tests: `effects_path.rs` (storage refused at the wrong size, for every family).

**BV-13. The readable fields.** bandvocoder's settings are read as its fields: the common fields 0 to 6, then `modulator` to `carrier_noise` as numbers 7 to 19, each the controller's value as last given or its value at the start; its own carrier's notes, velocities, bend and controllers as any family's performance. Its meter is idle.

**BV-14. Cost.** On the reference machine (oldvga, an Intel Core i3-4130), release, a 128-sample block with the own carrier playing eight voices took 113 to 115 µs at 20 bands (ceiling 120) and 148 µs at 32 (ceiling 190); with a channel as carrier 70 and 106 µs (the writer's measures of 5 December 2026).

## 4. ttxaudio's own choices

The name; the own carrier as the default; six band counts, 20 by default; the span 100 Hz to 8 kHz; two-stage followers; the continuous unvoiced measure; both sibilance and air; the gate; eight carrier voices; every default of BV-3. The build's own choices beyond the design (band-pass sections written for the band-pass output alone, the followers' calibration and second stage at a third of the shorter time, the carrier at twice the rate through the sharp decimator) are recorded with its decision in rdm.
