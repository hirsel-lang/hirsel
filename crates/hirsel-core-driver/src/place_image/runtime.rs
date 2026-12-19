//! Runtime-release helpers for single-decode packed Place module assembly and
//! service inspection without compiling a standalone ELF.
use super::*;
use crate::code_admission::{AdmittedModule, AssemblyUnit, BodySource, ExportClosure};

#[cfg(test)]
#[path = "runtime_laws.rs"]
mod laws;
#[cfg(test)]
#[path = "packed_launch_laws.rs"]
mod packed_launch_laws;

pub(super) enum Output {
    Product(Box<BuildProduct>),
    Proved,
}

impl Output {
    pub(super) fn product(self) -> Result<BuildProduct, NativeStop> {
        match self {
            Self::Product(product) => Ok(*product),
            Self::Proved => unreachable!("requested a packed product"),
        }
    }
}

impl crate::code_admission::RuntimeRelease {
    pub fn serves_place(&self) -> bool {
        let main = self.recipe.serve().expect("verified main");
        matches!(main.role, Role::Serve(wire::Serve::Place(_)))
    }

    /// The bound grants and their names from the admitted Serve declaration.
    pub fn entry_bindings(&self) -> Result<Vec<super::recipe_grants::EntryBinding>, String> {
        let main = self.recipe().serve().ok_or("recipe lacks a Serve export")?;
        bindings_from_serve_annex(
            self.recipe(),
            &self.closure.export.units[&main.identity].annex,
        )
    }

    /// Executor selection from the runtime verifier's checked serving annex.
    pub fn serving_plan(
        &self,
        options: &NativeOptions,
    ) -> Result<(hirsel_core_net::LaunchPlan, ServingExecutor), NativeStop> {
        let main = self.recipe().serve().expect("admitted Serve");
        let annex = &self.closure.export.units[&main.identity].annex;
        let plan = launch_plan(self.recipe(), annex, options)?;
        let executor = serving_executor(
            matches!(main.role, Role::Serve(wire::Serve::Place(_))),
            &plan,
        );
        Ok((plan, executor))
    }

    /// The toolchain half of this release's packed build identity under `options`.
    pub fn packed_toolchain(&self, options: &NativeOptions) -> Result<ContentHash, NativeStop> {
        let main = self.recipe().serve().expect("admitted Serve");
        let annex = &self.closure.export.units[&main.identity].annex;
        let parameters = annex
            .1
            .as_deref()
            .ok_or_else(|| NativeStop::Entry("Serve lacks startup parameters".into()))?;
        super::build_identity::packed_toolchain(self.recipe(), parameters, options)
    }

    /// Assemble a packed Place module directly from this already-admitted runtime
    /// release and its collection lease, without running a second `admit_local`.
    pub fn assemble_place_module(
        &self,
        _published: &CodeStore,
        lease: &crate::code_admission::ReleaseLease<'_>,
        options: &NativeOptions,
    ) -> Result<BuildProduct, NativeStop> {
        self.assemble_leased(lease, options)
    }

    pub(super) fn assemble_leased(
        &self,
        lease: &crate::code_admission::ReleaseLease<'_>,
        options: &NativeOptions,
    ) -> Result<BuildProduct, NativeStop> {
        self.project_leased(lease, options, false)?.product()
    }

