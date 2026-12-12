//! NET-21. Only this broker can release an escrow. Reading EOF on a child
//! channel is never evidence that its process or descendants have exited.
use super::session::{Group, Launch, Mode};
use super::spawn::RunningChild;
use hirsel_core_net::handover_wire::{Frame::*, *};
use std::collections::BTreeMap;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};

const VERSION: (u16, u16) = (HANDOVER_WIRE_V1, TCP_OPTION_LAYOUT_V1);
const OFFER_MS: u64 = 5000;
const ESCROW_MS: u64 = 30000;

#[derive(Clone, Debug)]
pub(super) enum Refused {
    Failed,
    Rejected(String),
    VersionMismatch,
    HeadroomExhausted,
    Fence,
    ActivationLost,
}
impl From<io::Error> for Refused {
    fn from(_: io::Error) -> Self {
        Self::Failed
    }
}
type Result<T> = std::result::Result<T, Refused>;

pub(super) trait Custody {
    /// Return only after reap and, for cgroup custody, populated 0.
    fn reap(&mut self, grace: Duration, terminate: bool) -> io::Result<()>;
}

impl Custody for RunningChild {
    fn reap(&mut self, grace: Duration, terminate: bool) -> io::Result<()> {
        // Keep the leader unreaped until Darwin has signalled its entire
        // process group. Its PID cannot be reused during that interval.
        let wait = |duration| {
            let end = Instant::now() + duration;
            while !self.process.exited() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        wait(grace);
        if terminate && !self.process.exited() {
            self.signal(libc::SIGTERM)?;
            wait(Duration::from_millis(100));
        }
        if crate::host::KILL_INCLUDES_GROUP || !self.process.exited() {
            self.signal(libc::SIGKILL)?;
        }
        let deadline = super::cgroup::drain_deadline();
        self.wait_leader(Some(deadline))?;
        if let Some(group) = &self.group {
            self.oom_kills = group.oom_kills();
            group.kill_and_wait_empty(deadline)?;
        }
        Ok(())
    }
}

pub(super) struct Endpoint {
    pub wire: Channel,
    pub foreign: bool,
    pub claimant: bool,
    pub hello: bool,
}

impl Endpoint {
    pub fn compatible(&mut self, end: Instant) -> Result<()> {
        if !self.hello {
            match self.wire.receive(Channel::deadline(end))?.0 {
                ChildHello {
                    wire_version,
                    tcp_option_layout_version,
                    ..
                } if (wire_version, tcp_option_layout_version) == VERSION => self.hello = true,
                _ => return Err(Refused::VersionMismatch),
            }
        }
        Ok(())
    }

    fn ready(&mut self, end: Instant) -> Result<u32> {
        if !self.claimant {
            return Err(Refused::Failed);
        }
        self.compatible(end)?;
        match self.wire.receive(Channel::deadline(end))?.0 {
            ClaimStart { fd_headroom } => Ok(fd_headroom),
            _ => Err(Refused::Failed),
        }
    }

