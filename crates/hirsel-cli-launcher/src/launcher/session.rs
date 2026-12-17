use hirsel_core_driver::code_admission::ObjectKey;
use std::io;

pub use super::grants::Grants;
pub use super::package_staging::PackageRoot;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Attempt {
    pub hi: u64,
    pub lo: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Group {
    pub name: String,
    pub incarnation: u64,
}

pub use child_wire::Role;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Child {
    pub group: Group,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub group: Group,
    pub assembly: Vec<u8>,
    pub args: Vec<String>,
    pub mode: Mode,
    pub recording: Option<Recording>,
    pub generation: [u8; 32],
    pub place: Option<(u64, u64)>,
    pub seat: Option<(Seat, String)>,
    pub memory: Option<u64>,
    pub core_allowances: Option<crate::operator::CoreAllowances>,
    pub net_allowances: Option<crate::operator::NetAllowances>,
}

impl Launch {
    pub(super) fn caller_birth(&self, class_child_called: bool) -> Option<&str> {
        let Mode::Serving(_, serve) = &self.mode else {
            return None;
        };
        (class_child_called && matches!(serve.room, ServingRoom::Required(_)))
            .then_some(self.group.name.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassCountKey {
    pub tag: Vec<u8>,
    pub fence: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegistryCount {
    pub live: u32,
    pub owed: u32,
    pub pools: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountWant {
    Children(u32),
    Vacant,
    PoolsAtMost(u32),
}

pub const EVENT_META_BYTES_MAX: u64 = 1_048_576;

pub(super) fn bounded_bytes(
    r: &mut Reader<'_>,
    max: usize,
    msg: &'static str,
) -> io::Result<Vec<u8>> {
    let body = r.slice()?;
    if body.len() > max {
        return Err(malformed(msg));
    }
    Ok(body.to_vec())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostCommand {
    Export(Vec<u8>, bool),
    Import(Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>),
    Cutover(
        Vec<u8>,
        Vec<u8>,
        u64,
        bool,
        Vec<SignedHorizonPolicy>,
        Option<[u8; 32]>,
        [u8; 32],
    ),
    Abort(Vec<u8>, Option<Vec<u8>>),
    StoreAccepted,
    Backup(Vec<u8>),
    Stage {
        generation: [u8; 32],
        revision: Vec<u8>,
        digest: Vec<u8>,
        target: String,
        store: (u64, u64),
        activation: u64,
        predecessor: Vec<u8>,
        max_pause_ms: u64,
    },
    Published,
    Snapshot,
    Desk(u64, DeskAsker, u64, Vec<u8>),
    History(u64, DeskAsker, Vec<u8>),
    DeskAt(u64, DeskAsker, u64, DeskTarget, Vec<u8>),
    Drain,
    StoreAcceptedFront,
    Rows(Vec<u8>),
    Hold(Vec<u8>),
    Child(String, u64, Vec<u8>),
    HorizonTime(u64, HorizonTimeAnswer),
    SettleForFork(u64, u64, [u8; 16], u64),
    CaptureForkDirectory(u64, u64, [u8; 16], u64),
    RegistryCounts(Vec<u8>, Vec<ClassCountKey>, Option<Vec<CountWant>>),
    RegistryCountsRelease(Vec<u8>),
    HubCall(HubCall),
    CallCancel(HubTicket),
    FenceForkCapture(u64, u64, [u8; 16]),
    ForkStatus(String, u64, Vec<u8>, u64, u64),
    PinOwned(HubTicket, OwnerStamp, u64),
    ChildCall(ChildCall),
    FinishOwned(HubTicket, bool),
    HubLink(HubLink),
    EventMeta(u64, DeskAsker, u64, u64),
    ExecutionReceipt(Vec<u8>),
    ExecutionPin(Vec<u8>),
    FrontCall(FrontCall),
    FrontDelivery(u64, HubTicket, u64, Vec<u8>),
    AppDelivery(HubTicket, u64, Vec<u8>),
    FrontPolicy(HubTicket, u64, FrontPolicyCut),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceReady {
    pub version: u64,
    pub store_hi: u64,
    pub store_lo: u64,
    pub release: Vec<u8>,
    pub ready_ns: u64,
    pub ingress_sockets: u64,
    pub read: Vec<u8>,
    pub describe: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CutoverAnswer {
    Installed(u64, bool),
    Drift,
    Refused(String),
    Uncertain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handed {
    First,
    Same,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChildFill {
    pub key: Vec<u8>,
    pub seed: Vec<u8>,
    pub digest: Vec<u8>,
    pub template: Option<Vec<u8>>,
    pub handed: Handed,
    pub room: ResolvedRoom,
    pub issuer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ChildAnswer {
    Live(ChildFill),
    None,
    Unavailable,
    Seated(Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AwakeWhy {
    Session,
    Worker,
    Run,
    ExportLease,
    TriggerDue,
    Control,
    DeployHold,
}

/// Runner's definitive pre-install answer to the outstanding stage command.
/// Only the recovery case attests that startup is both authorized and required.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageDecline {
    Denied,
    Stale,
    Busy,
    Expired,
    StartupKeyedRecovery,
}

impl Wire for StageDecline {
    fn put(&self, w: &mut Writer) {
        w.u32(match self {
            Self::Denied => 0,
            Self::Stale => 1,
            Self::Busy => 2,
            Self::Expired => 3,
            Self::StartupKeyedRecovery => 4,
        });
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match r.u32()? {
            0 => Self::Denied,
            1 => Self::Stale,
            2 => Self::Busy,
            3 => Self::Expired,
            4 => Self::StartupKeyedRecovery,
            _ => return Err(malformed("stage decline tag")),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostReply {
    Opened(PlaceReady),
    Current(u64, Vec<u8>),
    Refused(String),
    Exported(u64, String),
    Imported(Vec<u8>, Vec<u8>, Vec<Vec<u8>>, Vec<u8>),
    Installed(u64, bool),
    Drift,
    Aborted,
    Uncertain,
    WriteAck(u64),
    StoreMismatch(u64, u64, u64, u64),
    InstallRefused(InstallRefusal),
    BackedUp(u64, u64, u64, String),
    Deposed(u64, Vec<u8>, Option<Origin>),
    WakeReport(Option<u64>),
    Snapshot(Vec<u8>),
    Desk(u64, u64, Vec<u8>, DeskNote),
    Staged(u64, Vec<u8>),
    Rows(Vec<u8>),
    Flight(super::flight::Sample),
    Cutover(Vec<u8>, CutoverAnswer),
    Drained,
    Published,
    Held(bool),
    Owed(Vec<u8>),
    Child(String, u64, ChildAnswer),
    Awake(AwakeWhy),
    HorizonTimeAsk(u64),
    ForkSettled([u8; 16], u64, Result<Vec<u8>, Vec<u8>>),
    RegistryCounts(Vec<u8>, Option<(Vec<RegistryCount>, bool)>),
    CallAnswer(HubTicket, Vec<u8>),
    MailboxDepth(u64, u64),
    ForkCaptured([u8; 16], u64, u64, u64),
    ForkRefused([u8; 16], Vec<u8>),
    ForkFenced([u8; 16], u64, u64),
    OwnedPin(HubTicket, PinResult),
    OwnedClosing(HubTicket),
    OwnedFinished(HubTicket, bool),
    EventMeta(u64, Vec<u8>),
    History(u64, Vec<u8>),
    StageDeclined(StageDecline),
    StageRestart(String),
    ExecutionAsk(Vec<u8>),
}

pub use super::places::InstallRefusal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClaimClass {
    Permit,
    Continue,
    Adopt,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub epoch: u64,
    pub attempt: Vec<u8>,
    pub class: ClaimClass,
    pub(crate) permit_epoch: u64,
    pub(crate) permit_attempt: Vec<u8>,
}

pub(crate) const EDGE_ROUTES_MAX: usize = 262_144;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassAssetReuse {
    pub byte_limit: u64,
    pub generations: Vec<[u8; 32]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestFile {
    pub path: String,
    pub digest: Vec<u8>,
    pub len: u64,
}

impl Wire for ManifestFile {
    fn put(&self, w: &mut Writer) {
        w.bytes(self.path.as_bytes());
        w.bytes(&self.digest);
        w.u64(self.len);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            path: r.string()?,
            digest: r.bytes()?,
            len: r.u64()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForkPointRequest {
    pub source: Child,
    pub target: Group,
    pub attempt: Attempt,
    pub generation: u64,
    pub place: u64,
    pub tenant: String,
    pub image: Vec<u8>,
    pub selection: Vec<u8>,
    pub pool: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Hello,
    Bind(Group, String, String),
    Close(Group),
    Start(Launch),
    StartClaim(Launch),
    WarmOverlap(Child, Child, u64),
    ExportToEscrow(Child, u64, [u8; 32]),
    ClaimEscrow(Child, u64),
    CheckCustody(u64, ExecutionOpening),
    RegisterFront(Group, u64, u64),
    EndFront(Group, u64, u64, Vec<u64>),
    ReserveFront(u64, Group, u64, u64, u64),
    WakeFront(u64, u64, Launch),
    ClassifyFront(u64, u64, Selection),
    UpgradeFront(u64, Vec<u8>),
    AdmitFront(u64, Selection),
    ReleaseFront(u64),
    OutputFront(u64, u64, Vec<u8>),
    CheckSite(u64, String, SiteCheck),
    ReadFrontAsset(u64, Vec<u8>, String, String),
    BrowserReply(u64, u64, Vec<u8>),
    Stop(Child),
    Kill(Child),
    Acknowledge(Child),
    Command(Child, HostCommand),
    Retire(Group),
    Release(Attempt),
    CollectBegin,
    Collect(Vec<Vec<u8>>),
    Admit(Group, Attempt, Input, Approvals, u64),
    AdmitData(Attempt, Vec<u8>),
    AdmitEnd(Attempt),
    Assemble(Attempt, Option<CodePrefix>),
    CutoverAck(Child, Attempt),
    CollectAbort,
    SelectServing(Child, u64),
    DeleteStore(String),
    PlacesAnswered(Child, u64, Vec<u8>),
    PlaceFound(String, Finding),
    StartLink(String, u64, u64, Vec<u8>),
    EdgeRoutes(Vec<u8>),
    StartJournal(u64, String, String, String, String),
    JournalDecision(u64, Child, Option<String>),
    SuspendServing(Child),
    RestoreOperation(u64, Vec<u8>),
    EraseSeat(u64, u64, Seat, Vec<u8>),
    StageAssets(
        Group,
        Attempt,
        Vec<String>,
        Vec<ManifestFile>,
        u64,
        Option<ClassAssetReuse>,
    ),
    StageAssetsData(Attempt, Vec<u8>),
    StageAssetsEnd(Attempt),
    StartCapture(Launch, Attempt, Vec<u8>),
    ReadCapture(Attempt, u64, u64),
    DropCapture(Attempt),
    SampleWorkloads(u64, Vec<Child>),
    DropPlace(u64, u64),
    RunFork(Group, Group, Attempt, u64, Vec<u8>),
    ReapFork(Child, Group, Attempt, u64, u64, u64, bool, bool),
    /// A Dev request's answer: the child it started, the refusal ("" when accepted) and
    /// the member's persisted Place, whenever the request names a registered member.
    DevResult(u64, Option<Child>, String, Option<u64>),
    ReadHubBindings(Child),
    ReadForkPoint(ForkPointRequest),
    DrainForkReader(Option<Child>, Group, Attempt, u64),
    FoundBucketFork(BucketFounderRequest),
    FoundCutFork(CutFounderRequest),
    StagePackages(Attempt, Vec<PackageRoot>, Vec<[u8; 32]>),
    TailTelemetry(u64, Child, Vec<u8>, u64),
    ForkLinkDecision(u64, Attempt, u64, Option<String>),
    HoldAdmission(Attempt),
    AssembleDescribe(Attempt, Option<CodePrefix>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Finding {
    Unregistered,
    Unwakeable,
    Waking,
}

impl Finding {
    pub fn word(self) -> u64 {
        match self {
            Self::Unregistered => 1,
            Self::Unwakeable => 2,
            Self::Waking => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub generation: [u8; 32],
    pub activation: u64,
    pub assembly: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChildState {
    pub child: Child,
    pub phase: Phase,
    pub selection: Option<Selection>,
    pub answer: Option<HostReply>,
    pub(crate) store_accepted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkloadSample {
    pub child: Child,
    pub rss: Option<(u64, u64)>,
    pub mailbox_depth: Option<(u64, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontEvent {
    FrontWriterStopped(Group, u64, u64, u64, u64, u64),
    FrontPolicyCommitted(Group, u64, u64),
    FrontOpening(u64, String, Vec<u8>),
    FrontReserved(u64),
    FrontClassified(u64),
    FrontHello(u64, Vec<u8>),
    FrontAdmitted(u64),
    FrontReleased(u64),
    FrontInput(u64, Vec<u8>),
    SiteChecked(u64, SiteStatus),
    FrontAsset(u64, Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    ExecutionCustody(Child, (u64, u64), [u8; 32], [u8; 32], u64),
    CustodyChecked(u64, Option<Option<(u64, u64)>>),
    ExecutionCustodyLost,
    Inventory(Vec<ChildState>, Vec<Group>, Vec<(Child, Attempt)>),
    Launched(Child, Phase),
    Refused(Child, Refusal),
    Ended(Child, End),
    HandoverEnded(Child, End, u64, HandoverDecision),
    HandoverCleanupFailed(Child, u64, HandoverDecision, CleanupFailure),
    HandoverClaimed(Child, u64, u32),
    HandoverRefused(Child, u64, HandoverRefusal),
    HandoverClaimRetained(Child, u64, HandoverRefusal),
    HandoverClaimLost(Child, u64),
    Front(FrontEvent),
    Arrived(Group),
    Bound(Group, String, String),
    BindFailed(Group, String),
    Closed(Group),
    Retired(Group),
    Placed(Child, HostReply),
    Fenced,
    Collected(u64),
    Answered(Child, Vec<u8>),
    Need(Attempt, Vec<ObjectKey>, bool),
    Admitted(Attempt, Vec<u8>, Summary, String),
    Assembled(Attempt, Vec<u8>, Vec<u8>, u64, u64, Work),
    DescribedAssembly(Attempt, Vec<u8>, Vec<u8>, u64, u64, Work, Vec<u8>),
    AdmissionFailed(Attempt, Failure),
    CutoverResult(Child, Attempt, HostReply),
    RecoveredAssembly(Attempt, Vec<u8>, Vec<u8>, u64, u64, Work, Vec<u8>),
    StoreDeleted(String),
    PlacesAsked(Child, u64, String, Vec<u8>),
    PlaceLink(Child, String, String, u64),
    PlaceSought(String),
    LinkEnded(u64, End),
    JournalConnected(u64),
    JournalOffered(u64, Child),
    JournalEnded(u64, End),
    PublishAdmitted(
        Attempt,
        Vec<u8>,
        Summary,
        hirsel_pkg::root_evidence::RootEvidence,
    ),
    PublishAssembled(Attempt, Vec<u8>, u64, u64, Vec<u8>),
    TelemetryRefusedSettings,
    OperatorOffer(u64, Vec<u8>, bool),
    RestoreResult(u64, Vec<u8>),
    SeatStoreDeleted(u64, u64, Vec<u8>),
    AssetsNeed(Attempt, Vec<Vec<u8>>, bool),
    AssetsStaged(Attempt, Vec<u8>),
    AssetsFailed(Attempt, String),
    CapturePart(Attempt, u64, Vec<u8>, bool),
    CaptureFailed(Attempt, String),
    WorkloadsSampled(u64, Vec<WorkloadSample>),
    EdgeRowsRefused(Vec<EdgeRefused>),
    CollectFailed,
    PlaceDropped(u64, u64),
    ForkRan(Attempt, u64, Vec<u8>),
    ForkReaped(Option<Child>, Group, Attempt, u64),
    /// A dev member registers its group, named by its exact member key, with its listen
    /// address.
    DevRegister(u64, String, String),
    DevLaunch(u64, String, Vec<u8>, Vec<ServiceArg>, Mode),
    DevAccept(u64, Child, PlaceReady),
    DevEdit(u64, Child, HostCommand),
    /// A dev Hub member's checked class lines, each with its admitted Places
    /// parameter slot in image `assembly`, and the lines its developer approved.
    DevClasses(
        u64,
        String,
        Vec<u8>,
        Vec<(u32, crate::operator::ClassLine)>,
        Vec<crate::operator::ClassLine>,
    ),
    DevPrepare(
        u64,
        String,
        Option<String>,
        Vec<crate::operator::ClassLine>,
        Vec<crate::operator::ClassLine>,
    ),
    InstalledHubBindings(Child, Vec<u8>),
    ForkPointRead(Attempt, u64, Vec<u8>),
    BucketForkFounded(Attempt, u64, u64, Vec<u8>),
    PlacesCancelled(Child, u64),
    TelemetryTailed(u64, TailOutcome),
    AssetsAccepted(Attempt),
    PackagesStaged(Attempt),
    ForkLinkOffered(u64, Attempt, u64, u64, Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EdgeRefused {
    pub name: String,
    pub version: u64,
    pub reason: String,
}

pub fn malformed(what: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

#[path = "session_codec.rs"]
mod codec;
pub use codec::{Reader, Wire, Writer};

#[path = "session_child_wire.rs"]
mod child_wire;

#[path = "session_calls.rs"]
mod session_calls;
pub use session_calls::{
    CallExecution, CallScope, ChildCall, FrontCall, FrontPolicyCut, HubCall, HubLink, HubTicket,
    OwnerStamp, PinResult,
};

#[path = "session_execution.rs"]
mod execution;
pub use execution::{ExecutionOpening, ExecutionPin};

#[path = "session_host.rs"]
mod session_host;
pub(in crate::launcher) use session_host::valid_hub_reply;
pub use session_host::{
    DeskAsker, DeskBoundary, DeskNote, DeskTarget, HorizonTime, HorizonTimeAnswer,
    SignedHorizonTime,
};

#[path = "admission.rs"]
mod admission;
pub use admission::{
    Approvals, Failure, Green, Input, PublishChild, PublishLimit, PublishLimits, Summary,
};

/// One assembly's compilation work, as `launcher.Work` carries it.
pub use hirsel_meter::trace::AssemblyWork as Work;

#[path = "wanted.rs"]
mod wanted;
pub(crate) use wanted::*;

macro_rules! session_wire {
    ($ty:ty, $error:literal, $w:ident, $r:ident;
        $($tag:literal => $variant:ident $(($($field:ident),+))? $($put:block)? => $get:expr),+ $(,)?
    ) => {
        impl Wire for $ty {
            fn put(&self, $w: &mut Writer) {
                #[repr(u32)]
                enum Tag {
                    $($variant = $tag),+
                }

                match self {
                    $(Self::$variant $(($($field),+))? => {
                        $w.u32(Tag::$variant as u32);
                        $($put)?
                    }),+
                }
            }

            fn get($r: &mut Reader<'_>) -> io::Result<Self> {
                Ok(match $r.u32()? {
                    $($tag => $get,)+
                    _ => return Err(malformed($error)),
                })
            }
        }
    };
}

impl Wire for Approvals {
    fn put(&self, w: &mut Writer) {
        w.bool(self.recording);
        w.strings(&self.foreign);
        w.strings(&self.exec);
        w.option(&self.old, |w, old| w.bytes(old));
        put_roots(w, &self.packages);
        w.option(&self.publish, |w, publish| publish.put(w));
        w.option(&self.room, |w, room| room.put(w));
    }
    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Approvals {
            recording: r.bool()?,
            foreign: r.strings()?,
            exec: r.strings()?,
            old: r.option(Reader::bytes)?,
            packages: get_roots(r)?,
            publish: r.option(PublishLimits::get)?,
            room: r.option(crate::operator::ClassRoom::get)?,
        })
    }
}

session_wire!(Request, "request tag", w, r;
    0 => Hello => Self::Hello,
    1 => Bind(g, address, stream) {
        g.put(w);
        w.bytes(address.as_bytes());
        w.bytes(stream.as_bytes());
    } => Self::Bind(Group::get(r)?, r.string()?, r.string()?),
    2 => Close(g) { g.put(w); } => Self::Close(Group::get(r)?),
    50 => StartClaim(launch) { launch.put(w); } => Self::StartClaim(Launch::get(r)?),
    51 => WarmOverlap(old,new,id) { old.put(w);new.put(w);w.u64(*id); } => Self::WarmOverlap(Child::get(r)?,Child::get(r)?,r.u64()?),
    52 => ExportToEscrow(old,id,target) { old.put(w);w.u64(*id);w.0.extend_from_slice(target); } => Self::ExportToEscrow(Child::get(r)?,r.u64()?,r.fixed::<32>()?),
    54 => CheckCustody(id, opening) { w.u64(*id); opening.put(w); }
        => Self::CheckCustody(r.u64()?, ExecutionOpening::get(r)?),
    53 => ClaimEscrow(new,id) { new.put(w);w.u64(*id); } => Self::ClaimEscrow(Child::get(r)?,r.u64()?),
    57 => ReserveFront(id, group, publication, owner, generation) {
        w.u64(*id);
        group.put(w);
        w.u64(*publication);
        w.u64(*owner);
        w.u64(*generation);
    } => Self::ReserveFront(r.u64()?, Group::get(r)?, r.u64()?, r.u64()?, r.u64()?),
    58 => WakeFront(id, instance, launch) {
        w.u64(*id);
        w.u64(*instance);
        launch.put(w);
    } => Self::WakeFront(r.u64()?, r.u64()?, Launch::get(r)?),
    59 => ClassifyFront(id, instance, selected) {
        w.u64(*id);
        w.u64(*instance);
        selected.put(w);
    } => Self::ClassifyFront(r.u64()?, r.u64()?, Selection::get(r)?),
    60 => UpgradeFront(id, head) {
        w.u64(*id);
        w.bytes(head);
    } => Self::UpgradeFront(r.u64()?, r.bytes()?),
    61 => AdmitFront(id, selected) {
        w.u64(*id);
        selected.put(w);
    } => Self::AdmitFront(r.u64()?, Selection::get(r)?),
    65 => ReadFrontAsset(id, generation, root, path) {
        w.u64(*id);
        w.bytes(generation);
        w.bytes(root.as_bytes());
        w.bytes(path.as_bytes());
    } => Self::ReadFrontAsset(r.u64()?, r.bytes()?, r.string()?, r.string()?),
    66 => BrowserReply(id, expires, body) {
        w.u64(*id);
        w.u64(*expires);
        w.bytes(body);
    } => Self::BrowserReply(r.u64()?, r.u64()?, r.bytes()?),
    64 => CheckSite(ticket, authority, check) {
        w.u64(*ticket);
        w.bytes(authority.as_bytes());
        check.put(w);
    } => Self::CheckSite(r.u64()?, r.string()?, SiteCheck::get(r)?),
    63 => OutputFront(id, expires, body) {
        w.u64(*id);
        w.u64(*expires);
        w.bytes(body);
    } => Self::OutputFront(r.u64()?, r.u64()?, r.bytes()?),
    62 => ReleaseFront(id) {
        w.u64(*id);
    } => Self::ReleaseFront(r.u64()?),
    55 => RegisterFront(group, publication, capacity) {
        group.put(w);
        w.u64(*publication);
        w.u64(*capacity);
    } => Self::RegisterFront(Group::get(r)?, r.u64()?, r.u64()?),
    56 => EndFront(group, publication, operation, grants) {
        group.put(w);
        w.u64(*publication);
        w.u64(*operation);
        w.len(grants.len());
        for grant in grants { w.u64(*grant); }
    } => {
        let group = Group::get(r)?;
        let publication = r.u64()?;
        let operation = r.u64()?;
        let count = r.count(8)?;
        Self::EndFront(group, publication, operation, (0..count).map(|_| r.u64()).collect::<io::Result<_>>()?)
    },
    3 => Start(launch) { launch.put(w); } => Self::Start(Launch::get(r)?),
    4 => Stop(c) { c.put(w); } => Self::Stop(Child::get(r)?),
    5 => Kill(c) { c.put(w); } => Self::Kill(Child::get(r)?),
    6 => Acknowledge(c) { c.put(w); } => Self::Acknowledge(Child::get(r)?),
    7 => Command(c, command) {
        c.put(w);
        command.put(w);
    } => Self::Command(Child::get(r)?, HostCommand::get(r)?),
    8 => Retire(g) { g.put(w); } => Self::Retire(Group::get(r)?),
    9 => Release(a) { a.put(w); } => Self::Release(Attempt::get(r)?),
    10 => CollectBegin => Self::CollectBegin,
    11 => Collect(roots) {
        w.len(roots.len());
        for root in roots {
            w.bytes(root);
        }
    } => {
        let n = r.count(4)?;
        Self::Collect((0..n).map(|_| r.bytes()).collect::<io::Result<_>>()?)
    },
    12 => Admit(g, a, input, approvals, deadline_ms) {
        g.put(w);
        a.put(w);
        input.put(w);
        approvals.put(w);
        w.u64(*deadline_ms);
    } => Self::Admit(
        Group::get(r)?,
        Attempt::get(r)?,
        Input::get(r)?,
        Approvals::get(r)?,
        r.u64()?,
    ),
    13 => AdmitData(a, bytes) {
        a.put(w);
        w.bytes(bytes);
    } => Self::AdmitData(Attempt::get(r)?, r.bytes()?),
    14 => AdmitEnd(a) { a.put(w); } => Self::AdmitEnd(Attempt::get(r)?),
    15 => Assemble(a, prefix) {
        a.put(w);
        w.option(prefix, |w, p| p.put(w));
    } => Self::Assemble(Attempt::get(r)?, r.option(CodePrefix::get)?),
    16 => CutoverAck(c, a) {
        c.put(w);
        a.put(w);
    } => Self::CutoverAck(Child::get(r)?, Attempt::get(r)?),
    17 => CollectAbort => Self::CollectAbort,
    18 => SelectServing(child, cut) {
        child.put(w);
        w.u64(*cut);
    } => Self::SelectServing(Child::get(r)?, r.u64()?),
    19 => DeleteStore(name) {
        w.bytes(name.as_bytes());
    } => Self::DeleteStore(r.string()?),
    20 => PlacesAnswered(child, n, reply) {
        child.put(w);
        w.u64(*n);
        w.bytes(reply);
    } => Self::PlacesAnswered(Child::get(r)?, r.u64()?, r.bytes()?),
    21 => PlaceFound(key, finding) {
        w.bytes(key.as_bytes());
        w.u32(finding.word() as u32 - 1);
    } => Self::PlaceFound(r.string()?, match r.u32()? {
        0 => Finding::Unregistered,
        1 => Finding::Unwakeable,
        2 => Finding::Waking,
        _ => return Err(malformed("finding tag")),
    }),
    22 => StartLink(listen, node, incarnation, roster) {
        w.bytes(listen.as_bytes());
        w.u64(*node);
        w.u64(*incarnation);
        w.bytes(roster);
    } => Self::StartLink(r.string()?, r.u64()?, r.u64()?, r.bytes()?),
    23 => EdgeRoutes(table) {
        w.bytes(table);
    } => {
        let table = r.bytes()?;
        if table.len() > EDGE_ROUTES_MAX {
            return Err(malformed("edge routes table too large"));
        }
        Self::EdgeRoutes(table)
    },
    24 => StartJournal(incarnation, endpoint, region, bucket, prefix) {
        w.u64(*incarnation);
        w.bytes(endpoint.as_bytes());
        w.bytes(region.as_bytes());
        w.bytes(bucket.as_bytes());
        w.bytes(prefix.as_bytes());
    } => Self::StartJournal(r.u64()?, r.string()?, r.string()?, r.string()?, r.string()?),
    25 => JournalDecision(transfer, child, reason) {
        w.u64(*transfer);
        child.put(w);
        w.option(reason, |w, why| w.bytes(why.as_bytes()));
    } => Self::JournalDecision(r.u64()?, Child::get(r)?, r.option(Reader::string)?),
    26 => SuspendServing(child) { child.put(w); } => Self::SuspendServing(Child::get(r)?),
    27 => RestoreOperation(conn, ask) { w.u64(*conn); w.bytes(ask); } => Self::RestoreOperation(r.u64()?, r.bytes()?),
    28 => EraseSeat(place, generation, seat, claim) { w.u64(*place); w.u64(*generation); seat.put(w); w.bytes(claim); } => Self::EraseSeat(r.u64()?, r.u64()?, Seat::get(r)?, r.bytes()?),
    29 => StageAssets(g, a, roots, files, deadline_ms, reuse) {
        g.put(w);
        a.put(w);
        w.strings(roots);
        w.len(files.len());
        for f in files {
            f.put(w);
        }
        w.u64(*deadline_ms);
        w.option(reuse, |w, scope| {
            w.u64(scope.byte_limit);
            w.len(scope.generations.len());
            for digest in &scope.generations { w.0.extend_from_slice(digest); }
        });
    } => {
        let g = Group::get(r)?;
        let a = Attempt::get(r)?;
        let roots = r.strings()?;
        let n = r.count(16)?;
        let files = (0..n).map(|_| ManifestFile::get(r)).collect::<io::Result<_>>()?;
        let deadline = r.u64()?;
        let reuse = r.option(|r| {
            let byte_limit = r.u64()?;
            let n = r.count(32)?;
            let generations = (0..n).map(|_| r.fixed()).collect::<io::Result<_>>()?;
            Ok(ClassAssetReuse { byte_limit, generations })
        })?;
        Self::StageAssets(g, a, roots, files, deadline, reuse)
    },
    30 => StageAssetsData(a, bytes) {
        a.put(w);
        w.bytes(bytes);
    } => Self::StageAssetsData(Attempt::get(r)?, r.bytes()?),
    31 => StageAssetsEnd(a) { a.put(w); } => Self::StageAssetsEnd(Attempt::get(r)?),
    32 => StartCapture(l, a, ordinary) { l.put(w); a.put(w); w.bytes(ordinary); }
        => Self::StartCapture(Launch::get(r)?, Attempt::get(r)?, r.bytes()?),
    33 => ReadCapture(a, offset, room) { a.put(w); w.u64(*offset); w.u64(*room); } => Self::ReadCapture(Attempt::get(r)?, r.u64()?, r.u64()?),
    35 => SampleWorkloads(conn, children) {
        w.u64(*conn);
        w.len(children.len());
        for child in children { child.put(w); }
    } => {
        let conn = r.u64()?;
        let n = r.count(16)?;
        Self::SampleWorkloads(conn, (0..n).map(|_| Child::get(r)).collect::<io::Result<_>>()?)
    },
    34 => DropCapture(a) { a.put(w); } => Self::DropCapture(Attempt::get(r)?),
    39 => ReapFork(s, t, a, g, hi, lo, fenced, discard) { s.put(w); t.put(w); a.put(w); w.u64(*g); w.u64(*hi); w.u64(*lo); w.bool(*fenced); w.bool(*discard); }
        => Self::ReapFork(Child::get(r)?, Group::get(r)?, Attempt::get(r)?, r.u64()?, r.u64()?, r.u64()?, r.bool()?, r.bool()?),
    37 => RunFork(s, d, a, g, j) { s.put(w); d.put(w); a.put(w); w.u64(*g); w.bytes(j); }
        => Self::RunFork(Group::get(r)?, Group::get(r)?, Attempt::get(r)?, r.u64()?, r.bytes()?),
    36 => DropPlace(place, incarnation) { w.u64(*place); w.u64(*incarnation); }
        => Self::DropPlace(r.u64()?, r.u64()?),
    38 => DevResult(sequence, child, error, place) {
        w.u64(*sequence);
        w.option(child, |w, child| child.put(w));
        w.bytes(error.as_bytes());
        w.option(place, |w, p| w.u64(*p));
    } => Self::DevResult(r.u64()?, r.option(Child::get)?, r.string()?, r.option(Reader::u64)?),
    42 => DrainForkReader(s, t, a, g) { w.option(s, |w, v| v.put(w)); t.put(w); a.put(w); w.u64(*g); }
        => Self::DrainForkReader(r.option(Child::get)?, Group::get(r)?, Attempt::get(r)?, r.u64()?),
    41 => ReadForkPoint(job) { job.put(w); } => Self::ReadForkPoint(ForkPointRequest::get(r)?),
    49 => StagePackages(a, manifest, held) {
        a.put(w);
        w.len(manifest.len());
        for entry in manifest {
            w.0.extend_from_slice(&entry.root);
            w.u64(entry.len);
        }
        w.len(held.len());
        for root in held {
            w.0.extend_from_slice(root);
        }
    } => {
        let a = Attempt::get(r)?;
        let count = r.count(40)?;
        let manifest = (0..count).map(|_| Ok(PackageRoot {
            root: r.fixed::<32>()?,
            len: r.u64()?,
        })).collect::<io::Result<_>>()?;
        let count = r.count(32)?;
        let held = (0..count).map(|_| r.fixed::<32>()).collect::<io::Result<_>>()?;
        Self::StagePackages(a, manifest, held)
    },
    46 => FoundCutFork(job) { job.put(w); } => Self::FoundCutFork(CutFounderRequest::get(r)?),
    43 => FoundBucketFork(job) { job.put(w); } => Self::FoundBucketFork(BucketFounderRequest::get(r)?),
    44 => TailTelemetry(conn, child, cursor, max_bytes) { w.u64(*conn); child.put(w); w.bytes(cursor); w.u64(*max_bytes); }
        => Self::TailTelemetry(r.u64()?, Child::get(r)?, r.bytes()?, r.u64()?),
    40 => ReadHubBindings(child) { child.put(w); } => Self::ReadHubBindings(Child::get(r)?),
    45 => ForkLinkDecision(transfer, a, g, reason) {
        w.u64(*transfer);
        a.put(w);
        w.u64(*g);
        w.option(reason, |w, why| w.bytes(why.as_bytes()));
    } => Self::ForkLinkDecision(r.u64()?, Attempt::get(r)?, r.u64()?, r.option(Reader::string)?),
    47 => HoldAdmission(a) { a.put(w); } => Self::HoldAdmission(Attempt::get(r)?),
    48 => AssembleDescribe(a, prefix) { a.put(w); w.option(prefix, |w, prefix| prefix.put(w)); }
        => Self::AssembleDescribe(Attempt::get(r)?, r.option(CodePrefix::get)?),
);

#[path = "session_event_wire.rs"]
mod event_wire;
pub use event_wire::{
    BucketFounderRequest, CleanupFailure, CutFounderRequest, EndpointBinding, EndpointProtocol,
    EndpointValue, HandoverDecision, HandoverRefusal, ServiceArg, SiteCheck, SiteStatus,
    TailOutcome,
};

#[path = "session_room.rs"]
mod room;
pub use room::{OwnerBirth, OwnerSpace, Partition, PoolId, ResolvedRoom};

#[path = "session_mode.rs"]
mod mode;
#[cfg(test)]
use mode::MoveEnvelopeTooLarge;
#[cfg(test)]
pub(super) use mode::StoreControl;
pub use mode::{
    ClassBound, CodePrefix, End, HorizonPolicy, InstallKind, Mode, Phase, Recording, Refusal, Seat,
    Serve, ServingRoom, SignedHorizonPolicy, Status,
};

#[path = "frame.rs"]
mod frame;
pub use frame::{MAX_FRAME, write_frame};

#[cfg(test)]
#[path = "session_laws.rs"]
pub(super) mod tests;

#[cfg(test)]
#[test]
fn child_fill_requires_explicit_issuer_provenance() {
    let mut wire = vec![
        1, 0, 0, 0, 0xaa, 2, 0, 0, 0, 0xbb, 0xcc, 1, 0, 0, 0, 0xdd, 1, 0, 0, 0, 1, 0, 0, 0, 0xee,
        1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, b'p',
    ];
    assert!(ChildFill::decode(&wire).is_err());
    wire.extend([1, 0, 0, 0, 41, 0, 0, 0]);
    wire.extend([b'c'; 41]);
    let fill = ChildFill::decode(&wire).unwrap();
    assert_eq!(fill.issuer, Some("c".repeat(41)));
    assert_eq!(fill.encode(), wire);
    wire.pop();
    assert!(ChildFill::decode(&wire).is_err());
}
