//! Assemble, lower and describe closed compute modules. The embedding driver
//! checks sources, proves authority and supplies the host tool inputs.
use hirsel_core_front::Mode;
use hirsel_core_ids::{ContentHash, DefPath, PackageId, encoding};
use hirsel_core_ir::{AllocPlace, Body, Callee, FuncId, Identity, Inst, Module, RtOp, normal};
use hirsel_core_layout::BuildTarget;
use hirsel_core_resolve::{
    CapturedSource, CorpusManifest, ModuleSource, PackageManifest, PackageNamespace,
};
use hirsel_sdk::Schema;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::LazyLock;

mod link;
#[cfg(test)]
mod operation_tests;

pub use hirsel_core_layout::{
    COMPUTE_WIRE_BYTES_DEFAULT as DEFAULT_WIRE_BYTES, COMPUTE_WIRE_BYTES_MAX as MAX_WIRE_BYTES,
};
pub use link::{
    ComputeKit, ComputeProfile, EngineDepth, LINK_PROFILE, LinkTools, ModuleBuild, ModuleLink,
    ObjectCache, Observe, RetainedSymbol, Units, has_f, link, link_module, validate_abi,
};

#[cfg(test)]
hirsel_guard::install!();

#[derive(serde::Deserialize)]
pub struct OperationPlan {
    runtime: Vec<u8>,
    host: Vec<u8>,
    closed: Vec<u8>,
    reserved_isolate: u8,
    ordinary: String,
    pack_export: String,
    file: String,
    private: String,
}

static WASM: LazyLock<OperationPlan> = LazyLock::new(|| OperationPlan::load(false, false));
static PACKET: LazyLock<OperationPlan> = LazyLock::new(|| OperationPlan::load(false, true));
static NATIVE: LazyLock<OperationPlan> = LazyLock::new(|| OperationPlan::load(true, false));

