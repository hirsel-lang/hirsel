//! Shared compiler boundary for effect-free application inspection and execution.
//! The stdlib chooses the work. The driver binds its choices to captured packages and files.
use hirsel_core_ids::launch::ClassFront;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Command {
    Run,
    Dev,
    Build,
    Deploy,
    #[default]
    Inspect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Room {
    Process,
    Packed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Protocol {
    Http,
    Stream,
    Datagram,
    Runner,
    Turn,
}

/// An attachment describes the validated export. Private channel contents stay with the caller.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Attachment {
    pub key: String,
    pub slot: String,
    pub protocol: Protocol,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Selection {
    pub command: Command,
    pub members: Vec<String>,
    pub attached: Vec<Attachment>,
    pub disconnected: bool,
    pub offline: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Span {
    pub source: PathBuf,
    pub line: u32,
    pub column: u32,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub category: String,
    pub message: String,
    pub key: String,
    pub slot: String,
    pub sites: Vec<Span>,
}

impl Diagnostic {
    pub fn store(message: impl Into<String>) -> Self {
        Self {
            category: "APP-STORE".into(),
            message: message.into(),
            key: String::new(),
            slot: String::new(),
            sites: Vec::new(),
        }
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for s in &self.sites {
            write!(f, "{}:{}:{}: ", s.source.display(), s.line, s.column)?;
        }
        write!(f, "{}: {}", self.category, self.message)?;
        for part in [&self.key, &self.slot] {
            if !part.is_empty() {
                write!(f, " {part}")?;
            }
        }
        Ok(())
    }
}
impl std::error::Error for Diagnostic {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Entry,
    Host,
    Local,
    Default,
    Assets,
    Bundle,
    Publish,
    Link,
    Export,
    Argument,
    Sdk,
    Workdir,
    Tool,
    Job,
    Class,
    Placement,
    Limits,
    Retention,
    Readiness,
    Policy,
    PlaceAssets,
    PrivateEnv,
    TemplateSdk,
    ProtocolSdk,
    ProgramInput,
    ProgramExport,
    RouteTool,
    LocalProgram,
    Grants,
    RootLimit,
    Publication,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Retire {
    Keep,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum ClassOrigin {
    Suffix(String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct NetAllowances {
    pub tcp_kernel_bytes: u64,
    pub udp_kernel_bytes: u64,
    pub busy_poll_us: u32,
    pub hw_timestamps: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Delegation {
    pub rights: Vec<PlaceRight>,
    pub depth: u32,
    pub births: u32,
    pub retained_bytes: u64,
    pub templates: u32,
    pub builds: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlaceRight {
    Ensure,
    List,
    Fork,
    Remove,
    Stage,
    Publish,
    Upgrade,
    Delegate,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct ClassPolicy {
    pub children: u64,
    pub memory: u64,
    pub retire: Retire,
    pub room: Room,
    pub fork: bool,
    pub origin: Option<ClassOrigin>,
    pub asset_bytes: u64,
    pub net_allowances: Option<NetAllowances>,
    pub delegation: Option<Delegation>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Fact {
    pub address: String,
    pub program: bool,
    pub kind: Kind,
    pub key: String,
    pub package: String,
    pub slot: String,
    pub value: String,
    pub peer: String,
    pub selector: String,
    pub protocol: Protocol,
    pub required: bool,
    pub amount: u64,
    pub publications: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_policy: Option<ClassPolicy>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct File {
    pub owner: String,
    pub destination: String,
    pub source: String,
    pub digest: String,
    pub len: u64,
    pub reason: Kind,
}

#[derive(Debug, Default, Serialize)]
pub struct Ship {
    pub slots: Vec<Fact>,
    pub files: Vec<File>,
    /// Fingerprints of captured build inputs, before target selection or transformation.
    pub input_digest: BTreeMap<String, String>,
    /// Filled by the builder only from final delivered inventories.
    pub artifact_digest: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Binding {
    Absent,
    External,
    Session,
    Contract,
}

#[derive(Debug, Default, Serialize)]
pub struct Connect {
    pub bindings: Vec<EndpointValue>,
    pub exports: Vec<Fact>,
}

#[derive(Debug, Serialize)]
enum FrontDecision {
    Pending,
    Private,
    Approved(ClassFront),
}

#[derive(Debug, Serialize)]
struct FrontPolicy {
    origin: String,
    ceiling: ClassFront,
    decision: FrontDecision,
}

// Manager and class parameter identify a class even when templates are shared.
type ClassPolicies = BTreeMap<MemberKey, BTreeMap<String, FrontPolicy>>;

#[derive(Debug, Default, Serialize)]
pub struct Own {
    pub foreground: Option<String>,
    pub providers: Vec<String>,
    pub tools: Vec<Fact>,
    pub attached: Vec<String>,
    pub readiness: Vec<Fact>,
    pub configuration: Vec<Fact>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    class_fronts: ClassPolicies,
}

#[derive(Debug, Default, Serialize)]
pub struct Release {
    pub permissions: BTreeMap<String, Vec<distribution::PermissionOffer>>,
    pub sites: BTreeMap<String, distribution::SiteSlot>,
    pub roots: Vec<String>,
    pub jobs: Vec<String>,
    pub templates: Vec<String>,
    pub configuration: Vec<Fact>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    class_fronts: ClassPolicies,
    /// Required attestation slots. None is missing local evidence.
    pub recipes: BTreeMap<String, Option<String>>,
    pub packages: BTreeMap<String, String>,
}

/// The package sources a plan was discovered with, which its revalidation reads again.
#[derive(Clone)]
pub struct StoredSources(pub(super) hirsel_pkg_registry::package_sources::PackageSources);

impl StoredSources {
    pub fn new(sources: hirsel_pkg_registry::package_sources::PackageSources) -> Self {
        Self(sources)
    }
}

impl std::fmt::Debug for StoredSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("PackageSources")
            .field(&self.0.cache.path())
            .finish()
    }
}

#[derive(Debug, Serialize)]
pub struct CheckedPlan {
    pub selection: Selection,
    pub key: String,
    pub source: PathBuf,
    pub selected: Vec<MemberKey>,
    pub workspace: PathBuf,
    pub ship: Ship,
    pub connect: Connect,
    pub own: Own,
    pub release: Release,
    pub explicit: bool,
    pub capture_digest: String,
    pub desired_state_digest: String,
    pub operator_decision_digest: Option<String>,
    pub provenance: Vec<(Fact, Span)>,
    pub requested_grants: BTreeMap<String, Vec<String>>,
    pub class_ceilings: BTreeMap<String, Vec<String>>,
    pub effective_grants: BTreeMap<String, Vec<String>>,
    pub root_limits: BTreeMap<String, u64>,
    pub unresolved: Vec<String>,
    #[serde(skip)]
    pub sources: StoredSources,
}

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
impl Span {
    fn error(&self, category: &str, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            category: category.into(),
            message: message.into(),
            key: String::new(),
            slot: String::new(),
            sites: vec![self.clone()],
        }
    }
}

pub type MemberKey = String;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct EndpointValue {
    pub consumer: MemberKey,
    pub argv_index: Option<u64>,
    pub slot: String,
    pub provider: MemberKey,
    pub export: String,
    pub address: String,
    pub protocol: Protocol,
    pub delivery: Kind,
    pub required: bool,
    pub source: Binding,
}
impl EndpointValue {
    fn new(f: &Fact, source: Binding) -> Self {
        Self {
            consumer: f.key.clone(),
            argv_index: (f.kind == Kind::Argument).then_some(f.amount),
            slot: f.slot.clone(),
            provider: f.peer.clone(),
            export: f.value.clone(),
            address: f.address.clone(),
            protocol: f.protocol,
            delivery: f.kind,
            required: f.required,
            source,
        }
    }
}
impl CheckedPlan {
    /// Each workspace and app has a separate local catalog. Its group name is the exact key.
    pub fn local_group<'a>(&'a self, key: &str) -> Option<(&'a std::path::Path, &'a str, &'a str)> {
        let member = self.selected.iter().find(|m| m.as_str() == key)?;
        Some((&self.workspace, &self.key, member))
    }

    pub fn classes_for<'a>(&'a self, manager: &'a str) -> impl Iterator<Item = &'a Fact> {
        self.own
            .classes_for(manager)
            .chain(self.release.classes_for(manager))
    }
}
impl Own {
    /// The release memory a dev session admits for `key` (`app.limits`): the old and new
    /// generations' root limits together stay within it.
    pub fn memory_for(&self, key: &str) -> Option<u64> {
        self.configuration
            .iter()
            .find(|f| f.kind == Kind::Limits && f.key == key)
            .map(|f| f.amount)
    }
    pub fn classes_for<'a>(&'a self, manager: &'a str) -> impl Iterator<Item = &'a Fact> {
        self.configuration
            .iter()
            .filter(move |f| f.kind == Kind::Class && f.key == manager)
    }
}
impl Release {
    pub fn classes_for<'a>(&'a self, manager: &'a str) -> impl Iterator<Item = &'a Fact> {
        self.configuration
            .iter()
            .filter(move |f| f.kind == Kind::Class && f.key == manager)
    }
}
