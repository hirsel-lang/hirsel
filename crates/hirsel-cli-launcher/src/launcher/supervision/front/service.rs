use super::inventory::{Inventory, denied};
use super::{Child, ChildSupervisor, Fronts, Group, Role};
use crate::launcher::pack_host::front::{
    Action, EndStatus, Exchange, Origin, Owner, Publication, Receipt,
};
use crate::launcher::session::Event;
use crate::launcher::session::{FrontEvent, FrontPolicyCut};
use crate::launcher::session::{Launch, Mode, Selection, Wire, Writer};
use crate::launcher::{Images, Launcher};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;

struct Answer {
    stream: UnixStream,
    bytes: Vec<u8>,
}

struct Holder {
    owner: Owner,
    stream: UnixStream,
    receiver: UnixStream,
    packed: bool,
    answer: Option<Answer>,
}

struct Slot {
    target: Child,
    decision: Option<(Selection, u64)>,
    origin: Owner,
    writer: Box<dyn Origin>,
    holder: Option<Holder>,
    stale: bool,
    ending: bool,
}

#[derive(Default)]
pub(super) struct Service {
    slots: BTreeMap<Exchange, Slot>,
    wakes: BTreeMap<Child, Exchange>,
}

impl Service {
    fn open(&mut self, exchange: &Exchange) -> io::Result<&mut Slot> {
        self.slots
            .get_mut(exchange)
            .filter(|s| !s.ending && !s.stale)
            .ok_or_else(denied)
    }
}

impl Fronts {
    pub(in crate::launcher::supervision) fn invalidate_owner(&mut self, child: &Child) {
        for slot in self
            .service
            .slots
            .values_mut()
            .filter(|s| &s.target == child)
        {
            slot.stale = true;
        }
    }

    pub(super) fn ingress_lost(&mut self) {
        for slot in self.service.slots.values_mut() {
            slot.stale = true;
        }
    }

    pub(in crate::launcher::supervision) fn invalidate_pending(&mut self, child: &Child) {
        for slot in self.service.slots.values_mut() {
            if slot.holder.is_none() && slot.target == *child {
                slot.stale = true;
            }
        }
    }

    pub(in crate::launcher::supervision) fn dispatch_allowed(
        &mut self,
        child: &Child,
        recorded: bool,
    ) -> bool {
        let Some(exchange) = self.service.wakes.remove(child) else {
            return true;
        };
        self.service
            .open(&exchange)
            .is_ok_and(|s| !recorded && s.holder.is_none() && s.target == *child)
    }
}

impl ChildSupervisor {
    pub(super) fn invalidate_selection(&mut self, group: &Group, selected: Option<u64>) {
        for slot in self.fronts.service.slots.values_mut() {
            if slot.holder.is_none()
                && slot.origin.route.group() == *group
                && !matches!(slot.target.role, Role::Serving(g) if Some(g) == selected)
            {
                slot.stale = true;
            }
        }
    }

    fn release_leg(&mut self, holder: &Holder) {
        if holder.packed {
            let _ = self.front_order(&holder.owner, Action::Release, vec![]);
        }
    }

    fn stop_leg(&mut self, holder: &mut Holder, id: u64) -> io::Result<bool> {
        if !holder.packed {
            holder.stream.shutdown(Shutdown::Both)?;
            return Ok(true);
        }
        let mut expected = Writer::default();
        expected.u64(id);
        holder.owner.put(&mut expected);
        if holder.answer.is_none() {
            let (stream, worker) = UnixStream::pair()?;
            stream.set_nonblocking(true)?;
            self.front_order(&holder.owner, Action::End(id), vec![worker.into()])?;
            holder.answer = Some(Answer {
                stream,
                bytes: Vec::new(),
            });
        }
        let answer = holder.answer.as_mut().unwrap();
        match (&mut answer.stream)
            .take((expected.0.len() + 1 - answer.bytes.len()) as u64)
            .read_to_end(&mut answer.bytes)
        {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(false),
            result => {
                let received = holder.answer.take().unwrap();
                result?;
                Ok(received.bytes == expected.0)
            }
        }
    }

    fn stop_owner(&mut self, owner: &Owner, id: u64) -> io::Result<bool> {
        let exchange = owner.exchange();
        let Some(slot) = self.fronts.service.slots.get_mut(&exchange) else {
            return Ok(false);
        };
        if !slot.ending {
            return Ok(false);
        }
        if slot.origin == *owner {
            slot.writer.abort()?;
            return Ok(true);
        }
        let Some(mut holder) = slot.holder.take() else {
            return Ok(false);
        };
        let result = if holder.owner == *owner {
            self.stop_leg(&mut holder, id)
        } else {
            Ok(false)
        };
        self.fronts.service.slots.get_mut(&exchange).unwrap().holder = Some(holder);
        result
    }
}

