//! The release std: plain library instances, and every instance they reach,
//! lowered apart from the program. Every root is an export; a
//! program calls it by its symbol and holds none of its bodies. Every
//! optimised LLVM build takes one, of two kinds:
//! - prebuilt: `std-product` lowers every plain function its image checked
//!   whole, less the held roots, in several modules with
//!   their dependencies. It runs the full optimizer on each and generates every
//!   part's machine code into the image's own store ([`PREBUILT`]), once per
//!   toolchain and target. A build over that image whose units agree with the
//!   side's takes it, and lowers and generates none of it.
//! - reached: any other build lowers the plain roots its own closure reaches
//!   into its side of the content store, keeping in the program the plain roots its
//!   helpers and specialised library instances call, so their call chains
//!   optimise together; scalar floating-point routines are lent instead.
//!
//! A program lowers every other library instance it reaches itself, so its
//! optimiser sees the closure and dictionary arguments it passes them, and
//! the held roots alone: those that take code a caller can bind
//! ([`callable_variants::binds_code`]) and those that make an owned network
//! wait, whose private and returnable variants a program builds.
//!
//! The unit and a program meet at five contracts:
//! - callable: each root is defined under its instance symbol;
//! - launch: each root's [`Summary`] records whether it reaches a launch digest;
//! - width: neither side resolves a blob's `W` over the other's bodies;
//! - link: every other strong definition of the unit is renamed into its
//!   own namespace (`$std`), so no name the unit defines meets a program's;
//! - site: the unit's site references name source items, whose words the
//!   program's source map assigns over the unit's points and its own.
//!
//! The unit also lends its bodies of at most [`LEND_LIMIT`] instructions,
//! after its own optimiser, to each program's inliner
//! ([`hirsel_llvm_lazy::Lend`]) as `available_externally` definitions: a
//! call site LLVM's inline cost takes inlines the body, and every other call
//! reaches the unit's part, whose machine code is generated apart from the
//! program. A body copied into a program keeps the unit's site references
//! and step charges; each call it keeps reaches the unit's part under the
//! same five contracts.
use super::recipe_build::{StagedStdUnit, Unit};
use super::*;
use crate::native::{NativeOptions, NativeStop, ObjectProduct};
use crate::native_object::{self, Adjacency};
use crate::remote::{self, Remote};
use hirsel_core_ir::step_contexts::Summary;
use hirsel_core_ir::{FuncId, Identity, release_recipe::SourceRow, source::NativeObject};
use serde::{Deserialize, Serialize};
#[path = "std_release/deferred.rs"]
mod deferred;
#[path = "std_release/finish.rs"]
mod finish;
#[cfg(any(test, feature = "native-test-fixtures"))]
pub(super) use adjacency_laws::residual_roots;
use finish::finish;
#[path = "std_release/held.rs"]
mod held;
#[path = "std_release/image.rs"]
pub(crate) mod image;
#[path = "std_release/prebuild.rs"]
mod prebuild;
use prebuild::lower;
#[path = "std_release/objects.rs"]
mod objects;
#[path = "std_release/selection.rs"]
mod selection;
#[path = "std_release/stored.rs"]
mod stored;
use stored::{code_name, load_record, named_rows, record_files, whole};

const STD_SCHEMA: u32 = 22;

/// The largest body, in LLVM instructions after the std's optimiser, the std
/// lends a program's inliner. LLVM's inline cost decides each call site; this
/// bounds what each program reads and links.
const LEND_LIMIT: usize = 2000;

/// The source law runner places program modules in the core and std packages.
fn library(definition: &DefPath) -> bool {
    (definition.package_is("std", "1") || definition.package_is("core", "1"))
        && definition
            .0
            .modules
            .first()
            .is_none_or(|name| name != "tests")
}

