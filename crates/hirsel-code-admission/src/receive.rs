//! Receive an attested release's recipe and objects on the host control socket
//! into a reservation of the host's code store.
use crate::code_store::{CodeStore, Object};
use crate::exchange::{ControlConnection, Exchange};
use crate::limits::budget;
use crate::listing::{Listing, listed_objects};
use crate::prepared::PreparedIndex;
use crate::stored::{object_error, read_unverified, read_verified};
use crate::{
    AdmissionError, AdmissionLimits, Limit, LimitContext, ObjectKey, ObjectKind, check_hash,
    check_recipe_hash,
};
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::decode::Debit;
use hirsel_core_ir::release_recipe::{ObjectRef, Recipe};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;
use tempfile::TempDir;

/// One or more installed prepared libraries resolved for an admission attempt.
/// All prepared packages in an installation share `objects: CodeStore`.
pub struct PreparedObjects {
    pub libraries: Vec<PreparedIndex>,
    pub objects: CodeStore,
}

impl PreparedObjects {
    pub fn contains(&self, kind: ObjectKind, hash: ContentHash) -> bool {
        self.libraries
            .iter()
            .any(|library| library.contains(kind, hash))
    }
}

/// The live reservations for a host-owned code store. The host must use this
/// owner for collection, and keep the contents of published objects immutable.
pub struct AdmissionStore {
    store: CodeStore,
    staging: PathBuf,
    max_staging: u64,
    collection: Mutex<Collection>,
    _owner: File,
}

#[derive(Default)]
struct Collection {
    pins: BTreeMap<ObjectKey, usize>,
    staged: u64,
    staging_error: Option<io::Error>,
}

impl AdmissionStore {
    /// Open the host's private code store and discard staging left by a dead
    /// host. The owner lock excludes a second live host across processes.
    pub fn open(root: &Path, max_staging: u64) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let owner = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(root.join(".admission.lock"))?;
        owner.try_lock()?;

