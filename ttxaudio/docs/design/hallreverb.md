ttxaudio's design document for hallreverb.

Carried from the device design document of 6 December 2026 (source commit 4092109), cut to the device.

# hallreverb: the programming interface

**Purpose.** This document specifies how hallreverb, ttxaudio's hall reverb, is set up and controlled: the controllers it takes and the law of each, its values at the start, what it does with every other message, the memory it takes, how it falls silent, what is read of it, and the figures its build is held to. It is the basis for implementing hallreverb's part of the effect path.

**Scope.** hallreverb only. What every effect shares (the input levels from the lower audio channels, the take mask, the mix, the return level, controllers 120, 121 and 123, their arithmetic and their bounds) is `effects.md` in this folder, cited as EFX-n; the block and the common behaviours of every synthesizer are `midi-architecture.md`, cited as MIDI-n. How the reverb sounds inside (its network, its decay formula) is the design's, `synthesizer-reference/reverb/design.md` (DEC-7771), cited as "the design"; this document states only what can be seen and relied on.

**Status.** Written on 5 December 2026 from the engine as built and merged on its branch `effects` (`crates/ttxaudio-devices/src/effects/hallreverb/`), by the session that integrated it (TODO-7019 step 8; the build's departures and own choices are recorded in rdm with the build's other decisions, its provenance in DEC-7804). Every requirement states what that code does and names the tests that hold it. The owner has not yet ruled on DEC-7771, nor listened.

