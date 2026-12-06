ttxaudio's design document for synth808.

Carried from the device design document of 6 December 2026 (source commit 9a943f2), cut to the device.

# synth808: the programming interface

**Purpose.** This document specifies how synth808 is played and programmed: every MIDI message it takes, what each does, which key strikes which drum, what a synth808 patch is, and how each value becomes a position of a knob of synth808's panel. It is the basis for implementing synth808's part of the synthesizer protocols.

**Scope.** synth808 only: the instrument that models the Roland TR-808 Rhythm Composer. The form of a block and the behaviours common to every synthesizer belong to the architecture document, `midi-architecture.md` in this folder; this document states what synth808 needs of them and refers to it by requirement number (MIDI-n). The sound of the instrument (its eleven voice circuits, their trigger and accent, their levels) is not specified here: it is the engine's, judged against the circuit simulations filed with the instrument's documents (DEC-7018, DEC-7774).

**Status.** Written on 5 December 2026 from the engine as built on its branch `synth808` (`crates/ttxaudio-devices/src/synth808/`), by the session that integrated it (the engine's TODO-7785; the build's brief and choices are DEC-7774, its provenance DEC-7788, all awaiting the owner's confirmation). Every requirement below states what that code does, and names the tests that hold it.

**There is no adopted interface.** DEC-6453 has each instrument programmed as its best-known existing interface does it, and lets ttxaudio define something only where nothing exists. The instrument modelled has no MIDI and no memory for sounds: its own sequencer strikes its drums, and a sound is where its 22 knobs stand (section 3). The one existing interface synth808 adopts is the General MIDI percussion key map, for which key strikes which drum (S808-3). Every other choice of this interface that is not MIDI 1.0's own or the common layer's (MIDI-84 to MIDI-92) is ttxaudio's, and section 10 lists them all.

---

## 1. Sources

All files are under `synthesizer-reference/tr-808/`.

| Short name here | File | What it is used for |
|---|---|---|
| **Specification** | `specification.md` | The fact sheet of the instrument (DEC-7018, the emulation track's stage 2): each circuit block, its components and values, each fact cited to the filed documents. The panel's knobs (its sections 4 to 12), the trigger and the accent (section 2), the outputs (section 13). |
| **Service notes** | `manuals/roland-tr-808-service-notes-1981-first-edition.pdf` | Roland's service notes and schematics, the specification's first source. |
| **Owner's manual** | `manuals/roland-tr-808-owners-manual.pdf` | The panel as its player sees it, and how the instrument's sequencer plays the accent. |
| **Validation** | `validation/` | The ngspice simulations of the service notes' schematics (DEC-7774), the figures the build is judged against. |
| **synth808's source** | `crates/ttxaudio-devices/src/synth808/`: `patch.rs`, `midi.rs`, `engine.rs`, `law.rs` and `interface.rs`, as they stood on 5 December 2026 on the branch `synth808` | What is built: the patch, the controllers, the drum map, the messages taken. Each constant there names its own source. |
| **Architecture** | `midi-architecture.md` in this folder | The block, the bank, the common behaviours of every synthesizer (its section 11.1, MIDI-84 to MIDI-92) and every bound; cited as MIDI-n. Where the two documents differ, it governs. |

The filed MIDI standards (the MIDI 1.0 Detailed Specification 4.2, rdm SRC-6469, and Recommended Practice RP-015, rdm SRC-6468) are described in `midi-architecture.md`, section 1.5. This document rests on them only through the architecture's requirements, which cite them, and on the General MIDI percussion key map, whose key names S808-3 quotes.

Decisions this document follows: DEC-7018 (audio phase 2: the TR-808 emulated from its circuit diagrams), DEC-7774 (the circuit reference and the writer's brief: the name synth808, the drum map, the accent's threshold, the 22 controllers), DEC-7788 (the build's provenance), DEC-7154 and DEC-7767 (how synth303, the family before it, was integrated, which synth808's integration follows), DEC-6453 (an instrument's best-known interface is adopted; ttxaudio defines one only where none exists), DEC-6461 (the names), DEC-6464 and DEC-6473 (every synthesizer answers reset all controllers alike, by RP-015), DEC-6428 and DEC-7017 (the clean-room rules).

No web page was fetched and no reference program was opened for this document.

## 2. Terms

- **synth808.** ttxaudio's analogue drum machine of eleven voice circuits. In identifiers it is written `synth808`.
- **The instrument modelled.** The Roland TR-808 Rhythm Composer. It is named in this document only where a source is cited or the panel is described.
- **Circuit.** One of the eleven voice circuits: bass drum, snare drum, low tom, mid tom, high tom, rim shot, hand clap, cowbell, cymbal, open hi-hat and closed hi-hat. Each sounds one hit at a time.
- **Drum.** One of the sixteen sounds the circuits make: the eleven circuits' own, and for the five circuits with a switch the sound of its other position (low, mid and high conga, claves, maracas).
- **Hit.** One strike of a circuit, which then dies away by itself.
- **Knob.** One of the 22 controls of synth808's panel. **Controller** is a MIDI control change's controller number, 0 to 127. **Value** is its data byte, 0 to 127.
- **Patch.** The positions of all 22 knobs. On the wire it is the 22 bytes of section 7.
- **Bank.** The set of patches a synth808 sound plays from, chosen among by program change. How a bank is stored and named is the architecture document's.
- **Counted as ignored.** A message the instrument does not act on adds one to a count and changes nothing else. Nothing is an error. It is what the architecture calls "passed over and counted".

## 3. What the instrument modelled is (facts, not requirements)

The instrument is eleven analogue voice circuits, all of which can sound at once, each struck by a trigger pulse from the instrument's sequencer and dying away by itself; there is no note to hold (Specification, sections 2 and 4 to 12). Five circuits have a switch that turns them into a second drum: the three toms into congas, the rim shot into the claves, the hand clap into the maracas. The cowbell, the cymbal and the two hi-hats share six square-wave oscillators that run all the time (section 9); a closed hi-hat cuts an open one short (section 11). The panel has a LEVEL knob for each voice or pair, the bass drum's TONE and DECAY, the snare's TONE and SNAPPY, a TUNING knob for each tom and conga pair, the cymbal's TONE and DECAY, the open hi-hat's DECAY, ACCENT LEVEL and MASTER VOLUME. Its sequencer marks a step accented or not, and an accented step strikes every circuit of the step with a higher trigger, whose height ACCENT LEVEL sets (section 2). The sequencer, its patterns, its clock and its tempo are no part of synth808: whatever writes the notes is the sequencer.

---

## 4. The channel messages

**S808-1. The messages synth808 acts on.** synth808 MUST act on exactly these MIDI 1.0 channel messages, and on no other: note off (status `0x8n`) and note on (status `0x9n`) of a key of the drum map (S808-3); control change (status `0xBn`) of the 22 panel controllers of S808-12, of controllers 7, 64, 120, 121 and 123 to 127 (S808-8, S808-9), and of the parameter number controllers 6, 38, 96, 97, 98, 99, 100 and 101 (S808-6); program change (status `0xCn`); and pitch bend (status `0xEn`). A note of any other key, every other channel message (polyphonic key pressure, channel pressure, a control change of any controller not named) and every system exclusive message MUST be counted as ignored and MUST change nothing in the instrument.
- Reason: These are the messages that the instrument's trigger, accent and panel can act on, with those of the common layer every synthesizer takes (MIDI-9, MIDI-84 to MIDI-92).
- Source: synth808's source, `engine.rs` (`Synth808::event`, `control_change`), `midi.rs` and `interface.rs` (`accepts`, `takes_controller`). MIDI-9, MIDI-10.
- Verification: `tests/synth808_interface.rs`, `dec_7774_accepts_agrees_with_the_receiver_for_every_status_controller_and_key`; `tests/synth808_playing.rs`, `dec_7774_messages_out_of_range_and_of_no_kind_it_takes_are_counted_and_change_nothing` and `dec_7774_each_key_strikes_its_own_circuit_and_an_unmapped_key_is_counted`; `tests/synth808_patch.rs`, `dec_7774_controllers_that_move_no_control_are_counted_as_ignored`.

**S808-2. Channels.** synth808 MUST act on a channel message alike whatever its channel (0 to 15): the sixteen channels are one instrument and one panel.
- Reason: A synth808 sound holds one drum machine, whose circuits all sound at once, so there is nothing a second channel could address (MIDI-67, MIDI-68: the channel map of a one-part family). A General MIDI file's drums on channel 10 play it as they are.
- Source: synth808's source, `midi.rs` ("Every channel is the one instrument: each message is taken as if on channel 0").
- Verification: `tests/synth808_interface.rs`, `dec_7774_every_channel_plays_the_one_instrument`.

**S808-3. The drum map.** A note on of velocity 1 to 127 MUST strike the drum its key names in this table, the General MIDI percussion key map, and a note on of any other key MUST be counted as ignored:

| Keys (General MIDI's names) | Drum | Circuit |
|---|---|---|
| 35 Acoustic Bass Drum, 36 Bass Drum 1 | bass drum | bass drum |
| 37 Side Stick | rim shot | rim shot |
| 38 Acoustic Snare, 40 Electric Snare | snare drum | snare drum |
| 39 Hand Clap | hand clap | hand clap |
| 41 Low Floor Tom, 43 High Floor Tom | low tom | low tom |
| 42 Closed Hi-Hat, 44 Pedal Hi-Hat | closed hi-hat | closed hi-hat |
| 45 Low Tom, 47 Low-Mid Tom | mid tom | mid tom |
| 46 Open Hi-Hat | open hi-hat | open hi-hat |
| 48 Hi-Mid Tom, 50 High Tom | high tom | high tom |
| 49 Crash Cymbal 1, 51 Ride Cymbal 1, 57 Crash Cymbal 2, 59 Ride Cymbal 2 | cymbal | cymbal |
| 56 Cowbell | cowbell | cowbell |
| 62 Mute Hi Conga | high conga | high tom |
| 63 Open Hi Conga | mid conga | mid tom |
| 64 Low Conga | low conga | low tom |
| 70 Maracas | maracas | hand clap |
| 75 Claves | claves | rim shot |

A key of a switched pair MUST set that circuit's switch for its hit: a high conga strikes the high tom's circuit as a conga, and a high tom struck after it strikes the same circuit as a tom.
- Reason: The General MIDI percussion map is the most widely used assignment of drums to keys (DEC-6453, DEC-6465); the paired tom, snare, hi-hat and cymbal keys are those General MIDI files use. The instrument's switches are panel switches set by hand, but a score that plays a tom and a conga in one bar must be able to name each.
- Source: synth808's source, `patch.rs` (`drum_of_key`, `Drum`, `Circuit`); DEC-7774 item 6.
- Verification: `tests/synth808_playing.rs`: `dec_7774_the_drum_map_is_the_briefs_general_midi_table`, `dec_7774_each_key_strikes_its_own_circuit_and_an_unmapped_key_is_counted`, `dec_7774_each_hit_sets_its_circuits_switch_even_while_the_other_rings`.

**S808-4. Accent.** A note on of velocity 100 to 127 MUST strike its drum accented, and a velocity of 1 to 99 plain. Within each of those two bands the velocity MUST NOT change the sound. Each note carries its own accent. An accented hit's trigger rises with ACCENT LEVEL (S808-12) from about the plain hit's at the knob's anticlockwise end to the instrument's full accent at its clockwise end, as the simulated trigger bus does; a plain hit's trigger MUST NOT depend on ACCENT LEVEL.
- Reason: The instrument's sequencer marks a step accented or not and has nothing between; 100 is the threshold synth303 takes (synth303.md, S303-3), so that one score accents both alike. The instrument has one accent for every circuit of a step; with MIDI every note says its own.
- Source: synth808's source, `patch.rs` (`ACCENT_VELOCITY`), `law.rs` (`trigger_millivolts`, `voicing_millivolts`); Specification, section 2; Validation, the trigger and accent bus. DEC-7774 items 5 and 6.
- Verification: `tests/synth808_playing.rs`: `dec_7774_velocity_99_is_plain_and_100_is_accented_and_nothing_finer`, `dec_7774_the_trigger_levels_follow_accent_level_as_the_validation_simulates`, `dec_7774_accent_level_sets_the_accented_hits_height_and_not_the_plain_ones`.

**S808-5. A hit, a second hit, and note off.** A hit MUST sound until its circuit has died away by itself, whatever comes after it but all sound off (S808-9) and a closed hi-hat's cut of an open one (S808-11). A circuit struck again while it sounds MUST be struck again without being emptied first: a bass drum struck while it rings rings on with the new stroke added. A note off, and a note on of velocity 0, of a key of the drum map MUST change nothing; of another key they are counted as ignored.
- Reason: A struck drum is not held; the instrument's circuits are struck and decay by themselves, and a second trigger adds to what the circuit holds.
- Source: synth808's source, `engine.rs` (`event`, `strike`). MIDI-88.
- Verification: `tests/synth808_playing.rs`: `dec_7774_note_off_and_velocity_0_change_nothing`, `dec_7774_a_bass_drum_struck_twice_keeps_ringing`.

**S808-6. Pitch bend and the parameter numbers.** synth808 MUST take a pitch bend and its range as MIDI-90 and MIDI-91 require of every synthesizer (the 14-bit number centred on 8,192; the range set by registered parameter number 0 through controllers 101, 100, 6, 38, 96 and 97, 200 cents before any such message and at most 2,400), and MUST NOT change any drum's sound by them: no circuit has a pitch a bend moves. A data entry, increment or decrement while no parameter, a non-registered parameter (controllers 99 and 98) or a registered parameter other than 0 is selected MUST change nothing and MUST be counted as ignored.
- Reason: The common layer keeps the bend and its range for every family that plays notes (MIDI-9); the instrument has no bender.
- Source: synth808's source, `interface.rs` (`BEND_RANGE_CENTS`, `MOST_BEND_RANGE_CENTS`, `CONFIG`), `midi.rs`, `engine.rs` (`event`: "Pitch bend changes nothing"). MIDI-76, MIDI-90, MIDI-91.
- Verification: `tests/synth808_interface.rs`, `dec_7774_a_data_entry_to_no_bend_range_is_passed_over`; `tests/synth808_playing.rs`, `dec_7774_the_common_layers_messages_change_nothing_a_drum_has`.

**S808-7. Pressure and system exclusive.** synth808 MUST NOT act on polyphonic key pressure, on channel pressure or on any system exclusive message: each is counted as ignored.
- Reason: The instrument has no pressure and no system exclusive message.
- Source: synth808's source, `midi.rs` ("synth808 takes no system exclusive").
- Verification: The tests of S808-1.

**S808-8. MASTER VOLUME, controller 7.** On a control change of controller 7, synth808 MUST set a gain on its output, after the eleven circuits are summed, from the value, 0 (silent) to 127 (full), by the volume law every ttxaudio synthesizer shares (MIDI-82, MIDI-92), moving to its new place over 256 output samples. Before any controller 7 arrives the value is 127. It is no part of a patch.
- Reason: The instrument's MASTER VOLUME is the one gain after its mixer, which is what controller 7 is in every synthesizer.
- Source: synth808's source, `engine.rs` (`control_change`, the volume gain); `analog/volume.rs`, shared by all the analogue synthesizers. MIDI-82, MIDI-92.
- Verification: `tests/synth808_mix.rs`, `dec_7774_controller_7_is_the_master_volume_after_the_mix`.

**S808-9. The common layer's controllers.** synth808 MUST act on these control changes with the one behaviour section 11.1 of `midi-architecture.md` sets for every synthesizer, as a drum machine can:
1. controller 64, the sustain pedal (MIDI-87): kept, down at values 64 to 127 and up at 0 to 63, and changing nothing a circuit has, since no hit is held;
2. controller 120, all sound off (MIDI-86): the sound is taken out over 256 output samples (5.3 milliseconds), within the 1,024 that MIDI-86 allows, and every circuit then emptied; the pedal, every controller and the panel are left where they are; a message that arrives while the sound is on its way out is taken, in order, when it has gone;
3. controller 121, reset all controllers (MIDI-84, RP-015), on every channel and whatever its value: it sets the pitch bend to its centre, the sustain pedal up and the parameter number selection of S808-6 to none; it leaves controller 7's volume, the program, the bend range, all 22 knobs and every sounding hit as they are;
4. controllers 123 (all notes off), 124, 125, 126 and 127 (the mode messages; MIDI-85, MIDI-89): whatever its value, each changes nothing a circuit has, since no hit is held.
- Reason: They are needed by every ttxaudio sound, and the owner requires every synthesizer to behave the same way for them (DEC-6464); a struck drum has no note for a pedal or all notes off to hold or release.
- Source: synth808's source, `engine.rs` (`control_change`), `midi.rs`. MIDI-84 to MIDI-89; DEC-6464.
- Verification: `tests/synth808_playing.rs`: `dec_7774_all_sound_off_fades_empties_and_the_next_hit_sounds_from_rest`, `dec_7774_messages_during_all_sound_off_are_taken_after_it`, `dec_7774_the_common_layers_messages_change_nothing_a_drum_has`.

**S808-10. Program change.** On a program change, synth808 MUST take its data byte, 0 to 127, as the number of a patch in bank index 0 of the sound and MUST set all 22 knobs to that patch (S808-16). Controller 7's volume, the pitch bend and its range, the pedal and every sounding hit are left as they are; a hit sounding goes on under the new knobs. If the bank holds no patch of that number, synth808 MUST set the panel to the default patch (S808-14) and count the program change as ignored (MIDI-59); if the patch's bytes are no patch, it MUST set the default patch and count the patch as refused (MIDI-63). Until a first program change arrives the panel is at patch 0 of the bank, or at the default patch if the bank lacks patch 0 or it is refused (MIDI-61). synth808 has no bank select: controllers 0 and 32 are counted as ignored (MIDI-64), so of the 1 to 10 banks a sound may name (MIDI-57) only the first is reached.
- Reason: The instrument has no memory for sounds; a bank of patches reached by program change is how every ttxaudio synthesizer recalls a panel.
- Source: synth808's source, `patch.rs` (`bank_patch`) and `midi.rs`. MIDI-57, MIDI-59, MIDI-61, MIDI-63, MIDI-64.
- Verification: `tests/synth808_patch.rs`: `dec_7774_a_bank_of_1_to_128_patches_is_built_checked_and_read_by_program_change`, `dec_7774_the_receiver_takes_a_faulty_or_missing_program_as_the_rules_say`, `dec_7774_a_program_change_sounds_as_its_22_control_changes`.

**S808-11. The closed hi-hat cuts the open hi-hat.** A closed hi-hat struck while an open hi-hat sounds MUST cut the open hi-hat short, as a fade with a time constant of about 47 milliseconds, as the simulated circuit does.
- Reason: It is how the instrument's two hi-hats share a pair of transistors, and how a drummer's hi-hat sounds.
- Source: Specification, section 11; Validation, the hi-hats; synth808's source, `hats.rs`.
- Verification: `tests/synth808_voices.rs`, `dec_7774_the_closed_hat_cuts_the_open_hat_as_a_47_to_54_ms_fade`.

## 5. The panel

**S808-12. The 22 knobs and their controllers.** synth808 MUST have exactly these 22 knobs, each moved by the controller given, and each also the byte of the patch given (S808-16):

| Patch byte | Knob | Controller |
|---|---|---|
| 0 | BD LEVEL | 20 |
| 1 | BD TONE | 21 |
| 2 | BD DECAY | 22 |
| 3 | SD LEVEL | 23 |
| 4 | SD TONE | 24 |
| 5 | SD SNAPPY | 25 |
| 6 | LT/LC LEVEL | 26 |
| 7 | LT/LC TUNING | 27 |
| 8 | MT/MC LEVEL | 28 |
| 9 | MT/MC TUNING | 29 |
| 10 | HT/HC LEVEL | 30 |
| 11 | HT/HC TUNING | 31 |
| 12 | RS/CL LEVEL | 85 |
| 13 | CP/MA LEVEL | 86 |
| 14 | CB LEVEL | 87 |
| 15 | CY LEVEL | 88 |
| 16 | CY TONE | 89 |
| 17 | CY DECAY | 90 |
| 18 | OH LEVEL | 102 |
| 19 | OH DECAY | 103 |
| 20 | CH LEVEL | 104 |
| 21 | ACCENT LEVEL | 105 |

A knob's value is its rotation, 0 to 127: 0 fully anticlockwise, 127 fully clockwise, and every knob gives more of what it names clockwise. How each rotation becomes a level, a tone, a decay or a tuning is the engine's, from the instrument's circuit (`law.rs`).
- Reason: The knobs are the instrument's panel, MASTER VOLUME apart (S808-8). The controllers are ttxaudio's own (section 10 item 3): they lie in the ranges MIDI 1.0 leaves undefined (20 to 31, 85 to 90, 102 to 105), so that none is one the common layer or any other synthesizer's adopted interface acts on.
- Source: Specification, sections 4 to 12 (the panel); synth808's source, `patch.rs` (`CONTROLLERS`, `byte`). DEC-7774 item 6.
- Verification: `tests/synth808_patch.rs`: `dec_7774_the_patch_is_the_panels_22_knobs_on_the_briefs_controllers`, `dec_7774_each_panel_controller_moves_its_own_knob_and_no_other`; `tests/synth808_mix.rs`: `dec_7774_each_level_knob_turns_its_circuit_up_on_its_a_law`, `dec_7774_decay_and_tuning_knobs_go_up_clockwise`, `dec_7774_tone_and_snappy_knobs_go_their_ways_clockwise`.

**S808-13. A knob moves at once.** A control change of a knob MUST take effect at once, on the next sample, for every hit that sounds and every hit after it. Control changes are applied in the order and at the times the block gives them (MIDI-5, MIDI-35), and two instruments given the same events at the same times MUST give the same samples, however the rendering is divided into calls.
- Reason: The instrument's knobs set its circuits' parts directly. A knob turned under a sounding drum may click; whether that matters is the owner's listening (the engine's TODO-7786).
- Source: synth808's source, `engine.rs` (`control_change`, `Settings`).
- Verification: `tests/synth808_playing.rs`, `dec_7774_the_same_samples_come_however_the_render_calls_are_cut`.

**S808-14. The default patch.** An instrument that has been given no patch, and an instrument whose patch is missing or refused, MUST stand at this patch: every LEVEL knob and ACCENT LEVEL at 127, and every TONE, DECAY, SNAPPY and TUNING knob at 64. Its 22 bytes are `127, 64, 64, 127, 64, 64, 127, 64, 127, 64, 127, 64, 127, 127, 127, 127, 64, 64, 127, 64, 127, 127`.
- Reason: It is how the service notes set the panel for their table of each voice's sound: the levels fully clockwise and the other knobs at 12 o'clock (Service notes, page 14; Specification, section 13).
- Source: synth808's source, `patch.rs` (`Patch::DEFAULT`).
- Verification: `tests/synth808_patch.rs`, `dec_7774_the_patch_is_the_panels_22_knobs_on_the_briefs_controllers`.

## 6. Levels

**S808-15. The mix and its level.** The eleven circuits MUST be summed each at its own simulated output level, through one fixed output gain chosen so that every circuit struck at once at full accent, every LEVEL knob fully clockwise, does not reach the output's limiter. A drum played alone is then far below full scale: an unaccented bass drum peaks near −31 dBFS.
- Reason: The instrument's mixer resistors are not legible (Specification, open question 11), so each circuit enters the mix at the level its simulated circuit gives. The gain is the owner's to judge by ear (the engine's TODO-7786); a louder gain with the limiter is the alternative.
- Source: synth808's source, `engine.rs` (`OUTPUT_GAIN`).
- Verification: `tests/synth808_mix.rs`, `dec_7774_nothing_reaches_the_limiter_with_every_voice_struck_at_full_accent`.

## 7. What a synth808 patch is

**S808-16. The patch: 22 bytes in the panel's order.** A synth808 patch MUST be exactly 22 bytes, in the order of S808-12's table, each a knob's value from 0 to 127. The patch carries no status byte, no controller number, no name and no length. A receiver MUST accept every 22 bytes within that range and MUST set the panel from them as the control changes of S808-17 would, all at one instant; 22 bytes of which any is above 127, and bytes of any other length, are not a patch, and the instrument then stands at the default patch (S808-14) and the fault is counted (MIDI-63).
- Reason: A sound of the instrument is where its 22 knobs stand, and nothing more.
- Source: synth808's source, `patch.rs` (`Patch`, `from_bytes`, `to_bytes`, `PatchFault`) and `interface.rs` (`pack_patch`, `check_patch`).
- Verification: `tests/synth808_patch.rs`: `dec_7774_every_valid_patch_reads_back_as_its_own_bytes`, `dec_7774_bytes_of_any_other_length_are_no_patch`, `dec_7774_a_knob_above_127_is_no_patch_and_the_fault_names_its_byte_and_value`; the fuzz target `synth808`.

**S808-17. The same patch as control changes.** The sequence of 22 control changes that a patch stands for MUST be, in the patch's byte order, `0xBn, controller, value` for each byte, where `controller` is S808-12's for that byte and `value` is the byte. A sender that wishes to set the whole panel in a stream without a bank MAY send that sequence; after the last of them the panel equals the patch.
- Reason: So that a panel can be set inline, at one tick of one block, where no bank is wanted.
- Source: synth808's source, `interface.rs` (`patch_messages`).
- Verification: `tests/synth808_patch.rs`, `dec_7774_a_program_change_sounds_as_its_22_control_changes`.

**S808-18. What synth808 needs of the bank and of a block.** (a) A bank image is of the fixed-patch form of MIDI-56: 1 to 128 patches of 22 bytes each, back to back, patch k at byte `k × 22`: at most 2,816 bytes, within the 16,384 of MIDI-55. A bank whose length is 0, more than 2,816 or not a multiple of 22, or any of whose patches is no patch, is refused by the sender's check. (b) A program change's data byte is the patch's number in bank index 0 (S808-10). (c) No synth808 message is longer than three bytes; a whole panel as control changes (S808-17) is 22 events, well within a block's bounds (MIDI-30, MIDI-31).
- Reason: The architecture specifies the bank and the block; these are synth808's figures within them.
- Source: synth808's source, `interface.rs` (`build_bank`, `check_bank`, `MOST_BANK_IMAGE_BYTES`). MIDI-55, MIDI-56.
- Verification: `tests/synth808_patch.rs`: `dec_7774_a_bank_of_1_to_128_patches_is_built_checked_and_read_by_program_change`, `dec_7774_a_partial_patch_and_a_bad_byte_are_refused`.

## 8. The restatement and a lost block

**S808-19. synth808's restatement.** Not carried: it concerns the host application's layer, not the device.

**S808-20. After a lost block.** When the receiver tells synth808 that input was lost (MIDI-102), synth808 MUST lift the sustain pedal and set the parameter number selection to none, and MUST leave the panel, the pitch bend, its range, controller 7's volume and every sounding hit as they are.
- Reason: A lost block may have held hits or control changes, which cannot be known; a hit already struck rings on as a struck drum does.
- Source: synth808's source, `midi.rs` (`lost`).
- Verification: `tests/synth808_interface.rs`, `dec_7774_a_lost_block_lifts_the_pedal_and_clears_the_selection_and_the_drums_ring_on`.

## 9. What is read and played

**S808-21. The readable fields.** synth808's readable fields are these 22 fields of its patch as it stands, a field's number being its place in this table, never reused or reordered:

| Number | Field | Range |
|---|---|---|
| 0 | `bd_level` | 0 to 127 |
| 1 | `bd_tone` | 0 to 127 |
| 2 | `bd_decay` | 0 to 127 |
| 3 | `sd_level` | 0 to 127 |
| 4 | `sd_tone` | 0 to 127 |
| 5 | `sd_snappy` | 0 to 127 |
| 6 | `lt_level` | 0 to 127 |
| 7 | `lt_tuning` | 0 to 127 |
| 8 | `mt_level` | 0 to 127 |
| 9 | `mt_tuning` | 0 to 127 |
| 10 | `ht_level` | 0 to 127 |
| 11 | `ht_tuning` | 0 to 127 |
| 12 | `rs_level` | 0 to 127 |
| 13 | `cp_level` | 0 to 127 |
| 14 | `cb_level` | 0 to 127 |
| 15 | `cy_level` | 0 to 127 |
| 16 | `cy_tone` | 0 to 127 |
| 17 | `cy_decay` | 0 to 127 |
| 18 | `oh_level` | 0 to 127 |
| 19 | `oh_decay` | 0 to 127 |
| 20 | `ch_level` | 0 to 127 |
| 21 | `accent` | 0 to 127 |

Each reads the knob's byte as a control change last moved it, or as the patch last set has it, a program's read from the sound's bank. Every channel is the one instrument, so every part reads the same.
- Reason: The fields are the patch's bytes, so that what a rule reads is what a patch writes.
- Source: synth808's source, `interface/parameters.rs` (`PARAMETERS`, `read_parameter`).

**S808-22. The meter.** The envelope the meter follows MUST be, for synth808, the circuit struck last while it sounds: its stage is always decay, its level the height its output's follower holds, scaled to 0 to 255, and the voice count the number of circuits sounding, 0 to 11. When the circuit struck last has died away the meter is idle at level 0 while it still counts any other circuit sounding; when every circuit has died away it is idle with a count of 0. Every part reads the same.
- Reason: A struck drum has no attack, sustain or release a key controls; the newest hit is what the meter shows, and the count says how busy the machine is.
- Source: synth808's source, `engine.rs` (`Synth808::meter`).
- Verification: `tests/synth808_playing.rs`, `dec_7774_the_meter_follows_the_circuit_struck_last_within_its_ranges`.

**S808-23. The local sound.** A hit given before a block MUST be heard within that block's first 40 samples, and every circuit struck at once MUST render a device buffer in less than the buffer's own time.
- Reason: The viewer must hear a hit at once.
- Verification: `tests/synth808_hits.rs`: `a_hit_sounds_within_the_first_samples_of_its_block`, `every_circuit_struck_at_once_renders_within_the_buffers_time`.

## 10. What ttxaudio defines itself

The instrument modelled has no interface to adopt beyond the General MIDI percussion key map (S808-3), so each of these is ttxaudio's own (DEC-6453, DEC-7774 item 6):

1. That synth808 is played by MIDI at all, on the common layer of every synthesizer.
2. That a key of a switched pair sets the circuit's switch for its hit (S808-3).
3. The 22 controllers of the panel (S808-12).
4. The accent as a note on of velocity 100 or more, each note its own (S808-4).
5. That pitch bend, the pedal and all notes off are kept and change no drum (S808-6, S808-9).
6. The patch's 22 bytes and their order (S808-16), the default patch (S808-14), and one bank of at most 128 patches reached by program change (S808-10, S808-18).
7. That a moved knob takes effect at once (S808-13).
8. The mix's output gain (S808-15).
9. The names of the readable fields and the meter (S808-21, S808-22).

What is left out of the instrument: its sequencer, its patterns, its tempo and its clock; its trigger outputs, its separate voice outputs and its sync.

## 11. What is built

Built in the engine on the branch `synth808` and merged with it: the instrument; the interface module; the readable fields and the meter; the fuzz target over the patch, the bank, the event lists and the fields.

## 12. Open questions for the owner

1. **The accent's threshold.** Velocity 100 is an own choice shared with synth303. A lower threshold makes accents easier to play from a keyboard and harder to avoid.
2. **The switched pairs on keys.** A conga key sets the tom circuit's switch for its hit; the instrument sets it by hand for a whole pattern. A tom and a conga on one circuit cannot sound at once, as on the instrument.
3. **The output level** (S808-15) is low by design; the owner's listening decides it (the engine's TODO-7786).
4. **The field and controller names**: a field's number is never reused. Nothing is deployed yet.
