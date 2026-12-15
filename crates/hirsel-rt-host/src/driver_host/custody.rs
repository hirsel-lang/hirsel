//! Provider designations at one host boundary (DRV-6 HandleV1, PACK-15).
//!
//! A `HandleV1` word carries only a slot index and generation; it names no
//! execution. Every execution sharing the boundary therefore issues from one
//! slot table, so two live words never collide, and each designation records
//! the execution generation it was issued to. Every use checks that owner
//! against the host-supplied caller, the slot's live generation, the exact
//! nominal input and the permitted operation. A use is counted in flight from
//! its check until its operation returns, so a teardown cannot slip between the
//! check and the use; no lock is held while the operation runs.
//!
//! An execution generation is bound to one admitted release when it starts. A
//! designation is issued only for a provider grant slot of that admission,
//! carrying its exact installed input and slot identity. Attenuation copies
//! that identity and owner and only narrows the operations. Teardown retires
//! the generation at once, waits for its uses in flight and then retires every
//! slot it was issued, without blocking other owners' uses; a later
//! wake starts the next generation from the same table, so no pre-teardown word
//! resolves again.

use super::admit::{Admitted, InputClass, InstalledInput, ReleaseId};
use hirsel_core_layout::driver_abi::inventory::GrantSlot;
use hirsel_core_layout::driver_abi::{HandleError, HandleTable, HandleV1};
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// One execution generation. Only [`ProviderTable::activate`] mints one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExecutionId {
    execution: u64,
    generation: u64,
}

impl ExecutionId {
    pub fn execution(self) -> u64 {
        self.execution
    }

    /// Starts at 1 and advances on every wake of the same execution.
    pub fn generation(self) -> u64 {
        self.generation
    }
}

/// The exact admitted identity of one provider grant slot: the release, the
/// installed input it supplies and the slot it fills. Only
/// [`Admitted::provider_grant`] builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderGrant {
    release: ReleaseId,
    input: InstalledInput,
    slot: GrantSlot,
}

impl ProviderGrant {
    pub fn input(&self) -> &InstalledInput {
        &self.input
    }

    pub fn slot(&self) -> &GrantSlot {
        &self.slot
    }
}

impl Admitted {
    /// The provider grant filling `slot` of this admission. A Core slot or a
    /// slot this admission does not hold is refused.
    pub fn provider_grant(&self, slot: &GrantSlot) -> Result<ProviderGrant, CustodyError> {
        let launch = self.inventory.launch.as_ref().ok_or(CustodyError::Grant)?;
        let ordinal = launch
            .grants
            .slots
            .iter()
            .position(|s| s == slot)
            .ok_or(CustodyError::Grant)?;
        let InputClass::Provider { key, .. } = &self.classes[ordinal] else {
            return Err(CustodyError::Grant);
        };
        let input = self
            .provider
            .inputs
            .iter()
            .find(|i| &i.decl.key == key && i.ty == slot.ty)
            .expect("admission classified this slot");
        Ok(ProviderGrant {
            release: self.release,
            input: input.clone(),
            slot: slot.clone(),
        })
    }

    /// The installed provider input `key`, the nominal identity a provider
    /// operation parameter names.
    pub fn provider_input(&self, key: &str) -> Option<&InstalledInput> {
        self.provider.inputs.iter().find(|i| i.decl.key == key)
    }
}

/// What a live slot designates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Designation {
    owner: ExecutionId,
    grant: ProviderGrant,
    operations: u64,
}

impl Designation {
    pub fn owner(&self) -> ExecutionId {
        self.owner
    }

    pub fn grant(&self) -> &ProviderGrant {
        &self.grant
    }

    /// The operation bits this designation may be used with.
    pub fn operations(&self) -> u64 {
        self.operations
    }
}

/// Why a provider custody step was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustodyError {
    Handle(HandleError),
    /// The word was issued to another execution or another generation. The
    /// host reports this to guest code exactly as an unknown word.
    Owner,
    /// The caller's generation has been torn down.
    Retired,
    /// The execution is live or still tearing down; a wake starts only after
    /// teardown has finished.
    Live,
    /// The designation is of another nominal input.
    Type,
    /// The grant is a Core slot, outside the admission or of another release.
    Grant,
    /// The operation is not permitted, or an attenuation would widen.
    Operation,
}

