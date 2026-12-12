//! What the server needs of synth8, with no synthesis: the devices' core's
//! interface (`neoteletext_audio_devices::synth8::interface`: which messages it
//! takes and on which channels, its patch's packer and check, its bank's
//! builder and check, the VCO bend depth's reading, its patch numbers and
//! its settings), and beside it the tracker of the two halves' state and
//! the performance controls as the server writes them, with their
//! restatement (S8-29 (e); MIDI-93 to MIDI-99), and the reader of its
//! fields for a page's rules (RULE-29).

use crate::midi::common::{CENTS_PER_SEMITONE, PEDAL_DOWN};
use crate::midi::{
    Banks, CHANNEL_MASK, CHANNELS, ChannelMessage, DATA_MAX, Message, NULL_PARAMETER, PITCH_BEND_CENTRE,
    RPN_PITCH_BEND_SENSITIVITY, controller, status,
};

pub use neoteletext_audio_devices::synth8::interface::*;

/// How the VCO bend depth was last set, for its restatement (S8-29 (e)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Depth {
    /// Never: the default.
    Default,
    /// By controller 41, with its value.
    Controller(u8),
    /// By registered parameter number 0, to so many cents.
    Registered(u16),
}

/// The bytes of a parameter number as last selected on a channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Selection {
    registered: [u8; 2],
    non_registered: [u8; 2],
    /// Whether the registered number was selected last.
    registered_last: bool,
}

/// Both bytes of the null parameter number.
const NULL_BYTES: [u8; 2] = [DATA_MAX, DATA_MAX];
/// A selection of none.
const NO_SELECTION: Selection = Selection { registered: NULL_BYTES, non_registered: NULL_BYTES, registered_last: true };

impl Selection {
    /// Whether registered parameter number 0 is selected (S8-31).
    fn bend_range(self) -> bool {
        let [coarse, fine] = self.registered;
        let number = u16::from(coarse & DATA_MAX) << 7 | u16::from(fine & DATA_MAX);
        self.registered_last && number == RPN_PITCH_BEND_SENSITIVITY && number != NULL_PARAMETER
    }
}

/// One half's state as its restatement carries it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Half {
    /// The last program change, program 0 before any (MIDI-61, SRV-70).
    program: u8,
    /// Each panel control's value moved since the program change.
    moved: [Option<u8>; PATCH_BYTES],
}

const FRESH_HALF: Half = Half { program: 0, moved: [None; PATCH_BYTES] };

/// synth8's state as the server writes it (S8-29 (e); MIDI-94): each
/// half's program and the panel controls moved since, and the performance
/// controls of the whole instrument. It is of a fixed size: two halves of
/// 42 controls and sixteen channels' parameter selections.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tracker {
    halves: [Half; HALF_CHANNELS as usize],
    bend: u16,
    modulation: u8,
    portamento_time: u8,
    volume: u8,
    balance: u8,
    expression: u8,
    hold: bool,
    portamento: bool,
    depth: Depth,
    depth_cents: u16,
    selections: [Selection; CHANNELS],
    /// The settings no patch holds as they stand: the key mode, the split
    /// point and the arpeggio (S8-18, S8-32).
    live: Live,
    /// Those settings before any message: the key mode and split point
    /// the OBJECT gave (S8-18), the arpeggio's own (S8-32).
    starting: Live,
    /// Whether the last of start, continue and stop the server wrote was
    /// stop (S8-29 (e), S8-33).
    stopped: bool,
}

impl Default for Tracker {
    fn default() -> Self {
        Self::new()
    }
}

impl Tracker {
    /// synth8 as a sound starts it: both halves at program 0, every
    /// control at its start value, whole and split at key 60 as a sound
    /// without the OBJECT's extension tag 7 is (S8-18).
    #[must_use]
    pub const fn new() -> Self {
        Self::with_keys(KEY_MODE_WHOLE, SPLIT_DEFAULT)
    }

    /// synth8 as a sound whose OBJECT gives the key mode `key_mode` (0
    /// whole, 1 dual, 2 split; a larger code taken as split) and the split
    /// point `split_point` starts it (S8-18, MIDI-48): every other control
    /// at its start value.
    #[must_use]
    pub const fn with_keys(key_mode: u8, split_point: u8) -> Self {
        let mut starting = Live::DEFAULT;
        // LIVE_CONTROLLERS begins with the key mode and the split point.
        starting.values[0] = canonical(if key_mode < KEY_MODES { key_mode } else { KEY_MODES - 1 }, KEY_MODES);
        starting.values[1] = if split_point > DATA_MAX { DATA_MAX } else { split_point };
        Self {
            halves: [FRESH_HALF; HALF_CHANNELS as usize],
            bend: PITCH_BEND_CENTRE,
            modulation: 0,
            portamento_time: 0,
            volume: DATA_MAX,
            balance: BALANCE_CENTRE,
            expression: DATA_MAX,
            hold: false,
            portamento: false,
            depth: Depth::Default,
            depth_cents: BEND_DEFAULT_CENTS,
            selections: [NO_SELECTION; CHANNELS],
            live: starting,
            starting,
            stopped: false,
        }
    }

