use super::{Child, ChildNotice, Event, Fronts};
use crate::launcher::pack_host::front::{Exchange, Origin, Publication};
use crate::launcher::session::{FrontEvent, SiteCheck, SiteStatus};
use crate::launcher::session::{Launch, Selection};
use crate::launcher::{Images, Launcher, assets, ingress::Output};
use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

const OPEN: u8 = 0;
const ABORT: u8 = 1;
const WAITING: u8 = 2;
const STOPPED: u8 = 3;

#[derive(Clone, Default)]
struct IngressOrigin {
    state: Arc<AtomicU8>,
    output: Arc<Mutex<Option<Vec<u8>>>>,
}

impl Origin for IngressOrigin {
    fn try_release(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut output = self.output.lock().unwrap();
        if self.state.load(Ordering::Acquire) != OPEN {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        if bytes.is_empty() || bytes.len() > 262144 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if output.is_some() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        *output = Some(bytes.to_vec());
        Ok(bytes.len())
    }

    fn abort(&mut self) -> io::Result<()> {
        let mut output = self.output.lock().unwrap();
        *output = None;
        match self
            .state
            .compare_exchange(OPEN, ABORT, Ordering::AcqRel, Ordering::Acquire)
        {
            Err(STOPPED) => Ok(()),
            _ => Err(io::ErrorKind::WouldBlock.into()),
        }
    }
}

struct Pending {
    socket: (u64, u64),
    birth: String,
    writer: IngressOrigin,
    reading: bool,
    exchange: Option<Exchange>,
    classified: bool,
    upgraded: bool,
    browser: bool,
    hello: bool,
}

#[derive(Default)]
pub(super) struct Relay {
    next: u64,
    sockets: BTreeMap<(u64, u64), u64>,
    pending: BTreeMap<u64, Pending>,
}

impl Relay {
    pub(super) fn lost(&mut self) {
        self.sockets.clear();
        self.pending.clear();
    }

    pub(super) fn forget(&mut self, exchange: &Exchange) {
        self.pending.retain(|_, flight| {
            if flight.exchange.as_ref() == Some(exchange) {
                self.sockets.remove(&flight.socket);
                false
            } else {
                true
            }
        });
    }

    fn flight(&mut self, id: u64) -> Option<&mut Pending> {
        self.pending
            .get_mut(&id)
            .filter(|pending| pending.writer.state.load(Ordering::Acquire) == OPEN)
    }
}

impl Fronts {
    pub(super) fn send_aborts(&mut self) {
        if let Some(ingress) = self.ingress.as_mut() {
            for flight in self.relay.pending.values() {
                if flight
                    .writer
                    .state
                    .compare_exchange(ABORT, WAITING, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    ingress.protected(flight.socket.0, flight.socket.1, None);
                }
            }
        }
    }

    pub(super) fn protected_notice(
        &mut self,
        kind: u8,
        conn: u64,
        serial: u64,
        data: Vec<u8>,
        out: &mut Vec<ChildNotice>,
    ) {
        let socket = (conn, serial);
        if kind == 9 {
            let Some((birth, head)) = data.split_at_checked(41) else {
                return;
            };
            let Ok(key) = std::str::from_utf8(birth) else {
                return;
            };
            if self.relay.sockets.contains_key(&socket) || crate::launcher::place_key(key).is_none()
            {
                return;
            }
            let Some(id) = self.relay.next.checked_add(1) else {
                return;
            };
            self.relay.next = id;
            self.relay.sockets.insert(socket, id);
            self.relay.pending.insert(
                id,
                Pending {
                    socket,
                    birth: key.into(),
                    writer: IngressOrigin::default(),
                    reading: false,
                    exchange: None,
                    classified: false,
                    upgraded: false,
                    browser: false,
                    hello: false,
                },
            );
            out.push(ChildNotice::Event(Event::Front(FrontEvent::FrontOpening(
                id,
                key.into(),
                head.to_vec(),
            ))));
            return;
        }
        let Some(&id) = self.relay.sockets.get(&socket) else {
            return;
        };
        let Some(pending) = self.relay.pending.get_mut(&id) else {
            return;
        };
        match kind {
            10 if data.is_empty() => {
                pending.writer.state.store(STOPPED, Ordering::Release);
                self.relay.sockets.remove(&socket);
                out.push(ChildNotice::Event(Event::Front(FrontEvent::FrontReleased(
                    id,
                ))));
            }
            11 if !pending.browser
                && pending.reading
                && pending.writer.state.load(Ordering::Acquire) == OPEN =>
            {
                pending.reading = false;
                out.push(ChildNotice::Event(Event::Front(FrontEvent::FrontInput(
                    id, data,
                ))));
            }
            11 if pending.upgraded
                && !pending.hello
                && pending.writer.state.load(Ordering::Acquire) == OPEN =>
            {
                pending.hello = true;
                out.push(ChildNotice::Event(Event::Front(FrontEvent::FrontHello(
                    id, data,
                ))));
            }
            _ => {}
        }
    }
}

// Keep the installed profile closed until the independent policy
// commit and transport receipts have been qualified together.
fn protected_sites_enabled() -> bool {
    cfg!(test)
}

impl<I: Images> Launcher<I> {
    pub(in crate::launcher) fn check_site(
        &mut self,
        ticket: u64,
        authority: &str,
        check: &SiteCheck,
    ) {
        if !protected_sites_enabled()
            || !self
                .supervisor
                .fronts
                .ingress
                .as_mut()
                .is_some_and(|ingress| ingress.check_site(ticket, authority, check))
        {
            self.emit(Event::Front(FrontEvent::SiteChecked(
                ticket,
                SiteStatus::Unavailable,
            )));
        }
    }

