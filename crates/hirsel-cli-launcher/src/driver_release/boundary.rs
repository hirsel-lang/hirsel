//! One host boundary of driver releases (DRV-4, DRV-5, DRV-6).
//!
//! [`DriverBoundary::launch`] is the launcher's only path from a delivered
//! driver image to guest code. In order, and before any guest call:
//!
//! 1. the image facts are derived from the linked module's verified PROG-9
//!    descriptors ([`image_inventory`]), the release identity is computed from
//!    the inventory bytes and the installed provider's evidence and checked
//!    against the operator's [`Approval`], and the installed provider admits
//!    the linked image;
//! 2. the invocation picks its phase on the host side: a Host export through
//!    [`Admitted::select`], a direct process launch through
//!    [`Admitted::process_entry`], and a Public call through
//!    [`Admitted::select_public`], which then stops at the closed public gate;
//! 3. the execution's generation is activated in the boundary's shared
//!    [`ProviderTable`], and only the selected phase's grant slots are
//!    acquired, an absent source stopping the start with status 103.
//!
//! The generation stays live across [`run_launch`] and is torn down when the
//! launch leaves, on a normal exit, a stop or a panic; the next launch of the
//! same execution is its next generation. Guest code reaches provider words
//! only through a [`Session`], which reports another owner's word as unknown.

use super::linked::{ImageRefusal, ServedRoots, image_inventory};
use super::{ReleaseRefusal, admit_release};
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::driver_abi::inventory::GrantSlot;
use hirsel_rt_host::driver_host::{
    Admitted, CustodyError, Designation, ExecutionId, HostTypes, InputClass, InstalledProvider,
    LaunchCell, LaunchOutcome, NotStarted, Pins, ProviderTable, ReleaseId, RootControl, Seat,
    SelectError, StoreOpener, StoreRefusal, StoreRequest, acquire, open_store, run_launch,
};

/// The operator's approval of one driver release. It comes from the operator's
/// record, never from the release being admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Approval(pub ReleaseId);

/// One driver image as delivered to the launcher. The inventory bytes come from
/// the release; the provider, its evidence digest and the host types from the
/// installation; the image facts from verifying the linked image.
pub struct DriverImage<'a> {
    pub inventory: &'a [u8],
    pub evidence: ContentHash,
    pub provider: InstalledProvider,
    pub host: &'a HostTypes,
    pub linked: LinkedImage<'a>,
}

/// One linked image of the release: its module bytes, the module digest its
/// delivery records, the roots it serves and the pool the loader places it in.
pub struct LinkedImage<'a> {
    pub module: &'a [u8],
    pub digest: ContentHash,
    pub served: ServedRoots,
    pub pool: u64,
}

/// Who asks for the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invocation<'a> {
    /// A direct process launch.
    Process,
    /// The host's private transport selects a Host export.
    Host(&'a str),
    /// A public caller names a Public export.
    Public(&'a str),
}

/// One start of a driver image at a boundary.
pub struct Start<'a> {
    /// The execution this start belongs to; a wake reuses it.
    pub execution: u64,
    pub(super) image: DriverImage<'a>,
    pub approval: Approval,
    pub invocation: Invocation<'a>,
}

/// The root a start calls: a direct process, or the selected Host export's
/// root, which for the paired primary is its launch thunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<'a> {
    Process,
    Export { key: &'a str, address: u64 },
}

/// Why a start never reached guest code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchRefusal {
    Image(ImageRefusal),
    Release(ReleaseRefusal),
    Select(SelectError),
    /// Public admission is closed: a public caller never reaches guest code.
    PublicClosed,
    NotStarted(NotStarted),
    Custody(CustodyError),
}

/// A start that reached guest code.
#[derive(Debug, PartialEq, Eq)]
pub struct Launched<E> {
    /// The generation the launch ran as; it was torn down before this returned.
    pub execution: ExecutionId,
    pub outcome: LaunchOutcome<E>,
}

/// The guest side of one start: the input sources and the single call of the
/// selected root. A paired primary's producer runs inside its launch thunk.
pub trait DriverGuest {
    type Input;
    type Error;

    /// The value for `slot`, or `None` when its source is absent. `supply`
    /// designates this slot alone, and only while it is being acquired.
    fn input(
        &mut self,
        slot: &GrantSlot,
        class: &InputClass,
        supply: &Supply<'_>,
    ) -> Option<Self::Input>;

    fn run(
        &mut self,
        target: Target<'_>,
        inputs: Vec<Self::Input>,
        session: &Session<'_>,
        control: &RootControl<'_>,
    ) -> Result<(), Self::Error>;
}