    /// The settings no patch holds as the messages taken have set them.
    #[must_use]
    pub const fn live(&self) -> &Live {
        &self.live
    }

    /// Half `part`'s program, 0 the upper and 1 the lower, and each panel
    /// control's value moved since that program change, by the control's
    /// byte of the patch; `None` for another part.
    #[must_use]
    pub fn half(&self, part: u8) -> Option<(u8, &[Option<u8>; PATCH_BYTES])> {
        self.halves.get(usize::from(part)).map(|half| (half.program, &half.moved))
    }

    /// The VCO bend depth the messages taken have set, in cents.
    #[must_use]
    pub const fn bend_depth_cents(&self) -> u16 {
        self.depth_cents
    }

    /// Takes one message the server wrote. A message synth8 does not act
    /// on changes nothing.
    pub fn take(&mut self, message: &Message<'_>) {
        if let Message::RealTime(byte) = message {
            match *byte {
                status::STOP => self.stopped = true,
                status::START | status::CONTINUE => self.stopped = false,
                _ => {}
            }
            return;
        }
        let Message::Channel(message) = message else { return };
        if accepts(&Message::Channel(*message)).is_err() {
            return;
        }
        let channel = message.channel();
        let ChannelMessage { data1, data2, .. } = *message;
        match message.kind() {
            status::PROGRAM_CHANGE => {
                if let Some(half) = self.halves.get_mut(usize::from(channel)) {
                    *half = Half { program: data1, moved: [None; PATCH_BYTES] };
                }
            }
            status::PITCH_BEND => self.bend = message.bend(),
            status::CONTROL_CHANGE => self.control(channel, data1, data2),
            _ => {}
        }
    }

    fn control(&mut self, channel: u8, number: u8, value: u8) {
        let Some(selection) = self.selections.get_mut(usize::from(channel & CHANNEL_MASK)) else { return };
        match number {
            controller::MODULATION => self.modulation = value,
            PORTAMENTO_TIME => self.portamento_time = value,
            controller::VOLUME => self.volume = value,
            BALANCE => self.balance = value,
            controller::EXPRESSION => self.expression = value,
            controller::SUSTAIN => self.hold = value >= PEDAL_DOWN,
            PORTAMENTO_SWITCH => self.portamento = value >= PEDAL_DOWN,
            KEY_MODE | SPLIT_POINT | ARPEGGIO..=ARPEGGIO_CLOCK => {
                self.live.set(number, value);
            }
            BEND_PITCH => {
                self.depth = Depth::Controller(value);
                self.depth_cents = vco_bend_cents(value);
            }
            controller::RPN_COARSE | controller::RPN_FINE => {
                if let Some(byte) = selection.registered.get_mut(usize::from(number == controller::RPN_FINE)) {
                    *byte = value;
                }
                selection.registered_last = true;
            }
            controller::NRPN_COARSE | controller::NRPN_FINE => {
                if let Some(byte) = selection.non_registered.get_mut(usize::from(number == controller::NRPN_FINE)) {
                    *byte = value;
                }
                selection.registered_last = false;
            }
            controller::RESET_ALL_CONTROLLERS => {
                // RP-015 as S8-13 item 2 lists it: on every channel.
                self.modulation = 0;
                self.expression = DATA_MAX;
                self.hold = false;
                self.bend = PITCH_BEND_CENTRE;
                self.selections = [NO_SELECTION; CHANNELS];
            }
            _ => {
                if let Some(entry) = data_entry(number, value) {
                    if selection.bend_range() {
                        self.depth_cents = bend_entry(self.depth_cents, entry);
                        self.depth = Depth::Registered(self.depth_cents);
                    }
                } else if let Some(param) = Param::of_controller(number)
                    && let Some(half) = self.halves.get_mut(usize::from(channel))
                    && let Some(place) = half.moved.get_mut(param.byte())
                {
                    *place = Some(value);
                }
            }
        }
    }

