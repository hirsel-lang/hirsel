//! Native products compose the checked body and the two engines directly.
use super::*;
use crate::prelude::*;
use crate::store::Bare;
use crate::tool_inputs::system::source_link;
use hirsel_core_ir::Identity;
use hirsel_core_ir::normal::EntryParameter;
use hirsel_core_layout::{Layout, OutputKind, Recipe};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

#[path = "native_archive.rs"]
mod archive;
mod atom_executable;
#[path = "entry_cleanup.rs"]
mod cleanup;
mod entry_binding;
use crate::entry_binding::EntryDecl;
use entry_binding::{ENTRY_SCHEMA, EntryRecord, entry_abi, entry_record};
pub(crate) use entry_binding::{EntryAbi, bound_entry_abi, cleanup_identity};
#[path = "native_link.rs"]
mod link;
#[path = "link_input.rs"]
pub(crate) mod link_input;
#[path = "native_module.rs"]
pub(super) mod module;
#[path = "object_product.rs"]
mod object_product;
#[path = "release_publication.rs"]
pub mod recipe_build;
pub use crate::prebuild::Prebuilt;
pub use crate::tool_inputs::link_driver;
pub use recipe_build::Publication;
#[path = "recipe_groups.rs"]
pub(crate) mod recipe_groups;
#[path = "release_native.rs"]
pub(crate) mod release;
#[path = "slab.rs"]
mod slab;
#[path = "std_release.rs"]
pub(crate) mod std_release;
use cleanup::result_cleanup;
pub(crate) mod glue;
mod table;
pub(crate) use link::command;
pub use link::install_elf_helper;
pub(crate) use link::{direct_link, direct_link_collecting};
pub use object_product::ObjectProduct;
use table::Table;
pub(crate) mod instance_emit;
pub(crate) mod options;
pub(crate) mod reached;
pub use reached::ReachedObjects;
pub(crate) use reached::build_target;
mod request_tuple;
pub(crate) use request_tuple::native_tuple;
pub use request_tuple::record_request;
pub(crate) mod staged;
pub(crate) mod variant_publish;
pub use crate::native_debug::detached::LinkReuse;
pub use options::BuildProduct;
pub(crate) use options::RuntimeSlots;
pub use options::{EntryProvider, Link, NativeOptions, ReplayPlan, RuntimeArchive, placement};
pub use staged::{StagedObjectBuild, StagedObjects};

#[cfg(any(test, feature = "native-test-fixtures"))]
std::thread_local! {
    /// A pass the release image runs on its joined module after its own
    /// passes, before it reads the module's coverage sites: a test stands in
    /// for a later pass that changes a unit's blocks.
    pub(crate) static RELEASE_PASS: std::cell::Cell<Option<fn(&mut Module)>> = const { std::cell::Cell::new(None) };
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Backend {
    Cranelift,
    Llvm,
}
impl Backend {
    pub fn resolve(
        backend: Option<Self>,
        release: bool,
        goal: Option<hirsel_core_ids::CodegenProfile>,
    ) -> (Self, hirsel_core_ids::CodegenProfile) {
        let profile =
            goal.unwrap_or_else(|| hirsel_core_ids::CodegenProfile::native_default(release));
        (
            backend.unwrap_or(if profile.optimized() {
                Self::Llvm
            } else {
                Self::Cranelift
            }),
            profile,
        )
    }

    pub fn supports_target(self, triple: &str) -> bool {
        match self {
            Self::Cranelift => hirsel_cranelift::core::supports_target(triple),
            Self::Llvm => hirsel_llvm_lazy::core::supports_target(triple),
        }
    }
}
impl std::str::FromStr for Backend {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "cranelift" => Ok(Self::Cranelift),
            "llvm" => Ok(Self::Llvm),
            _ => Err("expected cranelift or llvm"),
        }
    }
}