        let staging = root.join("staging");
        match fs::remove_dir_all(&staging) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        DirBuilder::new().mode(0o700).create(&staging)?;
        Ok(Self {
            store: CodeStore::new(root),
            staging,
            max_staging,
            collection: Mutex::default(),
            _owner: owner,
        })
    }

    /// Remove an otherwise unrooted object if no admission leases it. The
    /// caller is responsible for computing the host's durable roots.
    pub fn remove_unreserved(&self, key: ObjectKey) -> io::Result<bool> {
        let collection = self.collection();
        if collection.pins.contains_key(&key) {
            return Ok(false);
        }
        match fs::remove_file(self.store.path(key.kind, key.hash)) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn collection(&self) -> MutexGuard<'_, Collection> {
        self.collection.lock().expect("code collection lock")
    }

    pub fn under_collection<R>(&self, action: impl FnOnce(&dyn Fn(ObjectKey) -> bool) -> R) -> R {
        let collection = self.collection();
        action(&|key| collection.pins.contains_key(&key))
    }

    fn reserve(
        &self,
        root: ContentHash,
        mut objects: Listing,
        prepared: Option<PreparedObjects>,
        max_outstanding: usize,
        budget: &Debit<'_>,
    ) -> Result<Reservation<'_>, AdmissionError> {
        let mut collection = self.collection();
        if let Some(error) = &collection.staging_error {
            return Err(AdmissionError::Io(io::Error::new(
                error.kind(),
                "admission staging cleanup failed",
            )));
        }

        // Pin under the same lock as collection. The presence snapshot and the
        // pins become visible together, before the caller can send Need.
        for (&key, row) in &mut objects {
            budget.check()?;
            match self.store.open(key.kind, key.hash) {
                Ok(_) => row.present = true,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    row.installed = prepared
                        .as_ref()
                        .is_some_and(|library| library.contains(key.kind, key.hash));
                }
                Err(error) => return Err(AdmissionError::Io(error)),
            }
        }
        let pin_bytes = objects
            .len()
            .checked_add(1)
            .and_then(|n| n.checked_mul(size_of::<(ObjectKey, usize)>() * 4))
            .ok_or_else(|| {
                AdmissionError::limit_with(
                    Limit::DecodeBytes,
                    LimitContext {
                        recipe: Some(root),
                        used: Some(u64::MAX),
                        limit: Some(budget.limit_bytes() as u64),
                        ..LimitContext::default()
                    },
                )
            })?;
        budget
            .charge_bytes(pin_bytes)
            .map_err(|e| AdmissionError::from(e).with_limit_context(Some(root), None, None))?;
        // Collection sees the same lease after the recipe and its staged
        // objects are published, until the host has published durable roots.
        let recipe = ObjectKey {
            kind: ObjectKind::Recipe,
            hash: root,
        };
        for &key in std::iter::once(&recipe).chain(objects.keys()) {
            *collection.pins.entry(key).or_default() += 1;
        }
        drop(collection);

        let mut reservation = Reservation {
            owner: self,
            recipe,
            objects,
            prepared,
            staging: None,
            bytes: 0,
        };
        let (count, bytes) = reservation
            .objects
            .values()
            .filter(|row| row.needed())
            .try_fold((0, 0_u64), |(count, bytes), row| {
                let next = bytes.checked_add(row.len).ok_or_else(|| {
                    AdmissionError::limit_with(
                        Limit::StagingBytes,
                        LimitContext {
                            recipe: Some(root),
                            used: Some(u64::MAX),
                            limit: Some(self.max_staging),
                            ..LimitContext::default()
                        },
                    )
                })?;
                Ok::<_, AdmissionError>((count + 1, next))
            })?;
        if count > max_outstanding {
            return Err(AdmissionError::limit_with(
                Limit::Outstanding,
                LimitContext {
                    recipe: Some(root),
                    used: Some(count as u64),
                    limit: Some(max_outstanding as u64),
                    ..LimitContext::default()
                },
            ));
        }
        if count != 0 {
            {
                let mut collection = self.collection();
                if let Some(error) = &collection.staging_error {
                    return Err(AdmissionError::Io(io::Error::new(
                        error.kind(),
                        "admission staging cleanup failed",
                    )));
                }
                let next = collection.staged.checked_add(bytes);
                collection.staged =
                    next.filter(|&total| total <= self.max_staging)
                        .ok_or_else(|| {
                            AdmissionError::limit_with(
                                Limit::StagingBytes,
                                LimitContext {
                                    recipe: Some(root),
                                    used: Some(next.unwrap_or(u64::MAX)),
                                    limit: Some(self.max_staging),
                                    ..LimitContext::default()
                                },
                            )
                        })?;
                reservation.bytes = bytes;
            }
            reservation.staging = Some(
                tempfile::Builder::new()
                    .permissions(Permissions::from_mode(0o700))
                    .tempdir_in(&self.staging)?,
            );
        }
        budget
            .check()
            .map_err(|e| AdmissionError::from(e).with_limit_context(Some(root), None, None))?;
        Ok(reservation)
    }
}

pub struct Reservation<'a> {
    owner: &'a AdmissionStore,
    recipe: ObjectKey,
    pub objects: Listing,
    pub prepared: Option<PreparedObjects>,
    staging: Option<TempDir>,
    bytes: u64,
}

