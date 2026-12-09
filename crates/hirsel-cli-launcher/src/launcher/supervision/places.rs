//! The `places` relay (RUNNER-SPEC §14.5 "The places relay"): a serving child's own
//! `places` stream, whose requests go to the host as `PlacesAsked` and whose replies come
//! back as `PlacesAnswered`. Management requests go one at a time. Numbered calls go up to
//! the installed window at once, each answered by its id; a cancel goes to the host as
//! `PlacesCancelled`. A Hub's requests name its `Places` parameters; a class child's one
//! management request is for its own seed.
//!
//! A `0c` asks the host for a same-host link to a Place. On a local holder the relay
//! mints the carrier: a Tier 0 token when the holder shares the caller's process, else a
//! Tier 1 socket pair. It offers the holder its end (`81`) before it answers the caller.
use super::super::Conn;
use super::super::session::{Child, Event};
use super::{ChildNotice, ChildSupervisor, WatchTarget};
use hirsel_core_ids::launch::exchange::{self, Exchange, HostDirection, Message, SourceWindow};
use std::{collections::BTreeMap, io, num::NonZeroU64, os::unix::net::UnixStream};

#[path = "places_input.rs"]
mod input;

/// The longest request frame relayed: a `PlacesAsked` carrying it still fits one control
/// frame.
const REQUEST_BYTES: usize = super::super::session::MAX_FRAME - (1 << 20);

const SEED: u8 = 4;

const DENIED: u8 = 4;

const UNAVAILABLE: u8 = 5;

const BUSY: u8 = 10;

const DEADLINE: u8 = 20;

const MALFORMED: u8 = 22;

const IN_DOUBT: u8 = 24;

/// One numbered call the host has not answered: its id, its cutoff, and whether it is a
/// `0c`, whose answers never say `InDoubt` because an open has no effect.
struct Flight {
    id: NonZeroU64,
    end: u64,
    link: bool,
}

/// The host's answer to a `0c` on a local holder: mint a carrier for this registration.
pub(super) struct LocalLink {
    id: NonZeroU64,
    registration: u64,
}

/// The host's answer to a `0c`: `00 00` Public, `00 01 ‖ registration` local, or one
/// status byte.
fn hub_link_reply(reply: &[u8]) -> Option<Result<u64, &[u8]>> {
    match reply {
        [0, 0] | [3 | 4 | 5 | 10 | 20] => Some(Err(reply)),
        [0, 1, registration @ ..] => Some(Ok(u64::from_le_bytes(registration.try_into().ok()?))),
        _ => None,
    }
}

pub(in crate::launcher) struct PlacesStream {
    conn: Conn,
    input: input::Input,
    /// Each `Places` parameter's position and name, from the image's launch plan.
    grants: hirsel_launch::PlacesService,
    /// The number of the stream's next request.
    next: u64,
    /// The management request the host has not answered yet.
    asked: Option<u64>,
    /// Numbered calls the host has not answered, by request number.
    flights: BTreeMap<u64, Flight>,
    /// The last call id the child issued; each issue must name a larger one.
    last_id: u64,
    /// The id of the last `81` offered to this stream's child.
    last_offer: u64,
}

impl PlacesStream {
    pub(in crate::launcher) fn new(conn: Conn, grants: hirsel_launch::PlacesService) -> Self {
        Self {
            conn,
            input: input::Input::default(),
            grants,
            next: 0,
            asked: None,
            flights: BTreeMap::new(),
            last_id: 0,
            last_offer: 0,
        }
    }

    pub(super) fn watch(&mut self) -> io::Result<()> {
        self.conn.watch()
    }

    pub(super) fn token(&self) -> u64 {
        self.conn.watch.token()
    }

    /// Read the child's requests while no reply waits to be written. A request that names
    /// no parameter of the image, or names none and is not a seed request, is answered
    /// here.
    fn read(&mut self, child: &Child, notices: &mut Vec<ChildNotice>) {
        self.conn.flush();
        while self.conn.output.is_empty() && !self.conn.closed {
            match self.input.next(&mut self.conn) {
                Ok(Some((body, cutoff))) => self.take(child, body, cutoff, notices),
                Ok(None) => break,
                Err(_) => self.input.close(&mut self.conn),
            }
            self.conn.flush();
        }
        self.conn.paused = !self.conn.output.is_empty();
    }