impl OperationPlan {
    fn load(native: bool, packets: bool) -> Self {
        let mut input = vec![native as u8, packets as u8];
        for name in hirsel_core_ir::CLOSED {
            input.extend_from_slice(name.as_bytes());
            input.push(0);
        }
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.compute-operations.v1",
            include_bytes!(concat!("../compute-operations.", "ir")),
            include_bytes!(concat!("../compute-operations.", "digest")),
            input,
        )
        .expect("sealed compute operations");
        encoding::read_fixed(&bytes).expect("compute operation plan")
    }

    pub fn for_target(target: BuildTarget, packet_grants: bool) -> &'static Self {
        match (target, packet_grants) {
            (BuildTarget::Native(_), _) => &NATIVE,
            (BuildTarget::Wasm32, true) => &PACKET,
            (BuildTarget::Wasm32, false) => &WASM,
        }
    }

    fn runtime(&self, op: RtOp) -> u8 {
        match op {
            RtOp::Host(host) => self.host[usize::from(normal::host_tag(&host))],
            RtOp::Closed(index) => self.closed[usize::from(index)],
            RtOp::IsolateEnter { reserve: true }
            | RtOp::IsolateLeave { reserve: true }
            | RtOp::IsolateCatch { reserve: true } => self.reserved_isolate,
            _ => self.runtime[usize::from(normal::runtime_tag(&op))],
        }
    }

    fn check_runtime(&self, op: RtOp) -> Result<(), String> {
        match self.runtime(op) {
            b'P' | b'M' | b'F' => Ok(()),
            _ => match op {
                RtOp::Closed(index) => {
                    let name = hirsel_core_ir::CLOSED
                        .get(usize::from(index))
                        .copied()
                        .unwrap_or("unknown closed operation");
                    Err(format!("unavailable runtime operation {name}"))
                }
                _ => Err(format!("unavailable runtime operation {op:?}")),
            },
        }
    }

    pub fn instruction(&self, inst: &Inst, body: &Body) -> Result<(), String> {
        let row = match inst {
            Inst::Call { call } => match body.calls[call.index()].callee {
                Callee::Runtime(op) => return self.check_runtime(op),
                Callee::PackExport(_) => &self.pack_export,
                Callee::Direct(_) | Callee::Indirect(_) | Callee::Closure(_) => &self.ordinary,
            },
            Inst::Alloc { place, .. } => match place {
                AllocPlace::PrivateBytes => &self.private,
                AllocPlace::FileBuffer | AllocPlace::FilePartner(_) => &self.file,
                AllocPlace::Current
                | AllocPlace::Like(_)
                | AllocPlace::Region(_)
                | AllocPlace::LentFrame(_)
                | AllocPlace::ByteHead
                | AllocPlace::ByteTail(_)
                | AllocPlace::ConstantCharge => &self.ordinary,
            },
            Inst::Simd { .. }
            | Inst::SimdTernary { .. }
            | Inst::SimdShuffle { .. }
            | Inst::SimdExtract { .. }
            | Inst::PutLanes { .. }
            | Inst::DescriptorRef { .. }
            | Inst::Const { .. }
            | Inst::ReadStatic { .. }
            | Inst::FunctionRef { .. }
            | Inst::Unary { .. }
            | Inst::Binary { .. }
            | Inst::Compare { .. }
            | Inst::Convert { .. }
            | Inst::IntArith { .. }
            | Inst::MulAdd { .. }
            | Inst::ScalarUnary { .. }
            | Inst::Address { .. }
            | Inst::Read { .. }
            | Inst::Store { .. }
            | Inst::StorageLive { .. }
            | Inst::StorageDead { .. }
            | Inst::UpdateMask { .. }
            | Inst::Pointer { .. }
            | Inst::Free { .. }
            | Inst::FrameAdmit { .. }
            | Inst::FrameActive { .. }
            | Inst::FrameRefund { .. }
            | Inst::Copy { .. }
            | Inst::Grow { .. }
            | Inst::Case { .. }
            | Inst::SetCase { .. }
            | Inst::RegionOpen { .. }
            | Inst::RegionClose { .. }
            | Inst::Trim { .. }
            | Inst::LimitEnter { .. }
            | Inst::LimitExit
            | Inst::Drop { .. }
            | Inst::Share { .. }
            | Inst::Release { .. }
            | Inst::TryUnwrap { .. }
            | Inst::SeqPush { .. }
            | Inst::SeqPop { .. }
            | Inst::SeqTruncate { .. }
            | Inst::Exchange { .. }
            | Inst::Step { .. }
            | Inst::PromoteFrame { .. }
            | Inst::LayoutConst { .. }
            | Inst::CompactWidth { .. }
            | Inst::BuiltinUse { .. }
            | Inst::LoopIteration
            | Inst::Move { .. }
            | Inst::Prefetch { .. }
            | Inst::Closure { .. }
            | Inst::Carrier { .. }
            | Inst::StackCheck { .. } => &self.ordinary,
        };
        if row.is_empty() {
            Ok(())
        } else {
            Err(row.clone())
        }
    }
}

fn may_return_failure(op: RtOp) -> bool {
    !matches!(WASM.runtime(op), b'P' | b'M')
}

pub fn body_uses_map_key(body: &Body) -> bool {
    body.insts.iter().any(|inst| {
        let Inst::Call { call } = inst else {
            return false;
        };
        matches!(body.calls[call.index()].callee, Callee::Runtime(op) if WASM.runtime(op) == b'M')
    })
}

/// What an export does with the artifact's state, read from its signature.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Call,
    Open,
    Step,
    View,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ComputeExport {
    pub definition: DefPath,
    pub key: hirsel_sdk::ExportKey,
    pub role: Role,
    /// An open whose two leading owned Secrets come from the trusted host.
    #[serde(default)]
    pub packet_grants: bool,
    /// The parameters that cross the boundary: a step or view omits its state.
    pub parameters: Vec<Schema>,
    pub parameter_names: Vec<String>,
    pub modes: Vec<hirsel_core_front::Mode>,
    /// What crosses back. An open returns `()` or `Result[(), E]`.
    pub result: Schema,
    pub codecs: BTreeSet<Identity>,
}