    pub(super) fn project_leased(
        &self,
        lease: &crate::code_admission::ReleaseLease<'_>,
        options: &NativeOptions,
        offline_plan: bool,
    ) -> Result<Output, NativeStop> {
        if lease.root() != self.root() {
            return Err(
                AdmissionError::Binding("Place assembly lease differs from its release").into(),
            );
        }
        let main = self.recipe().serve().expect("admitted Serve");
        let Role::Serve(wire::Serve::Place(placement)) = &main.role else {
            return Err(NativeStop::Entry(
                "module requires a Place(binding) Serve".into(),
            ));
        };
        let main_unit = &self.closure.export.units[&main.identity];
        let parameters = main_unit
            .annex
            .1
            .as_deref()
            .ok_or_else(|| NativeStop::Entry("Serve lacks startup parameters".into()))?;
        let (options, decl) =
            super::build_identity::module_options(self.recipe(), parameters, options)?;

        let place = self
            .closure
            .place
            .as_ref()
            .expect("verified Place projection");
        let body_source = Arc::new(lease.body_source(&self.recipe().packs));
        let startup = dev_config::project(self.recipe(), &self.closure.export, &body_source)?;
        let phase = crate::meter::trace::span("Place verified projection");
        let server_adapter_id =
            crate::program_exports::adapter_identity(&placement.factory.identity);
        let mut precomputed_facts = (options.backend != Backend::Llvm).then(BTreeMap::new);
        let toolchain = &self.recipe().toolchain;
        let mut export = if precomputed_facts.is_none() {
            project_place_lazy(&self.closure.export, &place.bodies, &body_source)?
        } else {
            project_place(
                &self.closure.export,
                &place.bodies,
                &body_source,
                |identity, module| {
                    let facts = precomputed_facts
                        .as_mut()
                        .expect("non-LLVM projection computes facts");
                    let module = module.into_module();
                    // Stream non-entry, non-view Core IR. Emission loads cold
                    // modules from the body source as it needs them.
                    let fact = place_members::Facts::compute(&module, toolchain)?;
                    let keep_module = fact.view
                        || identity == &placement.factory.identity
                        || identity == &server_adapter_id
                        || identity == &placement.activation.identity;
                    facts.insert(identity.clone(), Arc::new(fact));
                    Ok(AdmittedModule::owned(if keep_module {
                        module
                    } else {
                        Module::default()
                    }))
                },
            )?
        };
        let roles = class_install::roles(
            &self.closure.export,
            &self.recipe().toolchain,
            &body_source,
            None,
        )?;
        let helpers = class_install::project(
            &main.identity,
            placement,
            &self.recipe().toolchain,
            (&self.closure.export, None),
            &roles,
            &body_source,
            &mut export,
            None,
        )?;
        crate::working_sets::release_unused_pages();
        drop(phase);
        let library = installed_std_library(options.compiler);
        let packed_libraries = if options.backend == Backend::Llvm {
            packed_libraries(&options.target, &self.recipe().prepared)
        } else {
            Vec::new()
        };
        assemble_place_closure(
            self.root(),
            &self.recipe().toolchain,
            &self.recipe().sources,
            placement,
            &place.recipe,
            startup,
            (&main.identity, &helpers),
            export,
            &decl,
            options,
            Default::default(),
            None,
            Some(body_source),
            precomputed_facts,
            (library.as_deref(), &packed_libraries),
            offline_plan,
        )
    }
}

pub(super) fn project_place(
    serving: &ExportClosure<()>,
    bodies: &[ContentHash],
    source: &Arc<BodySource>,
    mut prepare: impl FnMut(&Identity, AdmittedModule) -> Result<AdmittedModule, NativeStop>,
) -> Result<ExportClosure<AdmittedModule>, NativeStop> {
    let mut ordered: Vec<_> = serving
        .units
        .iter()
        .filter(|(_, unit)| bodies.binary_search(&unit.code.body.hash).is_ok())
        .collect();
    debug_assert_eq!(ordered.len(), bodies.len());
    // Keep BodySource's single resident pack hot throughout each chunk.
    // The returned maps retain canonical identity order for assembly.
    ordered.sort_by_key(|(_, unit)| unit.code.pack);
    let mut units = BTreeMap::new();
    let mut addresses = BTreeMap::new();
    for (identity, unit) in ordered {
        addresses.insert(identity.clone(), serving.addresses[identity]);
        for builtin in unit.builtin_identities.iter() {
            addresses.insert(builtin.clone(), serving.addresses[builtin]);
        }
        let module = if unit.code.pack.is_some() {
            AdmittedModule::verified_bytes(source.read_body(&unit.code)?, unit.values.clone())
        } else {
            AdmittedModule::new(source.clone(), unit.code, unit.values.clone())
        };
        let module = prepare(identity, module)?;
        units.insert(
            identity.clone(),
            AssemblyUnit {
                code: unit.code,
                module,
                values: unit.values.clone(),
                annex: unit.annex.for_source(source),
                builtins: unit.builtins.clone(),
                dependencies: Arc::clone(&unit.dependencies),
                builtin_identities: Arc::clone(&unit.builtin_identities),
                has_pack_exports: unit.has_pack_exports,
            },
        );
    }
    source.clear_pack_cache();
    Ok(ExportClosure {
        units,
        addresses: Arc::new(addresses),
    })
}