impl<I: Images> Launcher<I> {
    /// Register the Catalog's fresh, unrecorded one-host publication.
    pub fn register_front(&mut self, route: Publication, capacity: u64) -> io::Result<()> {
        Inventory::create(&self.supervisor.protected.state, route, capacity)
    }

    pub fn reserve_front(
        &mut self,
        route: &Publication,
        serial: u64,
        generation: u64,
        origin: Box<dyn Origin>,
    ) -> io::Result<Exchange> {
        let supervisor = &mut self.supervisor;
        let state = &supervisor.protected.state;
        let mut inventory = Inventory::load(state, route)?;
        let owner = inventory.reserve(serial)?;
        let target = Child {
            group: route.group(),
            role: Role::Serving(generation),
        };
        if supervisor.fronts.recorded.contains(&target) {
            return Err(denied());
        }
        inventory.save(state)?;
        let exchange = Exchange(route.clone(), owner.owner);
        supervisor.fronts.service.slots.insert(
            exchange.clone(),
            Slot {
                target,
                decision: None,
                origin: owner,
                writer: origin,
                holder: None,
                stale: false,
                ending: false,
            },
        );
        Ok(exchange)
    }

    pub fn wake_front(
        &mut self,
        exchange: &Exchange,
        instance: u64,
        launch: Launch,
    ) -> io::Result<()> {
        let child = launch.child();
        let fronts = &mut self.supervisor.fronts;
        if launch.recording.is_some()
            || !matches!(launch.mode, Mode::Serving(1.., _))
            || self.journal.is_pending(&child)
            || self.supervisor.start_queue.contains_key(&child)
            || fronts.service.wakes.contains_key(&child)
        {
            return Err(denied());
        }
        let slot = fronts.service.open(exchange)?;
        if slot.target.group != child.group
            || slot.target.role != Role::Serving(0)
            || slot.holder.is_some()
            || slot.origin.grant_instance != 0
        {
            return Err(denied());
        }
        let state = &self.supervisor.protected.state;
        let mut inventory = Inventory::load(state, &exchange.0)?;
        let owner = inventory.classify(&slot.origin, instance, 0)?;
        inventory.save(state)?;
        slot.origin = owner;
        slot.target = child.clone();
        fronts.service.wakes.insert(child.clone(), exchange.clone());
        self.start(launch);
        if !self.journal.is_pending(&child) && !self.supervisor.start_queue.contains_key(&child) {
            self.supervisor.fronts.service.wakes.remove(&child);
        }
        Ok(())
    }

    /// Bind the final decision before upgrade. Hello must still recheck the
    /// same release and exchange before either direction can deliver bytes.
    pub fn classify_front(
        &mut self,
        exchange: &Exchange,
        instance: u64,
        expected: &Selection,
    ) -> io::Result<()> {
        let (generation, transfer) = self.check_front(exchange, expected)?;
        let slot = self.supervisor.fronts.service.open(exchange)?;
        if slot.origin.generation != 0 {
            return Err(denied());
        }
        let state = &self.supervisor.protected.state;
        let mut inventory = Inventory::load(state, &exchange.0)?;
        let origin = inventory.classify(&slot.origin, instance, generation)?;
        inventory.save(state)?;
        slot.decision = Some((expected.clone(), transfer));
        slot.origin = origin;
        Ok(())
    }

    fn check_front(&mut self, exchange: &Exchange, expected: &Selection) -> io::Result<(u64, u64)> {
        let supervisor = &mut self.supervisor;
        let slot = supervisor.fronts.service.open(exchange)?;
        let child = slot.target.clone();
        let Role::Serving(generation) = child.role else {
            return Err(denied());
        };
        let accepting = supervisor
            .fronts
            .accepting
            .get(&child.group)
            .filter(|a| a.child == child && !a.withdrawing)
            .ok_or_else(denied)?;
        if generation == 0
            || slot.holder.is_some()
            || supervisor.fronts.recorded.contains(&child)
            || !supervisor.front_release_matches(&child, expected)
            || supervisor.control.selected(&child.group) != Some(generation)
            || !supervisor.control.store_accepted(&child)
            || supervisor.control.child_selection(&child) != Some(expected)
        {
            return Err(denied());
        }
        Ok((generation, accepting.transfer))
    }

    fn check_classified(&mut self, exchange: &Exchange, expected: &Selection) -> io::Result<()> {
        let (generation, transfer) = self.check_front(exchange, expected)?;
        let slot = self.supervisor.fronts.service.open(exchange)?;
        if slot
            .decision
            .as_ref()
            .is_none_or(|(selection, t)| selection != expected || *t != transfer)
            || slot.origin.generation != generation
            || slot.origin.grant_instance == 0
        {
            return Err(denied());
        }
        Ok(())
    }