impl Reservation<'_> {
    pub fn root(&self) -> ContentHash {
        self.recipe.hash
    }

    pub fn staged_path(&self, key: ObjectKey) -> Option<PathBuf> {
        self.staging.as_ref().map(|staging| {
            let kind = match key.kind {
                ObjectKind::Group => "group",
                ObjectKind::Body => "body",
                ObjectKind::Annex => "annex",
                ObjectKind::ForeignArchive => "archive",
                ObjectKind::Value => "value",
                ObjectKind::Recipe => unreachable!("recipes are in the request header"),
            };
            staging
                .path()
                .join(format!("{kind}-{}", key.hash.to_string()))
        })
    }

    /// Make each imported object available to durable readers before exposing the root.
    /// The installation and the launcher's store can live on different filesystems.
    /// An installed object already durable in `store` is refreshed in place,
    /// as `put` of its bytes would, without reading it from the installation.
    fn publish_installed(&self, store: &CodeStore) -> io::Result<()> {
        let mut installed: Vec<_> = self
            .objects
            .iter()
            .filter(|(_, row)| row.installed)
            .map(|(&key, row)| (key, row.len))
            .collect();
        installed.sort_unstable_by_key(|(key, _)| key.kind);
        let mut absent = Vec::with_capacity(installed.len());
        for group in installed.chunk_by(|(a, _), (b, _)| a.kind == b.kind) {
            let objects: Vec<_> = group
                .iter()
                .map(|&(key, len)| ObjectRef {
                    hash: key.hash,
                    len,
                })
                .collect();
            let present = store.republish_batch(group[0].0.kind, &objects)?;
            absent.extend(
                group
                    .iter()
                    .zip(present)
                    .filter_map(|(&object, present)| (!present).then_some(object)),
            );
        }
        let installed = absent;
        let Some(largest) = installed.iter().map(|(_, len)| *len).max() else {
            return Ok(());
        };
        // Overlap independent file and directory syncs. Each worker holds at
        // most one verified object. Keep half the remaining guard for the
        // launcher and wait for every publication before exposing the recipe.
        let stack = hirsel_guard::JOB_STACK;
        let width = hirsel_guard::limit()
            .zip(hirsel_guard::data_used())
            .map_or(1, |(limit, used)| {
                limit.saturating_sub(used) / 2 / largest.saturating_add(stack as u64)
            }) as usize;
        let threads = hirsel_guard::jobs().min(width.clamp(1, 16));
        hirsel_guard::in_order_on(
            hirsel_guard::Pool { threads, stack },
            installed.chunks(32).collect(),
            |chunk| -> io::Result<()> {
                for &(key, len) in chunk {
                    let object = ObjectRef {
                        hash: key.hash,
                        len,
                    };
                    let bytes = self
                        .read(key.kind, &object, &crate::limits::local_budget().debit())
                        .map_err(io::Error::other)?;
                    store.put_addressed(key.kind, key.hash, &bytes)?;
                }
                Ok(())
            },
        )?;
        Ok(())
    }

    pub fn open(&self, key: ObjectKey) -> io::Result<Object> {
        if self.objects[&key].received {
            Object::file(File::open(
                self.staged_path(key).expect("received in staging"),
            )?)
        } else if self.objects[&key].installed {
            self.prepared
                .as_ref()
                .expect("reserved install")
                .objects
                .open(key.kind, key.hash)
        } else {
            self.owner.store.open(key.kind, key.hash)
        }
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        let cleanup = self.staging.take().map(TempDir::close).transpose();
        let mut collection = self.owner.collection();
        match cleanup {
            Ok(_) => collection.staged -= self.bytes,
            Err(error) => collection.staging_error = Some(error),
        }
        for key in std::iter::once(&self.recipe).chain(self.objects.keys()) {
            let count = collection.pins.get_mut(key).expect("object pin");
            *count -= 1;
            if *count == 0 {
                collection.pins.remove(key);
            }
        }
    }
}

impl Reservation<'_> {
    /// The host's code store this reservation pins.
    pub fn store(&self) -> &CodeStore {
        &self.owner.store
    }

    /// The private files containing objects received in this attempt.
    pub fn staged_objects(&self) -> impl Iterator<Item = (ObjectKey, PathBuf)> + '_ {
        self.objects
            .iter()
            .filter(|(_, row)| row.received)
            .map(|(&key, _)| (key, self.staged_path(key).expect("received in staging")))
    }

    pub fn read(
        &self,
        kind: ObjectKind,
        object: &ObjectRef,
        budget: &Debit<'_>,
    ) -> Result<Vec<u8>, AdmissionError> {
        read_verified(self.file(kind, object)?, kind, object, budget)
    }

    pub fn read_unverified(
        &self,
        kind: ObjectKind,
        object: &ObjectRef,
        budget: &Debit<'_>,
    ) -> Result<Vec<u8>, AdmissionError> {
        read_unverified(self.file(kind, object)?, kind, object, budget)
    }

    fn file(&self, kind: ObjectKind, object: &ObjectRef) -> Result<Object, AdmissionError> {
        self.open(ObjectKey {
            kind,
            hash: object.hash,
        })
        .map_err(|error| object_error(object.hash, error))
    }
}