pub use crate::native_stop::NativeStop;
/// Dev Cranelift allocator totals of this process (`hirsel-build-work`).
pub use hirsel_cranelift::core::allocator_counts as cranelift_allocator_counts;
impl Backend {
    /// How a module this backend builds places its cells: a development backend leaves
    /// room for edits, a release backend packs.
    pub fn density(self) -> hirsel_mod::Density {
        match self {
            Self::Cranelift => hirsel_mod::Density::Edit,
            Self::Llvm => hirsel_mod::Density::Packed,
        }
    }
}
/// The libLLVM an LLVM object's key takes (`tool_inputs::llvm_library`):
/// none for Cranelift, which is part of the compiler executable.
fn engine_library(backend: Backend) -> io::Result<Option<ContentHash>> {
    matches!(backend, Backend::Llvm)
        .then(crate::tool_inputs::llvm_library)
        .transpose()
}
pub use hirsel_core_ids::encoding::key;
/// An ELF debug alias's key (`__hirsel_debug_<key>_<section>`). The object and
/// part cache keys name the libLLVM file, as they must: what the engine emits
/// is a function of it. The alias is only a name the link keeps for the debug
/// rows, so it derives from content that file never enters — what the part's
/// bitcode records or the instance the object is emitted for — and a Linux
/// executable does not differ by the engine file.
pub(crate) fn debug_alias(content: &[u8]) -> ContentHash {
    ContentHash::of_parts("hirsel.core-debug-alias.v1", [content])
}
pub fn selection(hash: ContentHash) -> String {
    hash.to_string()
}
use options::{emit_bound, emit_unit, environment_key};
pub(crate) use options::{environment, image_slot_key};
/// A build's native inputs: its toolchain and link recipe, and for a
/// Cranelift development build the instance records its walk reads.
pub struct NativeInputs {
    pub toolchain: crate::tool_inputs::Toolchain,
    pub recipe: crate::tool_inputs::LinkRecipe,
    pub records: Option<crate::instances::Records>,
    pub library: Option<Store>,
}
pub(crate) fn native_inputs(
    product: &CheckProduct,
    options: &NativeOptions,
) -> io::Result<NativeInputs> {
    let (toolchain, recipe) = match &options.observed {
        Some(observed) => observed.as_ref().clone(),
        None if options.output_kind == OutputKind::Module => {
            crate::tool_inputs::module_toolchain(&options.target)
        }
        None => crate::tool_inputs::native_toolchain(options)?,
    };
    let library = (product.image.as_ref())
        .map(|i| {
            let cache = Store::library(&options.cas, &i.store_root(), i.identity)?;
            io::Result::Ok(match &options.platform {
                Some(pack) => pack.dev_store(cache),
                None => cache,
            })
        })
        .transpose()?;
    // LLVM development objects keep the v4 key, and LLVM release reads full IR.
    let records = if matches!(options.backend, Backend::Cranelift) && !options.codegen.optimized() {
        let env = environment(options, toolchain.runtime)?;
        Some(crate::instances::Records {
            digest: ContentHash::of_parts("hirsel.core-environment.v1", [&env[..]]),
            env,
            store: Store::cas(&options.cas)?,
            library: library.clone(),
            remote: crate::remote::for_build(options)
                .map(|remote| remote as Arc<dyn crate::remote_access::InstanceRemote>),
            load: crate::remote::load_instance,
        })
    } else {
        None
    };
    Ok(NativeInputs {
        toolchain,
        recipe,
        records,
        library,
    })
}

pub(crate) use link_objects::Linked;

struct Emitted {
    objects: Vec<ObjectProduct>,
    closed_image: bool,
    launch_digest_unused: bool,
    release_sites: Vec<hirsel_core_ir::source::ReleaseSite>,
    release_debug_sites: Vec<hirsel_core_ir::source::ReleaseSite>,
    remarks: Vec<hirsel_core_ir::source::CodegenRemark>,
}

pub trait NativeProduct {
    /// The objects of `entry`'s reached closure: each checked body as an
    /// independent development object, or, for an optimised LLVM build, the
    /// release image parts of the closure over the release std, and the std's
    /// objects.
    fn emit_reachable(
        &self,
        entry: &DefPath,
        options: &NativeOptions,
    ) -> Result<Vec<ObjectProduct>, NativeStop>;

