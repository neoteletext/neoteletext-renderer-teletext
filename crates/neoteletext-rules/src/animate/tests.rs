//! The animation operations, their fold and frame cycling (REQ-6526,
//! REQ-6529; ANIM-6, ANIM-14).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good and indexing into data it built to a known size"
)]

use super::*;
use crate::limits::MAX_FRAME;

const OBJECT: Target = Target::object(0x1234);

fn bytes(operation: &Operation) -> std::vec::Vec<u8> {
    let mut out = [0_u8; MAX_OPERATION_BYTES];
    let length = write(operation, &mut out).unwrap();
    out[..length].to_vec()
}

/// ANIM-6 (REQ-6529): each operation's bytes, which read back as it.
#[test]
fn each_operation_is_its_bytes() {
    let cases: [(OperationKind, &[u8]); 9] = [
        (OperationKind::Show, &[5, 2, 0x12, 0x34]),
        (OperationKind::Hide, &[6, 2, 0x12, 0x34]),
        (OperationKind::Look(2), &[7, 2, 0x12, 0x34, 2]),
        (OperationKind::Move { relative: true, x: -8, y: 300 }, &[15, 2, 0x12, 0x34, 1, 0xFF, 0xF8, 0x01, 0x2C]),
        (OperationKind::Order { layer: 255, order: -1 }, &[16, 2, 0x12, 0x34, 255, 0xFF]),
        (OperationKind::Frame(15), &[17, 2, 0x12, 0x34, 0, 15]),
        (
            OperationKind::Cycle { first: 1, last: 4, period: 3600, once: true },
            &[18, 2, 0x12, 0x34, 0, 1, 0, 4, 0x0E, 0x10, 1],
        ),
        (OperationKind::StopCycle, &[19, 2, 0x12, 0x34]),
        (OperationKind::Reset, &[20, 2, 0x12, 0x34]),
    ];
    for (kind, expected) in cases {
        let operation = Operation { target: OBJECT, kind };
        assert_eq!(bytes(&operation), expected, "{kind:?}");
        assert_eq!(read(expected), Ok((operation, expected.len())));
        // Cut short anywhere, it is short; bytes after it are the next
        // operation's.
        for length in 0..expected.len() {
            assert_eq!(read(&expected[..length]), Err(Fault::Short));
        }
        assert!(is_code(expected[0]));
    }
    assert_eq!(MAX_OPERATION_BYTES, 11);
    for code in [0, 4, 8, 14, 21] {
        assert!(!is_code(code));
        assert_eq!(read(&[code, 2, 0, 1, 0, 0, 0, 0, 0]), Err(Fault::Range("operation code")));
    }
}

