//! What the server needs of synth106 and synth60, with no synthesis: the
//! devices' core's interface (`neoteletext_audio_devices::synth106::interface`: the
//! panel, its system exclusive messages, its patches and banks, which
//! messages each model takes, its settings, and the part's state as the
//! instrument plays it), and beside it the tracker that adds to that state
//! what a sender keeps for its restatement (S106-40; MIDI-93 to MIDI-99;
//! `server.md`, SRV-68, SRV-69), and the reader of its fields for a page's
//! rules (RULE-29).

use crate::midi::common::{CENTS_PER_SEMITONE, Common, Selected};
use crate::midi::{
    Banks, CHANNEL_MASK, ChannelMessage, DATA_MAX, Message, Outcome, PITCH_BEND_CENTRE, RPN_PITCH_BEND_SENSITIVITY,
    controller, status,
};

pub use neoteletext_audio_devices::synth106::interface::*;

/// The part's state as the instrument plays it: the devices' core's.
type Part = neoteletext_audio_devices::synth106::interface::Tracker;

/// The last message that set the bend range (S106-26, S106-40 item 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RangeBy {
    /// Neither: two semitones.
    Default,
    /// Controller 87, with its semitones.
    Controller(u8),
    /// Registered parameter 0.
    Registered,
}

/// The state of a synth106 or synth60 part as a sender keeps it (MIDI-93,
/// MIDI-94; S106-10, S106-40): the part as the instrument plays it (the
/// panel, the live controls and the common layer's controllers), and
/// beside it the program last chosen, whether the panel has moved since or
/// came inline, and the message that last set the bend range. Its size is
/// fixed: one part.
#[derive(Clone, Debug)]
pub struct Tracker {
    part: Part,
    /// The last program chosen, or `None` before any.
    program: Option<u8>,
    /// Whether the panel has moved since that program change, or its last
    /// patch came inline (S106-40 item 2).
    moved: bool,
    range_by: RangeBy,
    /// Whether the last of start, continue and stop taken was stop
    /// (S106-40 item 5, MIDI-93): synth60's transport, which only a stop
    /// is restated for.
    stopped: bool,
}

impl Tracker {
    /// A part as a fresh instrument holds it, at its default patch until
    /// [`Tracker::start`] reads its bank.
    #[must_use]
    pub fn new(model: Model) -> Self {
        Self { part: Part::new(model), program: None, moved: false, range_by: RangeBy::Default, stopped: false }
    }

    /// The model.
    #[must_use]
    pub const fn model(&self) -> Model {
        self.part.model()
    }

    /// The panel as it stands.
    #[must_use]
    pub const fn panel(&self) -> &Patch {
        self.part.panel()
    }

    /// The live controls as they stand: the arpeggiator and portamento.
    #[must_use]
    pub const fn live(&self) -> &Live {
        self.part.live()
    }

    /// The program last chosen, or `None` before any.
    #[must_use]
    pub const fn program(&self) -> Option<u8> {
        self.program
    }

    /// The common layer's state, on channel 0, which every channel's
    /// messages are taken on (S106-2).
    #[must_use]
    pub const fn common(&self) -> &Common {
        self.part.common()
    }

    /// The panel at the sound's start: program 0 of bank index 0, or the
    /// default where it is missing or faulty (MIDI-61, S106-10).
    pub fn start(&mut self, banks: &Banks<'_>) -> Outcome {
        self.moved = false;
        self.part.start(banks)
    }

    /// Input was lost (MIDI-102, S106-40): the pedal up and no parameter
    /// selected; the panel stays.
    pub fn lost(&mut self) {
        self.part.lost();
    }

    /// Takes one message, in a block's order (S106-33, MIDI-35), as the
    /// instrument takes it, and keeps what its restatement needs: a
    /// program change chooses a program and the panel has not moved since;
    /// a patch, a parameter or a panel control moves it; controller 87 or
    /// registered parameter 0 sets the bend range; synth60's start,
    /// continue and stop set its transport.
    pub fn take(&mut self, message: &Message<'_>, banks: &Banks<'_>) -> (Outcome, Effect) {
        let (outcome, effect) = self.part.take(message, banks);
        match (message, effect) {
            (Message::Channel(message), Effect::Panel) if message.kind() == status::PROGRAM_CHANGE => {
                self.program = Some(message.data1);
                self.moved = false;
            }
            (Message::Channel(message), Effect::BendRange(_)) => {
                self.range_by = if message.kind() == status::CONTROL_CHANGE && message.data1 == panel::BEND_RANGE {
                    RangeBy::Controller(bend_semitones(message.data2))
                } else {
                    RangeBy::Registered
                };
            }
            (_, Effect::Panel) => self.moved = true,
            (_, Effect::RealTime(byte)) => match byte {
                status::STOP => self.stopped = true,
                status::START | status::CONTINUE => self.stopped = false,
                _ => {}
            },
            _ => {}
        }
        (outcome, effect)
    }