    fn abort(&self, id: u64, reason: &Refused) {
        let (reason_tag, detail) = match reason {
            Refused::Rejected(message) => (1, message.clone()),
            Refused::VersionMismatch => (2, String::new()),
            Refused::HeadroomExhausted => (3, String::new()),
            _ => (0, String::new()),
        };
        let _ = self.wire.send(
            &HandoverAbort {
                id,
                reason_tag,
                detail,
            },
            None,
            Channel::deadline(Instant::now() + Duration::from_millis(500)),
        );
    }
}

struct Item {
    fd: OwnedFd,
    meta: HandoverSocketMeta,
    state: Vec<u8>,
}

struct LauncherEscrow {
    id: u64,
    expires: Instant,
    items: Vec<Item>,
    total: u64,
}

impl LauncherEscrow {
    fn collect(old: &mut Endpoint, id: u64, headroom: u32, end: Instant) -> Result<Self> {
        if id == 0 || old.claimant {
            return Err(Refused::Failed);
        }
        old.compatible(end)?;
        let wire = &mut old.wire;
        wire.send(
            &HandoverRequest {
                id,
                deadline_ms: OFFER_MS,
                max_sockets: MAX_SOCKETS,
                max_socket_state_bytes: MAX_SOCKET_STATE,
                max_total_state_bytes: MAX_TOTAL_STATE,
            },
            None,
            Channel::deadline(end),
        )?;
        let (count, total) = match wire.receive(Channel::deadline(end))?.0 {
            OfferBegin {
                id: i,
                count,
                total_state_bytes,
            } if i == id && count <= MAX_SOCKETS && total_state_bytes <= MAX_TOTAL_STATE => {
                (count, total_state_bytes)
            }
            OfferDecline { id: i, reason } if i == id => return Err(Refused::Rejected(reason)),
            _ => return Err(Refused::Failed),
        };
        if count > headroom.min(fd_headroom(256)) {
            return Err(Refused::HeadroomExhausted);
        }
        wire.send(&OfferGo { id }, None, Channel::deadline(end))?;
        let mut items = Vec::with_capacity(count as usize);
        let mut left = total;
        for expected in 0..count {
            let (
                OfferItem {
                    id: i,
                    seq,
                    meta,
                    state,
                },
                Some(fd),
            ) = wire.receive(Channel::deadline(end))?
            else {
                return Err(Refused::Failed);
            };
            if i != id || seq != expected || state.len() > MAX_SOCKET_STATE as usize {
                return Err(Refused::Failed);
            }
            left = left
                .checked_sub(state.len() as u64)
                .ok_or(Refused::Failed)?;
            items.push(Item { fd, meta, state });
        }
        if left != 0 || wire.receive(Channel::deadline(end))?.0 != (OfferEnd { id }) {
            return Err(Refused::Failed);
        }
        Ok(Self {
            id,
            expires: Instant::now() + Duration::from_millis(ESCROW_MS),
            items,
            total,
        })
    }

    fn deliver(&self, new: &mut Endpoint, headroom: u32, end: Instant) -> Result<()> {
        let wire = &mut new.wire;
        let id = self.id;
        let count = self.items.len() as u32;
        if count > headroom {
            return Err(Refused::HeadroomExhausted);
        }
        wire.send(
            &DeliverBegin {
                id,
                count,
                total_state_bytes: self.total,
            },
            None,
            Channel::deadline(end),
        )?;
        // A claimant can reject the first item while the launcher is still
        // sending the rest. Preserve that diagnostic even on a broken pipe.
        let sent = (|| -> io::Result<()> {
            for (seq, item) in self.items.iter().enumerate() {
                wire.send(
                    &DeliverItem {
                        id,
                        seq: seq as u32,
                        meta: item.meta,
                        state: item.state.clone(),
                    },
                    Some(item.fd.as_fd()),
                    Channel::deadline(end),
                )?;
            }
            wire.send(&DeliverEnd { id }, None, Channel::deadline(end))
        })();
        match wire.receive(Channel::deadline(end))?.0 {
            HandoverPrepared { id: i } if i == id && sent.is_ok() => Ok(()),
            HandoverReject { id: i, detail, .. } if i == id => Err(Refused::Rejected(detail)),
            _ => Err(Refused::Failed),
        }
    }

    fn activate(self, new: &mut Endpoint) -> Result<u32> {
        let id = self.id;
        let count = self.items.len() as u32;
        drop(self);
        new.wire
            .send(
                &HandoverActivate { id },
                None,
                Channel::deadline(Instant::now() + Duration::from_secs(1)),
            )
            .map_err(|_| Refused::ActivationLost)?;
        new.claimant = false;
        Ok(count)
    }
}

pub(super) enum Schedule {
    WarmOverlap,
    EscrowAcrossReap,
}

pub(super) struct HandoverBroker {
    held: BTreeMap<Group, LauncherEscrow>,
    fence_timeout_ms: u64,
    old_exit_timeout_ms: u64,
}

impl Default for HandoverBroker {
    fn default() -> Self {
        Self {
            held: BTreeMap::new(),
            fence_timeout_ms: 500,
            old_exit_timeout_ms: 2000,
        }
    }
}

pub(super) fn allowed(launch: &Launch) -> bool {
    launch.recording.is_none() && matches!(launch.mode, Mode::Serving(..))
}

impl HandoverBroker {
    pub fn next_expiry(&self) -> Option<Instant> {
        self.held.values().map(|e| e.expires).min()
    }
    pub fn expire(&mut self, now: Instant) {
        self.held.retain(|_, e| e.expires > now);
    }
    pub fn discard(&mut self, group: &Group) {
        self.held.remove(group);
    }

