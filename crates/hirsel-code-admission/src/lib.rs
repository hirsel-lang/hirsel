pub mod app;
mod archives;
mod assembly_record;
pub use assembly_record::AssemblyRecord;
mod closure;
pub mod code_store;
mod constants;
pub use constants::bind_value;
pub mod contained;
pub mod dev_config;
mod dev_frames;
pub mod engine;
pub mod entry_show;
pub mod exchange;
pub mod exec_launch;
mod foreign_grants;
pub use foreign_grants::{
    foreign_grant_lines, foreign_grant_refusal, foreign_recording_refusal, native_bindings,
    recording_refusal, unapproved_foreign,
};
mod identity_ids;
pub mod installation;
pub(crate) mod fast_map {
    use std::collections::HashMap;
    use std::hash::{BuildHasherDefault, Hasher};

    #[derive(Default)]
    pub(crate) struct FxHasher {
        hash: u64,
    }

    const K: u64 = 0x517cc1b727220a95;

    impl FxHasher {
        #[inline]
        fn mix(&mut self, word: u64) {
            self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(K);
        }
    }

    impl Hasher for FxHasher {
        #[inline]
        fn finish(&self) -> u64 {
            self.hash
        }

        #[inline]
        fn write(&mut self, mut bytes: &[u8]) {
            while bytes.len() >= 8 {
                self.mix(u64::from_ne_bytes(bytes[..8].try_into().unwrap()));
                bytes = &bytes[8..];
            }
            if bytes.len() >= 4 {
                self.mix(u32::from_ne_bytes(bytes[..4].try_into().unwrap()) as u64);
                bytes = &bytes[4..];
            }
            if bytes.len() >= 2 {
                self.mix(u16::from_ne_bytes(bytes[..2].try_into().unwrap()) as u64);
                bytes = &bytes[2..];
            }
            if let Some(&b) = bytes.first() {
                self.mix(b as u64);
            }
        }

        #[inline]
        fn write_u8(&mut self, i: u8) {
            self.mix(i as u64);
        }

        #[inline]
        fn write_u16(&mut self, i: u16) {
            self.mix(i as u64);
        }

        #[inline]
        fn write_u32(&mut self, i: u32) {
            self.mix(i as u64);
        }

        #[inline]
        fn write_u64(&mut self, i: u64) {
            self.mix(i);
        }

        #[inline]
        fn write_usize(&mut self, i: usize) {
            self.mix(i as u64);
        }
    }

    pub(crate) type FxHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
    pub(crate) type Closure = hirsel_pkg::publication_closure::ExactClosure<
        crate::ObjectKey,
        BuildHasherDefault<FxHasher>,
    >;
}
pub mod foreign;
pub mod foreign_header;
pub use archives::verify_archives;
pub mod limits;
pub mod listing;
mod object;
pub mod packed;
pub mod placement;
pub mod prepared;
pub mod publication;
pub mod receive;
pub mod recipe_grants;
mod recipe_root;
mod recipe_store;
pub mod serving_executor;
pub mod stored;
pub use recipe_root::{packed_build_key, parse_root};
pub use recipe_store::{read_listed_recipe, read_stored_recipe};
mod types;
mod verify_core;
#[cfg(test)]
hirsel_guard::install!();
#[cfg(test)]
mod tests;

pub use closure::send_order;
pub use dev_frames::{DevFrames, GENERATION_ROWS, cap_rows};
use fast_map::Closure;
pub use hirsel_core_ids::ContentHash;
pub use hirsel_core_ir::normal::EngineTag;
use hirsel_core_ir::{
    FuncId, Identity,
    address::Group,
    decode::Debit,
    normal::{self, Annex, DecodedBody},
    release_recipe::{Backend, ObjectRef, Recipe},
};
pub use object::ObjectKind;
use prepared::PreparedEvidence;
use std::time::Duration;
pub use types::BodySummary;
pub use types::bind_module_constants;
pub use types::{AdmissionError, Limit, LimitContext, SlotContract};
pub use verify_core::{BodyVerdicts, VerifyCore};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ObjectKey {
    pub kind: ObjectKind,
    pub hash: ContentHash,
}