impl CustodyError {
    /// The error as guest code sees it: a word of another execution or
    /// generation is reported exactly as an unknown word, so no guest can probe
    /// whether a word is live elsewhere at the boundary.
    pub fn at_guest(self) -> Self {
        match self {
            Self::Owner => Self::Handle(HandleError::Unknown),
            other => other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Live,
    /// Torn down: no new use; waiting for uses in flight before retiring slots.
    Ending,
    Ended,
}

struct Execution {
    generation: u64,
    release: ReleaseId,
    phase: Phase,
    /// Uses checked and not yet returned.
    in_flight: usize,
    issued: Vec<HandleV1>,
}

#[derive(Default)]
struct State {
    slots: HandleTable<Designation>,
    executions: HashMap<u64, Execution>,
}

impl State {
    fn live(&self, caller: ExecutionId) -> Result<&Execution, CustodyError> {
        match self.executions.get(&caller.execution) {
            Some(e) if e.phase == Phase::Live && e.generation == caller.generation => Ok(e),
            _ => Err(CustodyError::Retired),
        }
    }

    fn check(
        &self,
        caller: ExecutionId,
        word: u64,
        input: &InstalledInput,
        bit: u64,
    ) -> Result<&Designation, CustodyError> {
        self.live(caller)?;
        let designation = self.slots.get_word(word).map_err(CustodyError::Handle)?;
        if designation.owner != caller {
            return Err(CustodyError::Owner);
        }
        if designation.grant.input != *input {
            return Err(CustodyError::Type);
        }
        if bit == 0 || designation.operations & bit != bit {
            return Err(CustodyError::Operation);
        }
        Ok(designation)
    }

    fn issue(&mut self, designation: Designation) -> Result<u64, CustodyError> {
        let owner = designation.owner.execution;
        let handle = self
            .slots
            .issue(designation)
            .map_err(CustodyError::Handle)?;
        self.executions
            .get_mut(&owner)
            .expect("issuer is live")
            .issued
            .push(handle);
        Ok(handle.abi_word())
    }
}

/// The provider table shared by every execution at one host boundary.
#[derive(Default)]
pub struct ProviderTable {
    state: Mutex<State>,
    /// Signalled when a use of a torn-down generation returns.
    returned: Condvar,
}

impl ProviderTable {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Start `execution` for `admitted`: generation 1 on first start, the next
    /// generation on a wake after teardown. Dropping the returned [`Live`]
    /// tears the generation down on every exit, including unwinding.
    pub fn activate(&self, execution: u64, admitted: &Admitted) -> Result<Live<'_>, CustodyError> {
        let mut state = self.lock();
        let generation = match state.executions.get(&execution) {
            None => 1,
            Some(e) if e.phase != Phase::Ended => return Err(CustodyError::Live),
            Some(e) => e
                .generation
                .checked_add(1)
                .ok_or(CustodyError::Handle(HandleError::Exhausted))?,
        };
        state.executions.insert(
            execution,
            Execution {
                generation,
                release: admitted.release,
                phase: Phase::Live,
                in_flight: 0,
                issued: Vec::new(),
            },
        );
        Ok(Live {
            table: self,
            id: ExecutionId {
                execution,
                generation,
            },
        })
    }

    /// Host supply: a designation of `grant` for the live `owner`, permitting
    /// `operations`. The only source besides [`ProviderTable::attenuate`].
    pub fn supply(
        &self,
        owner: ExecutionId,
        grant: &ProviderGrant,
        operations: u64,
    ) -> Result<u64, CustodyError> {
        let mut state = self.lock();
        if state.live(owner)?.release != grant.release {
            return Err(CustodyError::Grant);
        }
        if operations == 0 {
            return Err(CustodyError::Operation);
        }
        state.issue(Designation {
            owner,
            grant: grant.clone(),
            operations,
        })
    }

    /// One use of a guest word by `caller` as `input` with operation `bit`.
    /// The caller's teardown waits until `operation` returns or unwinds.
    pub fn use_word<R>(
        &self,
        caller: ExecutionId,
        word: u64,
        input: &InstalledInput,
        bit: u64,
        operation: impl FnOnce(&Designation) -> R,
    ) -> Result<R, CustodyError> {
        let designation = {
            let mut state = self.lock();
            let designation = state.check(caller, word, input, bit)?.clone();
            state
                .executions
                .get_mut(&caller.execution)
                .expect("checked caller is live")
                .in_flight += 1;
            designation
        };
        let _returned = InFlight {
            table: self,
            owner: caller,
        };
        Ok(operation(&designation))
    }

    /// Narrow a designation to `keep` under a fresh slot with the same owner
    /// and grant. `keep` must be a non-empty subset of what the word permits.
    pub fn attenuate(
        &self,
        caller: ExecutionId,
        word: u64,
        input: &InstalledInput,
        keep: u64,
    ) -> Result<u64, CustodyError> {
        let mut state = self.lock();
        let narrowed = Designation {
            operations: keep,
            ..state.check(caller, word, input, keep)?.clone()
        };
        state.issue(narrowed)
    }

    fn teardown(&self, owner: ExecutionId) {
        let mut state = self.lock();
        let execution = state
            .executions
            .get_mut(&owner.execution)
            .filter(|e| e.phase == Phase::Live && e.generation == owner.generation)
            .expect("only Live tears down, once");
        execution.phase = Phase::Ending;
        while state.executions[&owner.execution].in_flight > 0 {
            state = self
                .returned
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        let state = &mut *state;
        let execution = state
            .executions
            .get_mut(&owner.execution)
            .expect("torn-down execution stays recorded");
        execution.phase = Phase::Ended;
        for handle in execution.issued.drain(..) {
            // Supplied and attenuated slots alike belong to this generation alone.
            state
                .slots
                .retire(handle)
                .expect("issued slots stay live until teardown");
        }
    }
}

/// Ends one counted use, including by unwinding.
struct InFlight<'a> {
    table: &'a ProviderTable,
    owner: ExecutionId,
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        let mut state = self.table.lock();
        let execution = state
            .executions
            .get_mut(&self.owner.execution)
            .expect("a counted use keeps its execution recorded");
        execution.in_flight -= 1;
        if execution.in_flight == 0 && execution.phase == Phase::Ending {
            self.table.returned.notify_all();
        }
    }
}

/// One live execution generation. Dropping it is the teardown.
pub struct Live<'a> {
    table: &'a ProviderTable,
    id: ExecutionId,
}

impl Live<'_> {
    pub fn id(&self) -> ExecutionId {
        self.id
    }
}

impl Drop for Live<'_> {
    fn drop(&mut self) {
        self.table.teardown(self.id);
    }
}
