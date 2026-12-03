//! The agent's one entry point, [`UserAgent::handle`]: each [`Input`]
//! given to the part it concerns, then the requests dispatched and the
//! port told its next timer (decision E.103).

use neoteletext_core::types::Instant;

use super::{Event, Failure, Input, InputMessage, Output, PushPhase, Sink, UserAgent, Want, event};
use crate::channel;
use crate::map::{MapAddress, MapError};
use crate::port::{ConnectionId, NetInput, RandomSource};
use crate::url::{Url, UrlError};

impl<R: RandomSource> UserAgent<'_, R> {
    /// Handles one input. Outputs go to `sink` before this returns. In
    /// snapshot mode ([`Config::snapshot`](super::Config::snapshot)) only
    /// the first open, the network and the clock are taken, every input
    /// message is refused with [`Event::InputDropped`], and the snapshot ends
    /// with [`Event::SnapshotEnded`] (REQ-6880).
    pub fn handle(&mut self, now: Instant, input: Input<'_>, sink: &mut Sink<'_>) {
        if self.config.snapshot.is_some() {
            self.handle_snapshot(now, input, sink);
        } else {
            self.handle_input(now, input, sink);
        }
    }

    /// [`Self::handle`], once snapshot mode has let the input through.
    pub(super) fn handle_input(&mut self, now: Instant, input: Input<'_>, sink: &mut Sink<'_>) {
        let ticked = matches!(input, Input::Tick);
        // REQ-RCH-010: what this input writes on the push connection goes in
        // one send when it is done, unless more messages of the same moment
        // follow at once.
        let more = matches!(input, Input::Send(InputMessage { more: true, .. }));
        match input {
            Input::Tick => self.tick(now, sink),
            Input::Net(net) => self.net(now, net, sink),
            Input::OpenService(address) => match Url::parse(address) {
                Ok(url) if !url.scheme().is_websocket() => self.open_by_descriptor(&url),
                Ok(_) => event(sink, Event::DescriptorFailed(Failure::Address(UrlError::Scheme))),
                Err(error) => event(sink, Event::DescriptorFailed(Failure::Address(error))),
            },
            Input::OpenChannel(address) => match MapAddress::read_opened(address) {
                Ok(found) => self.open_channel(&found.folder),
                Err(MapError::Channel(channel::ChannelError::Address(error))) => {
                    event(sink, Event::DescriptorFailed(Failure::Address(error)));
                }
                // REQ-WEB-023: the diagnostic names the rule the address
                // breaks.
                Err(other) => event(sink, Event::DescriptorFailed(Failure::ChannelAddress(other))),
            },
            // REQ-WEB-018: a live channel fetches nothing after its
            // settings; its pages and its index come on its connection.
            Input::FetchContents | Input::FetchPage { .. } | Input::FetchSubPages { .. } if self.is_live() => {}
            Input::FetchContents => self.fetch_contents(sink),
            Input::FollowLink { service, page, subcode } => self.follow_link(service, page, subcode, sink),
            Input::FetchPage { page, subcode } => self.enqueue(page, subcode, Want::Page, sink),
            Input::FetchSubPages { page, part } => self.enqueue(page, None, Want::SubPages(part), sink),
            Input::Subscribe(subscription) => self.subscribe(subscription, sink),
            Input::Send(message) => self.send_input(message, sink),
            Input::MeasureRoundTrip(on) => self.measure_round_trip(on),
            Input::FetchResource { role, address } => self.request_resource(role, address, sink),
            Input::FetchScript { page, subcode, name } => self.request_script(page, subcode, name, sink),
            Input::FetchSound { load, name } => self.request_sound(load, name, sink),
            Input::PushOverStream(on) => self.push_over_stream(on),
            Input::PushStream(answer) if cfg!(feature = "push") => self.push_stream(now, answer, sink),
            Input::PushStream(_) => {}
        }
        self.dispatch(now, sink);
        if !more {
            self.flush_push(sink);
        }
        // The port is told its timer when the deadline changes, and again
        // after a tick, which spent the one it had; not after every input,
        // which woke the port twice for each (decision E.103).
        let deadline = self.next_deadline();
        if ticked || deadline != self.timer_told {
            self.timer_told = deadline;
            if let Some(at) = deadline {
                sink(Output::Timer { at });
            }
        }
    }

    /// Gives a connection's input to the connection it concerns.
    fn net(&mut self, now: Instant, net: NetInput<'_>, sink: &mut Sink<'_>) {
        match net {
            NetInput::Connected(ConnectionId::Fetch, peer) => self.fetch_connected(peer, sink),
            NetInput::ConnectFailed(ConnectionId::Fetch) => self.fetch_lost(now, Failure::Network, sink),
            NetInput::Received(ConnectionId::Fetch, bytes) => self.fetch_received(now, bytes, sink),
            NetInput::Closed(ConnectionId::Fetch) => self.fetch_closed(now, sink),
            NetInput::Connected(ConnectionId::Push, peer) if cfg!(feature = "push") => {
                self.push_connected(now, peer, sink);
            }
            NetInput::ConnectFailed(ConnectionId::Push) | NetInput::Closed(ConnectionId::Push)
                if cfg!(feature = "push") =>
            {
                let live = matches!(
                    self.push.phase,
                    PushPhase::Connecting { .. } | PushPhase::Handshake { .. } | PushPhase::Open { .. }
                );
                if live {
                    self.push_lost(now, None, false, sink);
                }
            }
            NetInput::Received(ConnectionId::Push, bytes) if cfg!(feature = "push") => {
                self.push_received(now, bytes, sink);
            }
            NetInput::Unsent(ConnectionId::Push, unsent) if cfg!(feature = "push") => self.push_unsent(unsent, sink),
            // The live feed has its own machine, a build without push never
            // opens a push connection, and only the push connection's moves
            // wait on the network (REQ-RCH-035).
            NetInput::Connected(ConnectionId::Push | ConnectionId::Live, _)
            | NetInput::ConnectFailed(ConnectionId::Push | ConnectionId::Live)
            | NetInput::Received(ConnectionId::Push | ConnectionId::Live, _)
            | NetInput::Closed(ConnectionId::Push | ConnectionId::Live)
            | NetInput::Unsent(..) => {}
        }
    }

    fn tick(&mut self, now: Instant, sink: &mut Sink<'_>) {
        if let Some(deadline) = self.fetch.deadline
            && now >= deadline
        {
            self.abandon_fetch(Failure::Timeout, sink);
        }
        self.push_tick(now, sink);
    }

    fn next_deadline(&self) -> Option<Instant> {
        let push = match self.push.phase {
            PushPhase::Backoff { until } => Some(until),
            PushPhase::Connecting { deadline } | PushPhase::Handshake { deadline } => Some(deadline),
            PushPhase::Open { .. } => [self.heartbeat_due(), self.round_trip_due()].into_iter().flatten().min(),
            PushPhase::Idle | PushPhase::Stopped => None,
        };
        let queue =
            (self.fetch.exchange.is_none() && self.queue.iter().any(Option::is_some)).then_some(self.next_fetch_at);
        [self.fetch.deadline, push, queue, self.snapshot_deadline()].into_iter().flatten().min()
    }
}