**Two patent limits are in force** (DEC-7771 version 3; non-lawyer's readings, not legal advice): the size is fixed at 0.80, so controller 104 is accepted and changes nothing (US 10,559,295 claim 10); and no early reflection comes sooner than 16 ms after the input at any pre-delay (US 8,041,045 claims 18 and 46). The output is mono, which keeps it outside US 8,345,887.

---

## 1. Sources

| Short name here | File | What it is used for |
|---|---|---|
| **The design** | `synthesizer-reference/reverb/design.md` | The structure, the controls' laws and defaults (its section 6), the memory (section 7), silence (section 8) and the validation figures (section 9). |
| **DEC-7771** | rdm | The proposal and its patent limits. |
| **The path** | `effects.md` in this folder | Everything every effect shares, cited as EFX-n. |
| **hallreverb's source** | the engine's `crates/ttxaudio-devices/src/effects/hallreverb/` (`mod.rs`, `laws.rs`, `design.rs`, `parts.rs`) and `effects/interface.rs`, as merged on 5 December 2026 | What is built; each constant names its source. |

No web page was fetched and no reference program was opened for this document.

## 2. Terms

- **Decay time.** The time the middle band's energy takes to fall 60 dB, set by controller 102.
- **Freeze.** Decay at its top value: the network keeps what it holds, its input muted.
- **Early reflections.** Eight taps of the pre-delay line summed to the output only, not fed into the network.

## 3. Requirements

**HR-1. Codec and family.** hallreverb MUST be an effect, built behind the instruments crate's feature `hallreverb`.

**HR-2. Messages taken.** hallreverb MUST take the common controllers of EFX-3 and its own single controllers 102 to 110 on every MIDI channel, every value 0 to 127. Note on, note off, pitch bend, program change, every other controller and any value above 127 are passed over and change no sample.
- Tests: `hallreverb_controls.rs` `notes_and_unknown_controllers_are_passed_over_and_change_nothing`.

**HR-3. The controllers, their laws and their values at the start** (the design's section 6):

| Controller | Field | Law | At the start |
|---|---|---|---|
| 102 | `decay` | 0 to 126: 0.1 s × 600^(v ÷ 126), 0.1 to 60 s; 127: freeze | 59: 1.99 s |
| 103 | `pre_delay` | 500 ms × (v ÷ 127)² | 25: 19.4 ms |
| 104 | `size` | accepted and changes nothing: the size is fixed at 0.80 (HR-5) | 106 |
| 105 | `damping` | the high band's decay as a share of the middle's, 10^(−v ÷ 127) | 50: 0.40 |
| 106 | `bass` | the low band's decay as a multiple of the middle's, 0.5 × 4^(v ÷ 127) | 80: 1.20 |
| 107 | `depth` | modulation depth, 32 × v ÷ 127 samples | 48: 12.1 |
| 108 | `early_level` | MIDI-82's square law | 64: −11.9 dB |
| 109 | `high_cut` | the input's high cut, 1 kHz × 20^(v ÷ 127) | 98: 10.1 kHz |
| 110 | `low_cut` | the input's low cut, 20 Hz × 20^(v ÷ 127) | 29: 39.9 Hz |

A setting given in the setup stands at once; given later, it moves over 5 ms so that it does not click (MIDI-83).
- Tests: `hallreverb_figures.rs` (each figure at the laws' values), `hallreverb_control_sweep.rs` `no_change_of_the_reverbs_controls_clicks` (release build), and `effects_rules.rs` (the values at the start).

**HR-4. Decay.** The middle band's decay at 500 Hz, 1 kHz and 2 kHz MUST be within ±8 % of its setting for settings from 1 to 30 seconds. At 0.3 seconds the measured decay is held at what was measured (up to 11 % long at 500 Hz and 2 kHz, the input diffusers' own ring). The low band (125 Hz) and the high band (8 kHz) follow `T × bass` and `T × damping` within the tolerances the tests hold, which are wider than the design's ±10 % for the reasons the tests give (first-order shelves measured one octave away, and the cubic read's loss of highs on every pass).
- Tests: `hallreverb_figures.rs` `a_one_second_decay_is_within_eight_per_cent_at_500_hz_1_khz_and_2_khz`, `a_three_second_…`, `a_ten_second_…`, `a_thirty_second_…`, `a_decay_of_three_tenths_of_a_second_is_held_at_what_was_measured`, `the_low_and_high_bands_at_two_seconds_are_held_at_what_was_measured`, `the_low_and_high_bands_at_other_decays_are_held_at_what_was_measured`, `with_damping_one_the_high_band_of_long_decays_is_held_at_what_was_measured`.

**HR-5. The size is fixed at 0.80.** Every length of the network, its all-passes and the early taps MUST be the design's at size 0.80, computed once; controller 104 MUST be accepted at every value and change no sample, whether given in the setup or under a sounding tail.
- Tests: `hallreverb_controls.rs` `controller_104_at_any_value_is_taken_and_changes_no_sample`, `controller_104_turned_under_a_sounding_tail_changes_no_sample`.

**HR-6. The early reflections and the pre-delay.** The pre-delay MUST delay the network by its time exactly. The eight early taps MUST come at their times (the design's section 5, at size 0.80) after the pre-delay to within one sample, alternating in sign, at their gains; and none MUST come sooner than 16 ms (768 samples) after the input at any pre-delay value 0 to 127, nor during the 5 ms crossfade of a pre-delay change: when the pre-delay is short, all eight move later together.
- Tests: `hallreverb_controls.rs` `at_every_pre_delay_the_eight_early_taps_are_at_their_times_and_none_before_16_ms`, `the_pre_delay_delays_the_network_by_its_time_exactly`, `no_early_tap_comes_within_16_ms_of_the_input_while_the_pre_delay_crossfades`.

**HR-7. Density and smoothness.** The network's echo density MUST reach 0.9 of a Gaussian's by 85 ms (measured on the network alone, and after the pre-delay at the defaults); the late tail's peakiness at size 0.80 is between the design's 2.45 and 2.9.
- Tests: `hallreverb_figures.rs` `the_network_reaches_an_echo_density_of_nine_tenths_by_85_ms`, `at_the_defaults_the_density_is_reached_by_85_ms_after_the_pre_delay`, `the_late_tail_is_no_peakier_than_the_design_expects_at_size_four_fifths`.

**HR-8. Stability.** For every finite decay an impulse's energy MUST fall window by window (100 ms windows after the first 200 ms) for decays up to 4.7 s; for longer decays the windows' rises are held at what was measured (at most 1.19 dB at 60 s, the network's modes beating). Frozen, a noise burst's level MUST stay within 3 dB over 60 seconds; a lone impulse frozen falls as much as was measured, its tail rounding toward zero.
- Tests: `every_window_falls_for_every_decay_up_to_four_point_seven_seconds`, `the_windows_of_long_decays_rise_no_more_than_was_measured`, `a_frozen_burst_holds_its_level_within_three_decibels_over_a_minute`, `a_frozen_lone_impulse_falls_as_much_as_was_measured`.

**HR-9. Exact silence and idle.** After the input stops, the output MUST reach exact zero within 2.4 decay times for decays from 0.3 to 60 seconds (0.1 s is held at what was measured, the diffusers' ring), and the kernel is then idle: its output is zeros and it costs a check per block (EFX-11). The longest tail (decay 60 s, bass 2, after 10 s of full-scale noise) MUST end at exact zero within the kernel's own stated bound.
- Tests: `a_tail_reaches_exact_zero_within_two_and_four_tenths_decay_times_then_idles`, `long_tails_reach_exact_zero_within_two_and_four_tenths_decay_times_then_idle`, `the_shortest_decay_reaches_exact_zero_when_was_measured`, `the_longest_tail_ends_at_exact_zero_within_its_bound_then_idles`.

**HR-10. Memory.** hallreverb's storage MUST be fixed by the size 0.80: 222,674 bytes in all, cells and words, refused at one cell or word more or fewer (EFX-10).
- Tests: `hallreverb_controls.rs` `the_storage_is_fixed_at_size_four_fifths_and_refused_at_any_other_size`.

**HR-11. Controller 120.** All sound off MUST empty every line behind the path's 5 ms fade; the reverb then answers as a new one.
- Tests: `hallreverb_controls.rs` `a_clear_empties_every_line_and_the_reverb_answers_as_new`.

**HR-12. The readable fields.** hallreverb's settings are read as its fields: the common fields 0 to 6, then `decay` to `low_cut` as numbers 7 to 15, each the controller's value as last given or its value at the start (HR-3). hallreverb has no notes and no envelope; its meter is idle.

**HR-13. Cost.** On the reference machine (oldvga, an Intel Core i3-4130) the kernel took 77.5 µs per 128-sample block with full-scale noise in, release build, against the design's ceiling of 90 µs (the writer's measure of 5 December 2026); its work does not depend on any setting.

## 4. ttxaudio's own choices

The name; this network over Dattorro's tank; sixteen lines; all-passes of gain one half; every line modulated; the crossovers at 250 Hz and 4 kHz; early reflections to the output only and never sooner than 16 ms; 32-bit lines; decay 0.1 to 60 s and freeze; no tail limit; every default of HR-3. The build's own choices beyond the design (the tank's scale, the control interval, the shelves' form, the cubic's 64-bit sums, the tail's bound) are recorded with its decision in rdm.
