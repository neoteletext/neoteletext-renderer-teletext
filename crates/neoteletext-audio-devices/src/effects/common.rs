//! The controllers every effect family shares
//! (`neoteletext-common/docs/audio/effects.md` at ad429e1, section 3), with
//! their laws and slews. Every number follows MIDI-78: 20 to 25 are coarse
//! controllers MIDI 1.0 leaves undefined (MIDI 1.0 4.2, Table III), each used
//! as one controller of 128 values, so their fine partners 52 to 57 are never
//! used; 7, 120, 121 and 123 keep MIDI-9's meaning.
//!
//! | Controller | Setting | Law | At start |
//! |---|---|---|---|
//! | 7 | Return level, before the channel's own gain | MIDI-82's square law and slew | 127 |
//! | 20 to 23 | Input level from channel 0 to 3 | MIDI-82's square law and slew | 0 |
//! | 24 | Take mask: bit `n` takes channel `n`'s direct path | the low four bits | 0, a send |
//! | 25 | Mix, the wet share of an insert | dry `min(1, 2(1 − m))`, wet `min(1, 2m)`, `m = v ÷ 127`, slewed as 7 | 127, wet only |
//! | 120 | All sound off: the memory emptied behind a 5 ms fade | MIDI-9 | |
//! | 121 | Reset all controllers: no setting of the effect | MIDI-9, RP-015 | |
//! | 123 | All notes off: the vocoder's carrier | MIDI-9 | |

use super::{CHANNEL_MASK, CHANNELS, scale};
use crate::SAMPLE_RATE;
use crate::analog::volume::{VolumeGain, wanted};
use crate::midi::DATA_MAX;
use crate::midi::common::VOLUME_ONE_Q28;

/// The return level (MIDI-9's channel volume, MIDI-82's law).
pub const RETURN_LEVEL: u8 = crate::midi::controller::VOLUME;
/// The input level from channel 0; channel `n`'s is this plus `n`.
pub const INPUT_LEVEL_FIRST: u8 = 20;
/// The input level from the last channel.
pub const INPUT_LEVEL_LAST: u8 = 23;
// One controller for each channel.
const _: () = assert!((INPUT_LEVEL_LAST - INPUT_LEVEL_FIRST) as usize + 1 == CHANNELS);
/// The take mask.
pub const TAKE_MASK: u8 = 24;
/// The mix.
pub const MIX: u8 = 25;
/// All sound off.
pub const ALL_SOUND_OFF: u8 = crate::midi::controller::ALL_SOUND_OFF;
/// Reset all controllers.
pub const RESET_ALL_CONTROLLERS: u8 = crate::midi::controller::RESET_ALL_CONTROLLERS;
/// All notes off.
pub const ALL_NOTES_OFF: u8 = crate::midi::controller::ALL_NOTES_OFF;
/// The first of the mode messages, which each act as all notes off
/// (MIDI-9, MIDI-71): omni off, omni on, mono on and poly on.
const FIRST_MODE_MESSAGE: u8 = crate::midi::controller::OMNI_OFF;
/// Local control, never carried (MIDI-8).
const LOCAL_CONTROL: u8 = crate::midi::controller::LOCAL_CONTROL;
/// The first controller a family takes for itself (effect-path.md section 3,
/// MIDI-78 rule 5: 102 to 119 are undefined single controllers).
pub const FAMILY_FIRST: u8 = 102;

/// The return level and mix at start: the controllers' top.
const AT_TOP: u8 = DATA_MAX;

/// Milliseconds of the fade around an all sound off.
///
/// Source: effect-path.md section 3 ("emptied behind a 5 ms fade").
const FADE_MS: u32 = 5;
/// Milliseconds in a second.
const MS_PER_SECOND: u32 = 1_000;
/// Samples of the fade: 240 at 48,000 Hz.
pub const FADE_SAMPLES: u32 = SAMPLE_RATE * FADE_MS / MS_PER_SECOND;
const _: () = assert!(FADE_SAMPLES == 240);
/// The fade's step a sample, Q28, rounded up so that it arrives in
/// [`FADE_SAMPLES`] steps.
const FADE_STEP: i32 = VOLUME_ONE_Q28.cast_unsigned().div_ceil(FADE_SAMPLES).cast_signed();

/// What a control change asks of the effect beyond the common settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    /// A common setting, set.
    Applied,
    /// All sound off: the memory is to be emptied behind the fade, which
    /// has begun.
    AllSoundOff,
    /// Reset all controllers: the kernel's to reset what it resets.
    ResetAllControllers,
    /// All notes off: the kernel's carrier, if it has one.
    AllNotesOff,
    /// A value above 127, or local control, which is never carried
    /// (MIDI-8): passed over.
    PassedOver,
    /// No common controller: the family's own.
    Family,
}