impl ComputeExport {
    /// The two kinds of open have distinct entries in the private role table.
    pub fn runtime_role(&self) -> u8 {
        if self.packet_grants {
            4
        } else {
            self.role as u8
        }
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
pub struct ComputeIndirect {
    pub caller: ContentHash,
    pub instruction: usize,
    pub targets: BTreeSet<ContentHash>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ComputeDescriptor {
    pub abi: u32,
    pub target: String,
    pub layout: String,
    pub features: Vec<String>,
    pub compiler: ContentHash,
    /// The type whose value stays in the instance between calls.
    pub state: Option<DefPath>,
    /// An entry ID is its index in this canonical identity order.
    pub exports: Vec<ComputeExport>,
    pub indirect: Vec<ComputeIndirect>,
    /// Content hashes of retained functions, codec bodies and computed initializers.
    pub bodies: Vec<(Identity, ContentHash)>,
}

impl ComputeDescriptor {
    pub fn packet_grants(&self) -> bool {
        self.exports.iter().any(|export| export.packet_grants)
    }

    pub fn hash(&self) -> io::Result<ContentHash> {
        hirsel_core_ids::encoding::key("hirsel.compute.admission.v2", self)
    }
}

#[derive(serde::Serialize)]
struct PathFact<'a> {
    package: &'a str,
    modules: &'a [String],
    name: &'a str,
}

impl<'a> PathFact<'a> {
    fn of(path: &'a DefPath) -> Self {
        Self {
            package: &path.0.package.name,
            modules: &path.0.modules,
            name: &path.0.name,
        }
    }
}

#[derive(serde::Serialize)]
struct ExportFact<'a> {
    definition: PathFact<'a>,
    role: u8,
    packet_grants: bool,
    parameters: Vec<(u8, Option<u64>)>,
    result_tag: Option<u64>,
}

#[derive(serde::Serialize)]
struct FrameRequest<'a> {
    existing_packages: Vec<(&'a str, &'a str)>,
    state: Option<PathFact<'a>>,
    exports: Vec<ExportFact<'a>>,
    base_template: &'a str,
}

#[derive(Debug, Eq, PartialEq, serde::Deserialize)]
struct RenderedFrame {
    package: String,
    source: String,
    entries: Vec<String>,
}

fn mode_tag(mode: Mode) -> u8 {
    match mode {
        Mode::View => 0,
        Mode::Take => 1,
        Mode::Bytes => 2,
        Mode::Steps => 3,
        Mode::Mut => 4,
    }
}

fn schema_tag(schema: &Schema) -> Option<u64> {
    schema.root().get(0)?.as_u64()
}

pub fn install_frames(
    inputs: &mut CorpusManifest,
    subject: &PackageId,
    exports: &[ComputeExport],
    state: Option<&DefPath>,
) -> io::Result<BTreeMap<DefPath, Identity>> {
    let request = FrameRequest {
        existing_packages: inputs
            .packages
            .iter()
            .map(|p| (p.package.name.as_str(), p.package.version.as_str()))
            .collect(),
        state: state.map(PathFact::of),
        exports: exports
            .iter()
            .map(|export| ExportFact {
                definition: PathFact::of(&export.definition),
                role: export.role as u8,
                packet_grants: export.packet_grants,
                parameters: export
                    .modes
                    .iter()
                    .zip(&export.parameters)
                    .map(|(&mode, schema)| (mode_tag(mode), schema_tag(schema)))
                    .collect(),
                result_tag: schema_tag(&export.result),
            })
            .collect(),
        base_template: include_str!("frame.hirsel"),
    };
    let facts = encoding::encode_fixed(&request)?;
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.compute-frame.v1",
        include_bytes!(concat!("../compute-frame.", "ir")),
        include_bytes!(concat!("../compute-frame.", "digest")),
        facts,
    )
    .map_err(io::Error::other)?;
    let rendered =
        encoding::read_fixed::<Result<RenderedFrame, String>>(&bytes)?.map_err(io::Error::other)?;
    let package = PackageId::v1(&rendered.package);
    let mut entries = BTreeMap::new();
    for (export, entry) in exports.iter().zip(rendered.entries) {
        let mut path = export.definition.clone();
        path.item_mut().package = package.clone();
        path.item_mut().modules = vec!["frame".into()];
        path.item_mut().name = entry;
        entries.insert(export.definition.clone(), Identity::plain(path));
    }
    let std = PackageId::v1("std");
    inputs.packages.push(PackageManifest {
        comptime: Default::default(),
        package,
        sources: vec![ModuleSource {
            package_path: None,
            modules: vec!["frame".into()],
            file: "frame.hirsel".into(),
            foreign: None,
            signatures: false,
            captured: Some(CapturedSource {
                bytes: rendered.source.into_bytes().into(),
                name: Some("frame.hirsel".into()),
                on_disk: false,
                test: false,
            }),
        }],
        dependencies: [PackageId::v1("core"), std.clone(), subject.clone()]
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        namespace: Some(PackageNamespace {
            version: None,
            root: None,
            foreign: ContentHash::default(),
            authority: vec![],
            published_sources: None,
            foreign_inputs: BTreeMap::new(),
            program_exports: BTreeMap::new(),
            host_functions: Vec::new(),
            driver: None,
            open_alias: None,
            stated_loops: false,
            bounds: Vec::new(),
            test_aliases: Default::default(),
            aliases: [("subject".into(), subject.clone()), ("std".into(), std)].into(),
        }),
        toolchain: false,
    });
    Ok(entries)
}

