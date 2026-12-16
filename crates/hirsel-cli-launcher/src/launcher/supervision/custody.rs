//! Live proof belongs to one locked launcher lifetime. The durable reservation
//! fence prevents reuse after a restart but cannot reconstitute this inventory.
use super::{Child, ChildSupervisor, Event, FxHashMap, HostCommand, HostReply, Launch, Mode, Role};
use crate::launcher::{
    session::{ExecutionOpening, ExecutionPin, Phase, PlaceReady, Reader, Seat, Wire, Writer},
    store_open::CurrentStore,
};
use hirsel_core_ids::launch::SupervisionEvidence;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ED25519, UnparsedPublicKey};
use rustix::fs::{self, FileType, Mode as FileMode, OFlags};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::os::fd::{BorrowedFd, OwnedFd};

#[derive(Default)]
pub(super) struct Custody(FxHashMap<String, Service>);

#[derive(PartialEq, Eq)]
enum Backing {
    Directory,
    Fleet((u64, u64), Seat, String),
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Stage {
    Reserved,
    Spawning,
    Offered,
    Accepting,
    Pinned,
    Asked,
    Checked,
    Attested,
}

#[derive(PartialEq, Eq)]
struct Activation {
    store: (u64, u64),
    version: u64,
    binding: [u8; 32],
    release: [u8; 32],
}

struct Service {
    term: SupervisionEvidence,
    executable: [u8; 32],
    backing: Backing,
    directory: Option<OwnedFd>,
    challenge: [u8; 32],
    previous: u64,
    stage: Stage,
    accepted: bool,
    nonce: [u8; 32],
    activation: Option<Activation>,
    pin: Option<ExecutionPin>,
    ask: Option<(ExecutionOpening, [u8; 32])>,
    // Accumulate exactly the prior codec rows, without retaining unbounded history.
    rows: Sha256,
    row_count: u32,
    row_bytes: usize,
}

// Compare both newly materialized Directory HEADER identities with the
// checked open. Recovery and full manifest validation remain Store operations.
fn manifest_matches(dir: &OwnedFd, name: &str, store: (u64, u64)) -> Option<()> {
    let fd = fs::openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        FileMode::empty(),
    )
    .ok()?;
    let stat = fs::fstat(&fd).ok()?;
    if FileType::from_raw_mode(stat.st_mode as _) != FileType::RegularFile
        || stat.st_size <= 72
        || stat.st_nlink != 1
    {
        return None;
    }
    let mut header = [0; 72];
    std::fs::File::from(fd).read_exact(&mut header).ok()?;
    let checksum = hirsel_tape_format::xxh3(&[
        &header[32..48],
        &[1],
        &header[56..64],
        &[0; 8],
        &header[..8],
        &header[16..],
    ]);
    (header[..8] == [1, 0, 1, 0, 56, 0, 0, 0]
        && header[8..16] == checksum.to_le_bytes()
        && &header[16..24] == b"HIRSTORE"
        && header[28..32] == [1, 0, 0, 0]
        && header[32..40] == store.0.to_le_bytes()
        && header[40..48] == store.1.to_le_bytes()
        && header[48..56] == [0; 8]
        && header[64..] == [0; 8])
        .then_some(())
}

fn random() -> Option<[u8; 32]> {
    let mut value = [0; 32];
    SystemRandom::new().fill(&mut value).ok()?;
    (value != [0; 32]).then_some(value)
}

impl Service {
    fn matches(&self, child: &Child) -> bool {
        child.group.incarnation == self.term.incarnation
            && child.group.name == self.term.group
            && child.role == Role::Serving(self.term.generation)
    }

    // Only reservations observed continuously before the spawn boundary
    // are vacant. An exec error, exit, or lost answer cannot certify vacancy.
    fn advance(&mut self, term: &SupervisionEvidence, last: u64) -> Option<()> {
        if self.term.generation != last
            || self.term.domain != term.domain
            || self.term.group != term.group
            || self.term.incarnation != term.incarnation
            || !term.prior_retired
            || term.generation != last.checked_add(1)?
        {
            return None;
        }
        match self.stage {
            Stage::Reserved => {}
            Stage::Attested => self.previous = last,
            _ => return None,
        }
        self.term = term.clone();
        self.stage = Stage::Reserved;
        self.accepted = false;
        Some(())
    }