#[derive(Serialize, Deserialize)]
struct StdRecord {
    schema: u32,
    prebuilt: bool,
    prepared: Option<ContentHash>,
    requested: Vec<Identity>,
    roots: Vec<StdRoot>,
    units: Vec<StdUnit>,
    points: crate::source_delta::FilePoints,
    modules: Vec<StdModule>,
    parts: Vec<StdPart>,
    shared: BTreeSet<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct StdRoot {
    identity: Identity,
    code: ContentHash,
    summary: Summary,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct StdUnit {
    identity: Identity,
    owner: ContentHash,
    member: Option<ContentHash>,
    files: Vec<u32>,
    edges: Vec<u32>,
}

#[derive(Serialize, Deserialize, Clone)]
struct StdModule {
    namespace: String,
    exports: BTreeSet<String>,
    lends: bool,
    lent: Bare,
    members: Vec<u32>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Edge {
    Inlined(u32),
    /// The part consumes its module's members ([`StdModule::members`]).
    Module,
    Private(u32),
    Shared(u32),
    Imported(u32),
}

#[derive(Serialize, Deserialize, Clone)]
struct PartObject {
    frame: Bare,
    length: u64,
    start: u32,
    size: u32,
    check: u64,
    adjacency: Adjacency,
}

#[derive(Serialize, Deserialize, Clone)]
struct StdPart {
    key: ContentHash,
    def: Part,
    unit: Option<u32>,
    edges: Vec<Edge>,
    object: Option<PartObject>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Part {
    name: String,
    strong: bool,
    module: usize,
}

/// A separately lowered release std, as a program's assembly takes it.
pub struct StdSide {
    pub key: ContentHash,
    pub roots: BTreeSet<Identity>,
    pub summaries: BTreeMap<ContentHash, Summary>,
    pub points: crate::source_delta::FilePoints,
    pub(crate) parts: Vec<StdParts>,
    pub(crate) lent: Vec<(usize, Bare)>,
    pub(crate) blocked: BTreeMap<String, Vec<String>>,
    pub lowered: u64,
}

#[derive(Clone)]
pub(crate) struct SideUnits<U> {
    roots: Vec<Identity>,
    units: BTreeMap<Identity, U>,
    files: Vec<SourceRow>,
    dependencies: Option<Vec<Vec<u32>>>,
}

/// The registered prepared library a packed record binds: its digest, and the
/// member key of each body it validated.
pub(crate) struct PreparedBinding {
    pub(crate) digest: ContentHash,
    pub(crate) members: BTreeMap<ContentHash, ContentHash>,
}

trait LowerUnit: Clone {
    fn owner(&self) -> io::Result<ContentHash>;
    fn body(&self) -> ContentHash;
    fn files(&self) -> Vec<std::sync::Arc<str>>;
    fn load(self) -> io::Result<Unit>;
}

impl LowerUnit for Unit {
    fn owner(&self) -> io::Result<ContentHash> {
        Unit::owner(self)
    }
    fn body(&self) -> ContentHash {
        self.code.body.hash
    }
    fn files(&self) -> Vec<std::sync::Arc<str>> {
        let files: BTreeSet<_> = self.annex().sites().map(|s| s.file.clone()).collect();
        files.into_iter().collect()
    }
    fn load(self) -> io::Result<Unit> {
        Ok(self)
    }
}

impl LowerUnit for StagedStdUnit {
    fn owner(&self) -> io::Result<ContentHash> {
        Ok(self.owner)
    }
    fn body(&self) -> ContentHash {
        self.body_hash()
    }
    fn files(&self) -> Vec<std::sync::Arc<str>> {
        self.files.clone()
    }
    fn load(self) -> io::Result<Unit> {
        StagedStdUnit::load(self)
    }
}

#[derive(Clone, Default)]
pub(crate) struct ModuleRoots {
    roots: Vec<Identity>,
    shared: Vec<Identity>,
    reached: BTreeSet<Identity>,
    lends: bool,
}

const STD_NAMESPACE: &str = hirsel_llvm_lazy::LENT_NAMESPACE;
/// The suffix of internal helpers shared across non-lending packed modules.
/// Ends with [`STD_NAMESPACE`] so reach resolution treats it as std-owned.
const SHARED_NAMESPACE: &str = "$shared$std";

/// A prebuilt module's namespace names its roots, never its position, so a
/// module's private definitions keep their names however the side is ordered.
fn module_namespace(module: &ModuleRoots) -> io::Result<String> {
    let roots: Vec<_> = module.roots.iter().chain(&module.shared).collect();
    let digest = hirsel_core_ids::encoding::key("hirsel.core-std-module.v1", &roots)?;
    let hex = digest.to_string();
    Ok(format!("$m{}{STD_NAMESPACE}", &hex[..16]))
}

/// Whether a non-exported symbol defined in a deferred (`lends == false`)
/// packed library module is content-addressed and ABI-self-describing, so
/// every deferred module can share a single definition under
/// [`SHARED_NAMESPACE`]. Register-carrier `.words` twins stay module-private
/// because their split-carrier signature depends on per-module role facts.
fn is_shared_deferred_symbol(name: &[u8]) -> bool {
    if name.ends_with(b".words") {
        return false;
    }
    if name.starts_with(b"hirsel.g.") {
        return true;
    }
    content_symbol(name).is_some_and(|stem| stem.len() == name.len() || name[65] == b'.')
}

/// The `h`-prefixed digest a content or identity symbol starts with.
impl StdSide {
    /// A residual partition's evidence: each member with its instruction
    /// count, then each blocked member's sorted witnesses, joined by the
    /// member's identity symbol.
    pub(crate) fn evidence(&self, members: &[(String, usize)]) -> String {
        use std::fmt::Write;
        let mut row = format!("build={}", self.key);
        for (symbol, instructions) in members {
            write!(row, " member={symbol}:{instructions}").unwrap();
        }
        for (symbol, _) in members {
            let stem = content_symbol(symbol.as_bytes()).map_or(symbol.as_str(), |stem| {
                std::str::from_utf8(stem).unwrap_or(symbol)
            });
            for witness in self.blocked.get(stem).into_iter().flatten() {
                write!(row, " blocked={symbol} {witness}").unwrap();
            }
        }
        row
    }
}

fn content_symbol(name: &[u8]) -> Option<&[u8]> {
    (name.len() >= 65
        && name[0] == b'h'
        && name[1..65]
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)))
    .then(|| &name[..65])
}

fn symbol_suffix<'a>(
    name: &[u8],
    namespace: &'a str,
    lends: bool,
    is_shared_helper: bool,
    is_private_local: bool,
) -> Option<&'a str> {
    if !lends && is_shared_helper {
        Some(SHARED_NAMESPACE)
    } else if is_private_local {
        if !lends && is_shared_deferred_symbol(name) {
            Some(SHARED_NAMESPACE)
        } else {
            Some(namespace)
        }
    } else {
        None
    }
}

