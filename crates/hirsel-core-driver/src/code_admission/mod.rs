//! Bounded admission of attested release recipes on a host's control socket.

mod bundle;
mod dev_frames;
pub use dev_frames::DevFrames;
pub(crate) use hirsel_code_admission::engine;
pub(crate) mod packed;
mod prepared;
use hirsel_code_admission::{
    BodySummary, VerifyCore, bind_module_constants, prepared::PreparedEvidence,
};
use prepared::HostInstallation;
pub use prepared::{admit_local, admit_local_installed, admit_local_serving};
pub mod incident;
pub use hirsel_code_admission::limits;
mod types;
pub(crate) use hirsel_code_admission::SlotContract;
pub use hirsel_code_admission::{
    AdmissionError, AdmissionLimits, BackendSemantics, EngineTag, Limit, LimitContext, ObjectKey,
};
use hirsel_code_admission::{
    charge_rows, check_hash, check_object, check_recipe_hash, decode_rows,
};
pub(crate) use types::BodySource;
mod verdict;
pub(crate) use verdict::{
    AdmittedAnnex, AdmittedModule, AssemblyUnit, ExportClosure, ProjectionRows,
};
pub use verdict::{RuntimeRelease, Verdicts};

pub use bundle::{
    admit_bundle, export_bundle, frame_limit as publication_bundle_limit, send_candidate,
};
pub use hirsel_code_admission::code_store::ObjectKind;
use hirsel_code_admission::code_store::{CodeStore, Object};
pub use hirsel_code_admission::receive::{AdmittedRelease as Admitted, ReleaseLease};
use hirsel_code_admission::receive::{HostPolicy, PreparedObjects, Reservation};

use hirsel_code_admission::exchange::{ControlConnection, Exchange};
use hirsel_code_admission::listing::{Listing, listed_objects};
pub(crate) use hirsel_code_admission::stored::read_stored_object;
use hirsel_code_admission::stored::{
    object_error, open_object, read_recipe, read_stored_unverified, read_unverified, read_verified,
};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_core_ir::Identity;
use hirsel_core_ir::address::Group;
use hirsel_core_ir::decode::Debit;
use hirsel_core_ir::normal::{Annex, DecodedBody};
use hirsel_core_ir::release_recipe::{Backend, ObjectRef, Recipe};
use limits::{budget, deadline};
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::path::PathBuf;
use std::time::Instant;

pub use hirsel_code_admission::NativeSemantics;

/// A checked recipe and the verified inputs to assembly.
/// Decoded `Module` and `Annex` payloads are streamed and dropped during verification;
/// only compact per-body summaries, the single `Serve` entry, and an on-demand `BodySource`
/// are retained.
pub struct VerifiedRelease {
    root: ContentHash,
    recipe_bytes: Vec<u8>,
    recipe: Recipe,
    groups: Vec<std::sync::Arc<Group>>,
    group_hashes: Vec<ContentHash>,
    bodies: Vec<BodySummary>,
    serve_entry: (DecodedBody, std::sync::Arc<Annex>),
    source: std::sync::Arc<BodySource>,
    export_groups: Vec<Vec<usize>>,
    place_groups: Option<Vec<usize>>,
    pub(crate) link_archives: crate::foreign_archive::LinkArchives,
}

pub type VerifiedParts = (
    ContentHash,
    Recipe,
    Vec<std::sync::Arc<Group>>,
    Vec<Identity>,
    Vec<Vec<usize>>,
);

impl VerifiedRelease {
    pub fn foreign_audits(
        &self,
    ) -> impl Iterator<Item = &crate::foreign_archive::late_load::ArchiveAudit> {
        self.link_archives.closure_audits()
    }
    /// Resolve a Loader parameter of this admitted release in the pack host's
    /// approved pools for this launch. Pool handles have process-local identity.
    pub fn resolve_loader(
        &self,
        ordinal: usize,
        issued_handle: impl FnOnce(&str) -> Option<u64>,
    ) -> io::Result<u64> {
        use hirsel_core_ids::launch::GrantKind;
        let binding = self
            .recipe
            .launch
            .grants
            .get(ordinal)
            .filter(|binding| binding.kind == GrantKind::Loader)
            .ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "Loader not granted"))?;
        let [pool] = binding.values.as_slice() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "missing Loader pool",
            ));
        };
        issued_handle(pool)
            .filter(|handle| *handle != 0)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Loader pool {pool} unavailable"),
                )
            })
    }

    /// Groups in ascending content-hash order (loose + inline merged).
    pub fn groups(&self) -> &[std::sync::Arc<Group>] {
        &self.groups
    }

    /// Content hash of group `index` in unified group order.
    pub fn group_hash(&self, index: usize) -> ContentHash {
        self.group_hashes[index]
    }

    pub(crate) fn source(&self) -> std::sync::Arc<BodySource> {
        std::sync::Arc::clone(&self.source)
    }

    /// Verified body count in recipe order.
    pub fn body_count(&self) -> usize {
        self.bodies.len()
    }

    /// Verified body identity in recipe order.
    pub fn body_identity(&self, index: usize) -> Option<&Identity> {
        self.bodies.get(index).map(|body| body.identity.as_ref())
    }

    pub fn into_parts(self) -> VerifiedParts {
        let bodies = self
            .bodies
            .into_iter()
            .map(|body| std::sync::Arc::unwrap_or_clone(body.identity))
            .collect();
        (
            self.root,
            self.recipe,
            self.groups,
            bodies,
            self.export_groups,
        )
    }
}