    fn spawning(&mut self, dir: BorrowedFd<'_>, created: bool) -> Option<()> {
        if self.stage != Stage::Reserved {
            return None;
        }
        self.stage = Stage::Spawning;
        if self.backing == Backing::Directory {
            if let Some(first) = &self.directory {
                let prior = fs::fstat(first).ok()?;
                let now = fs::fstat(dir).ok()?;
                if created || (prior.st_dev, prior.st_ino) != (now.st_dev, now.st_ino) {
                    return None;
                }
            } else {
                if !created
                    || fs::Dir::read_from(dir).ok()?.any(|entry| {
                        !entry.is_ok_and(|e| matches!(e.file_name().to_bytes(), b"." | b".."))
                    })
                {
                    return None;
                }
                self.directory = Some(dir.try_clone_to_owned().ok()?);
            }
        }
        Some(())
    }

    fn opened(&mut self, child: &Child, ready: &PlaceReady) -> Option<Event> {
        if self.stage != Stage::Spawning || ready.version == 0 {
            return None;
        }
        let read = CurrentStore::read(&ready.read).ok()?;
        if read.id == (0, 0) || read.id != (ready.store_hi, ready.store_lo) {
            return None;
        }
        // Directory creation was exclusive and the same descriptor went to
        // the writer. For a remote Place only Fleet can prove Store creation.
        if self.backing == Backing::Directory {
            let dir = self.directory.as_ref()?;
            for name in ["MANIFEST.a", "MANIFEST.b"] {
                manifest_matches(dir, name, read.id)?;
            }
        }
        let activation = Activation {
            store: read.id,
            version: ready.version,
            binding: read.binding,
            release: ready.release.as_slice().try_into().ok()?,
        };
        if self
            .activation
            .as_ref()
            .is_some_and(|old| *old != activation)
        {
            return None;
        }
        self.activation = Some(activation);
        self.stage = Stage::Offered;
        Some(Event::ExecutionCustody(
            child.clone(),
            self.term.domain,
            self.nonce,
            self.challenge,
            self.previous,
        ))
    }

    fn pin(&mut self, bytes: &[u8]) -> Option<()> {
        let pin = ExecutionPin::decode(bytes).ok()?;
        if self.stage != Stage::Accepting
            || pin.original != self.activation.as_ref()?.store
            || pin.nonce != self.nonce
        {
            return None;
        }
        if let Some(prior) = &self.pin
            && (pin.namespace != prior.namespace
                || pin.original != prior.original
                || pin.creation != prior.creation
                || pin.all_inside != prior.all_inside
                || pin.authority != prior.authority)
        {
            return None;
        }
        self.pin = Some(pin);
        self.stage = Stage::Pinned;
        Some(())
    }

    fn asked(&mut self, bytes: &[u8]) -> Option<()> {
        if self.stage != Stage::Pinned || !self.accepted {
            return None;
        }
        let mut policy = Writer::default();
        self.pin.as_ref()?.policy(&mut policy);
        let mut r = Reader::new(bytes.strip_prefix(policy.0.as_slice())?);
        let opening = ExecutionOpening::get(&mut r).ok()?;
        let challenge: [u8; 32] = r.slice().ok()?.try_into().ok()?;
        if !r.finished() || challenge == [0; 32] || !self.matches_opening(&opening) {
            return None;
        }
        self.ask = Some((opening, challenge));
        self.stage = Stage::Asked;
        Some(())
    }

    fn vacancy(&self) -> Option<(u64, u64)> {
        let first = self.previous + 1;
        (first < self.term.generation).then(|| (first, self.term.generation - 1))
    }