fn part_final_name(part: &Part, module: &StdModule, shared: &BTreeSet<String>) -> Vec<u8> {
    let mut name = part.name.as_bytes().to_vec();
    if !part.name.is_empty() && !module.exports.contains(&part.name) {
        let is_shared_helper = !module.lends && shared.contains(&part.name);
        if let Some(suffix) = symbol_suffix(
            &name,
            &module.namespace,
            module.lends,
            is_shared_helper,
            part.strong,
        ) {
            name.extend_from_slice(suffix.as_bytes());
        }
    }
    name
}

pub(crate) use stored::build_side;

impl StdSide {
    pub(super) fn uses_prepared_libraries(&self) -> bool {
        self.parts.iter().any(|parts| parts.packed_library)
    }

    fn empty(key: ContentHash) -> Self {
        Self {
            key,
            roots: BTreeSet::new(),
            summaries: BTreeMap::new(),
            points: BTreeMap::new(),
            parts: Vec::new(),
            lent: Vec::new(),
            blocked: BTreeMap::new(),
            lowered: 0,
        }
    }
}

pub(crate) fn std_side(
    units: &BTreeMap<Identity, Unit>,
    entry: &Identity,
    library: Option<&Path>,
    options: &NativeOptions,
    rows: &[SourceRow],
) -> Result<StdSide, NativeStop> {
    let generator = Generator::of(options);
    let kin = generator.kin(crate::tool_inputs::llvm_library()?)?;
    // A coverage build of a library package flags its bodies in the
    // program's own module: a side lends its bodies, so it is cut per
    // definition and holds no records, and its key omits the switch.
    let covered = options.coverage.as_ref().is_some_and(|scope| {
        units
            .keys()
            .any(|i| self::library(&i.definition) && scope.contains(&i.definition.0.package))
    });
    if covered {
        return Ok(StdSide::empty(side_key(kin, false, None, &[], &[], &[])?));
    }
    if let Some(side) = prebuilt_side(units, library, kin, rows, options)? {
        return Ok(side);
    }
    #[cfg(any(test, feature = "native-test-fixtures"))]
    adjacency_laws::before_fallback()?;
    let (roots, reached) = select_side(
        units,
        entry,
        options.output_kind == hirsel_core_layout::OutputKind::Module,
    );
    if roots.is_empty() {
        return Ok(StdSide::empty(side_key(kin, false, None, &[], &[], &[])?));
    }
    let units: BTreeMap<_, _> = reached
        .into_iter()
        .map(|identity| {
            let unit = units[&identity].clone();
            (identity, unit)
        })
        .collect();
    let side_units = SideUnits {
        roots,
        files: named_rows(
            units
                .values()
                .flat_map(|u| u.annex().sites().map(|s| &s.file)),
            rows,
        )?,
        units,
        dependencies: None,
    };
    let (shared, remote) = (Store::cas(&options.cas)?, remote::for_build(options));
    let (store, key, record, lowered) = lower(&generator, kin, side_units, &shared, remote)?;
    crate::meter::trace::count(crate::meter::trace::STD_UNITS_LOWERED, lowered);
    let whole = selection::Selection::whole(&record);
    side(vec![(store, key, record, whole)], key, lowered)
}