    /// Build through the real process runtime. Unsupported checker/entry products
    /// stop explicitly; no alternate scalar-main or interpreter path exists.
    fn build(&self, entry: &DefPath, options: &NativeOptions) -> Result<BuildProduct, NativeStop>;

    /// The entry's declaration part, bound by check.
    fn entry_decl(&self, entry: &DefPath) -> Result<&EntryDecl, NativeStop>;

    /// PROG-3: the text program for the checked entry's error value, placed on
    /// `module`'s rows with `dest` its `Result`; `None` when `E` is `Exit`.
    fn entry_error_text(
        &self,
        entry: &DefPath,
        module: &Module,
        dest: usize,
    ) -> Result<Option<hirsel_core_layout::show::Show>, String>;
}

impl NativeProduct for CheckProduct {
    fn emit_reachable(
        &self,
        entry: &DefPath,
        options: &NativeOptions,
    ) -> Result<Vec<ObjectProduct>, NativeStop> {
        if !options.llvm_release() {
            let reached = self.reachable_objects(entry, options)?;
            let inputs = &reached.native;
            self.preflight_foreign_link(&reached, entry, options, inputs)?;
            let (objects, _) = self.emit_reached(entry, &reached, options)?;
            return Ok(objects);
        }
        let reached = self.reachable_recipe(entry, options)?;
        let inputs = native_inputs(self, options)?;
        self.preflight_foreign_link(&reached, entry, options, &inputs)?;
        reached.require_native(self, entry, options)?;
        let root = Identity::plain(entry.clone());
        let code = crate::code_store::CodeStore::cache(&options.cas)?;
        let released = self.release_units(
            &root,
            &reached,
            &code,
            None,
            None,
            recipe_build::UnitPreparation::Eager,
            options.coverage.as_ref(),
        )?;
        let (mut units, files) = (released.units, released.files);
        drop(reached);
        let generator = (inputs.toolchain.runtime, None, &[][..], true);
        let library = self.image.as_ref().map(|image| image.store_root());
        let std = std_release::std_side(&units, &root, library.as_deref(), options, &files)?;
        units.retain(|identity, _| identity == &root || !std.roots.contains(identity));
        let none = BTreeMap::new();
        recipe_build::bind_annexes(&mut units, &none, &std.points, &files, true, None)?;
        let store = Store::cas(&options.cas)?;
        Ok(release::release_objects(units, &root, std, options, generator, &store, false)?.objects)
    }

    fn build(&self, entry: &DefPath, options: &NativeOptions) -> Result<BuildProduct, NativeStop> {
        if options.llvm_release() || options.output_kind == OutputKind::StaticLibrary {
            let reached = self.reachable_recipe(entry, options)?;
            let options = options.with_bound_exec()?;
            let code = crate::code_store::CodeStore::cache(&options.cas)?;
            let publication = self.publish_release(
                entry,
                &reached,
                &options,
                &code,
                hirsel_core_ids::launch::DEFAULT_N_PLACE,
            )?;
            let counters = reached.counters;
            drop(reached);
            let library = self.image.as_ref().map(|image| image.store_root());
            publication.assemble_with(&options, counters, library.as_deref())
        } else {
            let mut reached = self.reachable_objects(entry, options)?;
            self.build_objects(entry, &mut reached, options)
        }
    }

    fn entry_decl(&self, entry: &DefPath) -> Result<&EntryDecl, NativeStop> {
        let binding = self
            .native_entry
            .as_ref()
            .filter(|(path, _)| path == entry)
            .map(|(_, decl)| decl)
            .or_else(|| self.test_entries.get(entry))
            .ok_or_else(|| {
                NativeStop::Entry("no checked entry selected for this definition".into())
            })?;
        binding.as_ref().map_err(|e| NativeStop::Entry(e.clone()))
    }

    fn entry_error_text(
        &self,
        entry: &DefPath,
        module: &Module,
        dest: usize,
    ) -> Result<Option<hirsel_core_layout::show::Show>, String> {
        let decl = self.entry_decl(entry).map_err(|e| e.to_string())?;
        let recipes =
            hirsel_core_layout::compute(&module.types).map_err(|_| "invalid entry layout")?;
        decl.error
            .as_ref()
            .map(|e| crate::entry_show::place(e, &module.types, &recipes, dest))
            .transpose()
            .map_err(String::from)
    }
}