    pub(in crate::launcher) fn reserve_ingress(
        &mut self,
        id: u64,
        route: Publication,
        owner: u64,
        generation: u64,
    ) {
        let Some(flight) = self.supervisor.fronts.relay.flight(id) else {
            return;
        };
        if !protected_sites_enabled() || flight.exchange.is_some() || flight.birth != route.birth {
            self.release_ingress(id);
            return;
        }
        let writer = flight.writer.clone();
        if let Ok(exchange) = self.reserve_front(&route, owner, generation, Box::new(writer)) {
            self.supervisor
                .fronts
                .relay
                .pending
                .get_mut(&id)
                .unwrap()
                .exchange = Some(exchange);
            self.emit(Event::Front(FrontEvent::FrontReserved(id)));
        } else {
            self.release_ingress(id);
        }
    }

    pub(in crate::launcher) fn wake_ingress(&mut self, id: u64, instance: u64, launch: Launch) {
        let Some(key) = self
            .supervisor
            .fronts
            .relay
            .flight(id)
            .and_then(|f| f.exchange.clone())
        else {
            return;
        };
        if self.wake_front(&key, instance, launch).is_err() {
            self.release_ingress(id);
        }
    }

    pub(in crate::launcher) fn classify_ingress(
        &mut self,
        id: u64,
        instance: u64,
        selected: Selection,
    ) {
        let Some(key) = self
            .supervisor
            .fronts
            .relay
            .flight(id)
            .and_then(|f| f.exchange.clone())
        else {
            return;
        };
        if self.classify_front(&key, instance, &selected).is_ok() {
            self.supervisor
                .fronts
                .relay
                .pending
                .get_mut(&id)
                .unwrap()
                .classified = true;
            self.emit(Event::Front(FrontEvent::FrontClassified(id)));
        } else {
            self.release_ingress(id);
        }
    }

    pub(in crate::launcher) fn upgrade_ingress(&mut self, id: u64, head: &[u8]) {
        let fronts = &mut self.supervisor.fronts;
        let Some(flight) = fronts.relay.flight(id) else {
            return;
        };
        if !flight.classified || flight.upgraded || flight.browser {
            return;
        }
        if let Some(ingress) = &mut fronts.ingress {
            flight.upgraded = true;
            ingress.protected(flight.socket.0, flight.socket.1, Some(head));
        }
    }

    pub(in crate::launcher) fn admit_ingress(&mut self, id: u64, selected: Selection) {
        let Some(key) = self
            .supervisor
            .fronts
            .relay
            .flight(id)
            .filter(|f| f.hello)
            .and_then(|f| f.exchange.clone())
        else {
            return;
        };
        if self.admit_front(&key, &selected).is_ok() {
            self.emit(Event::Front(FrontEvent::FrontAdmitted(id)));
        } else {
            self.release_ingress(id);
        }
    }

    fn active_ingress(&mut self, id: u64) -> Option<Exchange> {
        self.supervisor
            .fronts
            .relay
            .flight(id)
            .filter(|f| f.hello && !f.reading)
            .and_then(|f| f.exchange.clone())
    }

    pub(in crate::launcher) fn dispatch_ingress(
        &mut self,
        id: u64,
        child: &Child,
        data: &[u8],
    ) -> bool {
        let Some(key) = self.active_ingress(id) else {
            return false;
        };
        if data.is_empty()
            || data.len() > 65536
            || self.delivery_target(&key).as_ref().ok() != Some(child)
        {
            return false;
        }
        // The worker can shut down this exchange's leg between the two
        // operations. Never forward a prefix or retry it on another holder.
        let mut admitted = vec![0; data.len()];
        self.front_input(&key, data).ok() == Some(data.len())
            && self.dispatch_front(&key, &mut admitted).ok() == Some(data.len())
            && admitted == data
    }

    pub(in crate::launcher) fn output_ingress(&mut self, id: u64, expires: u64, body: &[u8]) {
        let Some(key) = self.active_ingress(id) else {
            return;
        };
        if self.delivery_target(&key).is_err() || self.front_output(&key, body).is_err() {
            self.release_ingress(id);
            return;
        }
        self.send_ingress_output(id, expires, Output::Wire);
    }