/// ANIM-6 (REQ-6529): what each operation applies to, each field's
/// bounds and the reserved flag bits; `reset` may be in a group's
/// `ANIMATE` as in any other (ANIM-6).
#[test]
fn operations_are_bounded() {
    let reset = Operation { target: Target::control(1), kind: OperationKind::Reset };
    assert_eq!(reset.check(), Ok(()));
    assert_eq!(read(&[20, 2, 0, 1]).map(|read| read.0.kind), Ok(OperationKind::Reset));
    // A control takes show, hide, look and reset only.
    let [high, low] = MAX_CONTROL.to_be_bytes();
    assert_eq!(read(&[5, 1, high, low]).map(|read| read.0.target), Ok(Target::control(MAX_CONTROL)));
    let [high, low] = (MAX_CONTROL + 1).to_be_bytes();
    for refused in [
        [5, 1, high, low, 0, 0],
        [5, 1, 0, 0, 0, 0],
        [5, 2, 0, 0, 0, 0],
        [5, 0, 0, 0, 0, 0],
        [5, 3, 0, 0, 0, 0],
        [17, 1, 0, 1, 0, 0],
    ] {
        assert_eq!(read(&refused), Err(Fault::Range("operation's target")), "{refused:?}");
    }
    assert_eq!(read(&[5, 4, 0, 1]), Err(Fault::Range("operation's target")));
    assert_eq!(read(&[15, 2, 0, 1, 2, 0, 0, 0, 0]), Err(Fault::Reserved("move flags")));
    assert_eq!(read(&[18, 2, 0, 1, 0, 0, 0, 1, 0, 1, 0x80]), Err(Fault::Reserved("cycle flags")));
    for bad in [
        OperationKind::Look(4),
        OperationKind::Order { layer: 4, order: 0 },
        OperationKind::Cycle { first: 2, last: 1, period: 1, once: false },
        OperationKind::Cycle { first: 0, last: 1, period: 0, once: false },
    ] {
        let operation = Operation { target: OBJECT, kind: bad };
        assert_eq!(operation.check(), Err(Fault::Range("operation's field")), "{bad:?}");
        let mut out = [0_u8; MAX_OPERATION_BYTES];
        assert!(write(&operation, &mut out).is_err());
    }
    assert_eq!(write(&reset, &mut [0_u8; 3]), Err(Fault::Full));
    // REQ-7743 item 4: every period the record's 16 bits carry is taken,
    // the longest 65,535 ticks, and written and read back whole.
    assert_eq!(MAX_CYCLE_PERIOD, u16::MAX);
    let slowest = Operation {
        target: OBJECT,
        kind: OperationKind::Cycle { first: 0, last: 1, period: MAX_CYCLE_PERIOD, once: false },
    };
    assert_eq!(slowest.check(), Ok(()));
    let mut out = [0_u8; MAX_OPERATION_BYTES];
    let length = write(&slowest, &mut out).unwrap();
    assert_eq!(read(&out[..length]).map(|read| read.0), Ok(slowest));
}

/// ANIM-6, ANIM-14 (DEC-8346 item 1): a frame number is any the
/// operation's two bytes hold, 0 to 65,535, for `frame` and for a cycle's
/// first and last, written and read back whole.
#[test]
fn every_frame_number_the_two_bytes_hold_is_one() {
    assert_eq!(MAX_FRAME, u16::MAX);
    for kind in [
        OperationKind::Frame(16),
        OperationKind::Frame(256),
        OperationKind::Frame(MAX_FRAME),
        OperationKind::Cycle { first: 0, last: 16, period: 1, once: false },
        OperationKind::Cycle { first: 0, last: MAX_FRAME, period: 1, once: true },
        OperationKind::Cycle { first: MAX_FRAME, last: MAX_FRAME, period: 1, once: false },
    ] {
        let operation = Operation { target: OBJECT, kind };
        assert_eq!(operation.check(), Ok(()), "{kind:?}");
        let mut out = [0_u8; MAX_OPERATION_BYTES];
        let length = write(&operation, &mut out).unwrap();
        assert_eq!(read(&out[..length]).map(|read| read.0), Ok(operation), "{kind:?}");
    }
    let mut state = AnimationState::default();
    state.apply(OperationKind::Cycle { first: MAX_FRAME - 5, last: MAX_FRAME, period: 1, once: true }, (0, 0), 0);
    assert!(state.advance(10));
    assert_eq!((state.frame, state.cycle), (MAX_FRAME, None), "a cycle runs to frame 65,535 and ends there");
}