const MISSING_SIZE_STD: &str =
    "missing LLVM size std product: rebuild the toolchain with std-product";

impl NativeOptions {
    /// Resolve the installed size product before a cached executable can satisfy the request.
    /// Source-only builds construct the std side from their checked units.
    pub fn require_llvm_size_std(&self, image: Option<&crate::CoreImage>) -> io::Result<()> {
        if self.codegen != hirsel_core_ids::CodegenProfile::Size {
            return Ok(());
        }
        let Some(image) = image else {
            return Ok(());
        };
        let root = image.store_root().join(PREBUILT);
        if !root.is_dir() {
            return Err(io::Error::other(MISSING_SIZE_STD));
        }
        let store = Store::cas_artifact(&root)?;
        let kin = Generator::of(self).kin(crate::tool_inputs::llvm_library()?)?;
        installed_record(&store, kin, None)?.ok_or_else(|| io::Error::other(MISSING_SIZE_STD))?;
        Ok(())
    }
}

#[cfg(not(any(test, feature = "native-test-fixtures")))]
fn admitted_owner(_: &Identity, unit: &Unit, _: ContentHash) -> io::Result<ContentHash> {
    unit.owner()
}
#[cfg(any(test, feature = "native-test-fixtures"))]
use adjacency_laws::observe_owner as admitted_owner;

fn installed_record(
    store: &Store,
    kin: ContentHash,
    prepared: Option<ContentHash>,
) -> io::Result<Option<(ContentHash, StdRecord)>> {
    let Some(bytes) = store.get(prebuilt_name(kin, prepared)?)? else {
        return Ok(None);
    };
    let key = decode::<ContentHash>(&bytes)
        .ok_or_else(|| io::Error::other("an installed release std names no record"))?;
    let record = load_record(store, key, kin, true)?
        .ok_or_else(|| io::Error::other("an installed release std record is missing"))?;
    if record.prepared != prepared {
        return Err(io::Error::other(
            "an installed release std record binds another prepared library",
        ));
    }
    Ok(Some((key, record)))
}