    fn fence(
        &self,
        old: &mut Endpoint,
        process: &mut impl Custody,
        id: u64,
        schedule: Schedule,
    ) -> Result<bool> {
        let end = Instant::now() + Duration::from_millis(self.fence_timeout_ms);
        let sent = old
            .wire
            .send(&HandoverCommit { id }, None, Channel::deadline(end))
            .is_ok();
        if sent
            && !old.foreign
            && matches!(schedule, Schedule::WarmOverlap)
            && matches!(old.wire.receive(Channel::deadline(end)),Ok((HandoverFenced{id:i},None)) if i==id)
        {
            return Ok(false);
        }
        process
            .reap(end.saturating_duration_since(Instant::now()), false)
            .map_err(|_| Refused::Fence)?;
        Ok(true)
    }

    pub fn warm(
        &self,
        id: u64,
        old: &mut Endpoint,
        old_process: &mut impl Custody,
        new: &mut Endpoint,
        new_process: &mut impl Custody,
    ) -> Result<u32> {
        if id == 0 || old.claimant || !new.claimant {
            return Err(Refused::Failed);
        }
        let end = Instant::now() + Duration::from_millis(OFFER_MS);
        let ready = new.ready(end).and_then(|room| {
            old.compatible(end)?;
            Ok(room)
        });
        let room = match ready {
            Ok(room) => room,
            Err(e) => {
                new_process
                    .reap(Duration::ZERO, false)
                    .map_err(|_| Refused::Fence)?;
                return Err(e);
            }
        };
        let escrow = match LauncherEscrow::collect(old, id, room, end) {
            Ok(escrow) => escrow,
            Err(e) => {
                new_process
                    .reap(Duration::ZERO, false)
                    .map_err(|_| Refused::Fence)?;
                if !matches!(e, Refused::Rejected(_)) {
                    old.abort(id, &e);
                }
                return Err(e);
            }
        };
        if let Err(e) = escrow.deliver(new, room, end) {
            new_process
                .reap(Duration::ZERO, false)
                .map_err(|_| Refused::Fence)?;
            drop(escrow);
            old.abort(id, &e);
            return Err(e);
        }
        let exited = self.fence(old, old_process, id, Schedule::WarmOverlap)?;
        let result = escrow.activate(new);
        if !exited {
            old_process
                .reap(Duration::from_millis(self.old_exit_timeout_ms), true)
                .map_err(|_| Refused::Fence)?;
        }
        result
    }

    pub fn export(
        &mut self,
        group: Group,
        id: u64,
        target: (u16, u16),
        old: &mut Endpoint,
        process: &mut impl Custody,
    ) -> Result<u32> {
        if target != VERSION {
            return Err(Refused::VersionMismatch);
        }
        if id == 0 || old.claimant || self.held.contains_key(&group) {
            return Err(Refused::Failed);
        }
        let end = Instant::now() + Duration::from_millis(OFFER_MS);
        old.compatible(end)?;
        let escrow = match LauncherEscrow::collect(old, id, u32::MAX, end) {
            Ok(e) => e,
            Err(e) => {
                if !matches!(e, Refused::Rejected(_)) {
                    old.abort(id, &e);
                }
                return Err(e);
            }
        };
        self.fence(old, process, id, Schedule::EscrowAcrossReap)?;
        let count = escrow.items.len() as u32;
        self.held.insert(group, escrow);
        Ok(count)
    }

    pub fn claim(
        &mut self,
        group: &Group,
        id: u64,
        new: &mut Endpoint,
        process: &mut impl Custody,
    ) -> Result<u32> {
        if !new.claimant {
            return Err(Refused::Failed);
        }
        let escrow = self
            .held
            .get(group)
            .filter(|e| e.id == id)
            .ok_or(Refused::Failed)?;
        let end = escrow
            .expires
            .min(Instant::now() + Duration::from_millis(OFFER_MS));
        if let Err(e) = new
            .ready(end)
            .and_then(|room| escrow.deliver(new, room, end))
        {
            process
                .reap(Duration::ZERO, false)
                .map_err(|_| Refused::Fence)?;
            return Err(e);
        }
        self.held
            .remove(group)
            .ok_or(Refused::Failed)?
            .activate(new)
    }
}

#[cfg(test)]
mod laws;