impl Reservation<'_> {
    /// The exchange already checked staged objects. Check a reserved object's
    /// bytes with bounded scratch before using the facts recorded for them.
    pub fn check_bytes(
        &self,
        key: ObjectKey,
        len: u64,
        held: &Debit<'_>,
    ) -> Result<(), AdmissionError> {
        let mut file = self.open(key).map_err(|e| object_error(key.hash, e))?;
        if file.len() != len {
            return Err(AdmissionError::Hash(key.hash));
        }
        let mut remaining = len;
        let hash = key
            .kind
            .hash_stream(len, |hasher| {
                let mut buf = [0; 8192];
                while remaining != 0 {
                    held.check()?;
                    let count = remaining.min(buf.len() as u64) as usize;
                    let n = file.read(&mut buf[..count])?;
                    if n == 0 {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    hasher.write_all(&buf[..n])?;
                    remaining -= n as u64;
                }
                Ok(())
            })
            .map_err(|e| match e.kind() {
                io::ErrorKind::UnexpectedEof => AdmissionError::Hash(key.hash),
                _ => AdmissionError::from(e),
            })?;
        if file.read(&mut [0; 1])? != 0 {
            return Err(AdmissionError::Hash(key.hash));
        }
        held.check()?;
        check_hash(hash, key.hash)
    }
}

/// Keeps the staged files and collection pins until the host has published its
/// durable roots. Dropping the lease frees the pins and discards staging.
pub struct ReleaseLease<'a>(Reservation<'a>);

impl<'a> ReleaseLease<'a> {
    pub fn reservation(&self) -> &Reservation<'a> {
        &self.0
    }

    pub fn root(&self) -> ContentHash {
        self.0.root()
    }

    /// The private files containing verified objects received in this attempt.
    pub fn staged_objects(&self) -> impl Iterator<Item = (ObjectKey, PathBuf)> + '_ {
        self.0.staged_objects()
    }

    pub fn publish(&self, store: &CodeStore, recipe: &[u8]) -> io::Result<()> {
        self.0.publish_installed(store)?;
        for (key, path) in self.staged_objects() {
            store.publish_staged(key.kind, key.hash, &path)?;
        }
        store.put(ObjectKind::Recipe, recipe)?;
        Ok(())
    }
}

/// The verified inputs and their collection and staging leases.
pub struct AdmittedRelease<'a, R> {
    pub exec_lines: String,
    release: R,
    lease: ReleaseLease<'a>,
}

impl<'a, R> AdmittedRelease<'a, R> {
    pub fn release(&self) -> &R {
        &self.release
    }

    /// Move the verified inputs into assembly while retaining the host's leases.
    pub fn into_parts(self) -> (R, ReleaseLease<'a>) {
        (self.release, self.lease)
    }

    pub fn staged_objects(&self) -> impl Iterator<Item = (ObjectKey, PathBuf)> + '_ {
        self.lease.staged_objects()
    }
}

/// The host policy a received recipe must meet before any object is requested.
pub struct HostPolicy<'a> {
    pub recording: bool,
    pub approved_foreign: Option<&'a BTreeSet<String>>,
    pub approved_exec: Option<(&'a BTreeSet<String>, crate::exec_launch::PolicyDir<'a>)>,
    pub attested: Option<ContentHash>,
}

impl HostPolicy<'_> {
    /// A local caller's admission, held to no host approvals.
    pub const NONE: HostPolicy<'static> = HostPolicy {
        recording: false,
        approved_foreign: None,
        approved_exec: None,
        attested: None,
    };
}