    pub fn admit_front(&mut self, exchange: &Exchange, expected: &Selection) -> io::Result<()> {
        self.check_classified(exchange, expected)?;
        self.supervisor.attach_exchange(exchange)
    }

    // Asset delivery shares the classified writer and its cut receipts.
    // It must never acquire a guest holder or cross a selection change.
    pub(super) fn browser_selection(&mut self, exchange: &Exchange) -> io::Result<Selection> {
        let slot = self.supervisor.fronts.service.open(exchange)?;
        let (expected, _) = slot.decision.clone().ok_or_else(denied)?;
        self.check_classified(exchange, &expected)?;
        Ok(expected)
    }

    pub(super) fn browser_output(&mut self, exchange: &Exchange, body: &[u8]) -> io::Result<()> {
        self.browser_selection(exchange)?;
        let slot = self.supervisor.fronts.service.open(exchange)?;
        if slot.writer.try_release(body)? != body.len() {
            return Err(denied());
        }
        Ok(())
    }

    pub(super) fn delivery_target(&mut self, exchange: &Exchange) -> io::Result<Child> {
        let supervisor = &mut self.supervisor;
        let slot = supervisor.fronts.service.open(exchange)?;
        let target = slot.target.clone();
        let (expected, transfer) = slot.decision.clone().ok_or_else(denied)?;
        if slot.holder.is_none()
            || !supervisor
                .fronts
                .accepting
                .get(&target.group)
                .is_some_and(|a| a.child == target && !a.withdrawing && a.transfer == transfer)
            || !supervisor.front_release_matches(&target, &expected)
            || !matches!(target.role, Role::Serving(g) if supervisor.control.selected(&target.group) == Some(g))
            || !supervisor.control.store_accepted(&target)
            || supervisor.control.child_selection(&target) != Some(&expected)
        {
            return Err(denied());
        }
        Ok(target)
    }

    pub fn front_input(&mut self, exchange: &Exchange, bytes: &[u8]) -> io::Result<usize> {
        let slot = self.supervisor.fronts.service.open(exchange)?;
        slot.holder.as_mut().ok_or_else(denied)?.stream.write(bytes)
    }

    pub fn dispatch_front(&mut self, exchange: &Exchange, target: &mut [u8]) -> io::Result<usize> {
        let slot = self.supervisor.fronts.service.open(exchange)?;
        slot.holder
            .as_mut()
            .ok_or_else(denied)?
            .receiver
            .read(target)
    }

    pub fn front_output(&mut self, exchange: &Exchange, bytes: &[u8]) -> io::Result<usize> {
        let slot = self.supervisor.fronts.service.open(exchange)?;
        if slot.holder.is_none() {
            return Err(denied());
        }
        slot.writer.try_release(bytes)
    }

    /// Called only after ordinary teardown has quiesced the origin, including
    /// its callbacks. A hard end always requires explicit abort receipts.
    pub fn finish_front(&mut self, exchange: &Exchange) -> io::Result<()> {
        let supervisor = &mut self.supervisor;
        let state = &supervisor.protected.state;
        let slot = supervisor
            .fronts
            .service
            .slots
            .get(exchange)
            .filter(|s| !s.ending)
            .ok_or_else(denied)?;
        let mut inventory = Inventory::load(state, &exchange.0)?;
        inventory.finish(&slot.origin, slot.holder.as_ref().map(|h| &h.owner))?;
        inventory.save(state)?;
        let slot = supervisor.fronts.service.slots.remove(exchange).unwrap();
        if let Some(holder) = slot.holder {
            supervisor.release_leg(&holder);
        }
        Ok(())
    }

    /// Retry this same selection to collect outstanding physical receipts.
    /// Only reconcile_front records receipt delivery.
    pub fn end_front(
        &mut self,
        route: &Publication,
        operation_id: u64,
        grants: &[u64],
    ) -> io::Result<Vec<Receipt>> {
        let supervisor = &mut self.supervisor;
        let state = &supervisor.protected.state;
        let mut inventory = Inventory::load(state, route)?;
        let new = inventory.begin(operation_id, grants)?;
        let pending = inventory.outstanding(operation_id);
        for owner in &pending {
            if let Some(slot) = supervisor.fronts.service.slots.get_mut(&owner.exchange()) {
                slot.ending = true;
            }
        }
        if new {
            inventory.save(state)?
        }
        let mut changed = false;
        for owner in pending {
            if let Ok(true) = supervisor.stop_owner(&owner, operation_id) {
                inventory.issue(operation_id, owner);
                changed = true;
            }
        }
        if changed {
            inventory.save(&supervisor.protected.state)?;
        }
        Ok(inventory.issued(operation_id).collect())
    }