/// Where the fade around an all sound off stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fade {
    /// No fade: the output at its full.
    Steady,
    /// Fading out, to empty the memory at its foot.
    Out,
    /// Fading back in from the emptied memory.
    In,
}

/// A setting's controller value and the gain it asks for, Q28, with the
/// gain on its way there: the law is computed when the control changes,
/// and the slew each sample.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Setting {
    /// The controller's value, 0 to 127.
    value: u8,
    /// The gain the value asks for, Q28.
    wanted: i32,
    /// The gain as it stands.
    gain: VolumeGain,
}

impl Setting {
    /// A setting at `value` whose gain, `wanted`, stands there already.
    const fn at(value: u8, wanted: i32) -> Self {
        Self { value, wanted, gain: VolumeGain::at(wanted) }
    }

    /// The setting moved to `value`, asking for `wanted`: slewed there
    /// once the effect sounds, and standing there at once before, when
    /// there is nothing yet to click.
    fn set(&mut self, value: u8, wanted: i32, sounding: bool) {
        self.value = value;
        self.wanted = wanted;
        if !sounding {
            self.gain = VolumeGain::at(wanted);
        }
    }

    /// The gain of the next sample.
    fn next(&mut self) -> i32 {
        self.gain.towards(self.wanted)
    }

    /// Whether the gain stands where the value asks.
    fn settled(&self) -> bool {
        self.gain.now() == self.wanted
    }

    /// Whether an input at this level is silence whatever its taps hold.
    const fn deaf(&self) -> bool {
        self.value == 0 && self.gain.now() == 0
    }
}

/// The common settings of one effect, and their gains as they stand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Common {
    /// Each channel's input level, MIDI-82's law.
    levels: [Setting; CHANNELS],
    /// The take mask, the low four bits of controller 24.
    take: u8,
    /// The mix's dry gain; its value is the mix's.
    dry: Setting,
    /// The mix's wet gain; its value is the mix's.
    wet: Setting,
    /// The return level, MIDI-82's law.
    return_level: Setting,
    /// The fade around an all sound off.
    fade: Fade,
    /// The fade's gain, Q28.
    fade_gain: i32,
    /// Whether a sample has been rendered: before it, a setting (the
    /// setup's) stands at once.
    sounding: bool,
}

impl Default for Common {
    fn default() -> Self {
        Self::new()
    }
}

/// The dry and wet gains of mix value `mix`, Q28 (effect-path.md section 3):
/// `min(1, 2 (1 − m))` and `min(1, 2 m)` for `m = mix ÷ 127`, so both are
/// full at 64 and the middle keeps the source's level. It divides, so it
/// is computed when the control changes.
fn mix_gains(mix: u8) -> (i32, i32) {
    let mix = i64::from(mix.min(DATA_MAX));
    let top = i64::from(DATA_MAX);
    let one = i64::from(VOLUME_ONE_Q28);
    let share = |part: i64| {
        let doubled = part.saturating_mul(2).saturating_mul(one).checked_div(top).unwrap_or(one);
        i32::try_from(doubled.min(one)).unwrap_or(VOLUME_ONE_Q28)
    };
    (share(top.saturating_sub(mix)), share(mix))
}

impl Common {
    /// The settings at an effect's start: every input level 0, so that
    /// it hears nothing until told what to hear; no take, a send; mix 127,
    /// wet only; return level 127. The gains stand where the settings do:
    /// the start is the channel's own fade (effect-path.md section 2 item 1),
    /// not a slew.
    #[must_use]
    pub fn new() -> Self {
        let (dry, wet) = mix_gains(AT_TOP);
        Self {
            levels: [Setting::at(0, 0); CHANNELS],
            take: 0,
            dry: Setting::at(AT_TOP, dry),
            wet: Setting::at(AT_TOP, wet),
            return_level: Setting::at(AT_TOP, wanted(AT_TOP)),
            fade: Fade::Steady,
            fade_gain: VOLUME_ONE_Q28,
            sounding: false,
        }
    }