impl AdmissionStore {
    /// Receive the recipe offered on `connection`, check it against `policy`
    /// and `check_recipe`, reserve its closure against the installation that
    /// `prepared` resolves, take every missing object, then `verify` the
    /// reservation under the same decode budget.
    #[expect(clippy::too_many_arguments, reason = "one admission's whole input")]
    pub fn receive<R>(
        &self,
        connection: &mut ControlConnection,
        limits: &AdmissionLimits,
        deadline: Instant,
        policy: HostPolicy<'_>,
        check_recipe: impl FnOnce(&Recipe) -> Result<(), AdmissionError>,
        prepared: impl FnOnce(&Recipe, &Debit<'_>) -> Result<Option<PreparedObjects>, AdmissionError>,
        verify: impl FnOnce(
            ContentHash,
            Vec<u8>,
            Recipe,
            &Reservation<'_>,
            &Debit<'_>,
        ) -> Result<R, AdmissionError>,
    ) -> Result<AdmittedRelease<'_, R>, AdmissionError> {
        let offer = hirsel_meter::trace::span("admission offer and reservation");
        let mut exchange = Exchange::new(connection, deadline);
        let (root, recipe_bytes) = exchange.recipe(limits.recipe_bytes)?;
        check_recipe_hash(&recipe_bytes, root)?;
        if policy.attested.is_some_and(|attested| attested != root) {
            return Err(AdmissionError::Malformed(
                "the recipe is not the attested root",
            ));
        }

        let budget = budget(limits, Some(deadline));
        let held = budget.debit();
        let recipe = Recipe::decode(&recipe_bytes, &held).map_err(|e| {
            AdmissionError::from(e).with_limit_context(
                Some(root),
                Some(ObjectKind::Recipe),
                Some(root),
            )
        })?;
        if policy.recording
            && let Some(reason) = crate::foreign_recording_refusal(&recipe)
        {
            return Err(AdmissionError::RecordingForeign(reason));
        }
        if let Some(approved) = policy.approved_foreign
            && let Some(reason) = crate::foreign_grant_refusal(&recipe, approved)
        {
            return Err(AdmissionError::Refused(reason));
        }
        check_recipe(&recipe)?;
        let exec_lines = if let Some((approved, at)) = policy.approved_exec {
            if let Some(reason) = crate::exec_launch::refuse_missing(&recipe, approved) {
                return Err(AdmissionError::Refused(reason));
            }
            crate::exec_launch::approval_lines(&recipe, at).map_err(AdmissionError::Refused)?
        } else {
            String::new()
        };
        let prepared =
            prepared(&recipe, &held).map_err(|e| e.with_limit_context(Some(root), None, None))?;
        let objects = listed_objects(root, &recipe, limits, &held)?;
        let mut reservation = self.reserve(root, objects, prepared, limits.outstanding, &held)?;
        drop(offer);
        let transfer_span = hirsel_meter::trace::span("admission object transfer");
        transfer(
            root,
            &mut exchange,
            &mut reservation,
            limits.object_bytes,
            &held,
        )?;

        drop(transfer_span);
        let _verification = hirsel_meter::trace::span("admission verification");
        let release = verify(root, recipe_bytes, recipe, &reservation, &held)
            .map_err(|e| e.with_limit_context(Some(root), None, None))?;
        exchange
            .check_deadline()
            .map_err(|e| e.with_limit_context(Some(root), None, None))?;
        Ok(AdmittedRelease {
            exec_lines,
            release,
            lease: ReleaseLease(reservation),
        })
    }
}
fn transfer(
    root: ContentHash,
    exchange: &mut Exchange<'_>,
    reservation: &mut Reservation<'_>,
    max_bytes: u64,
    budget: &Debit<'_>,
) -> Result<(), AdmissionError> {
    let needs = reservation
        .objects
        .iter()
        .filter_map(|(&key, row)| row.needed().then_some(key));
    exchange.need(needs.clone().count(), needs)?;
    while let Some(key) = exchange.next_key()? {
        let len = reservation
            .objects
            .get(&key)
            .filter(|row| row.needed())
            .ok_or(AdmissionError::Unsolicited(key))?
            .len;
        let frame_len = exchange.length()?;
        if frame_len > len {
            return Err(AdmissionError::limit_with(
                Limit::ObjectBytes,
                LimitContext {
                    recipe: Some(root),
                    object_kind: Some(key.kind),
                    hash: Some(key.hash),
                    used: Some(frame_len),
                    limit: Some(len),
                },
            ));
        }
        if frame_len != len {
            return Err(AdmissionError::Malformed(
                "object frame length differs from the recipe",
            ));
        }
        let path = reservation
            .staged_path(key)
            .expect("needed object has staging");
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        exchange
            .object(key, len, max_bytes, &mut file)
            .map_err(|e| e.with_limit_context(Some(root), Some(key.kind), Some(key.hash)))?;
        reservation
            .objects
            .get_mut(&key)
            .expect("listed object")
            .received = true;
    }
    if let Some((key, _)) = reservation.objects.iter().find(|(_, row)| row.needed()) {
        return Err(AdmissionError::Missing(key.hash));
    }
    budget
        .check()
        .map_err(|e| AdmissionError::from(e).with_limit_context(Some(root), None, None))?;
    Ok(())
}