fn prebuilt_side(
    units: &BTreeMap<Identity, Unit>,
    library: Option<&Path>,
    kin: ContentHash,
    rows: &[SourceRow],
    options: &NativeOptions,
) -> Result<Option<StdSide>, NativeStop> {
    let Some(path) = library
        .map(|root| root.join(PREBUILT))
        .filter(|path| path.is_dir())
    else {
        return Ok(None);
    };
    let store = Store::cas_artifact(&path)?;
    let Some((key, record)) = installed_record(&store, kin, None)? else {
        if options.codegen == hirsel_core_ids::CodegenProfile::Size {
            return Err(NativeStop::Entry(MISSING_SIZE_STD.into()));
        }
        return Ok(None);
    };
    let mut matched = 0;
    let mut matched_specialized = 0;
    let specialized_library = |identity: &Identity| {
        self::library(&identity.definition)
            && !(identity.closures.is_empty() && identity.dictionaries.is_empty())
    };
    for row in &record.units {
        let Some(unit) = units.get(&row.identity) else {
            continue;
        };
        let candidate = admitted_owner(&row.identity, unit, row.owner)?;
        if candidate != row.owner {
            crate::meter::trace::count("std owner mismatch", 1);
            return Ok(None);
        }
        if options
            .coverage
            .as_ref()
            .is_some_and(|scope| scope.contains(&row.identity.definition.0.package))
        {
            return Ok(None);
        }
        matched += 1;
        matched_specialized += u64::from(specialized_library(&row.identity));
    }
    for (file, digest) in record_files(&record) {
        if crate::source_delta::file_digest(rows, file).is_some_and(|row| row != digest) {
            return Ok(None);
        }
    }
    crate::meter::trace::count("installed std owners matched", matched);
    crate::meter::trace::count(
        "specialized library owners outside installed std",
        units.keys().filter(|id| specialized_library(id)).count() as u64 - matched_specialized,
    );
    // A program imports bodies only from modules defining a root in its
    // checked closure. Calls left uninlined resolve to the shipped objects.
    let symbols: BTreeSet<_> = units.keys().map(Identity::symbol).collect();
    let lent = record
        .modules
        .iter()
        .map(|module| !module.exports.is_disjoint(&symbols))
        .collect();
    let chosen = selection::Selection {
        lent,
        ..selection::Selection::whole(&record)
    };
    Ok(Some(side(vec![(store, key, record, chosen)], key, 0)?))
}

/// The records `libraries` hold for this generator, each bound to its
/// registered prepared library, cut to the parts whose consumed members
/// agree with `units`. The program lowers every other member it reaches.
pub(super) fn packed_library_side(
    units: &BTreeMap<Identity, Unit>,
    libraries: &[(std::path::PathBuf, ContentHash)],
    rows: &[SourceRow],
    options: &NativeOptions,
    entered: &[Identity],
) -> Result<Option<StdSide>, NativeStop> {
    #[cfg(any(test, feature = "native-test-fixtures"))]
    if adjacency_laws::std_only() {
        return Ok(None);
    }
    if libraries.is_empty() || options.coverage.is_some() || !options.foreign_grants.is_empty() {
        return Ok(None);
    }
    let kin = Generator::of(options).kin(crate::tool_inputs::llvm_library()?)?;
    let owner = |identity: &Identity, installed: ContentHash| -> io::Result<Option<ContentHash>> {
        let Some(unit) = units.get(identity) else {
            return Ok(None);
        };
        admitted_owner(identity, unit, installed).map(Some)
    };
    let file = |path: &str| crate::source_delta::file_digest(rows, path);
    let program = selection::Program {
        owner: &owner,
        file: &file,
        entered,
    };
    let mut chosen = Vec::new();
    let mut keys = Vec::new();
    for (directory, digest) in libraries {
        let path = directory.join(PREBUILT);
        if !path.is_dir() {
            continue;
        }
        let store = Store::cas_artifact(&path)?;
        let Some((key, record)) = installed_record(&store, kin, Some(*digest))? else {
            continue;
        };
        let selection = selection::select(&record, &program)?;
        keys.push((key, selection.key(&record)));
        chosen.push((store, key, record, selection));
    }
    let selected: usize = chosen
        .iter()
        .map(|(_, _, _, selection)| selection.roots.iter().filter(|&&root| root).count())
        .sum();
    #[cfg(any(test, feature = "native-test-fixtures"))]
    adjacency_laws::packed_roots(chosen.iter().flat_map(|(_, _, record, selection)| {
        record
            .roots
            .iter()
            .zip(&selection.roots)
            .filter(|(_, selected)| **selected)
            .map(|(root, _)| &root.identity)
    }));
    #[cfg(any(test, feature = "native-test-fixtures"))]
    adjacency_laws::blocked(
        chosen
            .iter()
            .flat_map(|(_, _, _, selection)| &selection.blocked),
    );
    crate::meter::trace::count("installed packed library roots selected", selected as u64);
    if selected == 0 {
        crate::meter::trace::count("installed packed library empty selections", 1);
        return Ok(None);
    }
    let key = hirsel_core_ids::encoding::key("hirsel.core-std-selection.v1", &keys)?;
    side(chosen, key, 0).map(Some)
}