    fn deadline(&self) -> Option<u64> {
        let calls = self.flights.values().map(|f| f.end).min();
        match (calls, self.input.deadline(&self.conn.input)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn take(
        &mut self,
        child: &Child,
        body: Vec<u8>,
        cutoff: Option<u64>,
        notices: &mut Vec<ChildNotice>,
    ) {
        let n = self.next;
        let Some(next) = n.checked_add(1) else {
            return self.input.close(&mut self.conn);
        };
        self.next = next;
        // A child sends no answers here, so its 0x80 is the management fork grant check.
        match body.first() {
            Some(&(exchange::HUB | exchange::CHILD | exchange::LINK | exchange::CANCEL)) => {
                self.call(child, n, &body, cutoff, notices)
            }
            _ => self.ask(child, n, body, notices),
        }
    }

    /// One numbered frame. A frame whose id is missing, zero or out of order, or a cancel
    /// of an id never issued, closes the stream.
    fn call(
        &mut self,
        child: &Child,
        n: u64,
        body: &[u8],
        cutoff: Option<u64>,
        notices: &mut Vec<ChildNotice>,
    ) {
        let Some(id) = body.get(1..9).and_then(|raw| {
            NonZeroU64::new(u64::from_le_bytes(raw.try_into().expect("eight bytes")))
        }) else {
            return self.input.close(&mut self.conn);
        };
        if body[0] == exchange::CANCEL {
            if id.get() > self.last_id || body.len() != 9 {
                return self.input.close(&mut self.conn);
            }
            if let Some((&asked, flight)) = self.flights.iter().find(|(_, f)| f.id == id) {
                // A cancelled open mints nothing: it hears `Deadline` now, and the host's
                // late answer is stale.
                if flight.link {
                    self.flights.remove(&asked);
                    self.answer(id, &[DEADLINE]);
                }
                notices.push(ChildNotice::Event(Event::PlacesCancelled(
                    child.clone(),
                    asked,
                )));
            }
            return;
        }
        if id.get() <= self.last_id {
            return self.input.close(&mut self.conn);
        }
        self.last_id = id.get();
        if body[0] == exchange::LINK {
            return self.link(child, n, id, body, cutoff, notices);
        }
        let Some(Exchange {
            message:
                Message::Issue {
                    slot,
                    target,
                    argument,
                    ..
                },
            ..
        }) = Exchange::decode(body)
        else {
            return self.answer(id, &[MALFORMED]);
        };
        if self.flights.len() >= SourceWindow::DEFAULT.get() as usize {
            return self.answer(id, &[BUSY]);
        }
        // An owning Hub's call names a child birth on a FromHub slot; a class child's names
        // its Hub on a ToHub slot. Either direction on the other's slot is denied.
        let want = match target {
            exchange::Target::Hub => HostDirection::ToHub,
            exchange::Target::Child { .. } => HostDirection::FromHub,
        };
        let Some(name) = self
            .grants
            .called
            .iter()
            .find(|s| s.position == slot && s.source.direction() == want)
            .map(|s| s.name.clone())
        else {
            return self.answer(id, &[DENIED]);
        };
        if !matches!(child.role, super::super::session::Role::Serving(_)) {
            return self.answer(id, &[DENIED]);
        }
        let end = cutoff.expect("call frames carry the first-byte deadline");
        if hirsel_rt_kernel::tasks::clock::monotonic_ns() >= end {
            return self.answer(id, &[DEADLINE]);
        }
        let mut packet = Vec::with_capacity(exchange::CHILD_HEADER + argument.len());
        match target {
            exchange::Target::Hub => packet.push(exchange::HUB),
            exchange::Target::Child { .. } => packet.push(exchange::CHILD),
        }
        packet.extend(slot.to_le_bytes());
        packet.extend(end.to_le_bytes());
        if let exchange::Target::Child { wake, birth } = target {
            packet.push(u8::from(wake));
            packet.extend_from_slice(birth);
        }
        packet.extend((argument.len() as u64).to_le_bytes());
        packet.extend_from_slice(argument);
        self.flights.insert(
            n,
            Flight {
                id,
                end,
                link: false,
            },
        );
        notices.push(ChildNotice::Event(Event::PlacesAsked(
            child.clone(),
            n,
            name,
            packet,
        )));
    }

    /// One `0c`: admitted iff its designation's parameter is a manager `Places` of the
    /// image or a delegated `ToHub` slot, and relayed as `0c ‖ end ‖ birth ‖ field(base) ‖
    /// tail` under that parameter's name.
    fn link(
        &mut self,
        child: &Child,
        n: u64,
        id: NonZeroU64,
        body: &[u8],
        cutoff: Option<u64>,
        notices: &mut Vec<ChildNotice>,
    ) {
        let Some(Exchange {
            message: Message::Link {
                birth, base, tail, ..
            },
            ..
        }) = Exchange::decode(body)
        else {
            return self.answer(id, &[UNAVAILABLE]);
        };
        if self.flights.len() >= SourceWindow::DEFAULT.get() as usize {
            return self.answer(id, &[BUSY]);
        }
        let param = u64::from_le_bytes(tail[..8].try_into().expect("a checked tail"));
        let name = self
            .grants
            .params
            .iter()
            .find(|(at, _)| *at == param)
            .map(|(_, name)| name.clone())
            .or_else(|| {
                self.grants
                    .called
                    .iter()
                    .find(|s| s.position == param && s.source.direction() == HostDirection::ToHub)
                    .map(|s| s.name.clone())
            });
        let Some(name) = name else {
            return self.answer(id, &[DENIED]);
        };
        if !matches!(child.role, super::super::session::Role::Serving(_)) {
            return self.answer(id, &[DENIED]);
        }
        let end = cutoff.expect("link frames carry the first-byte deadline");
        if hirsel_rt_kernel::tasks::clock::monotonic_ns() >= end {
            return self.answer(id, &[DEADLINE]);
        }
        let mut packet = Vec::with_capacity(exchange::LINK_HEADER + base.len() + tail.len());
        packet.push(exchange::LINK);
        packet.extend(end.to_le_bytes());
        packet.extend_from_slice(birth);
        packet.extend((base.len() as u64).to_le_bytes());
        packet.extend_from_slice(base);
        packet.extend_from_slice(tail);
        self.flights.insert(
            n,
            Flight {
                id,
                end,
                link: true,
            },
        );
        notices.push(ChildNotice::Event(Event::PlacesAsked(
            child.clone(),
            n,
            name,
            packet,
        )));
    }

    /// Where an inbound link from this stream's child comes from, as the launcher knows
    /// it: a class child names its birth (its group), a Hub with manager roots is the Hub.
    fn source(&self, child: &Child) -> Option<[u8; 41]> {
        let class_child = self
            .grants
            .called
            .iter()
            .any(|s| s.source.direction() == HostDirection::ToHub);
        let birth: [u8; 41] = child.group.name.as_bytes().try_into().ok()?;
        (class_child && exchange::valid_birth(&birth)).then_some(birth)
    }

    fn offer(
        &mut self,
        registration: u64,
        carrier: exchange::Carrier,
        source: exchange::LinkSource<'_>,
    ) -> Option<Vec<u8>> {
        let id = NonZeroU64::new(self.last_offer.checked_add(1)?)?;
        self.last_offer = id.get();
        Exchange {
            id,
            message: Message::Offer {
                kind: exchange::LinkKind::Wire,
                carrier,
                registration,
                source,
            },
        }
        .encode()
    }

    /// Offer this stream's child the holder end of a new link to `registration`: a Tier 0
    /// token when it shares the caller's process, else one end of a socket pair. The `81`
    /// is queued and flushed before the caller hears anything, so the holder's offer is
    /// never behind the opener's first frame.
    pub(super) fn offer_link(
        &mut self,
        registration: u64,
        same: bool,
        source: exchange::LinkSource<'_>,
    ) -> Minted {
        if self.conn.closed {
            return Minted::Refused(UNAVAILABLE);
        }
        let minted = if same {
            let mut token = [0u8; 16];
            // SAFETY: getrandom fills only the 16 bytes it is lent.
            let n = unsafe { libc::getrandom(token.as_mut_ptr().cast(), token.len(), 0) };
            if n != token.len() as isize {
                return Minted::Refused(UNAVAILABLE);
            }
            let Some(frame) = self.offer(registration, exchange::Carrier::Tier0(token), source)
            else {
                return Minted::Refused(UNAVAILABLE);
            };
            self.conn.output.extend_from_slice(&frame);
            Minted::Tier0(token)
        } else {
            let Ok((theirs, ours)) = UnixStream::pair() else {
                return Minted::Refused(UNAVAILABLE);
            };
            let Some(frame) = self.offer(registration, exchange::Carrier::Tier1, source) else {
                return Minted::Refused(UNAVAILABLE);
            };
            self.conn.queue_with_right(&frame, theirs.into());
            Minted::Tier1(ours.into())
        };
        self.conn.flush();
        self.conn.paused = !self.conn.output.is_empty();
        let _ = self.conn.watch();
        minted
    }

    /// The caller's `80` for a minted link: `00 01 ‖ registration ‖ token`, or
    /// `00 02 ‖ registration` with its socket on the frame's first byte.
    pub(super) fn answer_link(&mut self, local: &LocalLink, minted: Minted) {
        let mut reply = vec![0];
        let right = match minted {
            Minted::Refused(status) => return self.answer(local.id, &[status]),
            Minted::Tier0(token) => {
                reply.push(1);
                reply.extend(local.registration.to_le_bytes());
                reply.extend(token);
                None
            }
            Minted::Tier1(fd) => {
                reply.push(2);
                reply.extend(local.registration.to_le_bytes());
                Some(fd)
            }
        };
        let frame = Exchange {
            id: local.id,
            message: Message::Answer(&reply),
        }
        .encode()
        .expect("a canonical link answer");
        match right {
            Some(fd) => self.conn.queue_with_right(&frame, fd),
            None => self.conn.output.extend_from_slice(&frame),
        }
    }

    /// One management request; a second before the first is answered closes the stream.
    fn ask(&mut self, child: &Child, n: u64, body: Vec<u8>, notices: &mut Vec<ChildNotice>) {
        if self.asked.is_some() {
            return self.input.close(&mut self.conn);
        }
        let param = match request_param(&body) {
            None => return self.reply(&[UNAVAILABLE]),
            Some(Some(position)) => match self.grants.params.iter().find(|(at, _)| *at == position)
            {
                Some((_, name)) => name.clone(),
                None => return self.reply(&[DENIED]),
            },
            Some(None) if body[0] == SEED && self.grants.seed => String::new(),
            Some(None) => return self.reply(&[DENIED]),
        };
        self.asked = Some(n);
        notices.push(ChildNotice::Event(Event::PlacesAsked(
            child.clone(),
            n,
            param,
            body,
        )));
    }

    /// The host's reply to request `n`. A reply to any other request is stale and dropped.
    /// A `0c` answered with a local holder is returned for the supervisor to mint.
    fn answered(
        &mut self,
        child: &Child,
        n: u64,
        reply: &[u8],
        notices: &mut Vec<ChildNotice>,
    ) -> Option<LocalLink> {
        let late = |end| hirsel_rt_kernel::tasks::clock::monotonic_ns() >= end;
        if self.asked == Some(n) {
            self.asked = None;
            self.reply(reply);
        } else if let Some(Flight { id, end, link }) = self.flights.remove(&n) {
            if link {
                match hub_link_reply(reply) {
                    _ if late(end) => self.answer(id, &[DEADLINE]),
                    None => self.answer(id, &[UNAVAILABLE]),
                    Some(Err(answer)) => self.answer(id, answer),
                    Some(Ok(registration)) => return Some(LocalLink { id, registration }),
                }
            } else if late(end) || !super::super::session::valid_hub_reply(reply) {
                self.answer(id, &[IN_DOUBT]);
            } else {
                self.answer(id, reply);
            }
        } else {
            return None;
        }
        self.read(child, notices);
        None
    }

    /// Answer every call whose cutoff passed `InDoubt`, and close a partial frame whose
    /// cutoff passed.
    fn expire(&mut self, now: u64) {
        let late: Vec<u64> = self
            .flights
            .iter()
            .filter(|(_, f)| f.end <= now)
            .map(|(n, _)| *n)
            .collect();
        for n in late {
            if let Some(f) = self.flights.remove(&n) {
                self.answer(f.id, &[if f.link { DEADLINE } else { IN_DOUBT }]);
            }
        }
        if self
            .input
            .deadline(&self.conn.input)
            .is_some_and(|end| end <= now)
        {
            self.input.close(&mut self.conn);
        }
        self.conn.flush();
        self.conn.paused = !self.conn.output.is_empty();
    }

    /// A new session: the host will not answer what it had. The management request hears
    /// `Unavailable` and may be asked again; each call hears `InDoubt`. A frame still
    /// arriving is relayed to the new host.
    fn abandon(&mut self) {
        if self.asked.take().is_some() {
            self.reply(&[UNAVAILABLE]);
        }
        for (_, f) in std::mem::take(&mut self.flights) {
            self.answer(f.id, &[if f.link { UNAVAILABLE } else { IN_DOUBT }]);
        }
        self.conn.flush();
        self.conn.paused = !self.conn.output.is_empty();
    }

    fn answer(&mut self, id: NonZeroU64, reply: &[u8]) {
        let frame = Exchange {
            id,
            message: Message::Answer(reply),
        }
        .encode()
        .expect("answers are checked replies");
        self.conn.output.extend_from_slice(&frame);
    }

    fn reply(&mut self, body: &[u8]) {
        self.conn
            .output
            .extend_from_slice(&(body.len() as u64).to_le_bytes());
        self.conn.output.extend_from_slice(body);
    }
}

/// The carrier minted for a caller's `0c`, its holder already offered the other end; or
/// the status the caller hears instead.
pub(super) enum Minted {
    Tier0([u8; 16]),
    Tier1(std::os::fd::OwnedFd),
    Refused(u8),
}

#[derive(PartialEq, Eq)]
enum Process {
    Pack(crate::launcher::session::PoolId),
    Dedicated(Child),
}

/// The position of the `Places` parameter a request names: `Some(None)` for a request that
/// names none (a seed request, or a kind this launcher does not know), and None for a frame
/// that is not a request.
fn request_param(body: &[u8]) -> Option<Option<u64>> {
    let mut at = 1;
    let word = |at: &mut usize| -> Option<u64> {
        let bytes = body.get(*at..at.checked_add(8)?)?;
        *at += 8;
        Some(u64::from_le_bytes(bytes.try_into().unwrap()))
    };
    let field = |at: &mut usize| -> Option<()> {
        let n = usize::try_from(word(at)?).ok()?;
        body.get(*at..at.checked_add(n)?)?;
        *at += n;
        Some(())
    };
    match *body.first()? {
        1 => {
            field(&mut at)?;
            field(&mut at)?;
        }
        2 | 5 => field(&mut at)?,
        // A private BeginFork carries the Hub handoff and the withdrawal serial
        // sampled before the Hub read its pending birth.
        129 => {
            field(&mut at)?;
            word(&mut at)?;
        }
        // Upgrade carries a key and fates. The Hub's private fork grant check carries
        // its class tag and drop fence. Application fork frames (8) end at the Hub.
        6 | 128 => {
            field(&mut at)?;
            field(&mut at)?;
        }
        3 => {
            match body.get(at)? {
                0 => at += 1,
                1 => {
                    at += 1;
                    field(&mut at)?;
                }
                _ => return None,
            }
            word(&mut at)?;
        }
        7 => {
            field(&mut at)?;
            match body.get(at)? {
                0 => at += 1,
                1 => {
                    at += 1;
                    field(&mut at)?;
                }
                _ => return None,
            }
        }
        _ => return Some(None),
    }
    word(&mut at).map(Some)
}

impl ChildSupervisor {
    pub(super) fn service_places(
        &mut self,
        child: &Child,
        notices: &mut Vec<ChildNotice>,
    ) -> io::Result<()> {
        if let Some(stream) = self.places_of(child) {
            let previous = stream.deadline();
            stream.read(child, notices);
            stream.conn.watch()?;
            let next = stream.deadline();
            self.update_places_deadline(child, previous, next);
        }
        Ok(())
    }

    fn update_places_deadline(&mut self, child: &Child, previous: Option<u64>, next: Option<u64>) {
        if previous == next {
            return;
        }
        if let Some(end) = previous {
            self.places_deadlines.remove(&(end, child.clone()));
        }
        if let Some(end) = next {
            self.places_deadlines.insert((end, child.clone()));
        }
    }

    pub(in crate::launcher) fn places_timeout(&self) -> Option<std::time::Duration> {
        let (end, _) = self.places_deadlines.first()?;
        let now = hirsel_rt_kernel::tasks::clock::monotonic_ns();
        Some(std::time::Duration::from_nanos(end.saturating_sub(now)))
    }

    pub(super) fn expire_places_input(&mut self) -> io::Result<()> {
        if self.places_deadlines.is_empty() {
            return Ok(());
        }
        let now = hirsel_rt_kernel::tasks::clock::monotonic_ns();
        while self
            .places_deadlines
            .first()
            .is_some_and(|(end, _)| *end <= now)
        {
            let (end, child) = self.places_deadlines.pop_first().expect("checked above");
            if let Some(stream) = self.places_of(&child)
                && stream.deadline() == Some(end)
            {
                stream.expire(now);
                stream.conn.watch()?;
                if let Some(next) = stream.deadline() {
                    self.places_deadlines.insert((next, child));
                }
            }
        }
        Ok(())
    }

    /// The host's `PlacesAnswered` for a live child's request `n`.
    pub(in super::super) fn places_answered(
        &mut self,
        child: &Child,
        n: u64,
        reply: &[u8],
        notices: &mut Vec<ChildNotice>,
    ) {
        let Some(stream) = self.places_of(child) else {
            return;
        };
        let previous = stream.deadline();
        let local = stream.answered(child, n, reply, notices);
        let _ = stream.conn.watch();
        let next = stream.deadline();
        self.update_places_deadline(child, previous, next);
        if let Some(local) = local {
            let minted = self.mint_link(child, local.registration);
            if let Some(stream) = self.places_of(child) {
                stream.answer_link(&local, minted);
                stream.read(child, notices);
                let _ = stream.conn.watch();
            }
        }
    }

    /// The carrier for a `0c` on a local holder. The holder is the child whose Front the
    /// ingress accepts under `registration`; it shares the caller's process when both are
    /// the same child or packed in the same pack host. A holder that is gone, withdrawing
    /// or without an open `places` stream mints nothing (`5`).
    fn mint_link(&mut self, caller: &Child, registration: u64) -> Minted {
        let Some(holder) = self.fronts.holder(registration).cloned() else {
            return Minted::Refused(UNAVAILABLE);
        };
        let Some((birth, hub)) = self
            .places_of(caller)
            .map(|s| (s.source(caller), !s.grants.params.is_empty()))
        else {
            return Minted::Refused(UNAVAILABLE);
        };
        let source = match &birth {
            Some(birth) => exchange::LinkSource::Child(birth),
            None if hub => exchange::LinkSource::Hub,
            None => exchange::LinkSource::Host,
        };
        let same = self
            .process_of(caller)
            .is_some_and(|p| Some(p) == self.process_of(&holder));
        match self.places_of(&holder) {
            Some(stream) => stream.offer_link(registration, same, source),
            None => Minted::Refused(UNAVAILABLE),
        }
    }

    /// The OS process a child runs in: a packed child shares its pack host's.
    fn process_of(&self, child: &Child) -> Option<Process> {
        if let Some((room, _)) = self.named_packs.iter().find(|(_, pack)| pack.holds(child)) {
            return Some(Process::Pack(room.clone()));
        }
        self.children
            .contains_key(child)
            .then(|| Process::Dedicated(child.clone()))
    }

    /// Hello: every request a host had is answered. A frame still arriving keeps its
    /// own cutoff.
    pub(in crate::launcher) fn abandon_places(&mut self) {
        self.places_deadlines.clear();
        let mut kept = Vec::new();
        let mut abandon = |child: &Child, stream: &mut PlacesStream| {
            stream.abandon();
            let _ = stream.conn.watch();
            if let Some(end) = stream.deadline() {
                kept.push((end, child.clone()));
            }
        };
        for pack in self.named_packs.values_mut() {
            for (child, prepared) in pack.starting.iter_mut() {
                if let Some(stream) = prepared.places.as_mut() {
                    abandon(child, stream);
                }
            }
        }
        for (child, held) in self.children.iter_mut() {
            if let Some(stream) = held.process.as_mut().and_then(|p| p.places.as_mut()) {
                abandon(child, stream);
            }
        }
        self.places_deadlines.extend(kept);
    }

    pub(super) fn watch_places(
        &mut self,
        child: &Child,
        stream: &mut PlacesStream,
    ) -> io::Result<()> {
        stream.conn.watch()?;
        self.tokens
            .insert(stream.token(), WatchTarget::Places(child.clone()));
        Ok(())
    }

    pub(super) fn drop_places(&mut self, child: &Child) {
        if let Some(stream) = self
            .children
            .get_mut(child)
            .and_then(|kept| kept.process.as_mut())
            .and_then(|p| p.places.take())
        {
            self.unwatch_places(child, &stream);
        }
    }

    pub(super) fn unwatch_places(&mut self, child: &Child, stream: &PlacesStream) {
        self.tokens.remove(&stream.token());
        self.update_places_deadline(child, stream.deadline(), None);
    }

    fn places_of(&mut self, child: &Child) -> Option<&mut PlacesStream> {
        if let Some(stream) = super::packed::starting_in(&mut self.named_packs, child)
            .and_then(|prepared| prepared.places.as_mut())
        {
            return Some(stream);
        }
        self.children
            .get_mut(child)
            .and_then(|kept| kept.process.as_mut())
            .and_then(|p| p.places.as_mut())
    }
}

#[cfg(test)]
#[path = "places_laws.rs"]
mod tests;