    // Only the pinned external signer can turn a checked opening into a
    // predecessor. A replay, a shortened history or a different gap cannot.
    fn receipt(&mut self, bytes: &[u8]) -> Option<()> {
        if self.stage != Stage::Checked {
            return None;
        }
        let (opening, challenge) = self.ask.as_ref()?;
        let pin = self.pin.as_ref()?;
        let mut prefix = Writer::default();
        prefix.bytes(challenge);
        let start = prefix.0.len();
        pin.policy(&mut prefix);
        opening.put(&mut prefix);
        prefix.u32(self.row_count);
        let rest = bytes.strip_prefix(prefix.0.as_slice())?;
        let (rows, rest) = rest.split_at_checked(self.row_bytes)?;
        if Sha256::digest(rows) != self.rows.clone().finalize() {
            return None;
        }
        let mut gap = Writer::default();
        gap.option(&self.vacancy(), |w, &(first, last)| {
            w.u64(first);
            w.u64(last);
        });
        let signature = rest.strip_prefix(gap.0.as_slice())?;
        let history = &bytes[start..bytes.len() - signature.len()];
        let mut r = Reader::new(signature);
        let signature = r.slice().ok()?;
        if !r.finished() {
            return None;
        }
        let commitment = Sha256::new()
            .chain_update(b"hirsel.execution.admission.v1\0")
            .chain_update(history)
            .finalize();
        let mut message = b"hirsel.execution.receipt.v1\0".to_vec();
        message.extend(challenge);
        message.extend(commitment);
        UnparsedPublicKey::new(&ED25519, pin.authority)
            .verify(&message, signature)
            .ok()?;
        let mut row = Writer::default();
        row.u64(opening.term.generation);
        row.u64(opening.version);
        row.bytes(&opening.nonce);
        row.0.extend(gap.0);
        self.row_count = self.row_count.checked_add(1)?;
        self.row_bytes = self.row_bytes.checked_add(row.0.len())?;
        self.rows.update(row.0);
        self.ask = None;
        self.stage = Stage::Attested;
        Some(())
    }

    fn check(&mut self, opening: &ExecutionOpening) -> Option<Option<(u64, u64)>> {
        if self.stage != Stage::Asked
            || &self.ask.as_ref()?.0 != opening
            || !self.matches_opening(opening)
        {
            return None;
        }
        self.stage = Stage::Checked;
        Some(self.vacancy())
    }

    fn matches_opening(&self, opening: &ExecutionOpening) -> bool {
        let Some(activation) = self.activation.as_ref() else {
            return false;
        };
        self.accepted
            && self.term == opening.term
            && self.term.prior_retired
            && self
                .pin
                .as_ref()
                .is_some_and(|pin| pin.nonce == opening.nonce)
            && self.nonce == opening.nonce
            && activation.store == opening.store_id
            && opening.branch == 0
            && activation.version == opening.activation
            && opening.version >= opening.activation
            && activation.binding == opening.binding
            && activation.release == opening.release
            && self.executable == opening.executable
    }
}

impl Custody {
    fn disconnect(&mut self) -> bool {
        let before = self.0.len();
        self.0.retain(|_, s| s.stage == Stage::Attested);
        self.0.len() != before
    }

    pub(super) fn forget(&mut self, name: &str) {
        self.0.remove(name);
    }

    pub(super) fn reserve(
        &mut self,
        launch: &Launch,
        executable: [u8; 32],
        term: Option<&SupervisionEvidence>,
        last: Option<u64>,
    ) {
        let name = &launch.group.name;
        let old = self.0.remove(name);
        let Some(term) = term.filter(|t| t.prior_retired) else {
            return;
        };
        let Mode::Serving(_, serve) = &launch.mode else {
            return;
        };
        let backing = match (launch.place, &launch.seat) {
            (None, None) => Backing::Directory,
            (Some(place), Some((seat, tenant))) => {
                Backing::Fleet(place, seat.clone(), tenant.clone())
            }
            _ => return,
        };
        let Some(nonce) = random() else { return };
        let service = match (old, last) {
            (None, None) if term.generation == 1 => {
                if backing == Backing::Directory
                    && (serve.activation != 0 || serve.store_id.is_some())
                {
                    return;
                }
                let Some(challenge) = random() else { return };
                Service {
                    term: term.clone(),
                    executable,
                    backing,
                    directory: None,
                    challenge,
                    previous: 0,
                    stage: Stage::Reserved,
                    accepted: false,
                    nonce,
                    activation: None,
                    pin: None,
                    ask: None,
                    rows: Sha256::new(),
                    row_count: 0,
                    row_bytes: 0,
                }
            }
            (Some(mut service), Some(last))
                if service.executable == executable && service.backing == backing =>
            {
                if service.advance(term, last).is_none() || service.nonce == nonce {
                    return;
                }
                service.nonce = nonce;
                service
            }
            _ => return,
        };
        self.0.insert(name.clone(), service);
    }