pub use stored::PREBUILT;
use stored::prebuilt_name;

pub(crate) trait StdReleaseProduct {
    /// Prepare an installed std for `target`. The caller can drop the checked
    /// image before [`PrebuiltStd::lower`] optimizes and publishes the parts.
    fn prebuilt_std(&self, target: &str) -> Result<PrebuiltStd, NativeStop>;

    fn prebuilt_std_into(
        &self,
        target: &str,
        store: Store,
        roots: Vec<Identity>,
    ) -> Result<PrebuiltStd, NativeStop>;

    fn prebuilt_packed_library(
        &self,
        target: hirsel_core_layout::Target,
        directory: &Path,
        prepared: PreparedBinding,
    ) -> Result<PrebuiltStd, NativeStop>;
}

impl StdReleaseProduct for CheckProduct {
    fn prebuilt_std(&self, target: &str) -> Result<PrebuiltStd, NativeStop> {
        let image = self
            .image
            .as_ref()
            .ok_or_else(|| NativeStop::Entry("the release std is an image's".into()))?;
        self.prebuilt_std_into(
            target,
            Store::cas_artifact(&image.store_root().join(PREBUILT))?,
            self.fixed_library_roots(|_| true)?,
        )
    }

    fn prebuilt_std_into(
        &self,
        target: &str,
        store: Store,
        roots: Vec<Identity>,
    ) -> Result<PrebuiltStd, NativeStop> {
        let build = hirsel_core_layout::Target::from_triple(target)
            .ok_or_else(|| NativeStop::Entry(format!("`target` names no target {target}")))?;
        let (units, modules) = self.image_side(build, roots, &store, false)?;
        Ok(PrebuiltStd {
            compiler: self.compiler,
            target: target.to_owned(),
            store,
            units,
            modules,
            prepared: None,
        })
    }

    fn prebuilt_packed_library(
        &self,
        target: hirsel_core_layout::Target,
        directory: &Path,
        prepared: PreparedBinding,
    ) -> Result<PrebuiltStd, NativeStop> {
        let roots = self.fixed_library_roots(|_| true)?;
        let store = Store::cas_artifact(&directory.join(PREBUILT))?;
        let (units, modules) = self.image_side(target, roots, &store, true)?;
        Ok(PrebuiltStd {
            compiler: self.compiler,
            target: target.triple().to_owned(),
            store,
            units,
            modules,
            prepared: Some(prepared),
        })
    }
}

/// A library image's release std, prepared to lower and generate for one
/// target.
pub struct PrebuiltStd {
    compiler: hirsel_core_ids::CompilerIdentity,
    target: String,
    store: Store,
    units: SideUnits<StagedStdUnit>,
    modules: Vec<ModuleRoots>,
    prepared: Option<PreparedBinding>,
}

