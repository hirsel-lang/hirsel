//! The `places` relay (RUNNER-SPEC §14.5 "The places relay"): a serving child's own
//! `places` stream, whose requests go to the host as `PlacesAsked` and whose replies come
//! back as `PlacesAnswered`. Management requests go one at a time. Numbered calls go up to
//! the installed window at once, each answered by its id; a cancel goes to the host as
//! `PlacesCancelled`. A Hub's requests name its `Places` parameters; a class child's one
//! management request is for its own seed.
use super::super::Conn;
use super::super::session::{Child, Event};
use super::{ChildNotice, ChildSupervisor, WatchTarget};
use hirsel_core_ids::launch::exchange::{self, Exchange, HostDirection, Message, SourceWindow};
use std::{collections::BTreeMap, io, num::NonZeroU64};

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

pub(in crate::launcher) struct PlacesStream {
    conn: Conn,
    input: input::Input,
    /// Each `Places` parameter's position and name, from the image's launch plan.
    grants: hirsel_launch::PlacesService,
    /// The number of the stream's next request.
    next: u64,
    /// The management request the host has not answered yet.
    asked: Option<u64>,
    /// Numbered calls the host has not answered, by request number: id and cutoff.
    flights: BTreeMap<u64, (NonZeroU64, u64)>,
    /// The last call id the child issued; each issue must name a larger one.
    last_id: u64,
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
        let calls = self.flights.values().map(|(_, end)| *end).min();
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
            Some(&(exchange::HUB | exchange::CHILD | exchange::CANCEL)) => {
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
            if let Some((&asked, _)) = self.flights.iter().find(|(_, (i, _))| *i == id) {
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
        self.flights.insert(n, (id, end));
        notices.push(ChildNotice::Event(Event::PlacesAsked(
            child.clone(),
            n,
            name,
            packet,
        )));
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
    fn answered(&mut self, child: &Child, n: u64, reply: &[u8], notices: &mut Vec<ChildNotice>) {
        if self.asked == Some(n) {
            self.asked = None;
            self.reply(reply);
        } else if let Some((id, end)) = self.flights.remove(&n) {
            if hirsel_rt_kernel::tasks::clock::monotonic_ns() >= end
                || !super::super::session::valid_hub_reply(reply)
            {
                self.answer(id, &[IN_DOUBT]);
            } else {
                self.answer(id, reply);
            }
        } else {
            return;
        }
        self.read(child, notices);
    }

    /// Answer every call whose cutoff passed `InDoubt`, and close a partial frame whose
    /// cutoff passed.
    fn expire(&mut self, now: u64) {
        let late: Vec<u64> = self
            .flights
            .iter()
            .filter(|(_, (_, end))| *end <= now)
            .map(|(n, _)| *n)
            .collect();
        for n in late {
            if let Some((id, _)) = self.flights.remove(&n) {
                self.answer(id, &[IN_DOUBT]);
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
        for (_, (id, _)) in std::mem::take(&mut self.flights) {
            self.answer(id, &[IN_DOUBT]);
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
        if let Some(stream) = self.places_of(child) {
            let previous = stream.deadline();
            stream.answered(child, n, reply, notices);
            let _ = stream.conn.watch();
            let next = stream.deadline();
            self.update_places_deadline(child, previous, next);
        }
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