    fn browser_exchange(&mut self, id: u64) -> Option<Exchange> {
        let flight = self.supervisor.fronts.relay.flight(id)?;
        if !flight.classified || flight.upgraded || flight.reading {
            return None;
        }
        flight.browser = true;
        flight.exchange.clone()
    }

    pub(in crate::launcher) fn read_front_asset(
        &mut self,
        id: u64,
        generation: &[u8],
        root: &str,
        path: &str,
    ) {
        let body = self
            .browser_exchange(id)
            .and_then(|key| self.browser_selection(&key).ok())
            .filter(|selected| selected.generation == generation)
            .and_then(|selected| {
                assets::browser_file(
                    &self.supervisor.protected.state,
                    &selected.generation,
                    root,
                    path,
                )
            });
        if let Some(bytes) = body {
            self.emit(Event::Front(FrontEvent::FrontAsset(id, bytes)));
        } else {
            self.release_ingress(id);
        }
    }

    pub(in crate::launcher) fn browser_reply(&mut self, id: u64, expires: u64, body: &[u8]) {
        if let Some(key) = self.browser_exchange(id)
            && self.browser_output(&key, body).is_ok()
        {
            self.send_ingress_output(id, expires, Output::Browser);
        } else {
            self.release_ingress(id);
        }
    }

    fn send_ingress_output(&mut self, id: u64, expires: u64, kind: Output) {
        let fronts = &mut self.supervisor.fronts;
        let Some(flight) = fronts.relay.flight(id) else {
            return;
        };
        let output = flight.writer.output.lock().unwrap().take();
        if let (Some(ingress), Some(bytes)) = (&mut fronts.ingress, output)
            && ingress.protected_output(kind, flight.socket, expires, &bytes)
        {
            flight.reading = true;
        } else {
            self.release_ingress(id);
        }
    }

    pub(in crate::launcher) fn release_ingress(&mut self, id: u64) {
        let Some(flight) = self.supervisor.fronts.relay.pending.get(&id) else {
            return;
        };
        if flight.writer.state.load(Ordering::Acquire) == STOPPED {
            if let Some(key) = flight.exchange.clone() {
                if self.finish_front(&key).is_err() {
                    return;
                }
            }
            self.supervisor.fronts.relay.pending.remove(&id);
        } else {
            let _ = flight.writer.clone().abort();
            self.supervisor.fronts.send_aborts();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_output_cannot_cross_the_abort_or_the_next_socket() {
        let mut alice = IngressOrigin::default();
        let mut bob = IngressOrigin::default();
        let mut other = alice.clone();
        assert_eq!(alice.try_release(b"first").unwrap(), 5);
        assert_eq!(
            other.try_release(b"second").unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(bob.try_release(b"independent").unwrap(), 11);
        assert_eq!(alice.abort().unwrap_err().kind(), io::ErrorKind::WouldBlock);
        assert!(other.output.lock().unwrap().is_none());
        assert_eq!(
            other.try_release(b"late").unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        assert_eq!(bob.output.lock().unwrap().take().unwrap(), b"independent");
        other.state.store(STOPPED, Ordering::Release);
        alice.abort().unwrap();
        assert_eq!(bob.try_release(b"continues").unwrap(), 9);
        assert_eq!(bob.output.lock().unwrap().take().unwrap(), b"continues");
    }

    #[test]
    fn protected_input_restores_only_one_message_on_the_exact_socket() {
        let mut fronts = Fronts::default();
        let mut received = Vec::new();
        fronts.protected_notice(
            9,
            33,
            7,
            b"caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaahead".to_vec(),
            &mut received,
        );
        let [ChildNotice::Event(Event::Front(FrontEvent::FrontOpening(id, _, _)))] = &received[..]
        else {
            panic!("missing opening");
        };
        let id = *id;
        received.clear();
        let pending = fronts.relay.flight(id).unwrap();
        pending.upgraded = true;
        fronts.protected_notice(11, 33, 7, b"hello".to_vec(), &mut received);
        assert!(
            matches!(&received[..], [ChildNotice::Event(Event::Front(FrontEvent::FrontHello(n, data)))] if *n == id && data == b"hello")
        );
        received.clear();
        fronts.protected_notice(11, 33, 7, b"unfunded".to_vec(), &mut received);
        fronts.relay.flight(id).unwrap().reading = true;
        fronts.protected_notice(11, 33, 6, b"stale".to_vec(), &mut received);
        fronts.protected_notice(11, 34, 7, b"other".to_vec(), &mut received);
        fronts.protected_notice(11, 33, 7, b"authorized".to_vec(), &mut received);
        fronts.protected_notice(11, 33, 7, b"repeat".to_vec(), &mut received);
        assert!(
            matches!(&received[..], [ChildNotice::Event(Event::Front(FrontEvent::FrontInput(n, data)))] if *n == id && data == b"authorized")
        );
    }
}