/// The instance limit every release std is walked and lowered under: the
/// side is a function of the std's content, never of the program it serves.
const SIDE_INSTANCE_LIMIT: usize = crate::instance_walk::DEFAULT_INSTANCE_LIMIT;

use stored::{Generator, side_key};

/// The side `chosen` exposes: only each record's surviving roots, summaries,
/// points, lent bodies and parts.
fn side(
    chosen: Vec<(Store, ContentHash, StdRecord, selection::Selection)>,
    key: ContentHash,
    lowered: u64,
) -> Result<StdSide, NativeStop> {
    let mut side = StdSide {
        key,
        roots: BTreeSet::new(),
        summaries: BTreeMap::new(),
        points: BTreeMap::new(),
        parts: Vec::with_capacity(chosen.len()),
        lent: Vec::new(),
        blocked: BTreeMap::new(),
        lowered,
    };
    for (source, (store, _, record, chosen)) in chosen.into_iter().enumerate() {
        let instance = record
            .roots
            .first()
            .map(|root| root.identity.clone())
            .ok_or_else(|| NativeStop::Entry("the release std has no root".into()))?;
        for (root, _) in record
            .roots
            .into_iter()
            .zip(&chosen.roots)
            .filter(|(_, s)| **s)
        {
            if let Some(known) = side.summaries.insert(root.code, root.summary.clone())
                && known != root.summary
            {
                return Err(NativeStop::Entry(format!(
                    "installed std records disagree on the summary of {}",
                    root.identity.definition
                )));
            }
            side.roots.insert(root.identity);
        }
        for ((file, row), _) in record
            .points
            .into_iter()
            .zip(&chosen.files)
            .filter(|(_, k)| **k)
        {
            match side.points.get(&file) {
                Some(known) if *known != row => {
                    return Err(NativeStop::Entry(format!(
                        "installed std records disagree on the points of {file}"
                    )));
                }
                Some(_) => {}
                None => {
                    side.points.insert(file, row);
                }
            }
        }
        side.lent.extend(
            (record.modules.iter().zip(&chosen.lent))
                .filter(|(_, lent)| **lent)
                .map(|(module, _)| (source, module.lent)),
        );
        for (identity, witness) in &chosen.blocked {
            (side.blocked.entry(identity.symbol()).or_default()).push(witness.to_string());
        }
        side.parts.push(StdParts {
            prebuilt: record.prebuilt,
            packed_library: record.prepared.is_some(),
            instance: Some(instance),
            store: Some(store),
            modules: record.modules,
            shared: record.shared,
            parts: (record.parts.into_iter().zip(&chosen.parts))
                .filter(|(_, kept)| **kept)
                .map(|(part, _)| part)
                .collect(),
        });
    }
    for witnesses in side.blocked.values_mut() {
        witnesses.sort();
        witnesses.dedup();
    }
    Ok(side)
}

#[derive(Default)]
pub(crate) struct StdParts {
    prebuilt: bool,
    packed_library: bool,
    instance: Option<Identity>,
    store: Option<Store>,
    modules: Vec<StdModule>,
    shared: BTreeSet<String>,
    parts: Vec<StdPart>,
}

fn private_names<'a>(
    parts: &'a [StdPart],
    modules: &[StdModule],
    shared: &BTreeSet<String>,
) -> Vec<BTreeSet<&'a [u8]>> {
    let mut names = vec![BTreeSet::new(); modules.len()];
    for StdPart { def: part, .. } in parts {
        let module = &modules[part.module];
        if part.strong
            && !module.exports.contains(&part.name)
            && (module.lends || !shared.contains(&part.name))
        {
            names[part.module].insert(part.name.as_bytes());
        }
    }
    names
}

#[derive(Default, Serialize)]
struct SealedUnitFact {
    is_entry: bool,
    is_library: bool,
    has_closures: bool,
    has_dictionaries: bool,
    held_root: bool,
    dependencies: Vec<u64>,
    helper_calls: Vec<u64>,
}