    /// Takes a control change of `controller` to `value`, and says what it
    /// asks beyond the common settings. A level set for the effect's own
    /// channel or a higher one is kept and has no effect, since the taps
    /// of those are silence (effect-path.md section 3). A gain set before the
    /// first sample is rendered (by the setup) stands at once; after,
    /// it slews (MIDI-82, MIDI-83).
    pub fn control(&mut self, controller: u8, value: u8) -> Taken {
        if value > DATA_MAX || controller == LOCAL_CONTROL {
            return Taken::PassedOver;
        }
        let sounding = self.sounding;
        match controller {
            RETURN_LEVEL => self.return_level.set(value, wanted(value), sounding),
            INPUT_LEVEL_FIRST..=INPUT_LEVEL_LAST => {
                if let Some(level) = self.levels.get_mut(usize::from(controller.saturating_sub(INPUT_LEVEL_FIRST))) {
                    level.set(value, wanted(value), sounding);
                }
            }
            // Values above 15 keep their low four bits.
            TAKE_MASK => self.take = value & CHANNEL_MASK,
            MIX => {
                let (dry, wet) = mix_gains(value);
                self.dry.set(value, dry, sounding);
                self.wet.set(value, wet, sounding);
            }
            ALL_SOUND_OFF => {
                self.fade = Fade::Out;
                return Taken::AllSoundOff;
            }
            RESET_ALL_CONTROLLERS => return Taken::ResetAllControllers,
            ALL_NOTES_OFF | FIRST_MODE_MESSAGE.. => return Taken::AllNotesOff,
            _ => return Taken::Family,
        }
        Taken::Applied
    }

    /// Channel `channel`'s input level, 0 to 127, as its controller was
    /// last set; 0 past the channels.
    #[must_use]
    pub fn level(&self, channel: usize) -> u8 {
        self.levels.get(channel).map_or(0, |level| level.value)
    }

    /// The take mask: the channels whose direct path the effect takes
    /// (effect-path.md section 2 item 3). The caller's mix passes over the bits of
    /// the effect's own channel and the higher ones.
    #[must_use]
    pub const fn take(&self) -> u8 {
        self.take
    }

    /// The mix, 0 to 127.
    #[must_use]
    pub const fn mix(&self) -> u8 {
        self.wet.value
    }

    /// The return level, 0 to 127.
    #[must_use]
    pub const fn return_level(&self) -> u8 {
        self.return_level.value
    }

    /// The channels the effect hears: those whose input level is set, or
    /// whose gain has not yet slewed to nothing.
    #[must_use]
    pub fn hearing(&self) -> u8 {
        (0_u32..)
            .zip(&self.levels)
            .filter(|(_, level)| !level.deaf())
            .fold(0, |mask, (channel, _)| mask | 1_u8.checked_shl(channel).unwrap_or(0))
    }

    /// Whether channel `channel`'s input is silence whatever its taps
    /// hold: its level is 0 and its gain is there.
    #[must_use]
    pub fn deaf_to(&self, channel: usize) -> bool {
        self.levels.get(channel).is_none_or(Setting::deaf)
    }

    /// Whether channel `channel`'s level gain stands where its level asks.
    #[must_use]
    pub fn level_settled(&self, channel: usize) -> bool {
        self.levels.get(channel).is_none_or(Setting::settled)
    }

    /// Channel `channel`'s input for one sample of its tap, `signal`: the
    /// tap at the level's gain, which moves on one sample.
    pub fn input(&mut self, channel: usize, signal: i32) -> i32 {
        self.levels.get_mut(channel).map_or(0, |level| scale(signal, level.next()))
    }

    /// One sample of output from the dry path (the taken channels' inputs,
    /// summed) and the kernel's wet sound: each at the mix's gain, then the
    /// return level, then the fade; every gain moves on one sample.
    pub fn output(&mut self, dry: i32, wet: i32) -> i32 {
        self.sounding = true;
        let dry = scale(dry, self.dry.next());
        let wet = scale(wet, self.wet.next());
        let returned = scale(dry.saturating_add(wet), self.return_level.next());
        self.fade_gain = match self.fade {
            Fade::Steady => VOLUME_ONE_Q28,
            Fade::Out => self.fade_gain.saturating_sub(FADE_STEP).max(0),
            Fade::In => {
                let gain = self.fade_gain.saturating_add(FADE_STEP).min(VOLUME_ONE_Q28);
                if gain == VOLUME_ONE_Q28 {
                    self.fade = Fade::Steady;
                }
                gain
            }
        };
        scale(returned, self.fade_gain)
    }

    /// Whether the fade of an all sound off has reached its foot: the
    /// memory is to be emptied now, and the fade turned back
    /// ([`Common::faded_in`]).
    #[must_use]
    pub fn faded_out(&self) -> bool {
        self.fade == Fade::Out && self.fade_gain == 0
    }

    /// The memory was emptied: the output fades back in.
    pub fn faded_in(&mut self) {
        if self.faded_out() {
            self.fade = Fade::In;
        }
    }

    /// Whether a fade is under way, in or out.
    #[must_use]
    pub fn fading(&self) -> bool {
        self.fade != Fade::Steady
    }

    /// Whether every gain stands where its setting asks and no fade is
    /// under way.
    #[must_use]
    pub fn settled(&self) -> bool {
        !self.fading()
            && self.dry.settled()
            && self.wet.settled()
            && self.return_level.settled()
            && self.levels.iter().all(Setting::settled)
    }
}
