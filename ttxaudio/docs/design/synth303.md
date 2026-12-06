ttxaudio's design document for synth303.

Carried from the device design document of 6 December 2026 (source commit 968a475), cut to the device.

# synth303: the programming interface

**Purpose.** This document specifies how synth303 is played and programmed: every MIDI message it takes, what each does, what a synth303 patch is, and how each value becomes a position of a control of synth303's panel. It is the basis for implementing synth303's part of the synthesizer protocols.

**Scope.** synth303 only: the instrument that models the Roland TB-303. The form of a block and the behaviours common to every synthesizer belong to the architecture document, `midi-architecture.md` in this folder; this document states what synth303 needs of them and refers to it by requirement number (MIDI-n). The sound of the instrument (its oscillator, filter, envelopes and accent) is not specified here: it is the engine's, judged against the circuit simulations filed with the instrument's documents (DEC-7018, DEC-7076).

**Status.** Written on 22 November 2026 from the engine as built on its branch `synth303` (`crates/ttxaudio-devices/src/synth303/`), by the session that integrated it (DEC-7154, awaiting the owner's confirmation). Every requirement below states what that code does.

**There is no adopted interface.** DEC-6453 has each instrument programmed as its best-known existing interface does it, and lets ttxaudio define something only where nothing exists. The instrument modelled has no MIDI, no keyboard and no memory for sounds: its own sequencer plays it, and a sound is where its knobs and its one switch stand (section 3). No interface of a later instrument is among the documents filed. So every choice of this interface that is not MIDI 1.0's own or the common layer's (MIDI-84 to MIDI-92) is ttxaudio's, and section 10 lists them all.

---

## 1. Sources

All files are under `synthesizer-reference/tb-303/`.

| Short name here | File | What it is used for |
|---|---|---|
| **Specification** | `specification.md` | The fact sheet of the instrument (DEC-7018, the emulation track's stage 2): each circuit block, its components and values, each fact cited to the filed documents. The panel's controls (its section 1), TUNING (section 3), the slide (sections 2 and 8), the accent (section 7), VOLUME (section 10). |
| **Service notes** | `manuals/roland-tb-303-service-notes-first-edition-1982-02-19.pdf` | Roland's service notes, the specification's first source. |
| **Owner's manual** | `manuals/roland-tb-303-owners-manual.pdf` | The panel as its player sees it, and how the instrument's sequencer plays accent and slide. |
| **synth303's source** | `crates/ttxaudio-devices/src/synth303/`: `patch.rs`, `midi.rs`, `voice.rs`, `law.rs` and `interface.rs`, as they stood on 22 November 2026 on the branch `synth303` | What is built: the patch, the controllers, the messages taken, the laws. Each constant there names its own source. |
| **Architecture** | `midi-architecture.md` in this folder | The block, the bank, the common behaviours of every synthesizer (its section 11.1, MIDI-84 to MIDI-92) and every bound; cited as MIDI-n. Where the two documents differ, it governs. |

The filed MIDI standards (the MIDI 1.0 Detailed Specification 4.2, rdm SRC-6469, and Recommended Practice RP-015, rdm SRC-6468) are described in `midi-architecture.md`, section 1.5. This document rests on them only through the architecture's requirements, which cite them.

Decisions this document follows: DEC-7018 (audio phase 2: the TB-303 emulated from its circuit diagrams; the name synth303), DEC-7076 (the filter follows the circuit simulation above the knob's range), DEC-7154 (the integration: the interface module, the readable fields), DEC-6453 (an instrument's best-known interface is adopted; ttxaudio defines one only where none exists), DEC-6461 (the names), DEC-6464 and DEC-6473 (every synthesizer answers reset all controllers alike, by RP-015), DEC-6428 and DEC-7017 (the clean-room rules).

No web page was fetched and no reference program was opened for this document.

## 2. Terms

- **synth303.** ttxaudio's monophonic bass synthesizer of one oscillator and a diode ladder filter. In identifiers it is written `synth303`.
- **The instrument modelled.** The Roland TB-303. It is named in this document only where a source is cited or the panel is described.
- **Panel control.** One knob or the one switch of synth303's panel. synth303 has eight: TUNING, CUT OFF FREQ, RESONANCE, ENV MOD, DECAY, ACCENT, the WAVEFORM switch and VOLUME.
- **Controller.** A MIDI control change's controller number, 0 to 127. **Value** is its data byte, 0 to 127.
- **Patch.** The positions of all eight panel controls. On the wire it is the eight bytes of section 7.
- **Bank.** The set of patches a synth303 sound plays from, chosen among by program change. How a bank is stored and named is the architecture document's.
- **Gate.** What the instrument's sequencer holds on while a note sounds. A new gate starts both envelopes; a slide moves the pitch under a gate that stays on.
- **Counted as ignored.** A message the instrument does not act on adds one to a count and changes nothing else. Nothing is an error. It is what the architecture calls "passed over and counted".

## 3. What the instrument modelled is (facts, not requirements)

The instrument is one voice: an oscillator giving a sawtooth or a square wave, a four-pole diode ladder low-pass filter, an amplifier, one envelope that sweeps the filter and one that shapes the loudness. It has six knobs for the sound (TUNING, CUT OFF FREQ, RESONANCE, ENV MOD, DECAY, ACCENT), a WAVEFORM switch and a VOLUME knob (Specification, section 1; Owner's manual). It is played by its own sequencer, which gives each step a pitch, and may mark it accented and may mark it slid. An accented step is louder and opens the filter further; a slid step holds the gate on into the next step and moves the pitch to it with a lag (Specification, sections 2, 7 and 8). The sequencer, its patterns and its timing are no part of synth303: whatever writes the notes is the sequencer.

---

## 4. The channel messages

**S303-1. The messages synth303 acts on.** synth303 MUST act on exactly these MIDI 1.0 channel messages, and on no other: note off (status `0x8n`); note on (status `0x9n`); control change (status `0xBn`) of the eight panel controllers of S303-15, of controller 65 (S303-14), of controllers 7, 64, 120, 121 and 123 to 127 (S303-8, S303-9, S303-11), and of the registered parameter number controllers 6, 38, 96, 97, 98, 99, 100 and 101 (S303-6); program change (status `0xCn`); and pitch bend (status `0xEn`). Every other channel message (polyphonic key pressure, channel pressure, a control change of any controller not named) and every system exclusive message MUST be counted as ignored and MUST change nothing in the instrument.
- Reason: These are the messages that the instrument's panel and its sequencer's two marks can act on, with those of the common layer every synthesizer takes (MIDI-9, MIDI-84 to MIDI-92).
- Source: synth303's source, `voice.rs` (`event`, `control_change`), `midi.rs` and `interface.rs` (`accepts`). MIDI-9, MIDI-10.
- Verification: `tests/synth303_playing.rs`, `messages_out_of_range_and_of_no_kind_it_takes_are_counted_and_change_nothing`; `tests/synth303_patch.rs`, `controllers_that_move_no_control_are_counted_as_ignored` and `the_receivers_controllers_move_the_panel_and_system_exclusive_is_passed_over`. A test of `interface::accepts` against the instrument, message by message, is owed (section 11).

**S303-2. Channels.** synth303 MUST act on a channel message alike whatever its channel (0 to 15): the sixteen channels are one voice and one panel.
- Reason: A synth303 sound holds one monophonic instrument, so there is nothing a second channel could address (MIDI-67, MIDI-68: the channel map of a one-part family).
- Source: synth303's source, `midi.rs` ("Every channel is the one panel: each message is taken as if on channel 0").
- Verification: A test plays the same score on each of the sixteen channels and checks identical samples (owed, section 11).

**S303-3. Note on, and the accent.** On a note on whose velocity is 1 to 127, synth303 MUST take the key (data byte 1, 0 to 127) as pressed, under the rules of section 5. A velocity of 100 to 127 MUST make the note accented; a velocity of 1 to 99 MUST make it plain. Within each of those two bands the velocity MUST NOT change the sound. A note on whose velocity is 0 MUST be taken as a note off of that key (MIDI-88).
- Reason: The instrument's sequencer marks a step accented or not, and has nothing between; a keyboard has only how hard a key is struck. 100 is the first velocity of the loudest quarter of the range, above what a keyboard played evenly sends.
- Source: synth303's source, `law.rs` (`ACCENT_VELOCITY`, own choice); Specification, section 7, for what an accent does. MIDI-88.
- Verification: `tests/synth303_voice.rs` holds the accent's loudness and sweep to the circuit simulation; a test that velocities 1 and 99 give identical samples, and 100 and 127, is owed (section 11).

**S303-4. Note off.** On a note off, synth303 MUST take the key as released, under the rules of section 5. The release velocity MUST NOT change the sound.
- Reason: The instrument has no release velocity.
- Source: synth303's source, `voice.rs` (`event`).
- Verification: `tests/synth303_playing.rs`, `the_newest_key_sounds_and_a_released_one_hands_back_to_the_one_still_held`.

**S303-5. The pitch of a key.** With TUNING at its centre and the pitch bend at its centre, key 45 MUST sound 110 Hz, and every other key the pitch the instrument's oscillator gives for a control voltage one twelfth of a volt a key from it: a little sharp at the bottom of its range and flat at the top, as the simulated circuit is, and not the equal-tempered pitch exactly. TUNING (S303-15) MUST move the pitch 700 cents either way along a straight line, nothing at its centre, value 64.
- Reason: The oscillator's tracking is part of the instrument's sound, and the emulation is judged against the circuit (DEC-7018). The anchor, the A of 110 Hz at key 45, is the note the service notes tune the oscillator at.
- Source: synth303's source, `law.rs` (`PITCH_KEY`, `PITCH`, `TRACKING`, `TUNING_CENTS`), each with its own source in the Specification (section 3) and the filed simulation of the oscillator.
- Verification: `tests/synth303_pitch.rs`: `every_key_of_the_simulations_range_sounds_its_simulated_pitch`, `keys_beyond_the_simulations_range_keep_the_ends_error`, `tuning_moves_the_pitch_700_cents_either_way_along_a_linear_track`.

**S303-6. Pitch bend and its range.** On a pitch bend, synth303 MUST form the 14-bit number `data byte 2 × 128 + data byte 1`, whose centre is 8,192 (MIDI-91), and MUST move the oscillator's pitch by `(number − 8,192) ÷ 8,192` of the bend range either way. The range MUST be set as MIDI-90 requires of every synthesizer, by registered parameter number 0: controllers 101 and 100 select a registered parameter and controllers 99 and 98 a non-registered one (MIDI-76); while registered parameter 0 is selected, controller 6 sets the range's semitones and clears its cents, controller 38 sets its cents, and controllers 96 and 97 raise and lower it by one cent, not below 0. The range is limited to 2,400 cents: a larger value MUST be set to 2,400. Before any such message the range MUST be 200 cents. A data entry, increment or decrement while no parameter, a non-registered parameter or a registered parameter other than 0 is selected MUST change nothing and MUST be counted as ignored. A program change and a reset all controllers MUST NOT change the range.
- Reason: The instrument has no bender, so the range is ttxaudio's own: two semitones is what a MIDI receiver assumes before registered parameter 0 says otherwise, and two octaves the most that is commonly asked.
- Source: synth303's source, `interface.rs` (`BEND_RANGE_CENTS`, `MOST_BEND_RANGE_CENTS`, `CONFIG`) and `midi.rs`. MIDI-76, MIDI-90, MIDI-91.
- Verification: `tests/synth303_pitch.rs`: `the_pitch_bend_moves_two_semitones_either_way_and_reset_all_controllers_centres_it`, `registered_parameter_0_sets_the_bends_range`.

**S303-7. Pressure and system exclusive.** synth303 MUST NOT act on polyphonic key pressure, on channel pressure or on any system exclusive message: each is counted as ignored.
- Reason: The instrument has no pressure and no documented system exclusive message.
- Source: synth303's source, `midi.rs` ("synth303 takes no system exclusive").
- Verification: The tests of S303-1.

**S303-8. Volume, controller 7.** On a control change of controller 7, synth303 MUST set a gain on its output from the value, 0 (silent) to 127 (full), by the volume law that every ttxaudio synthesizer shares (MIDI-82, MIDI-92), moving to its new place over at most 256 output samples. This gain is separate from the panel's VOLUME knob (S303-15, controller 80) and multiplies with it. Before any controller 7 arrives the value is 127.
- Reason: The architecture makes controller 7, in every synthesizer, a gain on the part's output separate from any volume of the patch, so that a patch's own volume and a performance's fades do not overwrite one another.
- Source: synth303's source, `voice.rs`; `analog/volume.rs`, shared by all the analogue synthesizers. MIDI-82, MIDI-92.
- Verification: `tests/synth303_control_sweep.rs`.

**S303-9. The common layer's controllers.** synth303 MUST act on these control changes with the one behaviour section 11.1 of `midi-architecture.md` sets for every synthesizer:
1. controller 64, the sustain pedal (MIDI-87): down at values 64 to 127, up at 0 to 63; while it is down a released key's note is held, and when it goes up every note so held is released;
2. controller 120, all sound off (MIDI-86): the sound is taken out over at most 256 output samples, within the 1,024 that MIDI-86 allows, and the voice then emptied; the pedal, every controller and the panel are left where they are; a message that arrives while the sound is on its way out is taken, in order, when it has gone;
3. controller 121, reset all controllers (MIDI-84, RP-015), on every channel and whatever its value: it sets the pitch bend to its centre, the sustain pedal up, the slide switch, controller 65, off, and the parameter number selection of S303-6 to none; it leaves controller 7's volume, the program, the bend range and all eight panel controls as they are;
4. controllers 123 (all notes off), 124, 125, 126 and 127 (the mode messages; MIDI-85, MIDI-89): whatever its value, each releases every key that is held, as a note off of each would, and does nothing else; a pedal that is down still holds the note.
- Reason: They are needed by every ttxaudio sound, and the owner requires every synthesizer to behave the same way for them (DEC-6464). Controller 65 is one of the pedals RP-015 sets to 0 by name, and synth303's slide switch carries that pedal's own meaning, as synthD's GLIDE switch does (DEC-6473). The eight panel controllers are parameters of the patch, which reset all controllers leaves (MIDI-84 item 4).
- Source: synth303's source, `voice.rs` (`control_change`). MIDI-84 to MIDI-89; DEC-6464, DEC-6473.
- Verification: `tests/synth303_playing.rs`: `the_sustain_pedal_holds_the_note_until_it_goes_up`, `all_notes_off_releases_every_key_but_what_the_pedal_holds`, `reset_all_controllers_centres_the_bend_lifts_the_pedal_and_turns_the_slide_off_and_keeps_the_rest`, `all_sound_off_silences_within_1024_samples_and_the_next_note_plays`.

**S303-10. Program change.** On a program change, synth303 MUST take its data byte, 0 to 127, as the number of a patch in bank index 0 of the sound and MUST set all eight panel controls to that patch (S303-19). The pitch bend and its range, the sustain pedal, the slide switch, controller 7's volume and the keys held are left as they are. If the bank holds no patch of that number, synth303 MUST set the panel to the default patch (S303-18) and count the program change as ignored (MIDI-59); if the patch's bytes are no patch, it MUST set the default patch and count the patch as refused (MIDI-63). Until a first program change arrives the panel is at patch 0 of the bank, or at the default patch if the bank lacks patch 0 or it is refused (MIDI-61). synth303 has no bank select: controllers 0 and 32 are counted as ignored (MIDI-64), so of the 1 to 10 banks a sound may name (MIDI-57) only the first is reached.
- Reason: The instrument has no memory for sounds; a bank of patches reached by program change is how every ttxaudio synthesizer recalls a panel.
- Source: synth303's source, `patch.rs` (`bank_patch`) and `midi.rs`. MIDI-57, MIDI-59, MIDI-61, MIDI-63, MIDI-64.
- Verification: `tests/synth303_patch.rs`: `a_bank_gives_its_patch_at_each_program_back_to_back`, `a_program_the_bank_lacks_is_passed_over_and_one_whose_bytes_are_no_patch_gives_the_default`, `a_program_change_sets_the_panel_from_the_bank_and_a_faulty_patch_gives_the_default`, `starting_with_a_faulty_program_0_gives_the_default_and_says_so`.

**S303-11. The messages are listed once.** The controllers S303-1 names are exactly: 6, 7, 16, 17, 18, 19, 38, 64, 65, 71, 74, 75, 80, 96 to 101, 120, 121 and 123 to 127. Controller 122, local control, is counted as ignored (MIDI-8).
- Reason: So that a check of messages (S303-1) and the instrument agree from one list.
- Source: synth303's source, `interface.rs` (`takes_controller`).
- Verification: The test of `interface::accepts` owed under S303-1.

## 5. The keys: one note, the newest key, and the slide

**S303-12. Note priority.** synth303 MUST sound one note at a time. While more than one key is held, the note MUST be the key that went down last. When that key is released while others are held, the note MUST pass to the newest key still held. When the last key is released (and the pedal is up) the gate goes off and the pitch stays where it was. synth303 remembers 16 held keys.
- Reason: The instrument's sequencer plays one step at a time, each replacing the last; last-note priority is what gives a keyboard that behaviour, and it is what lets a legato key slide (S303-13).
- Source: synth303's source, `voice.rs` and `analog/allocator.rs` (`HELD_KEYS`). Own choice (section 10 item 5).
- Verification: `tests/synth303_playing.rs`, `the_newest_key_sounds_and_a_released_one_hands_back_to_the_one_still_held`.

**S303-13. A new gate, and the slide by legato.** A key that goes down while no key is held and no pedal holds the note MUST start a new gate: both envelopes start, the pitch goes to the key at once, and the note is accented or not by its own velocity (S303-3). A key that goes down while another is held MUST slide: the pitch moves to the new key with the instrument's lag, a time constant of 22 milliseconds, the gate stays on, no envelope starts again, and the accent becomes the new key's. When the note passes back to a held key because the newest was released, the pitch MUST slide back the same way.
- Reason: It is how the instrument's sequencer plays a slid step: it holds the gate on over the step's end, and the pitch moves to the next step's through the slide capacitor. Overlapping keys are how a player, or a sequence written as notes, says the same thing.
- Source: Specification, sections 2 and 8 (the slide's 22 ms); synth303's source, `voice.rs` (`keys`) and `law.rs` (`SLIDE`).
- Verification: `tests/synth303_playing.rs`: `a_key_struck_while_another_is_held_slides_to_it_with_a_22_ms_lag_and_no_new_gate`, `a_slid_key_brings_its_own_accent`, `a_key_struck_after_the_last_is_up_starts_a_new_gate_at_its_pitch`.

**S303-14. The slide switch, controller 65.** On a control change of controller 65, the portamento switch MIDI 1.0 names, synth303 MUST turn its slide switch on at values 64 to 127 and off at 0 to 63. While it is on, every new gate's pitch MUST slide from the pitch last sounded, with the lag of S303-13, as well as every legato key's. It is no part of a patch; a sound starts with it off, and reset all controllers turns it off (S303-9).
- Reason: A sequence whose notes do not overlap can then still be slid, as a step of the instrument's sequencer can.
- Source: synth303's source, `patch.rs` (`SLIDE_CONTROLLER`, `SWITCH_ON`) and `voice.rs`. Own choice (section 10 item 4).
- Verification: `tests/synth303_playing.rs`, `the_slide_switch_controller_65_slides_every_note_from_the_last`.

## 6. The panel control map

**S303-15. The eight panel controls and their controllers.** synth303 MUST have exactly these eight panel controls, each moved by the controller given, and each also the byte of the patch given (S303-19):

| Patch byte | Control | Controller | Values |
|---|---|---|---|
| 0 | TUNING | 18 | 0 to 127; 64 the centre, 700 cents either way (S303-5) |
| 1 | CUT OFF FREQ | 74 | 0 to 127 |
| 2 | RESONANCE | 71 | 0 to 127 |
| 3 | ENV MOD | 16 | 0 to 127 |
| 4 | DECAY | 75 | 0 to 127 |
| 5 | ACCENT | 17 | 0 to 127 |
| 6 | WAVEFORM | 19 | 0 to 63 the sawtooth, 64 to 127 the square wave (S303-17) |
| 7 | VOLUME | 80 | 0 to 127 |

A knob's value is its rotation: 0 fully anticlockwise, 127 fully clockwise. How each rotation becomes a pitch, a cutoff, a resonance, a depth, a time or a level is the engine's, from the instrument's circuit (`law.rs`).
- Reason: The controls are the instrument's panel. The controllers are ttxaudio's own (section 10 item 2): CUT OFF FREQ and RESONANCE take the two sound controllers whose default names MIDI 1.0 gives them, 74 (brightness) and 71 (timbre, or harmonic intensity); DECAY takes sound controller 6, 75; the rest take the general purpose controllers 16 to 19 and 80. None is one the common layer acts on.
- Source: Specification, section 1 (the panel), sections 3 and 10 (TUNING and VOLUME); synth303's source, `patch.rs` (`CONTROLLERS`).
- Verification: `tests/synth303_patch.rs`, `each_panel_controller_moves_its_own_byte_and_no_other`.

**S303-16. A control moves under a sounding note.** A control change of a panel control MUST take effect on a note that is sounding, as moving the control does on the instrument: the WAVEFORM switch at once; CUT OFF FREQ, RESONANCE, ENV MOD and VOLUME by moving to their new place over at most 1,024 samples of the output (21 milliseconds). While no note is sounding every control is at its new place at once. Control changes are applied in the order and at the times the block gives them (MIDI-5, MIDI-35), and two instruments given the same events at the same times MUST give the same samples, however the rendering is divided into calls.
- Reason: A knob is under a hand, which passes every place between two; a control change that set it in no time would step a sounding note.
- Source: synth303's source, `voice.rs` (`POT_SLEW_SHIFT`, `set_patch`; own choices).
- Verification: `tests/synth303_control_sweep.rs`; `tests/synth303_playing.rs`, `the_same_samples_come_however_the_render_calls_are_cut`.

**S303-17. The WAVEFORM switch's values.** A control change of controller 19 with a value of 64 to 127 MUST select the square wave, and with 0 to 63 the sawtooth. In a patch the switch's byte is 0 for the sawtooth and 1 for the square wave, and no other value. A sender writing the switch as a control change MUST write its canonical value: 0 for the sawtooth, 127 for the square wave.
- Reason: A switch's controller is on from 64, as MIDI 1.0's switches are; a patch's byte names the position itself.
- Source: synth303's source, `patch.rs` (`SWITCH_ON`, `controlled`, `Waveform`) and `interface.rs` (`patch_messages`).
- Verification: `tests/synth303_patch.rs`: `the_waveform_controller_is_a_switch_on_from_64`, `a_waveform_byte_other_than_0_or_1_is_no_patch`.

**S303-18. The default patch.** An instrument that has been given no patch, and an instrument whose patch is missing or refused, MUST stand at this patch: TUNING 64, CUT OFF FREQ 64, RESONANCE 64, ENV MOD 64, DECAY 64, ACCENT 64, the sawtooth, VOLUME 127. Its eight bytes are `64, 64, 64, 64, 64, 64, 0, 127`.
- Reason: Every knob at its centre is how the service notes set the panel to calibrate the oscillator, and a volume that is the instrument's whole lets controller 7 be the one fader.
- Source: synth303's source, `patch.rs` (`Patch::DEFAULT`; own choice).
- Verification: `tests/synth303_patch.rs`, `the_patch_is_the_panels_eight_bytes_in_order`.

## 7. What a synth303 patch is

**S303-19. The patch: eight bytes in the panel's order.** A synth303 patch MUST be exactly 8 bytes, in the order of S303-15's table: bytes 0 to 5 and byte 7 each a knob's value from 0 to 127, and byte 6 the WAVEFORM switch, 0 or 1. The patch carries no status byte, no controller number, no name and no length. A receiver MUST accept every 8 bytes within those ranges and MUST set the panel from them as the control changes of S303-20 would, all at one instant; 8 bytes outside those ranges, and bytes of any other length, are not a patch, and the instrument then stands at the default patch (S303-18) and the fault is counted (MIDI-63).
- Reason: A sound of the instrument is where its eight controls stand, and nothing more.
- Source: synth303's source, `patch.rs` (`Patch`, `from_bytes`, `to_bytes`, `PatchFault`) and `interface.rs` (`pack_patch`, `check_patch`).
- Verification: `tests/synth303_patch.rs`: `the_patch_is_the_panels_eight_bytes_in_order`, `every_valid_patch_reads_back_as_its_own_bytes`, `bytes_of_any_other_length_are_no_patch`, `a_knob_above_127_is_no_patch_and_the_fault_names_its_byte_and_value`; the fuzz target `synth303`.

**S303-20. The same patch as control changes.** The sequence of 8 control changes that a patch stands for MUST be, in the patch's byte order, `0xBn, controller, value` for each byte, where `controller` is S303-15's for that byte and `value` is the byte, but for the WAVEFORM switch its canonical value (S303-17). A program that wishes to set the whole panel in a stream without a bank MAY send that sequence; after the last of them the panel equals the patch.
- Reason: So that a panel can be set inline, at one tick of one block, where no bank is wanted.
- Source: synth303's source, `interface.rs` (`patch_messages`).
- Verification: A test that a patch applied at an instant equals its 8 control changes at that instant is owed (section 11).

**S303-21. What synth303 needs of the bank and of a block.** (a) A bank image is of the fixed-patch form of MIDI-56: 1 to 128 patches of 8 bytes each, back to back, patch k at byte `k × 8`: at most 1,024 bytes, within the 16,384 of MIDI-55. A bank whose length is 0, more than 1,024 or not a multiple of 8, or any of whose patches is no patch, is refused by the check. (b) A program change's data byte is the patch's number in bank index 0 (S303-10). (c) No synth303 message is longer than three bytes; a whole panel as control changes (S303-20) is 8 events, well within a block's bounds (MIDI-30, MIDI-31).
- Reason: The architecture specifies the bank and the block; these are synth303's figures within them.
- Source: synth303's source, `interface.rs` (`build_bank`, `check_bank`, `MOST_BANK_IMAGE_BYTES`). MIDI-55, MIDI-56.
- Verification: A test of `build_bank` and `check_bank` is owed (section 11).

## 8. The restatement and a lost block

**S303-22. synth303's restatement.** Not carried: it concerns the host application's layer, not the device.

**S303-23. After a lost block.** When the receiver tells synth303 that input was lost (MIDI-102), synth303 MUST release the note, lift the sustain pedal and set the parameter number selection to none, and MUST leave the panel, the slide switch, the pitch bend, its range and controller 7's volume where they stand.
- Reason: A lost block may have held a note off; it may equally have held control changes, which cannot be known, so the panel is left.
- Source: synth303's source, `midi.rs` (`lost`).
- Verification: A test is owed (section 11).

## 9. The readable fields

**S303-24. The readable fields.** synth303's readable fields are these eight fields of its patch as it stands, a field's number being its place in this table, never reused or reordered:

| Number | Field | Range |
|---|---|---|
| 0 | `tuning` | 0 to 127 |
| 1 | `cutoff` | 0 to 127 |
| 2 | `resonance` | 0 to 127 |
| 3 | `env_mod` | 0 to 127 |
| 4 | `decay` | 0 to 127 |
| 5 | `accent` | 0 to 127 |
| 6 | `waveform` | `sawtooth`, `square` |
| 7 | `volume` | 0 to 127 |

Each reads the control's byte as a control change last moved it, or as the patch last set has it. Every channel is the one instrument, so every part reads the same. The envelope the meter follows is the loudness envelope of the one voice.
- Reason: The fields are the patch's bytes, so that what a rule reads is what a patch writes.
- Source: synth303's source, `interface/parameters.rs` (`PARAMETERS`, `read_parameter`) and `voice.rs` (`meter`).
- Verification: `tests/synth303_patch.rs`, `the_meter_follows_the_one_voice`.

## 10. What ttxaudio defines itself

The instrument modelled has no interface to adopt, so each of these is ttxaudio's own (DEC-6453, DEC-7154 item 7):

1. That synth303 is played by MIDI at all, on the common layer of every synthesizer.
2. The eight controllers of the panel (S303-15) and the value bands of the WAVEFORM switch (S303-17).
3. The accent as a note on of velocity 100 or more (S303-3).
4. The slide as legato, and the slide switch on controller 65 (S303-13, S303-14).
5. Last-note priority, and 16 keys remembered (S303-12).
6. The pitch bend, its range of 200 cents and its limit of 2,400 (S303-6).
7. The patch's eight bytes and their order (S303-19), the default patch (S303-18), and one bank of at most 128 patches reached by program change (S303-10, S303-21).
8. The times over which a moved knob arrives (S303-16).
9. The names of the readable fields (S303-24).

What is left out of the instrument: its sequencer, its patterns and its clock; its MIX IN input and its headphone amplifier.

## 11. What is not built, and what is owed

Built in the engine on the branch `synth303`: the instrument, the interface module, the readable fields, and the command line's family name.

Tests owed, for the testing session: `interface::accepts` against the instrument (S303-1, S303-11); the sixteen channels (S303-2); the two velocity bands (S303-3); a patch against its control changes (S303-20); `build_bank` and `check_bank` (S303-21); a lost block (S303-23).

## 12. Open questions for the owner

1. **The accent's threshold.** Velocity 100 is an own choice. A lower threshold makes accents easier to play from a keyboard and harder to avoid.
2. **Slide by legato alone, or the switch too.** Controller 65 is there so that notes that do not overlap can slide; it could be left out, leaving legato as the one way.
3. **The field and controller names**: a field's number is never reused. Nothing is deployed yet.