pub(super) fn project_place_lazy(
    serving: &ExportClosure<()>,
    bodies: &[ContentHash],
    source: &Arc<BodySource>,
) -> Result<ExportClosure<AdmittedModule>, NativeStop> {
    let mut units = BTreeMap::new();
    let mut addresses = BTreeMap::new();
    for (identity, unit) in serving
        .units
        .iter()
        .filter(|(_, unit)| bodies.binary_search(&unit.code.body.hash).is_ok())
    {
        addresses.insert(identity.clone(), serving.addresses[identity]);
        for builtin in unit.builtin_identities.iter() {
            addresses.insert(builtin.clone(), serving.addresses[builtin]);
        }
        units.insert(
            identity.clone(),
            AssemblyUnit {
                code: unit.code,
                module: AdmittedModule::new(source.clone(), unit.code, unit.values.clone()),
                values: unit.values.clone(),
                annex: unit.annex.for_source(source),
                builtins: unit.builtins.clone(),
                dependencies: Arc::clone(&unit.dependencies),
                builtin_identities: Arc::clone(&unit.builtin_identities),
                has_pack_exports: unit.has_pack_exports,
            },
        );
    }
    debug_assert_eq!(units.len(), bodies.len());
    Ok(ExportClosure {
        units,
        addresses: Arc::new(addresses),
    })
}

/// The bound grants and parameter names committed by a pinned recipe and its Serve annex.
pub fn read_serve_bindings(
    code: &CodeStore,
    recipe: &Recipe,
    decoded_bytes: u64,
) -> Result<Vec<super::recipe_grants::EntryBinding>, String> {
    let (_, annex) = read_serve_entry(code, recipe, decoded_bytes, &mut Vec::new())?;
    bindings_from_serve_annex(recipe, &annex)
}

fn bindings_from_serve_annex(
    recipe: &Recipe,
    annex: &Annex,
) -> Result<Vec<super::recipe_grants::EntryBinding>, String> {
    let parameters = annex.1.as_deref().ok_or("Serve lacks startup parameters")?;
    super::recipe_grants::entry_bindings(recipe, parameters)
}

/// Read the launcher `Services` declared by `recipe`'s Serve entry directly from
/// its stored group and annex in `code`, without reading an ELF or re-admitting
/// the whole closure.
pub fn read_serve_services(
    code: &CodeStore,
    recipe: &Recipe,
    decoded_bytes: u64,
    compiler: hirsel_core_ids::CompilerIdentity,
) -> Result<hirsel_launch::Services, String> {
    let (_, annex) = read_serve_entry(code, recipe, decoded_bytes, &mut Vec::new())?;
    let plan = retained_launch_plan(recipe, &annex, compiler)?;
    Ok(crate::native_entry::launch_config::services(&plan))
}

/// Recover launch facts for a module the launcher has already admitted and
/// assembled. Its installer must verify the exact module digest from that
/// assembly, and check its private descriptors against the returned recipe.
pub fn read_packed_launch(
    code: &CodeStore,
    listed: ObjectRef,
    decoded_bytes: u64,
    compiler: hirsel_core_ids::CompilerIdentity,
) -> Result<(hirsel_mod::ServingRecipe, hirsel_core_net::LaunchPlan), String> {
    PackedLaunchProof::read(code, listed, decoded_bytes, compiler)?.launch()
}

/// Verified Serve inputs from a previously admitted recipe, for one install.
/// Only the derived launch facts belong in the install cache.
pub struct PackedLaunchProof {
    code: CodeStore,
    listed: ObjectRef,
    decoded_bytes: u64,
    compiler: hirsel_core_ids::CompilerIdentity,
    recipe: Recipe,
    entry: ServeEntry,
    annex: Annex,
    inline_addresses: Vec<ContentHash>,
    plan: std::sync::OnceLock<Result<hirsel_core_net::LaunchPlan, String>>,
}

struct ServeEntry {
    root: StoredMember,
    source: BodySource,
}

impl PackedLaunchProof {
    pub fn read(
        code: &CodeStore,
        listed: ObjectRef,
        decoded_bytes: u64,
        compiler: hirsel_core_ids::CompilerIdentity,
    ) -> Result<Self, String> {
        let recipe = hirsel_code_admission::read_listed_recipe(code, listed, decoded_bytes)
            .map_err(|error| error.to_string())?;
        // Only this proof ever uses the prefix, in the order of its immutable
        // recipe. Bound scratch even for a recipe admitted under larger limits.
        let mut inline_addresses = Vec::with_capacity(
            recipe
                .inline_groups
                .len()
                .min(crate::code_admission::limits::control_limits().members),
        );
        let (entry, annex) = read_serve_entry(code, &recipe, decoded_bytes, &mut inline_addresses)?;
        Ok(Self {
            code: code.clone(),
            listed,
            decoded_bytes,
            compiler,
            recipe,
            entry,
            annex,
            inline_addresses,
            plan: Default::default(),
        })
    }