/// Limits for one admission. The store separately owns the host-wide staging limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdmissionLimits {
    pub recipe_bytes: usize,
    pub closure_objects: usize,
    pub object_bytes: u64,
    pub decoded_bytes: usize,
    pub members: usize,
    pub edges: usize,
    pub nesting: usize,
    pub outstanding: usize,
    /// Required for the socket exchange. Local verification has no deadline.
    pub timeout: Option<Duration>,
}

/// The implementation table belongs to the engine installation, not the sender.
pub trait BackendSemantics {
    fn supports_target(&self, backend: Backend, target: &str) -> bool;
    fn supports_builtin(&self, backend: Backend, identity: &Identity, version: u32) -> bool;
    fn supports_tag(&self, backend: Backend, tag: EngineTag) -> bool;
}

pub struct NativeSemantics;

impl BackendSemantics for NativeSemantics {
    fn supports_target(&self, backend: Backend, target: &str) -> bool {
        match backend {
            Backend::Cranelift | Backend::Llvm => {
                hirsel_core_layout::Target::from_triple(target).is_some()
            }
        }
    }

    fn supports_builtin(&self, backend: Backend, identity: &Identity, version: u32) -> bool {
        match backend {
            Backend::Cranelift | Backend::Llvm => {
                identity.dictionaries.is_empty()
                    && identity.closures.is_empty()
                    && hirsel_core_ir::address::builtin_semantics_number(&identity.definition)
                        == Some(version)
            }
        }
    }

    fn supports_tag(&self, backend: Backend, tag: EngineTag) -> bool {
        match backend {
            Backend::Cranelift | Backend::Llvm => tag.is_defined(),
        }
    }
}

pub struct VerifiedCore {
    pub entry_idx: usize,
    pub groups: Vec<std::sync::Arc<Group>>,
    pub group_hashes: Vec<ContentHash>,
    pub bodies: Vec<BodySummary>,
    pub serve_entry: (DecodedBody, std::sync::Arc<Annex>),
    pub export_groups: Vec<Vec<usize>>,
    pub place_groups: Option<Vec<usize>>,
}

