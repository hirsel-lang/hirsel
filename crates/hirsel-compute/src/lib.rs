//! Assemble, lower and describe closed compute modules. The embedding driver
//! checks sources, proves authority and supplies the host tool inputs.
use hirsel_core_front::Mode;
use hirsel_core_ids::{ContentHash, DefPath, PackageId, encoding};
use hirsel_core_ir::Identity;
use hirsel_core_resolve::{
    CapturedSource, CorpusManifest, ModuleSource, PackageManifest, PackageNamespace,
};
use hirsel_sdk::Schema;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

pub mod descriptor;
mod link;
pub mod operations;

pub use hirsel_core_layout::{
    COMPUTE_WIRE_BYTES_DEFAULT as DEFAULT_WIRE_BYTES, COMPUTE_WIRE_BYTES_MAX as MAX_WIRE_BYTES,
};
pub use link::{
    ComputeKit, ComputeProfile, EngineDepth, LINK_PROFILE, LinkTools, ModuleBuild, ModuleLink,
    ObjectCache, Observe, RetainedSymbol, Units, has_f, link, link_module, validate_abi,
};

#[cfg(test)]
hirsel_guard::install!();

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
    native: bool,
    base_template: &'a str,
    native_frame_template: &'a str,
    native_calls_template: &'a str,
    native_machine_template: &'a str,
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
    native: bool,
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
        native,
        base_template: include_str!("frame.hirsel"),
        native_frame_template: include_str!("native_frame.hirsel"),
        native_calls_template: include_str!("native_calls.hirsel"),
        native_machine_template: include_str!("native_machine.hirsel"),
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
        let entries = install_frames(&mut corpus, &subject, &exports, Some(&state), true).unwrap();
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
        assert!(generated.contains("let mut held: Option[subject.Machine] = None"));

        let bad_mut = vec![export(
            "local/app@1/app/bad",
            Role::Call,
            false,
            vec![Mode::Mut],
            vec![Schema::value(json!([5]), vec![])],
            Schema::value(json!([5]), vec![]),
        )];
        let err = install_frames(&mut corpus, &subject, &bad_mut, None, false)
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
        let err = install_frames(&mut corpus, &subject, &missing_state, None, false)
            .unwrap_err()
            .to_string();
        assert_eq!(err, "stateful compute export requires a state type");
    }
}
