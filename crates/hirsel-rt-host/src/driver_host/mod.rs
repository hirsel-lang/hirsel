//! The generic host side of a driver release (DRV-3, DRV-4, DRV-5).
//!
//! An independently installed provider admits a bound release before any guest
//! code runs: [`admit`] checks the exact release, protocol, operation owners,
//! PROG-9 identities, revisions and image-local addresses, opaque input type
//! origins, the launch thunk ABI, phase and pool masks, permitted imports and
//! the resource mask. [`Admitted::select`] then picks one admitted Host export
//! by the host's private transport, and [`acquire`] obtains exactly that
//! export's grant slots from the [`GrantBindingPlan`]. The primary entry takes
//! every slot; another Host export takes only its proven projection; an export
//! without a projection takes none. No rule here reads an export key, label or
//! package name: the inventory alone decides.
//!
//! [`run_launch`] owns one start: the single call of its compiled root, which
//! for a paired primary is the launch thunk holding the ownership transfer. [`ProviderTable`] holds the provider
//! designations of every execution at one host boundary, each bound to its
//! execution generation and admitted grant. [`open_store`] keeps a provider-private Seat scoped to
//! one operation and Store and never falls back to the approved directory.
//!
//! [`GrantBindingPlan`]: hirsel_core_layout::driver_abi::inventory::GrantBindingPlan

mod admit;
mod custody;
mod launch;
mod phase;
mod seat;

pub use admit::{
    AdmitError, Admitted, HostTypes, ImageFunction, ImageInventory, InputClass, InstalledInput,
    InstalledProvider, ReleaseId, admit,
};
pub use custody::{CustodyError, Designation, ExecutionId, Live, ProviderGrant, ProviderTable};
pub use launch::{LaunchCell, LaunchOutcome, Pins, RootControl, StopRoute, Woke, run_launch};
pub use phase::{NOT_STARTED_STATUS, NotStarted, SelectError, Selection, acquire};
pub use seat::{Backing, Seat, StoreId, StoreOpener, StoreRefusal, StoreRequest, open_store};