    fn plan(&self) -> Result<&hirsel_core_net::LaunchPlan, String> {
        self.plan
            .get_or_init(|| retained_launch_plan(&self.recipe, &self.annex, self.compiler))
            .as_ref()
            .map_err(Clone::clone)
    }

    pub fn launch(
        &self,
    ) -> Result<(hirsel_mod::ServingRecipe, hirsel_core_net::LaunchPlan), String> {
        let main = self.recipe.serve().ok_or("recipe lacks a Serve export")?;
        let Role::Serve(wire::Serve::Place(placement)) = &main.role else {
            return Err("the release is no Place".into());
        };
        let plan = self.plan()?;
        if serving_executor(true, plan) != ServingExecutor::Packed {
            return Err("the release serves in a dedicated process".into());
        }
        let serving = serving_recipe_from_root(
            self.listed.hash,
            &self.recipe,
            placement,
            &self.entry.root.body.module,
            &self.annex,
            &crate::code_admission::limits::listed_budget(self.decoded_bytes).debit(),
        )
        .map_err(|error| error.to_string())?;
        Ok((serving, plan.clone()))
    }

    /// The caller must first verify the installed image's assembly digest and descriptors.
    pub fn into_startup(
        self,
        plan: &hirsel_core_net::LaunchPlan,
        expected: hirsel_mod::DevBinding,
    ) -> Result<dev_config::Startup, String> {
        if self.plan()? != plan {
            return Err("development launch plan changed".into());
        }
        let inline_addresses = std::cell::RefCell::new(self.inline_addresses);
        dev_config::Startup::from_packed(
            &self.recipe,
            &self.entry.root,
            self.decoded_bytes,
            expected,
            |address, id| {
                read_member(
                    &self.code,
                    &self.recipe,
                    &self.entry.source,
                    address,
                    id,
                    self.decoded_bytes,
                    &mut inline_addresses.borrow_mut(),
                )
            },
        )
    }
}

fn read_serve_entry(
    code: &CodeStore,
    recipe: &Recipe,
    decoded_bytes: u64,
    inline_addresses: &mut Vec<ContentHash>,
) -> Result<(ServeEntry, Annex), String> {
    let main = recipe.serve().ok_or("recipe lacks a Serve export")?;
    let source = BodySource::store(code.clone(), None, &recipe.packs);
    let root = read_member(
        code,
        recipe,
        &source,
        main.address,
        &main.identity,
        decoded_bytes,
        inline_addresses,
    )?;
    let annex = root.annex(&source, decoded_bytes)?;
    Ok((ServeEntry { root, source }, annex))
}

pub(super) struct StoredMember {
    pub body: normal::DecodedBody,
    group: ContentHash,
    member: Member,
    code: BodyRef,
}

impl StoredMember {
    pub(super) fn address(&self, function: FuncId) -> Result<ContentHash, String> {
        let slot = self
            .body
            .slots
            .iter()
            .position(|slot| *slot == normal::Slot::External(function))
            .ok_or("missing startup function slot")?;
        match self.member.slots.get(slot) {
            Some(Binding::External(address)) => Ok(*address),
            Some(Binding::Internal(index)) => Ok(Group::member_address(self.group, *index)),
            _ => Err("invalid startup function slot".into()),
        }
    }

    fn annex(&self, source: &BodySource, decoded_bytes: u64) -> Result<Annex, String> {
        let bytes = source.read_annex(&self.code).map_err(|e| e.to_string())?;
        let budget = crate::code_admission::limits::listed_budget(decoded_bytes);
        Annex::decode(&bytes, &self.body.module, &budget.debit()).map_err(|e| e.to_string())
    }
}