/// The verified inputs and their collection and staging leases.
pub type AdmittedRelease<'a, R = VerifiedRelease> = Admitted<'a, R>;

/// The host's code store under admission. Receiving objects is
/// `hirsel_code_admission::receive`; verifying what arrives stays here.
pub struct AdmissionStore(hirsel_code_admission::receive::AdmissionStore);

impl AdmissionStore {
    pub fn open(root: &std::path::Path, max_staging: u64) -> io::Result<Self> {
        hirsel_code_admission::receive::AdmissionStore::open(root, max_staging).map(Self)
    }
}

impl std::ops::Deref for AdmissionStore {
    type Target = hirsel_code_admission::receive::AdmissionStore;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// The bodies a reservation holds, read on demand.
pub(crate) fn body_source(reservation: &Reservation<'_>, packs: &[ObjectRef]) -> BodySource {
    BodySource::reservation(
        reservation.store().clone(),
        reservation.prepared.as_ref().map(|p| p.objects.clone()),
        reservation.staged_objects().collect(),
        packs,
    )
}

impl AdmissionStore {
    #[expect(clippy::too_many_arguments, reason = "one admission's whole input")]
    fn admit_exchange<R>(
        &self,
        connection: &mut ControlConnection,
        host: HostInstallation,
        limits: &AdmissionLimits,
        deadline: Instant,
        policy: HostPolicy<'_>,
        check_recipe: impl FnOnce(&Recipe) -> Result<(), AdmissionError>,
        verify: impl FnOnce(
            ContentHash,
            Vec<u8>,
            Recipe,
            &Reservation<'_>,
            &Debit<'_>,
        ) -> Result<R, AdmissionError>,
    ) -> Result<AdmittedRelease<'_, R>, AdmissionError> {
        self.0.receive(
            connection,
            limits,
            deadline,
            policy,
            check_recipe,
            |recipe, held| host.resolve(recipe, held),
            verify,
        )
    }
}

fn verify_archives(
    root: ContentHash,
    recipe: &Recipe,
    budget: &Debit<'_>,
    load: impl FnMut(ObjectKind, &ObjectRef, &Debit<'_>) -> Result<Vec<u8>, AdmissionError>,
) -> Result<crate::foreign_archive::LinkArchives, AdmissionError> {
    let inputs = hirsel_code_admission::verify_archives(
        root,
        recipe,
        budget,
        |leaf, pin, bytes, target| {
            hirsel_rt_kernel::fiber::with_chained_fault_installer(|| {
                hirsel_code_admission_host::compile_recipe_module(leaf, pin, bytes, target)
            })
            .map_err(|err| {
                AdmissionError::Refused(format!(
                    "FFI-15: fault handler check failed: {}",
                    hirsel_rt_kernel::run_stop::Stop::from(err).name()
                ))
            })?
        },
        load,
    )?;
    Ok(crate::foreign_archive::LinkArchives::from_checked(
        inputs, recipe,
    ))
}

fn verify_release<const ASSEMBLY: bool>(
    root: ContentHash,
    recipe_bytes: Vec<u8>,
    recipe: Recipe,
    listing: &Listing,
    budget: &Debit<'_>,
    semantics: &impl BackendSemantics,
    verify_core: VerifyCore<'_>,
    prepared: Option<&PreparedObjects>,
    source: std::sync::Arc<BodySource>,
    load: impl Fn(ObjectKind, &ObjectRef, &Debit<'_>) -> Result<Vec<u8>, AdmissionError> + Sync,
) -> Result<VerifiedRelease, AdmissionError> {
    let (checked, link_archives) = hirsel_code_admission::verify_release(
        root,
        &recipe,
        listing.keys().copied(),
        budget,
        semantics,
        verify_core,
        prepared.map(|objects| PreparedEvidence(&objects.libraries)),
        load,
        |budget, load| {
            if ASSEMBLY {
                verify_archives(root, &recipe, budget, load)
            } else {
                Ok(crate::foreign_archive::LinkArchives::default())
            }
        },
    )?;
    if let Some(probe) = crate::assembly_memory::Probe::enabled() {
        probe.sample("admission", 0, recipe.bodies[checked.entry_idx].body.len);
    }
    Ok(VerifiedRelease {
        root,
        recipe_bytes,
        recipe,
        groups: checked.groups,
        group_hashes: checked.group_hashes,
        bodies: checked.bodies,
        serve_entry: checked.serve_entry,
        source,
        export_groups: checked.export_groups,
        place_groups: checked.place_groups,
        link_archives,
    })
}