pub fn frame_metadata(entry: &Identity) -> Identity {
    let mut id = entry.clone();
    id.definition.item_mut().name.push_str("_identity");
    id
}

#[derive(serde::Serialize)]
struct DescriptorEntryFact {
    definition: String,
    path: Vec<String>,
    revision: String,
    role: u8,
    packet_grants: bool,
    parameters: Vec<String>,
    parameter_names: Vec<String>,
    result: String,
    fingerprints: Vec<u8>,
}

#[derive(serde::Serialize)]
struct DescriptorRequest<'a> {
    abi: u32,
    target: &'a str,
    layout: &'a str,
    features: &'a [String],
    state: Option<String>,
    entries: Vec<DescriptorEntryFact>,
    items: Vec<String>,
    sites: Vec<(u32, u32)>,
    memory_pages: u32,
    stack_bytes: u32,
    cleanup_bytes: u32,
    wire_bytes: u32,
    private_memory: bool,
    map_key: bool,
    max_depth: u64,
}

pub fn descriptor_fingerprints(
    units: &Units,
    entries: &[Identity],
    revisions: &BTreeMap<Identity, ContentHash>,
) -> io::Result<Vec<[u8; 80]>> {
    let module = units.join(entries)?;
    let revisions = revisions
        .iter()
        .map(|(id, rev)| (id.digest(), *rev))
        .collect();
    let functions: BTreeMap<_, _> = module
        .functions
        .iter()
        .enumerate()
        .filter(|(_, f)| f.body.is_some())
        .map(|(i, f)| (module.identity(f.instance), FuncId(i as u32)))
        .collect();
    entries
        .iter()
        .map(|id| {
            let mut pair = [0; 80];
            let report = hirsel_core_eval::run_entry(
                &module,
                functions[id],
                &[],
                u64::MAX,
                hirsel_core_eval::Nans::Canonical,
                Some(&mut pair),
                1_000_000_000,
                &revisions,
                false,
                &[],
                None,
                None,
            )
            .0;
            if matches!(report.outcome, hirsel_core_eval::Outcome::Returned(_)) {
                Ok(pair)
            } else {
                Err(io::Error::other(format!(
                    "{}: SEM-10 fingerprint unavailable: {:?}",
                    id.definition, report.outcome
                )))
            }
        })
        .collect()
}

