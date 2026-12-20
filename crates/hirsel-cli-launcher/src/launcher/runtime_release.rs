use super::pack_host::packed_place::{Approvals, Approved, P3Proof, Policy, Serving};
use crate::toolchain::packed_place::{Hash32, closure_bundle_with};
use hirsel_client::codec::{decode, encode};
use hirsel_code_admission::code_store::CodeStore;
use hirsel_code_admission::installation::Installed;
use hirsel_code_admission::receive::{
    AdmissionStore, AdmittedRelease, HostPolicy, PreparedObjects,
};
use hirsel_code_admission::recipe_grants::EntryBinding;
use hirsel_code_admission::{
    AdmissionError, AdmissionLimits, BodyVerdicts, NativeSemantics, ObjectKey, prepared,
    verify_archives, verify_release,
};
use hirsel_core_ids::{CompilerIdentity, ContentHash, encoding};
use hirsel_core_ir::release_recipe::{Recipe, Role, Serve};
use std::time::Instant;

pub(crate) struct RuntimeRelease {
    root: ContentHash,
    bytes: Vec<u8>,
    recipe: Recipe,
    pub bindings: Vec<EntryBinding>,
    pub(super) approved: Option<Approved>,
}

impl RuntimeRelease {
    pub(crate) fn is_packed(&self) -> bool {
        self.approved
            .as_ref()
            .is_some_and(|p| p.admitted.dedicated.is_none())
    }
    pub fn root(&self) -> ContentHash {
        self.root
    }
    pub fn recipe_bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn recipe(&self) -> &Recipe {
        &self.recipe
    }
    pub fn serves_place(&self) -> bool {
        matches!(
            self.recipe.serve().map(|e| &e.role),
            Some(Role::Serve(Serve::Place(_)))
        )
    }
    pub fn recheck_host_approvals(
        &self,
        identity: CompilerIdentity,
        recording: bool,
        at: hirsel_code_admission::exec_launch::PolicyDir<'_>,
    ) -> Result<String, AdmissionError> {
        check_archive(identity, &self.recipe, recording, None)?;
        hirsel_code_admission::exec_launch::approval_lines(&self.recipe, at)
            .map_err(AdmissionError::Refused)
    }
}

pub(super) fn late_load(
    recipe: &Recipe,
    stored: Option<(Option<ContentHash>, ContentHash)>,
) -> Result<Option<ContentHash>, String> {
    let target = &recipe.launch.target;
    let system = recipe
        .foreign_modules
        .iter()
        .filter_map(|leaf| leaf.targets().iter().find(|row| &row.target == target))
        .flat_map(|row| row.system.iter().cloned())
        .collect::<std::collections::BTreeSet<_>>();
    let mut leaves = Vec::new();
    for leaf in recipe.foreign_modules.iter().filter(|l| l.wasm().is_none()) {
        let row = leaf.targets().iter().find(|row| &row.target == target);
        leaves.push(row.map(|row| Hash32::from(row.archive.hash)));
    }
    if leaves.is_empty() {
        return Ok(None);
    }
    let stored = stored.map(|(pin, closure)| (pin.map(Hash32::from), Hash32::from(closure)));
    let request = encode(&(
        target.clone(),
        system.into_iter().collect::<Vec<_>>(),
        leaves,
        stored,
    ))
    .map_err(|e| e.to_string())?;
    let reply: Result<Option<Hash32>, super::pack_host::packed_place::Stop> =
        decode(&crate::packed_place("late-load", request)?).map_err(|e| e.to_string())?;
    match reply {
        Ok(pin) => Ok(pin.map(Into::into)),
        Err(super::pack_host::packed_place::Stop::Refused(why)) => Err(why),
        Err(_) => Err("unexpected late-load request for evidence".into()),
    }
}

