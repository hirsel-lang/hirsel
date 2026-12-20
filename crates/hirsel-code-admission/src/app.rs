//! The checked plan of an `app.hirsel` composition and the operator decisions bound to it.
use hirsel_core_ids::launch::ClassFront;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Attachment {
    pub key: String,
    pub slot: String,
    pub protocol: Protocol,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Selection {
    pub command: Command,
    pub members: Vec<String>,
    pub attached: Vec<Attachment>,
    pub disconnected: bool,
    pub offline: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub source: PathBuf,
    pub line: u32,
    pub column: u32,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ClassOrigin {
    Suffix(String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NetAllowances {
    pub tcp_kernel_bytes: u64,
    pub udp_kernel_bytes: u64,
    pub busy_poll_us: u32,
    pub hw_timestamps: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct File {
    pub owner: String,
    pub destination: String,
    pub source: String,
    pub digest: String,
    pub len: u64,
    pub reason: Kind,
}

#[derive(Debug, Default, Serialize, Deserialize)]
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

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Connect {
    pub bindings: Vec<EndpointValue>,
    pub exports: Vec<Fact>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum FrontDecision {
    Pending,
    Private,
    Approved(ClassFront),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FrontPolicy {
    pub origin: String,
    pub ceiling: ClassFront,
    pub decision: FrontDecision,
}

// Manager and class parameter identify a class even when templates are shared.
pub type ClassPolicies = BTreeMap<MemberKey, BTreeMap<String, FrontPolicy>>;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Own {
    pub foreground: Option<String>,
    pub providers: Vec<String>,
    pub tools: Vec<Fact>,
    pub attached: Vec<String>,
    pub readiness: Vec<Fact>,
    pub configuration: Vec<Fact>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub class_fronts: ClassPolicies,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Release {
    pub permissions: BTreeMap<String, Vec<distribution::PermissionOffer>>,
    pub sites: BTreeMap<String, distribution::SiteSlot>,
    pub roots: Vec<String>,
    pub jobs: Vec<String>,
    pub templates: Vec<String>,
    pub configuration: Vec<Fact>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub class_fronts: ClassPolicies,
    /// Required attestation slots. None is missing local evidence.
    pub recipes: BTreeMap<String, Option<String>>,
    pub packages: BTreeMap<String, String>,
}

/// The package sources a plan was discovered with, which its revalidation reads again.
/// Admission never reads them: the discovering driver stores its own handle and takes it back.
#[derive(Clone, Default)]
pub struct StoredSources(Option<std::sync::Arc<dyn std::any::Any + Send + Sync>>);

impl StoredSources {
    pub fn new<T: std::any::Any + Send + Sync>(sources: T) -> Self {
        Self(Some(std::sync::Arc::new(sources)))
    }

    /// The handle stored by `new`, if it has type `T`.
    pub fn get<T: std::any::Any>(&self) -> Option<&T> {
        self.0.as_ref()?.downcast_ref()
    }
}

impl std::fmt::Debug for StoredSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StoredSources(..)")
    }
}

#[derive(Debug, Serialize, Deserialize)]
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

pub mod distribution;
mod publication_grants;
pub use publication_grants::{class_grants, publication_grants};
pub mod native;

impl Span {
    pub fn error(&self, category: &str, message: impl Into<String>) -> Diagnostic {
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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
    pub fn new(f: &Fact, source: Binding) -> Self {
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

pub fn digest(bytes: &[u8]) -> String {
    hirsel_core_ids::ContentHash::of_bytes(bytes).to_string()
}

pub fn identity(domain: &str, value: &impl serde::Serialize) -> String {
    hirsel_core_ids::ContentHash::of_parts(
        domain,
        [serde_json::to_vec(value)
            .expect("serializable app facts")
            .as_slice()],
    )
    .to_string()
}

pub fn front_decision(manager: &str, param: &str) -> String {
    format!("class Front {manager:?} {param:?}")
}

impl CheckedPlan {
    pub fn class_fronts_mut(&mut self) -> &mut ClassPolicies {
        if self.selection.command == Command::Dev {
            &mut self.own.class_fronts
        } else {
            &mut self.release.class_fronts
        }
    }

    /// Approve exactly the declared surface, optionally reducing wake and Origins.
    pub fn bind_front_access(
        &mut self,
        manager: &str,
        param: &str,
        origin: &str,
        access: Option<(Vec<String>, bool)>,
    ) -> Result<(), String> {
        let policy = self
            .class_fronts_mut()
            .get(manager)
            .and_then(|classes| classes.get(param))
            .ok_or("unknown or private class Front")?;
        let requested = access.map(|(origins, wake)| policy.ceiling.with_access(origins, wake));
        self.bind_class_front(manager, param, origin, requested)
    }

    /// Bind one verified operator decision. A declaration alone never authorizes a route.
    pub fn bind_class_front(
        &mut self,
        manager: &str,
        param: &str,
        origin: &str,
        approved: Option<ClassFront>,
    ) -> Result<(), String> {
        let policy = self
            .class_fronts_mut()
            .get_mut(manager)
            .and_then(|classes| classes.get_mut(param))
            .ok_or("unknown or private class Front")?;
        if policy.origin != origin {
            return Err("unapproved class Front origin suffix".into());
        }
        if !matches!(policy.decision, FrontDecision::Pending) {
            return Err("duplicate class Front decision".into());
        }
        policy.decision = match approved {
            Some(front) => {
                policy.ceiling.check_narrowing(&front)?;
                FrontDecision::Approved(front)
            }
            None => FrontDecision::Private,
        };
        let pending = front_decision(manager, param);
        self.unresolved.retain(|e| e != &pending);
        self.desired_state_digest = self.desired_digest();
        self.operator_decision_digest = None;
        Ok(())
    }

    pub fn approved_class_front(
        &self,
        manager: &str,
        param: &str,
    ) -> Result<Option<&ClassFront>, &'static str> {
        let policies = if self.selection.command == Command::Dev {
            &self.own.class_fronts
        } else {
            &self.release.class_fronts
        };
        match policies
            .get(manager)
            .and_then(|classes| classes.get(param))
            .map(|p| &p.decision)
        {
            None | Some(FrontDecision::Private) => Ok(None),
            Some(FrontDecision::Pending) => Err("class Front is not approved"),
            Some(FrontDecision::Approved(front)) => Ok(Some(front)),
        }
    }

    pub fn check_class_front(
        &self,
        manager: &str,
        param: &str,
        origin: &str,
        requested: &ClassFront,
    ) -> Result<(), String> {
        let policies = if self.selection.command == Command::Dev {
            &self.own.class_fronts
        } else {
            &self.release.class_fronts
        };
        let policy = policies
            .get(manager)
            .and_then(|classes| classes.get(param))
            .ok_or("unknown or private class Front")?;
        if policy.origin != origin {
            return Err("unapproved class Front origin suffix".into());
        }
        let FrontDecision::Approved(approved) = &policy.decision else {
            return Err("class Front is not approved".into());
        };
        approved.check_narrowing(requested).map_err(String::from)
    }

    pub fn desired_digest(&self) -> String {
        hirsel_core_ids::ContentHash::of_parts(
            "hirsel.app.desired.v1",
            [self.desired_bytes().as_slice()],
        )
        .to_string()
    }

    /// The canonical desired-state bytes a host registration carries. Their identity under
    /// `hirsel.app.desired.v1` is `desired_state_digest`. Workspace paths never enter them.
    pub fn desired_bytes(&self) -> Vec<u8> {
        let hosted_files = self
            .ship
            .files
            .iter()
            .filter(|f| self.release.packages.contains_key(&f.owner))
            .collect::<Vec<_>>();
        let hosted_grants = self
            .effective_grants
            .iter()
            .filter(|(k, _)| self.release.packages.contains_key(*k))
            .collect::<BTreeMap<_, _>>();
        let hosted = (&self.key, &self.release, hosted_files, hosted_grants);
        if self.own.class_fronts.is_empty() {
            serde_json::to_vec(&hosted)
        } else {
            serde_json::to_vec(&(hosted, &self.own.class_fronts))
        }
        .expect("serializable app facts")
    }

    /// Populate effective grants only from verified operator settings/attestation,
    /// monotonically bounded by `requested_grants`.
    pub fn bind_effective_grants(
        &mut self,
        bindings: &BTreeMap<String, Vec<String>>,
    ) -> Result<(), String> {
        for (key, grants) in bindings {
            let requested = self
                .requested_grants
                .get(key)
                .ok_or_else(|| format!("unknown effective grants key {key}"))?;
            if self.effective_grants.contains_key(key) {
                return Err(format!("duplicate effective grants {key}"));
            }
            for grant in grants {
                if !requested.contains(grant) {
                    return Err(format!(
                        "effective grant {grant:?} outside requested grants for {key}"
                    ));
                }
            }
        }
        for (key, grants) in bindings {
            self.effective_grants.insert(key.clone(), grants.clone());
            self.unresolved
                .retain(|e| e != &format!("effective grants {key}"));
        }
        self.unresolved.sort();
        self.desired_state_digest = self.desired_digest();
        self.operator_decision_digest = None;
        Ok(())
    }

    /// Mark already-bound recipes as verified after operator object/target verification.
    pub fn verify_recipes(&mut self, verified: &[String]) -> Result<(), String> {
        for key in verified {
            match self.release.recipes.get(key) {
                Some(Some(_)) => {}
                Some(None) => return Err(format!("recipe {key} is not bound")),
                None => return Err(format!("unknown recipe key {key}")),
            }
        }
        for key in verified {
            self.unresolved
                .retain(|e| e != &format!("unverified recipe {key}"));
        }
        self.unresolved.sort();
        Ok(())
    }

    /// Keep a supplied hash unresolved until the operator verifies its object and target.
    pub fn bind_recipes(&mut self, bindings: &[(String, String)]) -> Result<(), String> {
        let mut slots = self.release.recipes.clone();
        for (key, hash) in bindings {
            let slot = slots
                .get_mut(key)
                .ok_or_else(|| format!("unknown recipe key {key}"))?;
            if slot.is_some() {
                return Err(format!("duplicate recipe {key}"));
            }
            let hex = hash.strip_prefix("sha256:").unwrap_or(hash);
            hirsel_core_ids::hex::decode_lower_32(hex)
                .ok_or_else(|| format!("invalid recipe {key}"))?;
            *slot = Some(hex.to_string());
        }
        for (key, _) in bindings {
            self.unresolved
                .retain(|e| e != &format!("missing required recipe {key}"));
            self.unresolved.push(format!("unverified recipe {key}"));
        }
        self.unresolved.sort();
        self.release.recipes = slots;
        self.desired_state_digest = self.desired_digest();
        self.operator_decision_digest = None;
        Ok(())
    }

    pub fn decision_digest(&self, reviewed_inputs: &[u8]) -> String {
        identity(
            "hirsel.app.decision.v1",
            &(&self.desired_state_digest, digest(reviewed_inputs)),
        )
    }

    pub fn inspect_json(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }
}

#[test]
fn native_deploy_plan_preserves_reviewed_facts_and_pending_front() {
    let fact = serde_json::json!({
        "address":"", "program":false, "kind":"Class", "key":"hub", "package":"server",
        "slot":"rooms", "value":"", "peer":"child", "selector":"template", "protocol":"Http",
        "required":true,"amount":0,"publications":0,
        "class_policy":{"children":8,"memory":4096,"retire":"Keep","room":"Packed","fork":false,
          "origin":{"Suffix":"example.test"},"asset_bytes":0,"net_allowances":null,"delegation":null}
    });
    let wire = serde_json::json!({
        "selection":{"command":"Deploy","members":[],"attached":[],"disconnected":false,"offline":true},
        "key":"demo","source":"app.hirsel","selected":["hub"],"workspace":".",
        "ship":{"slots":[],"files":[],"input_digest":{},"artifact_digest":{}},
        "connect":{"bindings":[],"exports":[]},
        "own":{"foreground":null,"providers":[],"tools":[],"attached":[],"readiness":[],"configuration":[fact]},
        "release":{"permissions":{},"sites":{"host":{"kind":"OneHost","consumers":["hub"]}},
          "roots":["hub"],"jobs":[],"templates":["child"],"configuration":[fact],
          "class_fronts":{"hub":{"rooms":{"origin":"example.test","ceiling":{"WireOnly":{
              "surface":"chat","path":"/","origins":["https://example.test"],"wake":true,
              "admission":{"ByHub":"rooms"}}},"decision":"Pending"}}},
          "recipes":{"hub":null,"child":null},"packages":{"hub":"local/server@1"}},
        "explicit":true,"capture_digest":"sha256:abc","desired_state_digest":"sha256:def",
        "operator_decision_digest":null,"provenance":[[fact,{"source":"app.hirsel","line":3,"column":4,"start":5,"end":10}]],
        "requested_grants":{"hub":["Clock"]},"class_ceilings":{"child":["Clock"]},
        "effective_grants":{"hub":["Clock"]},"root_limits":{"hub":4096},
        "unresolved":["missing required recipe hub"]
    });
    let plan: CheckedPlan = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(plan.selection.command, Command::Deploy);
    assert_eq!(plan.provenance[0].1.line, 3);
    assert_eq!(
        plan.release.classes_for("hub").next().unwrap().selector,
        "template"
    );
    assert!(plan.approved_class_front("hub", "rooms").is_err());
    assert_eq!(plan.inspect_json().unwrap(), wire);
    let mut invalid = wire;
    invalid["release"]["class_fronts"]["hub"]["rooms"]["decision"] = "Automatic".into();
    assert!(serde_json::from_value::<CheckedPlan>(invalid).is_err());
}