pub fn verify_release<A>(
    root: ContentHash,
    recipe: &Recipe,
    objects: impl ExactSizeIterator<Item = ObjectKey>,
    budget: &Debit<'_>,
    semantics: &impl BackendSemantics,
    verify_core: VerifyCore<'_>,
    prepared: Option<PreparedEvidence<'_>>,
    load: impl Fn(ObjectKind, &ObjectRef, &Debit<'_>) -> Result<Vec<u8>, AdmissionError> + Sync,
    link: impl FnOnce(
        &Debit<'_>,
        &mut dyn FnMut(ObjectKind, &ObjectRef, &Debit<'_>) -> Result<Vec<u8>, AdmissionError>,
    ) -> Result<A, AdmissionError>,
) -> Result<(VerifiedCore, A), AdmissionError> {
    let load = |kind: ObjectKind, object: &ObjectRef, debit: &Debit<'_>| {
        let bytes = load(kind, object, debit)?;
        check_object(kind, object, &bytes)?;
        Ok(bytes)
    };
    let previous = match &verify_core {
        VerifyCore::Dev { frames, .. } => Some(&**frames),
        _ => None,
    };
    let checked = match recheck_worker(&verify_core, recipe, budget) {
        None => {
            let reread = match &verify_core {
                VerifyCore::Dev { reread: true, .. } => dev_frames::Reread::Inline,
                _ => dev_frames::Reread::Never,
            };
            verify_frames(
                root,
                recipe,
                objects,
                budget,
                semantics,
                &verify_core,
                prepared,
                dev_frames::Frames::new(previous, reread),
                &load,
                link,
            )?
        }
        Some((limits, reserved)) => {
            let stop = std::sync::atomic::AtomicBool::new(false);
            let (queue, queued) = std::sync::mpsc::channel();
            let checked = std::thread::scope(|scope| {
                let worker = std::thread::Builder::new()
                    .name("hirsel-recheck".into())
                    .stack_size(hirsel_guard::JOB_STACK)
                    .spawn_scoped(scope, || recheck_queued(root, limits, queued, &stop, &load))
                    .unwrap_or_else(|e| hirsel_guard::spawn_failed(hirsel_guard::JOB_STACK, e));
                let checked = verify_frames(
                    root,
                    recipe,
                    objects,
                    budget,
                    semantics,
                    &verify_core,
                    prepared,
                    dev_frames::Frames::new(previous, dev_frames::Reread::Queued(&queue)),
                    &load,
                    link,
                );
                if checked.is_err() {
                    stop.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                drop(queue);
                let rechecked = worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                let checked = checked?;
                rechecked?;
                Ok::<_, AdmissionError>(checked)
            });
            drop(reserved);
            checked?
        }
    };
    let (core, linked, next, live) = checked;
    if let VerifyCore::Dev { frames: prior, .. } = verify_core {
        *prior = if next.outgrown(live) {
            dev_frames::DevFrames::default()
        } else {
            next
        };
    }
    Ok((core, linked))
}

fn recheck_worker<'b>(
    verify_core: &VerifyCore<'_>,
    recipe: &Recipe,
    budget: &Debit<'b>,
) -> Option<(hirsel_core_ir::decode::DecodeLimits, Debit<'b>)> {
    if !matches!(verify_core, VerifyCore::Dev { reread: true, .. }) || hirsel_guard::jobs() < 2 {
        return None;
    }
    let largest = recipe
        .groups
        .iter()
        .chain(&recipe.values)
        .chain(&recipe.packs)
        .chain(
            recipe
                .bodies
                .iter()
                .flat_map(|pair| [&pair.body, &pair.annex]),
        )
        .map(|object| usize::try_from(object.len).unwrap_or(usize::MAX))
        .max()?;
    let limits = budget
        .local_worker_limits(largest)
        .filter(|limits| limits.bytes == largest)?;
    let reserved = budget.scratch();
    reserved.charge_bytes(largest).ok()?;
    Some((limits, reserved))
}

fn recheck_queued(
    root: ContentHash,
    limits: hirsel_core_ir::decode::DecodeLimits,
    queued: std::sync::mpsc::Receiver<(ObjectKind, ObjectRef)>,
    stop: &std::sync::atomic::AtomicBool,
    load: &impl Fn(ObjectKind, &ObjectRef, &Debit<'_>) -> Result<Vec<u8>, AdmissionError>,
) -> Result<(), AdmissionError> {
    let budget = hirsel_core_ir::decode::DecodeBudget::new(limits);
    for (kind, object) in queued {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        load(kind, &object, &budget.debit())
            .map_err(|e| e.with_limit_context(Some(root), Some(kind), Some(object.hash)))?;
    }
    Ok(())
}

type Checked<A> = (VerifiedCore, A, dev_frames::DevFrames, usize);

#[allow(clippy::too_many_arguments)]
fn verify_frames<A>(
    root: ContentHash,
    recipe: &Recipe,
    objects: impl ExactSizeIterator<Item = ObjectKey>,
    budget: &Debit<'_>,
    semantics: &impl BackendSemantics,
    verify_core: &VerifyCore<'_>,
    prepared: Option<PreparedEvidence<'_>>,
    mut frames: dev_frames::Frames<'_>,
    mut load: &impl Fn(ObjectKind, &ObjectRef, &Debit<'_>) -> Result<Vec<u8>, AdmissionError>,
    link: impl FnOnce(
        &Debit<'_>,
        &mut dyn FnMut(ObjectKind, &ObjectRef, &Debit<'_>) -> Result<Vec<u8>, AdmissionError>,
    ) -> Result<A, AdmissionError>,
) -> Result<Checked<A>, AdmissionError> {
    let inventory_memory = budget.scratch();
    charge_map::<ObjectKey, bool>(&inventory_memory, objects.len().saturating_add(1))
        .map_err(|e| e.with_limit_context(Some(root), Some(ObjectKind::Recipe), Some(root)))?;
    let root_key = ObjectKey {
        kind: ObjectKind::Recipe,
        hash: root,
    };
    let mut closure = Closure::new(objects.chain([root_key]));
    closure.require(root_key);
    let runtime = packed::runtime::Request::new(verify_core, recipe, prepared)?;
    let trusted = match verify_core {
        VerifyCore::Admission | VerifyCore::Runtime(_) | VerifyCore::Dev { .. } => prepared,
        VerifyCore::Strict => None,
    };
    let groups_phase = hirsel_meter::trace::span("admission groups");
    let loose_groups = decode_rows(&recipe.groups, budget, |object, budget| {
        frames
            .group(object, trusted, budget, || {
                let raw_scratch = budget.scratch();
                load(ObjectKind::Group, object, &raw_scratch)
            })
            .map_err(|e| {
                e.with_limit_context(Some(root), Some(ObjectKind::Group), Some(object.hash))
            })
    })
    .map_err(|e| e.with_limit_context(Some(root), Some(ObjectKind::Group), None))?;
    let (groups, group_hashes, group_is_loose, group_addresses) =
        packed::merge_groups(root, recipe, loose_groups, budget)?;
    drop(groups_phase);
    let decode = hirsel_meter::trace::span("admission stream-verify bodies and contracts");
    let mut first_engine_err: Option<AdmissionError> = None;
    let mut first_wf_err: Option<AdmissionError> = None;
    let mut entry_candidate: Option<(usize, DecodedBody, std::sync::Arc<Annex>)> = None;
    let mut bodies = packed::stream_verify_bodies(
        root,
        recipe,
        &mut frames,
        runtime.as_ref(),
        budget,
        semantics,
        verify_core,
        trusted,
        &mut first_engine_err,
        &mut first_wf_err,
        &mut entry_candidate,
        &mut load,
    )?;
    drop(decode);
    let identity_ids = frames.identity_ids(recipe, &bodies);
    let bindings = hirsel_meter::trace::span("admission check bindings");
    archives::check_foreign_archive_bindings(recipe, &budget.scratch(), &mut closure)
        .map_err(|e| e.with_limit_context(Some(root), Some(ObjectKind::ForeignArchive), None))?;
    let entry_ref = entry_candidate
        .as_ref()
        .map(|(idx, decoded, annex)| (*idx, decoded, annex.as_ref()));
    let mut pack_cache: packed::PackCache<'_> = None;
    let export_groups = closure::check_bindings(
        recipe,
        &groups,
        &group_hashes,
        &group_is_loose,
        &group_addresses,
        &bodies,
        &identity_ids,
        semantics,
        budget,
        &mut closure,
        trusted,
        entry_ref,
        first_engine_err,
        &mut |body_idx, scratch| {
            frames.binding_body(&recipe.bodies[body_idx], scratch, || {
                packed::decode_body_for(
                    root,
                    recipe,
                    body_idx,
                    budget,
                    scratch,
                    &mut pack_cache,
                    &mut load,
                )
            })
        },
    )
    .map_err(|e| e.with_limit_context(Some(root), None, None))?;
    let values = decode_rows(&recipe.values, budget, |object, budget| {
        frames
            .value(object, budget, || {
                let raw_scratch = budget.scratch();
                load(ObjectKind::Value, object, &raw_scratch)
            })
            .map_err(|e| {
                e.with_limit_context(Some(root), Some(ObjectKind::Value), Some(object.hash))
            })
    })
    .map_err(|e| e.with_limit_context(Some(root), Some(ObjectKind::Value), None))?;
    constants::bind_constant_slots(
        root,
        recipe,
        &groups,
        &mut bodies,
        values,
        budget,
        &mut closure,
        verify_core,
        &mut first_wf_err,
        &mut entry_candidate,
        &mut frames,
        &mut |body_idx, scratch| {
            packed::decode_body_for(
                root,
                recipe,
                body_idx,
                budget,
                scratch,
                &mut pack_cache,
                &mut load,
            )
        },
    )?;
    drop(pack_cache);
    if let Some(extra) = closure.extra() {
        return Err(AdmissionError::Extra(extra.hash));
    }
    drop((closure, inventory_memory));
    drop(bindings);
    if let Some(err) = first_wf_err {
        return Err(err);
    }
    let link_archives = link(budget, &mut load)?;
    budget
        .check()
        .map_err(|e| AdmissionError::from(e).with_limit_context(Some(root), None, None))?;
    let live = identity_ids
        .iter()
        .map(|ids| 1 + ids.slots.len())
        .sum::<usize>();
    drop(identity_ids);
    let (entry_idx, entry_decoded, entry_annex) =
        entry_candidate.expect("checked Serve entry carries startup parameters");
    Ok((
        VerifiedCore {
            entry_idx,
            groups,
            group_hashes,
            bodies,
            serve_entry: (entry_decoded, entry_annex),
            export_groups: export_groups.exports,
            place_groups: export_groups.place,
        },
        link_archives,
        frames.next.capped(),
        live,
    ))
}

fn require_object(
    closure: &mut Closure,
    kind: ObjectKind,
    hash: ContentHash,
) -> Result<bool, AdmissionError> {
    closure
        .require(ObjectKey { kind, hash })
        .ok_or(AdmissionError::Missing(hash))
}

pub fn decode_rows<T, U>(
    rows: &[T],
    budget: &Debit<'_>,
    mut decode: impl FnMut(&T, &Debit<'_>) -> Result<U, AdmissionError>,
) -> Result<Vec<U>, AdmissionError> {
    charge_rows::<U>(budget, rows.len())?;
    let mut decoded = Vec::with_capacity(rows.len());
    for row in rows {
        budget.check()?;
        decoded.push(decode(row, budget)?);
    }
    Ok(decoded)
}

pub fn check_recipe_hash(bytes: &[u8], root: ContentHash) -> Result<(), AdmissionError> {
    if Recipe::obsolete_root(bytes, root) {
        return Err(AdmissionError::Unsupported("code frame version"));
    }
    check_hash(Recipe::hash(bytes), root)
}

pub fn check_object(
    kind: ObjectKind,
    object: &ObjectRef,
    bytes: &[u8],
) -> Result<(), AdmissionError> {
    if bytes.len() as u64 != object.len {
        return Err(AdmissionError::Hash(object.hash));
    }
    check_hash(kind.hash(bytes), object.hash)
}

pub fn check_hash(actual: ContentHash, expected: ContentHash) -> Result<(), AdmissionError> {
    if actual != expected {
        return Err(AdmissionError::Hash(expected));
    }
    Ok(())
}

fn charge_map<K, V>(budget: &Debit<'_>, count: usize) -> Result<(), AdmissionError> {
    // Bound hash-table growth and its control bytes as well as the entries.
    charge_rows::<(K, V, u8)>(budget, count.saturating_mul(4))
}

pub fn charge_rows<T>(budget: &Debit<'_>, count: usize) -> Result<(), AdmissionError> {
    let size = count.checked_mul(size_of::<T>()).ok_or_else(|| {
        AdmissionError::limit_with(
            Limit::DecodeBytes,
            LimitContext {
                used: Some(u64::MAX),
                limit: Some(budget.limit_bytes() as u64),
                ..LimitContext::default()
            },
        )
    })?;
    budget.charge_bytes(size)?;
    Ok(())
}