fn read_member(
    code: &CodeStore,
    recipe: &Recipe,
    source: &BodySource,
    address: ContentHash,
    identity: &Identity,
    decoded_bytes: u64,
    inline_addresses: &mut Vec<ContentHash>,
) -> Result<StoredMember, String> {
    let (group, member) = find_member(code, recipe, address, inline_addresses)?;
    let pair = recipe
        .bodies
        .binary_search_by_key(&member.body, |row| row.body.hash)
        .map(|i| recipe.bodies[i])
        .map_err(|_| format!("recipe lacks member body {}", member.body))?;
    let bytes = source.read_body(&pair).map_err(|e| e.to_string())?;
    let budget = crate::code_admission::limits::listed_budget(decoded_bytes);
    let body = normal::decode(&bytes, &budget.debit()).map_err(|e| e.to_string())?;
    if body
        .identity(FuncId(0), &budget.debit())
        .map_err(|e| e.to_string())?
        != *identity
    {
        return Err("retained member differs from the admitted identity".into());
    }
    Ok(StoredMember {
        group,
        member,
        body,
        code: pair,
    })
}

fn retained_launch_plan(
    recipe: &Recipe,
    annex: &Annex,
    compiler: hirsel_core_ids::CompilerIdentity,
) -> Result<hirsel_core_net::LaunchPlan, String> {
    #[cfg(test)]
    packed_launch_laws::PLANS.set(packed_launch_laws::PLANS.get() + 1);
    let options = NativeOptions::development(
        compiler,
        recipe.launch.target.clone(),
        PathBuf::new(),
        Link::Driver(PathBuf::new()),
        PathBuf::new(),
        PathBuf::new(),
    );
    launch_plan(recipe, annex, &options).map_err(|error| error.to_string())
}

fn find_member(
    code: &CodeStore,
    recipe: &Recipe,
    address: ContentHash,
    inline_addresses: &mut Vec<ContentHash>,
) -> Result<(ContentHash, Member), String> {
    // Keep first-match order. Only hash the part of the list that previous
    // lookups have not covered. A one-shot reader reserves no scratch.
    let prefix = inline_addresses.len();
    let index = inline_addresses
        .iter()
        .position(|&a| a == address)
        .or_else(|| {
            recipe.inline_groups[prefix..]
                .iter()
                .position(|group| {
                    #[cfg(test)]
                    packed_launch_laws::HASHES.set(packed_launch_laws::HASHES.get() + 1);
                    let current = Group::member_address(group.hash, 0);
                    if inline_addresses.len() < inline_addresses.capacity() {
                        inline_addresses.push(current);
                    }
                    current == address
                })
                .map(|i| prefix + i)
        });
    if let Some(index) = index {
        let inline = &recipe.inline_groups[index];
        return Ok((
            inline.hash,
            Member {
                body: inline.body,
                slots: inline.slots.clone(),
            },
        ));
    }
    let read_group = |group_ref: &ObjectRef| -> Result<Group, String> {
        let bytes = crate::code_admission::read_stored_object(
            code,
            ObjectKind::Group,
            group_ref,
            &crate::code_admission::limits::local_budget().debit(),
        )
        .map_err(|e| e.to_string())?;
        Group::decode(
            &bytes,
            &crate::code_admission::limits::local_budget().debit(),
        )
        .map_err(|e| e.to_string())
    };
    if let Some(group_ref) = recipe
        .groups
        .iter()
        .find(|group| Group::member_address(group.hash, 0) == address)
    {
        let group = read_group(group_ref)?;
        return group
            .members
            .into_iter()
            .next()
            .map(|member| (group_ref.hash, member))
            .ok_or_else(|| "Serve group has no members".into());
    }
    for group_ref in &recipe.groups {
        let group = read_group(group_ref)?;
        for (i, member) in group.members.into_iter().enumerate() {
            if Group::member_address(group_ref.hash, i as u32) == address {
                return Ok((group_ref.hash, member));
            }
        }
    }
    Err(format!("recipe has no group member at {address}"))
}

pub(super) fn launch_plan(
    recipe: &Recipe,
    annex: &Annex,
    options: &NativeOptions,
) -> Result<hirsel_core_net::LaunchPlan, NativeStop> {
    let main = recipe.serve().expect("admitted Serve");
    let entry = match &main.role {
        Role::Serve(wire::Serve::Place(placement)) => &placement.factory.identity,
        _ => &main.identity,
    };
    let parameters = annex
        .1
        .as_deref()
        .ok_or_else(|| NativeStop::Entry("Serve lacks startup parameters".into()))?;
    let (options, _) = launch_options(recipe, parameters, None, options)?;
    crate::native_entry::launch_plan(&entry.definition.to_string(), parameters, &options)
}