fn run_std_side_select(module_mode: bool, facts: &[SealedUnitFact]) -> (Vec<u64>, Vec<u64>) {
    let encoded = hirsel_core_ids::encoding::encode_fixed(&(module_mode, facts))
        .expect("encode std_side_select request");
    let reply = hirsel_core_eval::validate::run_program(
        "hirsel.std-side-select.v1",
        include_bytes!(concat!("../std-side-select.", "ir")),
        include_bytes!(concat!("../std-side-select.", "digest")),
        encoded,
    )
    .expect("sealed std_side_select program");
    hirsel_core_ids::encoding::read_fixed::<Result<(Vec<u64>, Vec<u64>), String>>(&reply)
        .expect("decode std_side_select reply")
        .expect("valid std_side_select request")
}

fn select_side(
    units: &BTreeMap<Identity, Unit>,
    entry: &Identity,
    module_mode: bool,
) -> (Vec<Identity>, BTreeSet<Identity>) {
    let identities: Vec<&Identity> = units.keys().collect();
    let index: BTreeMap<&Identity, u64> = identities
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, i as u64))
        .collect();
    let facts: Vec<SealedUnitFact> = units
        .iter()
        .map(|(identity, unit)| {
            let (is_entry, is_library) = (identity == entry, library(&identity.definition));
            let has_closures = !identity.closures.is_empty();
            let has_dictionaries = !identity.dictionaries.is_empty();
            let plain = !is_entry && is_library && !has_closures && !has_dictionaries;
            let mut fact = SealedUnitFact {
                is_entry,
                is_library,
                has_closures,
                has_dictionaries,
                ..Default::default()
            };
            if module_mode && !is_library {
                return fact;
            }
            let module = unit.unbound();
            if is_library {
                fact.dependencies = (module.functions.iter())
                    .filter(|f| f.body.is_none())
                    .filter_map(|f| index.get(&module.identity(f.instance)).copied())
                    .collect();
            }
            fact.held_root = plain && held::root(&module, FuncId(0));
            if !module_mode && !plain {
                for function in &module.functions[usize::from(is_entry)..] {
                    for call in function.body.iter().flat_map(|b| &b.calls) {
                        let hirsel_core_ir::Callee::Direct(callee) = call.callee else {
                            continue;
                        };
                        let callee = &module.functions[callee.index()];
                        let sig = &module.signatures[callee.signature.index()];
                        let float_only = sig.dest.is_none()
                            && matches!(sig.results.as_slice(), [r] if r.ty().is_float())
                            && sig.params.iter().all(
                                |p| matches!(p, hirsel_core_ir::Param::Value(ty) if ty.is_float()),
                            );
                        if !float_only
                            && let Some(&i) = index.get(&module.identity(callee.instance))
                        {
                            fact.helper_calls.push(i);
                        }
                    }
                }
            }
            fact
        })
        .collect();
    let (roots, reached) = run_std_side_select(module_mode, &facts);
    (
        roots
            .into_iter()
            .map(|i| identities[i as usize].clone())
            .collect(),
        reached
            .into_iter()
            .map(|i| identities[i as usize].clone())
            .collect(),
    )
}

#[cfg(any(test, feature = "native-test-fixtures"))]
#[path = "std_release/adjacency_laws.rs"]
pub mod adjacency_laws;

#[cfg(feature = "native-test-fixtures")]
pub(crate) use stored::without_lent;

#[cfg(test)]
mod select_tests {
    use super::*;

    #[test]
    fn sealed_std_side_select_program_and_module_modes() {
        let plain = |dependencies: Vec<u64>| SealedUnitFact {
            is_library: true,
            dependencies,
            ..Default::default()
        };
        let facts = vec![
            SealedUnitFact {
                helper_calls: vec![1],
                ..Default::default()
            },
            plain(vec![2]),
            plain(Vec::new()),
            plain(vec![2]),
        ];
        assert_eq!(run_std_side_select(false, &facts), (vec![3], vec![2, 3]));
        assert_eq!(
            run_std_side_select(true, &facts),
            (vec![1, 2, 3], vec![1, 2, 3])
        );
    }
}