#[cfg(any(test, feature = "native-test-fixtures"))]
pub struct ImageUnitRead {
    pub key: ContentHash,
    pub store: crate::Store,
    pub unit: crate::store::Bare,
    pub prelinked: bool,
}

#[cfg(any(test, feature = "native-test-fixtures"))]
thread_local! {
    /// The image unit the last link on this thread read.
    pub static UNIT: std::cell::RefCell<Option<ImageUnitRead>> =
        const { std::cell::RefCell::new(None) };
    /// Set: a link reads the image objects one by one, not as their unit.
    pub static SEPARATE_IMAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Runs between the objects' check and the linker's spawn, with the objects.
    pub static AFTER_CHECK: std::cell::RefCell<Option<Box<dyn FnMut(&[&ObjectProduct])>>> =
        const { std::cell::RefCell::new(None) };
}

mod link_objects;
mod steps;
use link_objects::link_objects;
pub(crate) use steps::NativeSteps;

#[cfg(any(test, feature = "native-test-fixtures"))]
pub(crate) mod test_support;

pub mod recipe_grants {
    use super::selection;
    use super::{EntryParameter, NativeOptions, NativeStop};
    use hirsel_core_ids::{ContentHash, encoding, launch::GrantKind};
    use hirsel_core_ir::release_recipe::{GrantBinding, Recipe};
    use hirsel_pkg::grant::GRANT_NAMES;
    use serde::{Serialize, de::DeserializeOwned};
    use std::collections::BTreeSet;

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct EntryBinding {
        pub kind: GrantKind,
        pub slot: u32,
        pub param: String,
        pub values: Vec<String>,
        pub policy: Option<ContentHash>,
        pub hub: Option<hirsel_core_ir::normal::HubSchemas>,
    }

    fn eval<T: DeserializeOwned>(request: &impl Serialize) -> T {
        type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String>;
        thread_local! {
            static RUN: Box<Program> = Box::new(
                hirsel_core_eval::validate::prepare_program(
                    "hirsel.recipe-grants.v1",
                    include_bytes!(concat!("../recipe-grants.", "ir")),
                    include_bytes!(concat!("../recipe-grants.", "digest")),
                )
                .expect("sealed recipe-grants program"),
            );
        }
        let input = encoding::encode_fixed(request).expect("recipe-grants request encodes");
        let output = RUN
            .with(|run| run(input))
            .expect("sealed recipe-grants worker succeeds");
        encoding::read_fixed(&output).expect("sealed recipe-grants reply decodes")
    }

    fn param_rows(parameters: &[EntryParameter]) -> Vec<(&str, &str, bool)> {
        parameters
            .iter()
            .map(|p| (p.name.as_str(), p.ty.as_str(), p.hub.is_some()))
            .collect()
    }