fn check_archive(
    identity: CompilerIdentity,
    recipe: &Recipe,
    recording: bool,
    retained: Option<ContentHash>,
) -> Result<P3Proof, AdmissionError> {
    let reviewed = identity.reviewed_x86_closure();
    let mut installed = None;
    if late_load(recipe, retained.map(|c| (reviewed, c)))
        .map_err(AdmissionError::Refused)?
        .is_some()
        && retained.is_none()
    {
        let target = &recipe.launch.target;
        let flavour = hirsel_pkg::installed::registration::Flavour {
            record: recording,
            ..hirsel_pkg::installed::registration::Flavour::PLAIN
        };
        let kit =
            crate::toolchain::require_target_installation("archive approval", target, flavour)
                .map_err(AdmissionError::Refused)?;
        let (_, _, inputs) = crate::toolchain::dedicated_toolchain(identity, &kit, target, flavour)
            .map_err(AdmissionError::Refused)?;
        let closure = crate::toolchain::link_closure(&inputs).map_err(AdmissionError::Refused)?;
        late_load(recipe, Some((reviewed, closure))).map_err(AdmissionError::Refused)?;
        installed = Some(closure);
    }
    Ok(P3Proof {
        reviewed,
        installed,
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "one control exchange and host policy"
)]
pub(crate) fn receive<'a>(
    store: &'a AdmissionStore,
    connection: &mut hirsel_code_admission::exchange::ControlConnection,
    limits: &AdmissionLimits,
    deadline: Instant,
    identity: CompilerIdentity,
    policy: HostPolicy<'_>,
    retained: Option<ContentHash>,
    passes: &BodyVerdicts,
) -> Result<AdmittedRelease<'a, RuntimeRelease>, AdmissionError> {
    let installed = Installed::discover(&hirsel_host_tools::compiler_executable()?)?;
    let foreign = policy.approved_foreign;
    let exec = policy.approved_exec.as_ref().map(|(names, _)| *names);
    let recording = policy.recording;
    let proof = std::cell::OnceCell::new();
    passes.admit(|verify| {
        store.receive(
            connection,
            limits,
            deadline,
            policy,
            |recipe| {
                let _ = proof.set(check_archive(identity, recipe, recording, retained)?);
                Ok(())
            },
            |recipe, held| {
                if recipe.prepared.is_empty() {
                    return Ok(None);
                }
                let kit = installed
                    .as_ref()
                    .ok_or(AdmissionError::Binding("prepared library digest"))?;
                let libraries =
                    prepared::resolve_in(&kit.root, kit.registration(), identity, recipe, held)?;
                prepared::check_used(recipe, &libraries, held)?;
                Ok(Some(PreparedObjects {
                    libraries,
                    objects: CodeStore::new(
                        hirsel_pkg::installed::prepared_directory(&kit.root).join("objects"),
                    ),
                }))
            },
            |root, bytes, recipe, reservation, held| {
                let (core, _) = verify_release(
                    root,
                    &recipe,
                    reservation.objects.keys().copied(),
                    held,
                    &NativeSemantics,
                    verify,
                    reservation
                        .prepared
                        .as_ref()
                        .map(|p| prepared::PreparedEvidence(&p.libraries)),
                    |kind, obj, d| reservation.read_unverified(kind, obj, d),
                    |d, load| verify_archives(root, &recipe, d, compile_contained, load),
                )?;
                let params = core
                    .serve_entry
                    .1
                    .1
                    .as_deref()
                    .ok_or(AdmissionError::Binding("Serve lacks startup parameters"))?;
                let grants = recipe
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
                    .collect::<Vec<_>>();
                let rows = params
                    .iter()
                    .map(|p| (p.name.as_str(), p.ty.as_str(), p.hub.is_some()))
                    .collect::<Vec<_>>();
                let reply = crate::plan(
                    "recipe-grants",
                    encoding::encode_fixed(&(1u8, grants, rows))?,
                )
                .map_err(AdmissionError::Refused)?;
                let chosen: Result<Vec<u64>, String> = encoding::read_fixed(&reply)?;
                let bindings = chosen
                    .map_err(AdmissionError::Refused)?
                    .into_iter()
                    .map(|i| {
                        let p = params.get(i as usize)?;
                        let g = recipe.launch.grants.get(i as usize)?;
                        Some(EntryBinding {
                            kind: g.kind,
                            slot: g.ordinal,
                            param: p.name.clone(),
                            values: g.values.clone(),
                            policy: g.policy,
                            hub: p.hub.clone(),
                        })
                    })
                    .collect::<Option<_>>()
                    .ok_or(AdmissionError::Binding("entry grant index"))?;
                drop(core);
                // The private writer verifies every closure before testing local
                // eligibility. Foreign releases and Programs cannot be packed.
                // With a host policy, always request full runtime approval.
                if foreign.is_none()
                    && exec.is_none()
                    && (recipe.has_foreign()
                        || !matches!(
                            recipe.serve().map(|e| &e.role),
                            Some(Role::Serve(Serve::Place(_)))
                        ))
                {
                    return Ok(RuntimeRelease {
                        root,
                        bytes,
                        recipe,
                        bindings,
                        approved: None,
                    });
                }
                let frame = closure_bundle_with(
                    &|kind, hash| reservation.open(ObjectKey { kind, hash }),
                    root,
                    &bytes,
                    &recipe,
                    limits,
                )?;
                let p3 = |target: &str, pin: ContentHash| {
                    if target != recipe.launch.target || late_load(&recipe, None)? != Some(pin) {
                        return Err("archive evidence differs from the selected target".into());
                    }
                    let p = proof.get().ok_or("missing archive evidence")?;
                    Ok(P3Proof {
                        installed: p.installed,
                        reviewed: p.reviewed,
                    })
                };
                let mut serving = Serving::new(
                    frame,
                    root,
                    limits,
                    false,
                    installed.as_ref().map(|i| i.root.as_path()),
                );
                let approved = if let (Some(foreign), Some(exec)) = (foreign, exec) {
                    serving.approve(Policy {
                        recording,
                        retained,
                        approvals: Approvals { foreign, exec },
                        p3: &p3,
                    })
                } else {
                    serving.admit().map(|admitted| Approved {
                        admitted,
                        audits: vec![],
                        exec: vec![],
                    })
                }
                .map_err(AdmissionError::Refused)?;
                if exec.is_some()
                    && hirsel_code_admission::exec_launch::arguments(&recipe).ne(approved
                        .exec
                        .iter()
                        .map(|request| format!("--hirsel-exec={request}")))
                {
                    return Err(AdmissionError::Binding(
                        "Exec requests differ from the approved release",
                    ));
                }
                Ok(RuntimeRelease {
                    root,
                    bytes,
                    recipe,
                    bindings,
                    approved: Some(approved),
                })
            },
        )
    })
}

pub(crate) fn compile_contained(
    leaf: &hirsel_core_ir::release_recipe::ForeignLeaf,
    pin: ContentHash,
    bytes: &[u8],
    target: &str,
) -> Result<Vec<u8>, AdmissionError> {
    hirsel_rt_kernel::fiber::with_chained_fault_installer(|| {
        hirsel_code_admission::contained::compile_recipe_module(leaf, pin, bytes, target)
    })
    .map_err(|err| {
        AdmissionError::Refused(format!(
            "FFI-15: fault handler check failed: {}",
            hirsel_rt_kernel::run_stop::Stop::from(err).name()
        ))
    })?
}
