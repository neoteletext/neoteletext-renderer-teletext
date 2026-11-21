//! synth303: one voice of an oscillator's sawtooth or square wave into a
//! four-pole diode ladder filter and an amplifier, with an envelope that
//! sweeps the filter, an accent and a slide, rendered from MIDI messages
//! to 16-bit mono samples at 48,000 Hz.
//!
//! Which instrument it models is said in
//! `neoteletext-common/docs/audio/synthesizers.md`.
//!
//! # The instrument
//!
//! - **Oscillator.** One, at one volt an octave, a little sharp at the
//!   bottom of its range and flat at the top as the circuit is
//!   ([`law::TRACKING`]). Its sawtooth falls and is restored in an
//!   instant; its square wave is made from the sawtooth by one
//!   transistor, so its duty depends on the pitch, from 64 % at 23 Hz to
//!   35 % at 740 Hz, and its top falls while it is high. TUNING moves the
//!   pitch 700 cents either way.
//! - **Filter.** The diode ladder
//!   ([`DiodeLadder`](crate::analog::diode::DiodeLadder)): 24 dB an
//!   octave, with the instrument's capacitors, its lowest about half the
//!   others. The amplifier that reads it loads it and is coupled through
//!   capacitors, so the filter passes little below 50 Hz; the resonance
//!   path has three coupling capacitors more, which with the reader's
//!   make a second, low resonance near 8 Hz. RESONANCE never brings it to
//!   oscillation, and takes less hold the lower the cutoff. The filter
//!   does not follow the keyboard.
//! - **Cutoff.** An antilog converter: CUT OFF FREQ sets a current, and
//!   ENV MOD how much of the main envelope multiplies it, lowering the
//!   cutoff at rest as it raises the sweep.
//! - **Main envelope.** Each gate charges it in 1.3 ms; DECAY sets its
//!   fall, 174 ms to 2.4 s to a tenth, and an accented note's is always
//!   the shortest.
//! - **Accent.** On an accented note the envelope also reaches the
//!   amplifier, which makes the note louder, and the filter through a
//!   capacitor that RESONANCE smooths and that successive accents charge
//!   higher each time.
//! - **Amplifier.** A gate starts the note 4 ms later, at a level that
//!   falls over seconds while the key is held, and ends it 16 ms after
//!   the key is up.
//! - **Slide.** A key that goes down while another is held moves the
//!   pitch to it with a lag of 22 ms, with no new gate.
//!
//! # How it is played
//!
//! The instrument has neither keyboard nor MIDI: its own sequencer plays
//! it, and that sequencer is not part of this (its timing, six clocks to
//! a sixteenth with the gate on for three and a half, is for whatever
//! writes the notes). It is played here as a monophonic MIDI instrument
//! on the common layer of every synthesizer (`midi-architecture.md`,
//! MIDI-84 to MIDI-92), with these choices of its own:
//!
//! - **Accent** is a note on of velocity [`law::ACCENT_VELOCITY`] or
//!   more.
//! - **Slide** is legato: a note on while another key is held, as the
//!   sequencer holds its gate over a slid step. Controller 65, the
//!   portamento switch, on, makes every note slide from the last.
//! - **The panel** is eight controllers ([`patch::CONTROLLERS`]), and a
//!   patch their eight bytes ([`Patch`]); a program change takes patch
//!   `program` of the sound's one bank, patches of eight bytes back to
//!   back.
//! - **Pitch bend** has a range of two semitones until registered
//!   parameter 0 sets another.
//!
//! [`midi::Midi`] is the instrument the receiver plays. Its codec in the
//! audio profile is to be 20, the next free
//! ([`crate::midi::family::SYNTH303`]); the audio crate does not yet know
//! it.
//!
//! # Whose work this is
//!
//! It is written under the clean-room procedure of DEC-6428 and DEC-7017,
//! from the specification filed with the instrument's documents (Roland's
//! service notes and schematic, Stinchcombe's analysis of the filter,
//! Whittle's measurements, Civolani and Fontana's equations of the diode
//! ladder) and the circuit simulations made from the schematic, with no
//! code and no table from any emulator or plugin. Each constant names its
//! source where it is defined, in [`law`] and [`patch`].
//!
//! # What is not here, or is weaker than the instrument
//!
//! - **The filter's calibration is this model's own**, by the service
//!   notes' procedure, and stands 8 semitones below the simulations'
//!   ([`law::CUTOFF_SERIES`] says why).
//! - **The amplifier is a plain multiplier** by its control current: the
//!   chip's own curve and input range are in no document.
//! - **The ladder's diodes and pairs are ideal and matched**, at one
//!   temperature; the filter's output amplifier bends as one pair.
//! - **The oscillator's waveforms are the ideal ones** but for the square
//!   wave's duty, height and falling top; the sawtooth's reset time is in
//!   its tracking alone.
//! - **The potentiometers' tapers are assumed**, as the simulations
//!   assumed them.
//! - **The accent's diode is a straight line**, and the junctions its
//!   current ends in are fixed drops.
//! - **Mix in, the headphone amplifier and the output's tone** are left
//!   out.

pub mod law;
pub mod midi;
pub mod patch;
mod voice;

pub use patch::{PATCH_BYTES, Patch, PatchFault, Waveform};
pub use voice::{OUTPUT_GAIN, Probe, Synth303};