/// ANIM-6 (REQ-6529): each operation's effect on the state, and the fold
/// of a list of them in order.
#[test]
fn operations_fold_into_the_state() {
    let own = (10, 20);
    let mut state = AnimationState::default();
    assert!(state.is_default());
    state.apply(OperationKind::Hide, own, 0);
    assert_eq!(state.shown, Some(false));
    state.apply(OperationKind::Show, own, 0);
    assert_eq!(state.shown, Some(true));
    state.apply(OperationKind::Look(3), own, 0);
    assert_eq!(state.look, 3);
    // A relative move adds to the object's own position until one is in
    // force, then to that; it saturates at the 16-bit bounds.
    state.apply(OperationKind::Move { relative: true, x: 5, y: -5 }, own, 0);
    assert_eq!(state.position, Some((15, 15)));
    state.apply(OperationKind::Move { relative: true, x: 5, y: -5 }, own, 0);
    assert_eq!(state.position, Some((20, 10)));
    state.apply(OperationKind::Move { relative: true, x: i16::MAX, y: i16::MIN }, own, 0);
    state.apply(OperationKind::Move { relative: true, x: i16::MAX, y: i16::MIN }, own, 0);
    assert_eq!(state.position, Some((i16::MAX, i16::MIN)));
    state.apply(OperationKind::Move { relative: false, x: -3, y: 4 }, own, 0);
    assert_eq!(state.position, Some((-3, 4)));
    // Layer 255 keeps the layer in force.
    state.apply(OperationKind::Order { layer: 2, order: -7 }, own, 0);
    state.apply(OperationKind::Order { layer: 255, order: 9 }, own, 0);
    assert_eq!((state.layer, state.order), (Some(2), Some(9)));
    // A cycle starts at the tick after its operation; `frame` stops it.
    state.apply(OperationKind::Cycle { first: 2, last: 5, period: 10, once: false }, own, 99);
    assert_eq!(state.cycle, Some(Cycle { first: 2, last: 5, period: 10, once: false, start: 100 }));
    assert_eq!((state.frame_at(99), state.frame_at(100), state.frame_at(110)), (2, 2, 3));
    state.apply(OperationKind::Frame(7), own, 120);
    assert_eq!((state.cycle, state.frame), (None, 7));
    // `stop_cycle` stops at the frame shown.
    state.apply(OperationKind::Cycle { first: 0, last: 3, period: 1, once: false }, own, 0);
    state.apply(OperationKind::StopCycle, own, 3);
    assert_eq!((state.cycle, state.frame), (None, 2));
    state.apply(OperationKind::Reset, own, 0);
    assert!(state.is_default());
    let list = [
        OperationKind::Hide,
        OperationKind::Move { relative: true, x: 1, y: 1 },
        OperationKind::Show,
        OperationKind::Frame(4),
    ];
    let folded = fold(AnimationState::default(), list, own, 0);
    let expected = AnimationState { shown: Some(true), position: Some((11, 21)), frame: 4, ..Default::default() };
    assert_eq!(folded, expected);
}

/// ANIM-14 (REQ-6529): both frame formulas at their edges.
#[test]
fn the_frame_formulas_hold_at_their_edges() {
    // Looping: first + ((t − s) ÷ p) mod c.
    let looping = Cycle { first: 3, last: 6, period: 30, once: false, start: 100 };
    for (tick, frame) in [(0, 3), (100, 3), (129, 3), (130, 4), (189, 5), (190, 6), (219, 6), (220, 3)] {
        assert_eq!(looping.frame_at(tick), (frame, false), "tick {tick}");
    }
    // The last tick there is.
    let steps = (u32::MAX - 100) / 30;
    assert_eq!(looping.frame_at(u32::MAX).0, 3 + u16::try_from(steps % 4).unwrap());
    // Once: min(first + (t − s) ÷ p, last), ended when last is reached.
    let once = Cycle { once: true, ..looping };
    for (tick, frame, ended) in [(100, 3, false), (130, 4, false), (189, 5, false), (190, 6, true), (5000, 6, true)] {
        assert_eq!(once.frame_at(tick), (frame, ended), "tick {tick}");
    }
    // One frame, the fastest period and the slowest.
    let single = Cycle { first: 15, last: 15, period: 1, once: false, start: 0 };
    assert_eq!((single.frame_at(0), single.frame_at(77)), ((15, false), (15, false)));
    assert_eq!(Cycle { once: true, ..single }.frame_at(0), (15, true));
    let slow = Cycle { first: 0, last: 15, period: 3600, once: false, start: 1 };
    assert_eq!((slow.frame_at(3600).0, slow.frame_at(3601).0, slow.frame_at(1 + 16 * 3600).0), (0, 1, 0));
    let slowest = Cycle { period: MAX_CYCLE_PERIOD, ..slow };
    let period = u32::from(MAX_CYCLE_PERIOD);
    assert_eq!(
        (slowest.frame_at(period).0, slowest.frame_at(period + 1).0, slowest.frame_at(1 + 16 * period).0),
        (0, 1, 0)
    );
    // Advancing a state follows the cycle, and a cycle run once ends.
    let mut state = AnimationState::default();
    state.apply(OperationKind::Cycle { first: 0, last: 2, period: 2, once: true }, (0, 0), 9);
    let changed: std::vec::Vec<bool> = (10..=15).map(|tick| state.advance(tick)).collect();
    assert_eq!(changed, [false, false, true, false, true, false]);
    assert_eq!((state.frame, state.cycle), (2, None));
}