    /// Gives the part's restatement to `out`, on `channel` (S106-40,
    /// MIDI-93, MIDI-95), in this order: the program change of the last
    /// program chosen (0 if none has been); where the panel has moved since
    /// or came inline, the whole panel as one function type `30` message
    /// and on synth60 its three control changes; the bend range where it is
    /// not two semitones, by the message that last set it; then pitch bend,
    /// controller 7, controller 1 and hold where each is not at rest; then
    /// the settings no patch holds where each is not at its value before
    /// any message, in ascending order of controller number (synth106's
    /// portamento, 5 and 65; synth60's arpeggio, 102 to 106), and on
    /// synth60 a stop where the last of start, continue and stop was stop
    /// (S106-40 item 5, as amended by DEC-7910). Held notes, the timing
    /// clocks and a start are not restated (MIDI-93).
    pub fn restate(&self, channel: u8, out: &mut dyn FnMut(Message<'_>)) {
        let channel = channel & CHANNEL_MASK;
        let cc = |number: u8, value: u8| {
            Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, channel, number, value))
        };
        let program = self.program.unwrap_or(0);
        out(Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, channel, program, 0)));
        if self.moved {
            let mut bytes = [0u8; MOST_PATCH_BYTES];
            let length = pack_patch(self.part.model(), self.part.panel(), program, channel, &mut bytes);
            out(Message::SystemExclusive(bytes.get(1..PATCH_MESSAGE_BYTES).unwrap_or(&[])));
            for &[_, number, value] in bytes.get(PATCH_MESSAGE_BYTES..length).unwrap_or(&[]).as_chunks::<3>().0 {
                out(cc(number, value));
            }
        }
        let state = self.part.common().channel(0);
        if state.bend_range_cents != DEFAULT_BEND_RANGE_CENTS {
            match self.range_by {
                RangeBy::Controller(semitones) => out(cc(panel::BEND_RANGE, bend_range_value(semitones))),
                RangeBy::Registered | RangeBy::Default => {
                    let range = state.bend_range_cents;
                    let byte = |value: u16| u8::try_from(value).unwrap_or(DATA_MAX).min(DATA_MAX);
                    out(cc(controller::RPN_COARSE, 0));
                    out(cc(controller::RPN_FINE, 0));
                    out(cc(controller::DATA_ENTRY, byte(range / CENTS_PER_SEMITONE)));
                    out(cc(controller::DATA_ENTRY_FINE, byte(range % CENTS_PER_SEMITONE)));
                    // The sequence leaves registered parameter 0 selected;
                    // where the part has none selected, the null number
                    // puts that back (MIDI-76, MIDI-93).
                    if state.selected != Selected::Registered(RPN_PITCH_BEND_SENSITIVITY) {
                        out(cc(controller::RPN_COARSE, DATA_MAX));
                        out(cc(controller::RPN_FINE, DATA_MAX));
                    }
                }
            }
        }
        if state.bend != PITCH_BEND_CENTRE {
            let seven = u16::from(DATA_MAX);
            let low = u8::try_from(state.bend & seven).unwrap_or(0);
            let high = u8::try_from((state.bend >> 7) & seven).unwrap_or(0);
            out(Message::Channel(ChannelMessage::new(status::PITCH_BEND, channel, low, high)));
        }
        if state.volume != DATA_MAX {
            out(cc(controller::VOLUME, state.volume));
        }
        if state.modulation != 0 {
            out(cc(controller::MODULATION, state.modulation));
        }
        if state.sustain {
            out(cc(controller::SUSTAIN, DATA_MAX));
        }
        self.restate_live(channel, out);
        if self.stopped {
            out(Message::RealTime(status::STOP));
        }
    }

    /// The settings no patch holds that are not at their value before any
    /// message, each as the control change that sets it, in ascending
    /// order of controller number (S106-40 item 5).
    fn restate_live(&self, channel: u8, out: &mut dyn FnMut(Message<'_>)) {
        let model = self.part.model();
        let mut moved = [ChannelMessage::new(status::CONTROL_CHANGE, channel, 0, 0); MOST_LIVE_SETTINGS];
        let mut count: usize = 0;
        let table = parameters(model);
        for number in (0..table.len()).filter_map(|number| u16::try_from(number).ok()) {
            let (Some(now), Some(before)) =
                (live_parameter(model, self.live(), number), live_parameter(model, &Live::DEFAULT, number))
            else {
                continue;
            };
            if now == before {
                continue;
            }
            let Ok(messages) = setting_messages(model, channel, number, now) else { continue };
            for message in messages.iter() {
                if let Message::Channel(message) = message
                    && let Some(place) = moved.get_mut(count)
                {
                    *place = message;
                    count = count.saturating_add(1);
                }
            }
        }
        let moved = moved.get_mut(..count).unwrap_or(&mut []);
        moved.sort_unstable_by_key(|message| message.data1);
        for message in moved.iter() {
            out(Message::Channel(*message));
        }
    }
}

/// The most settings no patch holds of either model: synth60's arpeggio's
/// five (S106-42); synth106's portamento has two (S106-41).
const MOST_LIVE_SETTINGS: usize = 5;

/// The present value of field `number` (RULE-29): the panel's, or a live
/// control's. Every channel is the one part (S106-2), so there is no part
/// number. `None` for a number past the model's table.
#[must_use]
pub fn read_parameter(tracker: &Tracker, number: u16) -> Option<i32> {
    if is_live(tracker.model(), number) {
        live_parameter(tracker.model(), tracker.live(), number)
    } else {
        parameter(tracker.model(), tracker.panel(), number)
    }
}