    pub(super) fn grant_name(kind: GrantKind) -> &'static str {
        GRANT_NAMES[kind as usize]
    }

    pub(super) fn directory_grant(slot: &str) -> String {
        eval(&(0u8, slot))
    }

    pub(super) fn entry_bindings(
        recipe: &Recipe,
        parameters: &[EntryParameter],
    ) -> Result<Vec<EntryBinding>, String> {
        let grants: Vec<(u32, u8, &[String], bool, bool)> = recipe
            .launch
            .grants
            .iter()
            .map(|g| {
                (
                    g.ordinal,
                    g.kind as u8,
                    g.values.as_slice(),
                    g.policy.is_some(),
                    g.archive.is_some(),
                )
            })
            .collect();
        let selected: Result<Vec<u64>, String> = eval(&(1u8, grants, param_rows(parameters)));
        Ok(selected?
            .into_iter()
            .map(|slot| {
                let i = slot as usize;
                let g = &recipe.launch.grants[i];
                let p = &parameters[i];
                EntryBinding {
                    kind: g.kind,
                    slot: g.ordinal,
                    param: p.name.clone(),
                    values: g.values.clone(),
                    policy: g.policy,
                    hub: p.hub.clone(),
                }
            })
            .collect())
    }

    pub fn grant_units(recipe: &Recipe) -> BTreeSet<String> {
        let rows: Vec<(u32, u8, &[String], Option<String>, Option<String>)> = recipe
            .launch
            .grants
            .iter()
            .map(|g| {
                let policy = g.policy.map(selection);
                let sts_host = (g.kind == GrantKind::Cred)
                    .then(|| match g.values.as_slice() {
                        [source, _] => match hirsel_core_net::CredSource::parse(source) {
                            Ok(hirsel_core_net::CredSource::Sts(sts))
                                if sts.host.parse::<std::net::IpAddr>().is_err() =>
                            {
                                Some(sts.host)
                            }
                            _ => None,
                        },
                        _ => None,
                    })
                    .flatten();
                (
                    g.ordinal,
                    g.kind as u8,
                    g.values.as_slice(),
                    policy,
                    sts_host,
                )
            })
            .collect();
        let units: Vec<String> = eval(&(2u8, rows));
        units.into_iter().collect()
    }

    pub fn keep_entry_grants(parameters: &[EntryParameter], options: &mut NativeOptions) {
        let (
            mask,
            keep_dir,
            keep_loader,
            keep_net,
            keep_env,
            keep_cores,
            keep_hub,
            keep_places,
            keep_child_call,
            keep_secret,
            keep_cred,
        ): (
            u64,
            bool,
            bool,
            bool,
            bool,
            bool,
            Vec<String>,
            Vec<String>,
            Vec<String>,
            Vec<String>,
            Vec<String>,
        ) = eval(&(3u8, param_rows(parameters), options.grant_mask));
        options.grant_mask = mask;
        if !keep_dir {
            options.directories.clear();
        }
        if !keep_loader {
            options.loader_pools.clear();
        }
        if !keep_net {
            options.net_rules.clear();
            options.unix_roots.clear();
        }
        if !keep_env {
            options.env_patterns = None;
        }
        if !keep_cores {
            options.cores = None;
        }
        options
            .hub_entries
            .retain(|name, _| keep_hub.contains(name));
        options
            .delegated_places
            .retain(|name, _| keep_places.contains(name));
        options
            .child_calls
            .retain(|slot, _| keep_child_call.contains(slot));
        options
            .secret_grants
            .retain(|g| keep_secret.iter().any(|name| name == g.parameter()));
        options
            .cred_grants
            .retain(|g| keep_cred.iter().any(|name| name == g.parameter()));
    }

    pub(crate) fn refuse_unmatched_grants(
        entry: &str,
        parameters: &[EntryParameter],
        options: &NativeOptions,
    ) -> Result<(), NativeStop> {
        let exec_grants: Vec<String> = options.exec_grants.iter().map(|g| g.grant()).collect();
        let foreign_grants: Vec<&str> = options.foreign_grants.iter().map(String::as_str).collect();
        let hub_entries: Vec<&str> = options.hub_entries.keys().map(String::as_str).collect();
        let delegated_places: Vec<&str> = options
            .delegated_places
            .keys()
            .map(String::as_str)
            .collect();
        let child_calls: Vec<(&str, &str, &str)> = options
            .child_calls
            .iter()
            .map(|(slot, (class, entry_name))| (slot.as_str(), class.as_str(), entry_name.as_str()))
            .collect();
        let secret_params: Vec<&str> = options
            .secret_grants
            .iter()
            .map(|g| g.parameter())
            .collect();
        let cred_params: Vec<&str> = options.cred_grants.iter().map(|g| g.parameter()).collect();
        let reply: Result<(), String> = eval(&(
            (4u8, entry, param_rows(parameters), options.grant_mask),
            (
                options.loader_pools.as_slice(),
                options.directories.as_slice(),
                exec_grants,
                foreign_grants,
            ),
            (
                !options.net_rules.is_empty() || !options.unix_roots.is_empty(),
                options.env_patterns.is_some(),
                options.sim_providers.clock.is_some(),
                options.sim_providers.random.is_some(),
                options.sim_providers.telemetry.is_some(),
                options.sim_providers.net.is_some(),
                options.sim_providers.fs.is_some(),
            ),
            (
                hub_entries,
                delegated_places,
                child_calls,
                secret_params,
                cred_params,
            ),
        ));
        reply.map_err(NativeStop::Entry)
    }

    pub(crate) fn refuse_ungranted_foreign(
        parameters: &[EntryParameter],
        options: &NativeOptions,
    ) -> Result<(), NativeStop> {
        let param_tys: Vec<&str> = parameters.iter().map(|p| p.ty.as_str()).collect();
        let foreign_grants: Vec<&str> = options.foreign_grants.iter().map(String::as_str).collect();
        let reply: Result<(), String> =
            eval(&(5u8, options.replay.is_some(), param_tys, foreign_grants));
        reply.map_err(NativeStop::Entry)
    }

    pub fn net_rule(rule: &hirsel_core_net::GrantRule) -> String {
        use hirsel_core_net::{AddressFamily, GrantRule, Reach, RuleRow, TlsTrust};
        let tls_fields = |r: &hirsel_core_net::TlsRule| {
            let (first, last) = r.ports();
            let (trust_kind, trust_hash) = match r.trust() {
                TlsTrust::System => (0u8, String::new()),
                TlsTrust::Roots(hash) => (1u8, selection(ContentHash(hash))),
                TlsTrust::Any => (2u8, String::new()),
            };
            (r.pattern_text(), first, last, trust_kind, trust_hash)
        };
        match rule {
            GrantRule::Address(rule) => {
                let direction = rule.direction().word();
                let row = RuleRow::from(*rule);
                let ip = if row.family == AddressFamily::V4 as u8 {
                    std::net::IpAddr::V4(std::net::Ipv4Addr::from(row.lo as u32))
                } else {
                    std::net::IpAddr::V6(std::net::Ipv6Addr::from(
                        (u128::from(row.hi) << 64) | u128::from(row.lo),
                    ))
                };
                eval(&(
                    6u8,
                    0u8,
                    direction,
                    ip.to_string(),
                    row.bits,
                    row.first,
                    row.last,
                    row.reach == Reach::Public as u8,
                    0u8,
                    "",
                    "",
                ))
            }
            GrantRule::Tls(r) => {
                let (pattern, first, last, trust_kind, trust_hash) = tls_fields(r);
                eval(&(
                    6u8, 1u8, "", pattern, 0u8, first, last, false, trust_kind, trust_hash, "",
                ))
            }
            GrantRule::TlsClient(r) => {
                let (pattern, first, last, trust_kind, trust_hash) = tls_fields(r);
                eval(&(
                    6u8, 2u8, "", pattern, 0u8, first, last, false, trust_kind, trust_hash, "",
                ))
            }
            GrantRule::Resolve(r) => eval(&(
                6u8,
                3u8,
                "",
                r.pattern_text(),
                0u8,
                0u16,
                0u16,
                false,
                0u8,
                "",
                "",
            )),
            GrantRule::Unix(r) => {
                let (root, path) = r.endpoint().expect("launch rule has a concrete endpoint");
                eval(&(
                    6u8,
                    4u8,
                    r.direction.word(),
                    root,
                    0u8,
                    0u16,
                    0u16,
                    false,
                    0u8,
                    "",
                    path,
                ))
            }
        }
    }

    pub(crate) fn refuse_ungranted_rows(
        rows: &[(u32, u8, bool)],
        parameters: &[EntryParameter],
    ) -> Result<(), NativeStop> {
        let names: Vec<&str> = parameters.iter().map(|p| p.name.as_str()).collect();
        let reply: Result<(), String> = eval(&(7u8, rows, names));
        reply.map_err(NativeStop::Entry)
    }

    pub(super) fn refuse_ungranted(
        bindings: &[GrantBinding],
        parameters: &[EntryParameter],
    ) -> Result<(), NativeStop> {
        let rows: Vec<(u32, u8, bool)> = bindings
            .iter()
            .map(|b| (b.ordinal, b.kind as u8, b.values.is_empty()))
            .collect();
        refuse_ungranted_rows(&rows, parameters)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::test_fixtures::admission::Fixture;

        #[test]
        fn host_places_keep_their_serve_slots_without_recipe_values() {
            let mut fixture = Fixture::new("serve");
            let fields = [
                (GrantKind::Args, "core@1/core/Args", "args"),
                (GrantKind::Places, "core@1/places/Places", "items"),
                (GrantKind::Env, "core@1/core/Env", "env"),
                (GrantKind::Places, "core@1/places/Places", "sessions"),
                (GrantKind::Seed, "core@1/places/Seed", "tenant_seed"),
            ];
            fixture.recipe.launch.grants = fields
                .iter()
                .enumerate()
                .map(|(slot, &(kind, _, _))| GrantBinding {
                    ordinal: slot as u32,
                    kind,
                    values: Vec::new(),
                    archive: None,
                    policy: None,
                })
                .collect();
            let parameters = fields.map(|(_, ty, name)| EntryParameter {
                hub: None,
                ty: ty.into(),
                name: name.into(),
            });
            let err = refuse_ungranted(&fixture.recipe.launch.grants, &parameters).unwrap_err();
            let NativeStop::Entry(lines) = err else {
                panic!("{err:?}")
            };
            let refused = lines
                .lines()
                .filter(|l| l.starts_with("not granted"))
                .collect::<Vec<_>>();
            assert_eq!(refused, ["not granted: `env`"]);
            let bindings = entry_bindings(&fixture.recipe, &parameters).unwrap();
            let named_slots: Vec<_> = bindings
                .iter()
                .map(|b| (b.kind, b.slot, b.param.as_str(), b.values.as_slice()))
                .collect();
            assert_eq!(
                named_slots,
                [
                    (GrantKind::Places, 1, "items", [].as_slice()),
                    (GrantKind::Places, 3, "sessions", [].as_slice()),
                    (GrantKind::Seed, 4, "tenant_seed", [].as_slice()),
                ]
            );
        }

        #[test]
        fn launch_plan_enforces_required_entry_grants_without_a_recipe() {
            let mut options = NativeOptions::development(
                hirsel_core_ids::CompilerIdentity::new(hirsel_core_ids::ContentHash([1; 32])),
                crate::host::HOST_TARGET.triple().to_owned(),
                std::path::PathBuf::from("/runtime.a"),
                crate::native::Link::Driver(std::path::PathBuf::from("/cc")),
                std::path::PathBuf::from("/out/app"),
                std::path::PathBuf::from("/cas"),
            );
            options.require_entry_grants = true;
            let parameters = [
                EntryParameter {
                    hub: None,
                    ty: "core@1/core/Args".into(),
                    name: "args".into(),
                },
                EntryParameter {
                    hub: None,
                    ty: "core@1/core/Clock".into(),
                    name: "clock".into(),
                },
                EntryParameter {
                    hub: None,
                    ty: "core@1/core/Env".into(),
                    name: "env".into(),
                },
                EntryParameter {
                    hub: None,
                    ty: "core@1/places/Places".into(),
                    name: "items".into(),
                },
            ];
            let err =
                crate::native_entry::launch_plan("local/app@1/main/serve", &parameters, &options)
                    .unwrap_err();
            let NativeStop::Entry(message) = err else {
                panic!("{err:?}");
            };
            assert!(message.contains("not granted: `clock`"), "{message}");
            assert!(message.contains("not granted: `env`"), "{message}");
            assert!(!message.contains("not granted: `args`"), "{message}");
            assert!(!message.contains("not granted: `items`"), "{message}");

            let mut grants = hirsel_pkg::package_dir::grants::Grants::default();
            grants.grant("Clock").unwrap();
            grants.grant("Env=HOME").unwrap();
            options.apply_grants(&grants);
            crate::native_entry::launch_plan("local/app@1/main/serve", &parameters, &options)
                .expect("granted parameters must pass");
        }
    }
}