pub fn descriptor_section(
    admission: &ComputeDescriptor,
    module: &Module,
    revisions: &BTreeMap<Identity, ContentHash>,
    profile: ComputeProfile,
    wire_bytes: u32,
    pairs: Vec<[u8; 80]>,
    map_key: bool,
) -> io::Result<Vec<u8>> {
    if admission.exports.len() != pairs.len() {
        return Err(io::Error::other("compute fingerprint count mismatch"));
    }
    let mut entries = Vec::with_capacity(admission.exports.len());
    for (export, pair) in admission.exports.iter().zip(pairs) {
        let revision = revisions
            .get(&Identity::plain(export.definition.clone()))
            .ok_or_else(|| {
                io::Error::other(format!(
                    "missing compute export revision for {}",
                    export.definition
                ))
            })?;
        let canonical_schema = |schema: &Schema| -> io::Result<String> {
            let value = serde_json::to_value(schema).map_err(io::Error::other)?;
            serde_json::to_string(&value).map_err(io::Error::other)
        };
        let parameters = export
            .parameters
            .iter()
            .map(canonical_schema)
            .collect::<io::Result<Vec<_>>>()?;
        let result = canonical_schema(&export.result)?;
        entries.push(DescriptorEntryFact {
            definition: export.definition.to_string(),
            path: export.key.components().map(ToOwned::to_owned).collect(),
            revision: revision.to_string(),
            role: export.role as u8,
            packet_grants: export.packet_grants,
            parameters,
            parameter_names: export.parameter_names.clone(),
            result,
            fingerprints: pair.to_vec(),
        });
    }
    let items: Vec<String> = module.items.iter().map(ToString::to_string).collect();
    let sites: Vec<(u32, u32)> = hirsel_llvm_lazy::core::compute::sites(module)
        .into_keys()
        .collect();
    let private_memory = admission.packet_grants()
        || module
            .functions
            .iter()
            .filter_map(|f| f.body.as_ref())
            .any(|body| {
                body.insts.iter().any(|inst| {
                    matches!(inst, hirsel_core_ir::Inst::Alloc { place, kind, .. }
                        if *place == hirsel_core_ir::AllocPlace::PrivateBytes || kind.private_resource(&module.types))
                }) || body.calls.iter().any(|call| {
                    matches!(
                        call.callee,
                        hirsel_core_ir::Callee::Runtime(hirsel_core_ir::RtOp::CtBarrier)
                    )
                })
            });
    let request = DescriptorRequest {
        abi: admission.abi,
        target: &admission.target,
        layout: &admission.layout,
        features: &admission.features,
        state: admission.state.as_ref().map(ToString::to_string),
        entries,
        items,
        sites,
        memory_pages: profile.memory_pages,
        stack_bytes: profile.stack_bytes,
        cleanup_bytes: profile.cleanup_bytes,
        wire_bytes,
        private_memory,
        map_key,
        max_depth: hirsel_core_front::TYPE_DEPTH as u64,
    };
    let facts = encoding::encode_fixed(&request)?;
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.compute-descriptor.v1",
        include_bytes!(concat!("../compute-descriptor.", "ir")),
        include_bytes!(concat!("../compute-descriptor.", "digest")),
        facts,
    )
    .map_err(io::Error::other)?;
    encoding::read_fixed::<Result<Vec<u8>, String>>(&bytes)?.map_err(io::Error::other)
}