/// The provider designations of every execution at one host boundary.
#[derive(Default)]
pub struct DriverBoundary {
    table: ProviderTable,
}

impl DriverBoundary {
    /// Admit, select, activate, acquire and run one start.
    pub fn launch<G: DriverGuest>(
        &self,
        start: Start<'_>,
        cell: &LaunchCell,
        pins: Pins,
        guest: &mut G,
    ) -> Result<Launched<G::Error>, LaunchRefusal> {
        let Start {
            execution,
            image,
            approval,
            invocation,
        } = start;
        let linked = image.linked;
        let facts = image_inventory(linked.module, linked.digest, linked.served, linked.pool)
            .map_err(LaunchRefusal::Image)?;
        let admitted = admit_release(
            image.inventory,
            image.evidence,
            approval.0,
            image.provider,
            image.host,
            &facts,
        )
        .map_err(LaunchRefusal::Release)?;
        let selection = match invocation {
            Invocation::Process => {
                admitted.process_entry().map_err(LaunchRefusal::Select)?;
                None
            }
            Invocation::Host(key) => Some(admitted.select(key).map_err(LaunchRefusal::Select)?),
            Invocation::Public(key) => {
                admitted.select_public(key).map_err(LaunchRefusal::Select)?;
                return Err(LaunchRefusal::PublicClosed);
            }
        };
        let live = self
            .table
            .activate(execution, &admitted)
            .map_err(LaunchRefusal::Custody)?;
        let session = Session {
            table: &self.table,
            admitted: &admitted,
            execution: live.id(),
        };
        let (target, inputs) = match &selection {
            Some(selection) => (
                Target::Export {
                    key: selection.key,
                    address: selection.address,
                },
                acquire(selection, |slot, class| {
                    guest.input(
                        slot,
                        class,
                        &Supply {
                            session: &session,
                            slot,
                        },
                    )
                })
                .map_err(LaunchRefusal::NotStarted)?,
            ),
            None => (Target::Process, Vec::new()),
        };
        let outcome = run_launch(cell, pins, |control| {
            guest.run(target, inputs, &session, control)
        });
        let execution = live.id();
        drop(live);
        Ok(Launched { execution, outcome })
    }
}

/// Guest code's view of the boundary during one live generation.
pub struct Session<'b> {
    table: &'b ProviderTable,
    admitted: &'b Admitted,
    execution: ExecutionId,
}

impl Session<'_> {
    #[cfg(test)]
    pub(super) fn admitted(&self) -> &Admitted {
        self.admitted
    }

    pub fn execution(&self) -> ExecutionId {
        self.execution
    }

    /// One guest use of `word` as the provider input `input` with operation `bit`.
    pub fn use_word<R>(
        &self,
        word: u64,
        input: &str,
        bit: u64,
        operation: impl FnOnce(&Designation) -> R,
    ) -> Result<R, CustodyError> {
        let input = self
            .admitted
            .provider_input(input)
            .ok_or(CustodyError::Type)?;
        self.table
            .use_word(self.execution, word, input, bit, operation)
            .map_err(CustodyError::at_guest)
    }

    /// Narrow `word` to `keep` under a fresh word of this generation.
    pub fn attenuate(&self, word: u64, input: &str, keep: u64) -> Result<u64, CustodyError> {
        let input = self
            .admitted
            .provider_input(input)
            .ok_or(CustodyError::Type)?;
        self.table
            .attenuate(self.execution, word, input, keep)
            .map_err(CustodyError::at_guest)
    }

    /// Open the Store a selected operation requests through [`open_store`]:
    /// Seat backing needs the inherited Seat for exactly that operation and
    /// Store, and never falls back to the directory.
    pub fn open_store<O: StoreOpener>(
        &self,
        request: StoreRequest<'_>,
        seat: Option<Seat>,
        opener: &mut O,
    ) -> Result<O::Store, StoreRefusal> {
        open_store(request, seat, opener)
    }
}

/// Host supply for the one grant slot being acquired.
pub struct Supply<'s> {
    session: &'s Session<'s>,
    slot: &'s GrantSlot,
}

impl Supply<'_> {
    /// A designation of this provider grant slot for the live generation. A
    /// Core slot is refused.
    pub fn designate(&self, operations: u64) -> Result<u64, CustodyError> {
        let session = self.session;
        let grant = session.admitted.provider_grant(self.slot)?;
        session.table.supply(session.execution, &grant, operations)
    }
}