/// ANIM-6, ANIM-14 (REQ-6529; TODO-7749 step 14): the store holds at most
/// `N` states, any number of them cycling, and forgets what the stream
/// replaces.
#[test]
fn a_store_keeps_the_states_of_a_sub_page() {
    let mut store: AnimationStore<2> = AnimationStore::new();
    let on = |target, kind| Operation { target, kind };
    let cycle = OperationKind::Cycle { first: 0, last: 1, period: 5, once: false };
    assert_eq!(store.apply(&on(Target::object(1), OperationKind::Hide), (0, 0), 0), Applied::Done);
    assert_eq!(store.apply(&on(Target::object(2), cycle), (0, 0), 0), Applied::Done);
    assert_eq!(store.apply(&on(Target::object(3), OperationKind::Show), (0, 0), 0), Applied::NoRoom);
    // Every state may cycle; the one cycling may be given a new cycle.
    assert_eq!(store.apply(&on(Target::object(1), cycle), (0, 0), 0), Applied::Done);
    assert_eq!(store.apply(&on(Target::object(2), cycle), (0, 0), 7), Applied::Done);
    assert_eq!((store.cycling(), store.entries().len()), (2, 2));
    assert_eq!(store.get(Target::object(1)).unwrap().shown, Some(false));
    let mut changed = std::vec::Vec::new();
    store.advance(13, &mut |target| changed.push(target));
    assert_eq!(changed, [Target::object(2)]);
    store.advance(16, &mut |target| changed.push(target));
    assert_eq!(changed, [Target::object(2), Target::object(1)]);
    // A stream that sets the object's own position forgets only that.
    store.get_mut(Target::object(1)).unwrap().position = None;
    // `reset` and `forget` remove a state, making room.
    assert_eq!(store.apply(&on(Target::object(1), OperationKind::Reset), (0, 0), 0), Applied::Done);
    assert_eq!(store.get(Target::object(1)), None);
    assert_eq!(store.apply(&on(Target::object(3), OperationKind::Show), (0, 0), 0), Applied::Done);
    store.forget(Target::object(2));
    assert_eq!(store.entries().iter().map(|(target, _)| target.number).collect::<std::vec::Vec<_>>(), [3]);
    store.clear();
    assert_eq!(store.entries(), []);
}

