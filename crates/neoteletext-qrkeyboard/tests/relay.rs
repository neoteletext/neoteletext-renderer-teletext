//! Tests of the screen and the phone paired through a running qrkeyboard relay
//! (REQ-INT-007):
//! `QRKEYBOARD_RELAY=http://127.0.0.1:8791` names one, such as the relay's
//! own `npm run dev -- --port 8791 --ip 127.0.0.1`. These tests are ignored,
//! and asked for without a relay they fail.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good and `panic!` on outcomes it rules out"
)]

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use neoteletext_qrkeyboard::config::{Layout, ScreenConfig};
use neoteletext_qrkeyboard::phone::Phone;
use neoteletext_qrkeyboard::screen::{Event, Join, Screen};

const LIMIT: Duration = Duration::from_secs(30);

/// A connector that reaches a relay on this computer, as `--allow-local
/// localhost` gives (REQ-7488).
fn connector() -> std::sync::Arc<neoteletext_transport::SystemConnector> {
    let list = neoteletext_local_access::AllowList::parse(["localhost"]).unwrap();
    std::sync::Arc::new(neoteletext_transport::SystemConnector::new(Some(&list), None).unwrap())
}

fn relay() -> String {
    std::env::var("QRKEYBOARD_RELAY").expect("QRKEYBOARD_RELAY names the running relay to pair through")
}

/// Runs a screen in its own thread, sending its join details and then
/// every event, until it finishes or the limit passes.
fn screen(relay: String, config: ScreenConfig) -> (Join, mpsc::Receiver<Event>) {
    let (join_sender, join) = mpsc::channel();
    let (events_sender, events) = mpsc::channel();
    thread::spawn(move || {
        let mut screen = Screen::create(&relay, config, connector()).unwrap();
        join_sender.send(screen.join().clone()).unwrap();
        let started = Instant::now();
        while let Some(left) = LIMIT.checked_sub(started.elapsed()) {
            for event in screen.wait(Some(left)).unwrap() {
                let finished = event == Event::Finished;
                if events_sender.send(event).is_err() || finished {
                    return;
                }
            }
        }
    });
    (join.recv_timeout(LIMIT).unwrap(), events)
}

fn until(events: &mpsc::Receiver<Event>, wanted: &Event) -> Vec<Event> {
    let mut seen = Vec::new();
    while let Ok(event) = events.recv_timeout(LIMIT) {
        let done = event == *wanted;
        seen.push(event);
        if done {
            return seen;
        }
    }
    panic!("never saw {wanted:?}: {seen:?}");
}

#[test]
#[ignore = "needs a running qrkeyboard relay named by QRKEYBOARD_RELAY"]
fn a_phone_pairs_by_key_and_types() {
    let config =
        ScreenConfig { name: "neoteletext test".into(), layout: Layout::Terminal, pin: false, rejoin_seconds: Some(0) };
    let (join, events) = screen(relay(), config);
    assert!(join.url.contains("&k=") && join.pin.is_none());
    let mut phone = Phone::join(&join.url, None, &*connector()).unwrap();
    // In no-PIN mode the phone is connected by its first sealed frame
    // (decision E.116 item 3), so it presses before the screen says so.
    assert!(phone.press("ColorF0Red").unwrap());
    let mut seen = until(&events, &Event::Connected);
    assert!(phone.type_text("hé").unwrap());
    seen.extend(until(&events, &Event::Text("hé".into())));
    assert!(
        seen.contains(&Event::Down("ColorF0Red".into())) && seen.contains(&Event::Up("ColorF0Red".into())),
        "{seen:?}"
    );
    phone.finish().unwrap();
    until(&events, &Event::Finished);
}

#[test]
#[ignore = "needs a running qrkeyboard relay named by QRKEYBOARD_RELAY"]
fn a_phone_pairs_by_pin_and_a_wrong_pin_fails() {
    let config = ScreenConfig {
        name: "neoteletext test".into(),
        layout: Layout::Preset("teletext"),
        pin: true,
        rejoin_seconds: Some(0),
    };
    let (join, events) = screen(relay(), config);
    let pin = join.pin.clone().unwrap();
    assert!(!join.url.contains("&k="), "no key in a PIN code's QR");
    let wrong = if pin == "1234" { "4321" } else { "1234" };
    assert!(Phone::join(&join.url, Some(wrong), &*connector()).is_err());
    until(&events, &Event::PinFailed(4));
    let mut phone = Phone::join(&join.url, Some(&pin), &*connector()).unwrap();
    until(&events, &Event::Connected);
    assert!(phone.press("5").unwrap());
    until(&events, &Event::Up("5".into()));
    phone.leave();
}