    fn current(&mut self, child: &Child) -> Option<&mut Service> {
        self.0
            .get_mut(&child.group.name)
            .filter(|s| s.matches(child))
    }

    pub(super) fn spawning(&mut self, child: &Child, dir: BorrowedFd<'_>, created: bool) {
        if let Some(s) = self.current(child)
            && s.spawning(dir, created).is_none()
        {
            self.forget(&child.group.name);
        }
    }

    pub(super) fn opened(&mut self, child: &Child, ready: &PlaceReady) -> Option<Event> {
        let service = self.current(child)?;
        let event = service.opened(child, ready);
        if event.is_none() {
            self.forget(&child.group.name);
        }
        event
    }

    // A pin can be queued behind StoreAccepted even under backpressure.
    // The ask still requires the tracked acceptance frame to have arrived.
    pub(super) fn accepting(&mut self, child: &Child) {
        if let Some(s) = self.current(child)
            && s.stage == Stage::Offered
        {
            s.stage = Stage::Accepting;
        }
    }

    pub(super) fn accepted(&mut self, child: &Child) {
        if let Some(s) = self.current(child) {
            s.accepted = true;
        }
    }

    pub(super) fn withdraw(&mut self, child: &Child) {
        if let Some(s) = self.current(child)
            && s.stage != Stage::Attested
        {
            self.forget(&child.group.name);
        }
    }

    pub(super) fn command(&mut self, child: &Child, command: &HostCommand) -> bool {
        match command {
            HostCommand::ExecutionPin(bytes) => {
                return self.current(child).is_some_and(|s| s.pin(bytes).is_some());
            }
            HostCommand::ExecutionReceipt(bytes) => {
                let Some(s) = self.current(child) else {
                    return false;
                };
                return s.receipt(bytes).is_some();
            }
            HostCommand::Drain
            | HostCommand::Stage { .. }
            | HostCommand::Cutover(..)
            | HostCommand::Import(..) => self.withdraw(child),
            _ => {}
        }
        true
    }

    pub(super) fn reply(&mut self, child: &Child, reply: &HostReply) -> bool {
        match reply {
            HostReply::ExecutionAsk(bytes) => {
                let Some(s) = self.current(child) else {
                    return false;
                };
                return s.asked(bytes).is_some();
            }
            HostReply::Deposed(..) | HostReply::StoreMismatch(..) | HostReply::Drained => {
                self.withdraw(child)
            }
            _ => {}
        }
        true
    }
}

impl ChildSupervisor {
    pub(in crate::launcher) fn disconnect_custody(&mut self) -> bool {
        self.custody.disconnect()
    }

    pub(in crate::launcher) fn check_custody(
        &mut self,
        opening: &ExecutionOpening,
    ) -> Option<Option<(u64, u64)>> {
        let term = &opening.term;
        let child = Child {
            group: super::Group {
                name: term.group.clone(),
                incarnation: term.incarnation,
            },
            role: Role::Serving(term.generation),
        };
        self.live_custody(&child)?.check(opening)
    }

    pub(super) fn can_attest(&mut self, child: &Child) -> bool {
        self.live_custody(child)
            .is_some_and(|service| service.stage == Stage::Checked)
    }

    fn live_custody(&mut self, child: &Child) -> Option<&mut Service> {
        let term = self.custody.current(child)?.term.clone();
        if !term.prior_retired {
            return None;
        }
        let root = self.cgroup_root.as_deref()?;
        let boot = crate::host::current_boot_id().ok()??;
        if !self.reservation_matches(&term)
            || SupervisionEvidence::domain_for(root, &boot).ok()? != term.domain
            || self.group_serving_count(&child.group) != 1
            || self.ordered_stops.contains(child)
            || self
                .listener(&child.group)
                .is_none_or(|l| l.retiring || l.stream.is_none())
        {
            return None;
        }
        let phase = self.control.child_phase(child)??;
        let process = self.children.get(child)?.process.as_ref()?;
        let running = process.child.as_ref()?;
        if !matches!(phase, Phase::Started)
            || !self.control.store_accepted(child)
            || process.endpoint.as_ref()?.closed
            || running.status.is_some()
            || !running
                .group
                .as_ref()?
                .holds(root, child, running.process.pid())
                .ok()?
            || running.process.exited()
        {
            return None;
        }
        self.custody.current(child)
    }
}

#[cfg(test)]
mod tests;