#[cfg(test)]
mod descriptor_tests {
    use super::*;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};

    #[test]
    fn sealed_compute_descriptor_builds_verified_wasm_custom_section_and_sdk_files() {
        let def = DefPath::from_full("local/app@1/main/compute").unwrap();
        let state = DefPath::from_full("local/app@1/main/State").unwrap();
        let export = ComputeExport {
            definition: def.clone(),
            key: hirsel_sdk::ExportKey::from_components(vec!["main".into(), "compute".into()])
                .unwrap(),
            role: Role::Open,
            packet_grants: true,
            parameters: vec![Schema::value(json!([5]), vec![])],
            parameter_names: vec!["count".into()],
            modes: vec![Mode::View],
            result: Schema::value(json!([0]), vec![]),
            codecs: BTreeSet::new(),
        };
        let admission = ComputeDescriptor {
            abi: 2,
            target: "wasm32".into(),
            layout: "compute-v2".into(),
            features: vec!["simd128".into()],
            compiler: ContentHash([0x11; 32]),
            state: Some(state.clone()),
            exports: vec![export],
            indirect: vec![],
            bodies: vec![],
        };
        let mut revisions = BTreeMap::new();
        revisions.insert(Identity::plain(def.clone()), ContentHash([0x22; 32]));
        let mut pair = [0u8; 80];
        pair[..32].fill(0xaa);
        pair[32..40].copy_from_slice(&0x0123_4567_89ab_cdefu64.to_le_bytes());
        pair[40..72].fill(0xbb);
        pair[72..80].copy_from_slice(&0x0000_0000_0000_0099u64.to_le_bytes());
        let profile = ComputeProfile {
            memory_pages: 16,
            stack_bytes: 65536,
            cleanup_bytes: 4096,
        };
        let module = Module::default();
        let section = descriptor_section(
            &admission,
            &module,
            &revisions,
            profile,
            0,
            vec![pair],
            true,
        )
        .unwrap();

        let mut wasm = b"\0asm\x01\0\0\0".to_vec();
        wasm.extend_from_slice(&section);
        let extracted = hirsel_core_contained::compile::compute_descriptor(&wasm).unwrap();
        let outer: Value = serde_json::from_slice(extracted).unwrap();
        let descriptor = &outer["descriptor"];
        let expected_hash =
            hirsel_core_ids::hex::encode(&Sha256::digest(serde_json::to_vec(descriptor).unwrap()));
        assert_eq!(outer["sha256"].as_str(), Some(expected_hash.as_str()));
        assert_eq!(descriptor["maxNodes"], json!(1));
        assert_eq!(descriptor["privateMemory"], json!(true));
        assert_eq!(descriptor["mapKey"], json!(true));
        assert_eq!(descriptor["state"], json!(state.to_string()));
        assert_eq!(
            descriptor["entries"][0]["argumentsFingerprint"]["schema"],
            json!("0123456789abcdef")
        );
        assert_eq!(
            descriptor["entries"][0]["resultFingerprint"]["schema"],
            json!("0000000000000099")
        );
        let sdk = hirsel_sdk::compute::files(extracted, "fixture-hash", Some("demo")).unwrap();
        assert!(sdk.contains_key("index.js"));
        assert!(sdk.contains_key("packet.js"));
        assert!(sdk["index.d.ts"].contains("reservePacketSeat"));

        let err = descriptor_section(&admission, &module, &revisions, profile, 64, vec![], false)
            .unwrap_err()
            .to_string();
        assert_eq!(err, "compute fingerprint count mismatch");

        let err = descriptor_section(
            &admission,
            &module,
            &BTreeMap::new(),
            profile,
            64,
            vec![pair],
            false,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("missing compute export revision"));
    }

    #[test]
    fn sealed_compute_descriptor_preserves_native_target_with_wasm32_arena_layout() {
        let def = DefPath::from_full("local/app@1/main/entry").unwrap();
        let export = ComputeExport {
            definition: def.clone(),
            key: hirsel_sdk::ExportKey::from_components(vec!["main".into(), "entry".into()])
                .unwrap(),
            role: Role::Call,
            packet_grants: false,
            parameters: vec![],
            parameter_names: vec![],
            modes: vec![],
            result: Schema::value(json!([5]), vec![]),
            codecs: BTreeSet::new(),
        };
        let mut revisions = BTreeMap::new();
        revisions.insert(Identity::plain(def), ContentHash([0x33; 32]));
        let mut pair = [0u8; 80];
        pair[..32].fill(0x11);
        pair[40..72].fill(0x22);
        let profile = ComputeProfile {
            memory_pages: 4,
            stack_bytes: 16384,
            cleanup_bytes: 4096,
        };
        let module = Module::default();

        for (triple, features) in [
            ("x86_64-unknown-linux-gnu", Vec::<String>::new()),
            ("aarch64-unknown-linux-gnu", Vec::new()),
            ("wasm32-unknown-unknown", vec!["simd128".into()]),
        ] {
            let admission = ComputeDescriptor {
                abi: 2,
                target: triple.into(),
                layout: "form-wasm32-v1".into(),
                features: features.clone(),
                compiler: ContentHash([0x44; 32]),
                state: None,
                exports: vec![export.clone()],
                indirect: vec![],
                bodies: vec![],
            };
            let section = descriptor_section(
                &admission,
                &module,
                &revisions,
                profile,
                4096,
                vec![pair],
                false,
            )
            .unwrap();
            let mut wasm = b"\0asm\x01\0\0\0".to_vec();
            wasm.extend_from_slice(&section);
            let extracted = hirsel_core_contained::compile::compute_descriptor(&wasm).unwrap();
            let outer: Value = serde_json::from_slice(extracted).unwrap();
            let descriptor = &outer["descriptor"];
            let expected_hash = hirsel_core_ids::hex::encode(&Sha256::digest(
                serde_json::to_vec(descriptor).unwrap(),
            ));
            assert_eq!(outer["sha256"].as_str(), Some(expected_hash.as_str()));
            assert_eq!(descriptor["target"], json!(triple));
            assert_eq!(descriptor["layout"], json!("form-wasm32-v1"));
            assert_eq!(descriptor["features"], json!(features));
        }
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;
    use serde_json::json;

    fn export(
        path: &str,
        role: Role,
        packet_grants: bool,
        modes: Vec<Mode>,
        parameters: Vec<Schema>,
        result: Schema,
    ) -> ComputeExport {
        ComputeExport {
            definition: DefPath::from_full(path).unwrap(),
            key: hirsel_sdk::ExportKey::from_components(vec!["app".into(), "f".into()]).unwrap(),
            role,
            packet_grants,
            parameters,
            parameter_names: vec![],
            modes,
            result,
            codecs: BTreeSet::new(),
        }
    }

    #[test]
    fn sealed_compute_frame_installs_adapters_and_refuses_invalid_exports() {
        let subject = PackageId::v1("local/app");
        let mut corpus = CorpusManifest {
            core: PackageId::v1("core"),
            packages: vec![PackageManifest::mapped(
                std::path::Path::new("."),
                PackageId::v1("hirsel.compute/frames"),
                vec![],
                false,
                vec![],
            )],
        };
        let state = DefPath::from_full("local/app@1/app/Machine").unwrap();
        let exports = vec![
            export(
                "local/app@1/app/open",
                Role::Open,
                true,
                vec![Mode::View],
                vec![Schema::value(json!([5]), vec![])],
                Schema::value(json!([0]), vec![]),
            ),
            export(
                "local/app@1/app/step",
                Role::Step,
                false,
                vec![Mode::Take],
                vec![Schema::value(json!([20]), vec![])],
                Schema::value(json!([6]), vec![]),
            ),
            export(
                "local/app@1/app/view",
                Role::View,
                false,
                vec![],
                vec![],
                Schema::value(json!([1]), vec![]),
            ),
        ];
        let entries = install_frames(&mut corpus, &subject, &exports, Some(&state)).unwrap();
        assert_eq!(entries.len(), 3);
        let entry_0 = &entries[&exports[0].definition];
        assert_eq!(entry_0.definition.0.package.name, "hirsel.compute/frames_");
        assert_eq!(entry_0.definition.0.name, "entry_0");
        assert_eq!(
            frame_metadata(entry_0).definition.0.name,
            "entry_0_identity"
        );
        let generated = std::str::from_utf8(
            corpus.packages.last().unwrap().sources[0]
                .captured
                .as_ref()
                .unwrap()
                .bytes
                .as_ref(),
        )
        .unwrap();
        assert!(
            generated
                .contains("fn invoke_0(f: fn(take Secret, take Secret, u32) -> subject.Machine")
        );
        assert!(
            generated.contains("fn invoke_1[A0: codec](f: fn(mut subject.Machine, take A0) -> u64")
        );

        let bad_mut = vec![export(
            "local/app@1/app/bad",
            Role::Call,
            false,
            vec![Mode::Mut],
            vec![Schema::value(json!([5]), vec![])],
            Schema::value(json!([5]), vec![]),
        )];
        let err = install_frames(&mut corpus, &subject, &bad_mut, None)
            .unwrap_err()
            .to_string();
        assert_eq!(err, "mutable export parameter");

        let missing_state = vec![export(
            "local/app@1/app/open",
            Role::Open,
            false,
            vec![],
            vec![],
            Schema::value(json!([0]), vec![]),
        )];
        let err = install_frames(&mut corpus, &subject, &missing_state, None)
            .unwrap_err()
            .to_string();
        assert_eq!(err, "stateful compute export requires a state type");
    }
}