    pub(in crate::launcher) fn collect_front_receipts(
        &mut self,
        group: Group,
        publication: u64,
        operation: u64,
        grants: &[u64],
    ) -> io::Result<()> {
        let route = Publication {
            birth: group.name.clone(),
            incarnation: group.incarnation,
            publication,
        };
        let issued = self.end_front(&route, operation, grants)?;
        self.supervisor.fronts.send_aborts();
        for receipt in issued {
            self.reconcile_front(&receipt)?;
        }
        let status = self.front_status(&route, operation)?;
        for receipt in status.stopped() {
            let owner = receipt.owner();
            self.supervisor.fronts.relay.forget(&owner.exchange());
            self.emit(Event::Front(FrontEvent::FrontWriterStopped(
                group.clone(),
                publication,
                operation,
                owner.grant_instance,
                owner.generation,
                owner.owner,
            )));
        }
        if status.policy_committed {
            self.emit(Event::Front(FrontEvent::FrontPolicyCommitted(
                group,
                publication,
                operation,
            )));
        }
        Ok(())
    }

    pub fn reconcile_front(&mut self, receipt: &Receipt) -> io::Result<EndStatus> {
        let supervisor = &mut self.supervisor;
        let state = &supervisor.protected.state;
        let owner = receipt.owner();
        let mut inventory = Inventory::load(state, &owner.route)?;
        inventory.receive(receipt)?;
        inventory.save(state)?;
        let status = inventory.status(receipt.operation_id())?;
        let key = owner.exchange();
        if !status.pending.iter().any(|o| o.owner == key.1)
            && let Some(slot) = supervisor.fronts.service.slots.remove(&key)
            && let Some(holder) = slot.holder
        {
            supervisor.release_leg(&holder);
        }
        Ok(status)
    }

    // A status request cannot attest policy. Only the matching serving Hub's
    // private ticket can, and both sides of the wait check the saved cut.
    pub(in crate::launcher) fn front_policy_ready(
        &mut self,
        hub: &Child,
        cut: &FrontPolicyCut,
    ) -> bool {
        let supervisor = &mut self.supervisor;
        if hub.role != Role::Serving(cut.generation)
            || cut.generation == 0
            || supervisor.fronts.recorded.contains(hub)
            || supervisor.control.selected(&hub.group) != Some(cut.generation)
            || !supervisor.control.store_accepted(hub)
        {
            return false;
        }
        let route = Publication {
            birth: cut.group.name.clone(),
            incarnation: cut.group.incarnation,
            publication: cut.publication,
        };
        Inventory::load(&supervisor.protected.state, &route)
            .is_ok_and(|i| i.awaiting_policy(cut.operation, &cut.instances))
    }

    pub(in crate::launcher) fn accept_front_policy(&mut self, hub: &Child, cut: &FrontPolicyCut) {
        if !self.front_policy_ready(hub, cut) {
            return;
        }
        let route = Publication {
            birth: cut.group.name.clone(),
            incarnation: cut.group.incarnation,
            publication: cut.publication,
        };
        if self
            .front_policy_committed(&route, cut.operation)
            .is_ok_and(|s| s.confirmed())
        {
            self.emit(Event::Front(FrontEvent::FrontPolicyCommitted(
                cut.group.clone(),
                cut.publication,
                cut.operation,
            )));
        }
    }

    pub fn front_policy_committed(
        &mut self,
        route: &Publication,
        operation_id: u64,
    ) -> io::Result<EndStatus> {
        let state = &self.supervisor.protected.state;
        let mut inventory = Inventory::load(state, route)?;
        inventory.commit(operation_id)?;
        inventory.save(state)?;
        inventory.status(operation_id)
    }

    pub fn front_status(&self, route: &Publication, operation_id: u64) -> io::Result<EndStatus> {
        Inventory::load(&self.supervisor.protected.state, route)?.status(operation_id)
    }
}

impl ChildSupervisor {
    fn attach_exchange(&mut self, exchange: &Exchange) -> io::Result<()> {
        let origin = self.fronts.service.open(exchange)?.origin.clone();
        let state = &self.protected.state;
        let mut inventory = Inventory::load(state, &exchange.0)?;
        let owner = inventory.attach(&origin)?;
        let (stream, receiver) = UnixStream::pair()?;
        stream.set_nonblocking(true)?;
        receiver.set_nonblocking(true)?;
        let packed = self.serves_packed(&owner.child());
        let right = packed.then(|| stream.try_clone()).transpose()?;
        inventory.save(state)?;
        let slot = self.fronts.service.open(exchange)?;
        slot.holder = Some(Holder {
            owner: owner.clone(),
            stream,
            receiver,
            packed,
            answer: None,
        });
        if let Some(right) = right
            && let Err(error) = self.front_order(&owner, Action::Hold, vec![right.into()])
        {
            self.fronts.service.slots.get_mut(exchange).unwrap().stale = true;
            return Err(error);
        }
        Ok(())
    }
}
