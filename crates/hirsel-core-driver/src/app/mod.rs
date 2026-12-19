//! Shared compiler boundary for effect-free application inspection and execution.
//! The stdlib chooses the work. The driver binds its choices to captured packages and files.
pub use hirsel_code_admission::app::{
    Attachment, Binding, CheckedPlan, ClassOrigin, ClassPolicy, Command, Connect, Diagnostic,
    EndpointValue, Fact, File, Kind, Own, PlaceRight, Protocol, Release, Retire, Room, Selection,
    Ship, Span, StoredSources,
};
use hirsel_code_admission::app::{
    Delegation, FrontDecision, FrontPolicy, NetAllowances, front_decision,
};

mod discovery;
pub mod distribution;
mod publication_grants;
pub use publication_grants::publication_grants;
mod inventory;
pub use inventory::{class_grants, grant_text};
mod plan;
pub use discovery::{
    Capture, Discovery, discover, discover_with_package_store, discover_with_sources,
};
mod eval;
mod sink;
pub use eval::Evaluator;