/// ANIM-6 (REQ-6529, DEC-6599): the `ANIMATE` record's body is its page,
/// its sub-code, a count, a reserved byte and its operations; the first
/// form's sub-code `0x3F7F`, "whichever sub-page is shown", is refused.
#[test]
fn the_animate_record_names_one_page() {
    let operations = [
        Operation { target: OBJECT, kind: OperationKind::Show },
        Operation { target: Target::control(3), kind: OperationKind::Look(1) },
    ];
    let mut out = [0_u8; MAX_RECORD_BYTES];
    let length = write_record(0x101, 0x0002, &operations, &mut out).unwrap();
    let body = &out[..length];
    assert_eq!(body, [0x01, 0x01, 0x00, 0x02, 0, 2, 5, 2, 0x12, 0x34, 7, 1, 0, 3, 1]);
    let (header, bytes) = read_record(body).unwrap();
    assert_eq!(header, RecordHeader { page: 0x101, sub: 0x0002, count: 2 });
    assert!(super::operations(bytes).eq(operations));
    for (code, length) in [(5, 4), (6, 4), (7, 5), (15, 9), (16, 6), (17, 6), (18, 11), (19, 4), (20, 4)] {
        assert_eq!(length_of(code), Some(length), "{code}");
    }
    assert_eq!(length_of(8), None);

    let mut any = body.to_vec();
    any[2..4].copy_from_slice(&[0x3F, 0x7F]);
    assert_eq!(read_record(&any), Err(Fault::Range("sub-code")));
    let mut none = body.to_vec();
    none[5] = 0;
    assert_eq!(read_record(&none), Err(Fault::Range("animate count")));
    // The count is two bytes (DEC-8346 item 2): 258 operations are not
    // there.
    let mut more = body.to_vec();
    more[4] = 1;
    assert_eq!(read_record(&more), Err(Fault::Short));
    let mut long = body.to_vec();
    long.push(0);
    assert_eq!(read_record(&long), Err(Fault::Trailing));
    assert_eq!(read_record(&body[..length - 1]), Err(Fault::Short));
    assert_eq!(write_record(0x101, 0, &[], &mut out), Err(Fault::Range("animate count")));
}

/// DEC-8346 items 1 and 2 (REQ-6529): an ANIMATE record counts its
/// operations in two bytes, and `frame` and `cycle` name frames in two
/// bytes, so an operation shows an object's 256th frame and beyond.
#[test]
fn frames_past_the_255th_are_named_in_two_bytes() {
    #[rustfmt::skip]
    let body: &[u8] = &[
        0x01, 0x01, 0x00, 0x01, 0x00, 0x02,
        17, 2, 0x12, 0x34, 0x01, 0x2C,
        18, 2, 0x12, 0x34, 0x01, 0x00, 0x01, 0x2B, 0x00, 0x03, 1,
    ];
    let (header, bytes) = read_record(body).unwrap();
    assert_eq!(usize::from(header.count), 2);
    let kinds: std::vec::Vec<OperationKind> = operations(bytes).map(|operation| operation.kind).collect();
    assert_eq!(kinds.len(), 2);
    assert!(matches!(kinds[0], OperationKind::Frame(frame) if u32::from(frame) == 300), "{kinds:?}");
    assert!(
        matches!(kinds[1], OperationKind::Cycle { first, last, period: 3, once: true }
            if u32::from(first) == 256 && u32::from(last) == 299),
        "{kinds:?}"
    );
    // The state holds the frame in force: the 300th frame's number, 299,
    // once the cycle has run its course.
    let state = fold(AnimationState::default(), kinds.iter().copied(), (0, 0), 0);
    assert_eq!(u32::from(state.frame_at(1 + 3 * 43)), 299);
}

/// ANIM-6 (DEC-8346 item 2): an ANIMATE record carries as many operations
/// as its 8,184 bytes hold, 2,044 of the smallest, so more than 255
/// objects change together; one more passes the bytes and is refused.
#[test]
fn a_record_carries_as_many_operations_as_its_bytes_hold() {
    assert_eq!((MAX_RECORD_BYTES, MAX_RECORD_OPERATIONS), (8_184, 2_044));
    let show = |number: u16| Operation { target: Target::object(number), kind: OperationKind::Show };
    let most: std::vec::Vec<Operation> = (1..=2_044).map(show).collect();
    let mut out = [0_u8; MAX_RECORD_BYTES + 4];
    let length = write_record(0x101, 0, &most, &mut out).unwrap();
    assert_eq!(length, 6 + 2_044 * 4);
    let (header, bytes) = read_record(&out[..length]).unwrap();
    assert_eq!(header.count, 2_044);
    assert!(operations(bytes).eq(most.iter().copied()));
    let over: std::vec::Vec<Operation> = (1..=2_045).map(show).collect();
    assert_eq!(write_record(0x101, 0, &over, &mut out), Err(Fault::Range("animate length")));
}