    /// Gives synth8's restatement to `out` (S8-29 (e)): on channel 1 the
    /// upper half's program change, then each panel controller moved since
    /// in ascending order of controller number (a move by controller 63
    /// as controller 62); the performance controls on channel 1, each only
    /// where it is not at its start value: pitch bend, controllers 1, 5,
    /// 7, 8, 11, 64 and 118, and the VCO bend depth as controller 41 or as
    /// registered parameter number 0 followed by the null selection, as it
    /// was last set; among them, in ascending order of controller number,
    /// controllers 111 to 117 where each is not at its value before any
    /// message, and after them all a stop where the last of start,
    /// continue and stop was stop (S8-29 (e) as amended by DEC-7910; the
    /// timing clocks and a start are never restated, MIDI-93); then the
    /// lower half's on channel 2. The server writes it whole at one tick
    /// of one block (MIDI-98).
    pub fn restate(&self, out: &mut dyn FnMut(Message<'_>)) {
        // A status of the system real-time range is the stop, which has no
        // channel or data (S8-33).
        let mut send = |status: u8, channel: u8, data1: u8, data2: u8| {
            out(if status == status::STOP {
                Message::RealTime(status)
            } else {
                Message::Channel(ChannelMessage::new(status, channel, data1, data2))
            });
        };
        for (half, channel) in self.halves.iter().zip(0u8..) {
            send(status::PROGRAM_CHANGE, channel, half.program, 0);
            for number in 0..=DATA_MAX {
                let Some(param) = Param::ALL.into_iter().find(|param| param.controller() == number) else {
                    continue;
                };
                if let Some(Some(value)) = half.moved.get(param.byte()) {
                    send(status::CONTROL_CHANGE, channel, number, *value);
                }
            }
            if channel == UPPER_CHANNEL {
                self.restate_performance(&mut send);
            }
        }
    }

    fn restate_performance(&self, send: &mut dyn FnMut(u8, u8, u8, u8)) {
        let channel = UPPER_CHANNEL;
        let seven = u16::from(DATA_MAX);
        if self.bend != PITCH_BEND_CENTRE {
            let low = u8::try_from(self.bend & seven).unwrap_or(0);
            let high = u8::try_from((self.bend >> 7) & seven).unwrap_or(0);
            send(status::PITCH_BEND, channel, low, high);
        }
        let mut cc = |number: u8, value: u8| send(status::CONTROL_CHANGE, channel, number, value);
        for (number, value, start) in [
            (controller::MODULATION, self.modulation, 0),
            (PORTAMENTO_TIME, self.portamento_time, 0),
            (controller::VOLUME, self.volume, DATA_MAX),
            (BALANCE, self.balance, BALANCE_CENTRE),
            (controller::EXPRESSION, self.expression, DATA_MAX),
            (controller::SUSTAIN, if self.hold { DATA_MAX } else { 0 }, 0),
        ] {
            if value != start {
                cc(number, value);
            }
        }
        for ((&number, &value), &start) in LIVE_CONTROLLERS.iter().zip(&self.live.values).zip(&self.starting.values) {
            if value != start {
                cc(number, value);
            }
        }
        if self.portamento {
            cc(PORTAMENTO_SWITCH, DATA_MAX);
        }
        match self.depth {
            Depth::Default => {}
            Depth::Controller(value) => cc(BEND_PITCH, value),
            Depth::Registered(cents) => {
                let semitones = u8::try_from(cents / CENTS_PER_SEMITONE).unwrap_or(DATA_MAX);
                let rest = u8::try_from(cents % CENTS_PER_SEMITONE).unwrap_or(0);
                cc(controller::RPN_COARSE, 0);
                cc(controller::RPN_FINE, 0);
                cc(controller::DATA_ENTRY, semitones);
                cc(controller::DATA_ENTRY_FINE, rest);
                cc(controller::RPN_COARSE, DATA_MAX);
                cc(controller::RPN_FINE, DATA_MAX);
            }
        }
        if self.stopped {
            send(status::STOP, channel, 0, 0);
        }
    }
}

/// The present value of field `number` of half `part`, 0 the upper and 1
/// the lower (RULE-29): the byte as last moved, or as the half's program
/// has it, a selector's the position its band selects, read from `banks`. `None` for a part past the two halves or a
/// number past the table.
#[must_use]
pub fn read_parameter(tracker: &Tracker, banks: &Banks<'_>, part: u8, number: u16) -> Option<i32> {
    if part >= HALF_CHANNELS {
        return None;
    }
    let param = param_of(number)?;
    let (program, moved) = tracker.half(part)?;
    match moved.get(param.byte()).copied().flatten() {
        Some(moved) => byte_value(number, moved),
        None => parameter(&program_patch(banks, program), number),
    }
}
