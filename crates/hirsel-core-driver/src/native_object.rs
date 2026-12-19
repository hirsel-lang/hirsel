//! An emitted object, its debug rows and the record naming them. The object
//! and its debug rows are blobs, named by the SHA-256 of their bytes, so
//! equal objects made under different keys are stored once; the record is
//! framed under the object's key and names each blob with its read check, so
//! a blob damaged or swapped for another's fails that check and is a miss.
//! A coverage object's map fragment is a record named from the object's key.
use crate::store::Bare;
use crate::{Store, decode, encode};
use hirsel_core_ids::ContentHash;
use hirsel_core_ids::encoding::read_fixed_prefix;
use hirsel_core_ir::source::{NativeDebug, NativeObject};
use serde::{Deserialize, Serialize};
use std::io;

use crate::reach::Definitions;
pub(crate) const SCHEMA: u32 = 6;
#[derive(Serialize, Deserialize)]
struct Root {
    schema: u32,
    object: Bare,
    debug: Option<Bare>,
    definitions: Definitions,
}

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Adjacency {
    pub defined: Vec<Vec<u8>>,
    pub referenced: Vec<Vec<u8>>,
}

pub(crate) type StdObject = (Bare, NativeObject, Adjacency);

const DEBUG_SCHEMA: u32 = 2;
fn coverage_name(key: ContentHash) -> ContentHash {
    ContentHash::of_parts("hirsel.core-object-coverage.v2", [&key.0[..]])
}
const COVERAGE_SCHEMA: u32 = 1;

fn put_parts(
    store: &Store,
    key: ContentHash,
    native: &NativeObject,
) -> io::Result<(Bare, Option<Bare>)> {
    let object = store.put_blob(&native.bytes)?;
    let debug = match &native.debug {
        Some(debug) => Some(store.put_blob(&encode(&(DEBUG_SCHEMA, debug))?)?),
        None => None,
    };
    // A coverage object's fragment is stored before its record, so a record
    // under a coverage key always has one.
    if let Some(fragment) = &native.coverage {
        put_coverage(store, key, fragment)?;
    }
    Ok((object, debug))
}

fn put_coverage(
    store: &Store,
    key: ContentHash,
    fragment: &hirsel_core_ir::coverage::Fragment,
) -> io::Result<()> {
    store.put_keyed(coverage_name(key), &encode(&(COVERAGE_SCHEMA, fragment))?)?;
    Ok(())
}

fn load_coverage(
    store: &Store,
    key: ContentHash,
) -> io::Result<Option<hirsel_core_ir::coverage::Fragment>> {
    Ok(store
        .get(coverage_name(key))?
        .and_then(|bytes| decode::<(u32, hirsel_core_ir::coverage::Fragment)>(&bytes))
        .and_then(|(schema, fragment)| (schema == COVERAGE_SCHEMA).then_some(fragment)))
}

/// A coverage link's site map: the fragment of each linked object, read
/// from the store that holds it (`objects`: each object's store and record
/// key), in link order, keeping the first record of each id. Records of one
/// id have the same sites; only the code variants' arm positions can differ,
/// so the first in link order is the one kept. An object with no fragment in
/// its store (a plain object, or one held in no store) adds no record, and a
/// raw record of its id is refused when the file is read.
pub(crate) fn join_coverage<'s>(
    objects: impl Iterator<Item = (Option<&'s Store>, ContentHash)>,
) -> io::Result<hirsel_core_ir::coverage::Fragment> {
    let mut map = hirsel_core_ir::coverage::Fragment::default();
    let mut seen = std::collections::BTreeSet::new();
    for (store, key) in objects {
        let Some(store) = store else {
            continue;
        };
        for record in load_coverage(store, key)?
            .into_iter()
            .flat_map(|f| f.records)
        {
            if seen.insert(record.id) {
                map.records.push(record);
            }
        }
    }
    Ok(map)
}

pub(crate) fn publish(store: &Store, key: ContentHash, native: &NativeObject) -> io::Result<Bare> {
    publish_with(store, key, native, vec![])
}
pub(crate) fn publish_with(
    store: &Store,
    key: ContentHash,
    native: &NativeObject,
    definitions: Definitions,
) -> io::Result<Bare> {
    publish_parts(store, key, native, definitions).map(|(object, _)| object)
}
pub(crate) fn publish_parts(
    store: &Store,
    key: ContentHash,
    native: &NativeObject,
    definitions: Definitions,
) -> io::Result<(Bare, Option<Bare>)> {
    let (object, debug) = put_parts(store, key, native)?;
    store.put_keyed(
        key,
        &encode(&Root {
            schema: SCHEMA,
            object,
            debug,
            definitions,
        })?,
    )?;
    Ok((object, debug))
}

pub(crate) fn publish_std(
    store: &Store,
    key: ContentHash,
    native: &NativeObject,
    adjacency: &Adjacency,
) -> io::Result<Bare> {
    let (object, debug) = put_parts(store, key, native)?;
    let root = Root {
        schema: SCHEMA,
        object,
        debug,
        definitions: vec![],
    };
    store.put_keyed_value(key, &(root, adjacency))?;
    Ok(object)
}

/// A lowered std part's object and its adjacency. A part never stored is a
/// miss; a part stored without its adjacency is damaged and refused.
pub(crate) fn load_std(store: &Store, key: ContentHash) -> io::Result<Option<StdObject>> {
    let Some(payload) = store.get(key)? else {
        return Ok(None);
    };
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid std object record");
    let (root, suffix) = read_fixed_prefix::<Root>(&payload).map_err(|_| invalid())?;
    let adjacency: Adjacency = decode(suffix).ok_or_else(invalid)?;
    let Some((bare, object)) = load_native(store, root)? else {
        return Ok(None);
    };
    Ok(Some((bare, object, adjacency)))
}

/// The object stored under `key` when every part checks; the link hands its
/// checked bytes to the linker.
pub fn load(store: &Store, key: ContentHash) -> io::Result<Option<(Bare, NativeObject)>> {
    match store.get(key)? {
        Some(payload) => load_payload(store, &payload),
        None => Ok(None),
    }
}

pub(crate) fn load_payload(
    store: &Store,
    payload: &[u8],
) -> io::Result<Option<(Bare, NativeObject)>> {
    let Some(root) = decode(payload) else {
        return Ok(None);
    };
    load_native(store, root)
}

fn load_native(store: &Store, root: Root) -> io::Result<Option<(Bare, NativeObject)>> {
    let Some((object, debug, _)) = checked_root(store, root)? else {
        return Ok(None);
    };
    let Some(bytes) = store.get_blob(object)? else {
        return Ok(None);
    };
    Ok(Some((
        object,
        NativeObject {
            bytes: bytes.to_vec(),
            debug,
            coverage: None,
        },
    )))
}

fn checked_root(
    store: &Store,
    root: Root,
) -> io::Result<Option<(Bare, Option<NativeDebug>, Definitions)>> {
    if root.schema != SCHEMA {
        return Ok(None);
    }
    let debug = match root.debug {
        Some(rows) => match load_debug(store, rows)? {
            Some(debug) => Some(debug),
            None => return Ok(None),
        },
        None => None,
    };
    Ok(Some((root.object, debug, root.definitions)))
}

pub(crate) type Shared = (
    Bare,
    Option<std::sync::Arc<NativeDebug>>,
    std::sync::Arc<[u8]>,
    Definitions,
);

pub(crate) fn shared_payload(store: &Store, bytes: &[u8]) -> io::Result<Option<Shared>> {
    let Some(root) = decode(bytes) else {
        return Ok(None);
    };
    let Some((bare, debug, definitions)) = checked_root(store, root)? else {
        return Ok(None);
    };
    Ok(store.get_blob(bare)?.map(|bytes| {
        (
            bare,
            debug.map(std::sync::Arc::new),
            std::sync::Arc::from(&*bytes),
            definitions,
        )
    }))
}

/// An eager object hit can be linked in this store only if its imported
/// definitions are available here, including after a resident cross-store hit.
fn available(store: &Store, object: Shared) -> io::Result<Option<Shared>> {
    for &(_, bare) in &object.3 {
        if store.get_blob(bare)?.is_none() {
            return Ok(None);
        }
    }
    Ok(Some(object))
}

fn read_object(store: &Store, key: ContentHash) -> io::Result<Option<Shared>> {
    match store.get_derived(key)? {
        Some(bytes) => shared_payload(store, &bytes),
        None => Ok(None),
    }
}

pub(crate) fn read_shared(store: &Store, key: ContentHash) -> io::Result<Option<Shared>> {
    match read_object(store, key)? {
        Some(object) => available(store, object),
        None => Ok(None),
    }
}

pub(crate) fn stored_payload(
    store: &Store,
    bytes: &[u8],
) -> io::Result<Option<(Bare, Option<Bare>, Definitions)>> {
    let Some(root) = decode::<Root>(bytes).filter(|root| root.schema == SCHEMA) else {
        return Ok(None);
    };
    if let Some(rows) = root.debug
        && load_debug(store, rows)?.is_none()
    {
        return Ok(None);
    }
    if store.get_blob(root.object)?.is_none() {
        return Ok(None);
    }
    for &(_, bare) in &root.definitions {
        if store.get_blob(bare)?.is_none() {
            return Ok(None);
        }
    }
    Ok(Some((root.object, root.debug, root.definitions)))
}

/// Verify a stored object record and its blobs without retaining its object or
/// debug bytes in memory, so streaming builds hold only `Bare` handles until link.
pub(crate) fn read_stored(
    store: &Store,
    key: ContentHash,
) -> io::Result<Option<(Bare, Option<Bare>, Definitions)>> {
    match store.get(key)? {
        Some(bytes) => stored_payload(store, &bytes),
        None => Ok(None),
    }
}

/// [`load`] with its object read and checked: a resident compiler remembers
/// each record it read with its object's bytes, which are a function of the
/// record's key alone, whichever store held them, and reads neither again.
pub(crate) fn load_shared(store: &Store, key: ContentHash) -> io::Result<Option<Shared>> {
    let shared = OBJECT_RECORDS.get_or(Some(key), || match read_object(store, key) {
        Ok(Some(found)) => Ok(found),
        Ok(None) => Err(None),
        Err(error) => Err(Some(error)),
    });
    match shared {
        Ok(shared) => available(store, shared),
        Err(None) => Ok(None),
        Err(Some(error)) => Err(error),
    }
}

pub(crate) use crate::instance_record::INSTANCE_SCHEMA;
pub use crate::instance_record::Instance;

pub(crate) fn publish_instance(
    store: &Store,
    key: ContentHash,
    object: &NativeObject,
    mut record: Instance,
) -> io::Result<(Bare, Option<Bare>)> {
    let (bare, debug) = put_parts(store, key, object)?;
    record.object = bare;
    record.debug = debug;
    store.put_keyed(key, &encode(&record)?)?;
    if crate::link_batch::active() {
        crate::link_batch::insert_instance(key, std::sync::Arc::new(record));
    }
    Ok((bare, debug))
}

/// The record stored under `key`, when it decodes and every closure's hash
/// checks against its rows. Anything else is a miss; the blobs it names are
/// checked when they are read.
pub(crate) fn load_instance(store: &Store, key: ContentHash) -> io::Result<Option<Instance>> {
    Ok(store.get(key)?.as_deref().and_then(instance))
}

pub(crate) fn instance(payload: &[u8]) -> Option<Instance> {
    let mut record = decode::<Instance>(payload)?;
    if record.schema != INSTANCE_SCHEMA {
        return None;
    }
    for closure in &mut record.closures {
        *closure = shared_closure(closure)?;
    }
    Some(record)
}

/// Every closure a decoded instance record holds, by hash, while any holds it:
/// a walk loads every instance's record and most name the same closures.
static CLOSURES: std::sync::LazyLock<std::sync::Mutex<SharedClosures>> =
    std::sync::LazyLock::new(Default::default);

#[derive(Default)]
struct SharedClosures {
    closures: rustc_hash::FxHashMap<ContentHash, std::sync::Weak<hirsel_core_ir::Closure>>,
    pruned: usize,
}

/// Reuse an identical closure. Presentation hints are outside the closure
/// hash, so a valid record can need its own copy even on a hash hit.
fn shared_closure(
    decoded: &std::sync::Arc<hirsel_core_ir::Closure>,
) -> Option<std::sync::Arc<hirsel_core_ir::Closure>> {
    let lock = || {
        CLOSURES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    let held = |shared: &SharedClosures| {
        shared
            .closures
            .get(&decoded.hash)
            .and_then(std::sync::Weak::upgrade)
    };
    let existing = held(&lock());
    if let Some(existing) = existing
        && *existing == **decoded
    {
        return Some(existing);
    }
    let (rows, signatures, pointees) = (
        decoded.rows.clone(),
        decoded.signatures.clone(),
        decoded.pointees.clone(),
    );
    if hirsel_core_ir::Closure::new(rows, signatures, pointees).hash != decoded.hash {
        return None;
    }
    let mut shared = lock();
    if let Some(existing) = held(&shared) {
        drop(shared);
        return Some(if *existing == **decoded {
            existing
        } else {
            decoded.clone()
        });
    }
    if shared.closures.len() >= 2 * shared.pruned.max(1024) {
        shared.closures.retain(|_, weak| weak.strong_count() > 0);
        shared.pruned = shared.closures.len();
    }
    shared
        .closures
        .insert(decoded.hash, std::sync::Arc::downgrade(decoded));
    Some(std::sync::Arc::clone(decoded))
}

pub(crate) fn blobs(payload: &[u8], instance: bool) -> Option<Vec<Bare>> {
    let (object, debug, defs) = match instance {
        true => self::instance(payload).map(|r| (r.object, r.debug, r.definitions))?,
        false => decode::<Root>(payload)
            .filter(|root| root.schema == SCHEMA)
            .map(|root| (root.object, root.debug, root.definitions))?,
    };
    Some(
        [object]
            .into_iter()
            .chain(debug)
            .chain(defs.into_iter().map(|(_, blob)| blob))
            .collect(),
    )
}

/// Stored debug rows by their blob; a damaged or foreign blob is none.
pub fn load_debug(store: &Store, rows: Bare) -> io::Result<Option<NativeDebug>> {
    Ok(store
        .get_blob(rows)?
        .and_then(|bytes| decode::<(u32, NativeDebug)>(&bytes))
        .filter(|(schema, _)| *schema == DEBUG_SCHEMA)
        .map(|(_, debug)| debug))
}

pub(crate) fn load_debug_shared(
    store: &Store,
    rows: Bare,
) -> io::Result<Option<std::sync::Arc<NativeDebug>>> {
    if let Some(debug) = crate::link_batch::get_debug(rows) {
        return Ok(Some(debug));
    }
    let Some(debug) = load_debug(store, rows)? else {
        return Ok(None);
    };
    let debug = std::sync::Arc::new(debug);
    crate::link_batch::insert_debug(rows, std::sync::Arc::clone(&debug));
    Ok(Some(debug))
}

/// Each stored object record's key-determined parts, by its key alone: a
/// key determines its object whichever store holds it.
pub(crate) static OBJECT_RECORDS: crate::working_sets::Memo<
    ContentHash,
    crate::native_object::Shared,
> = crate::working_sets::Memo::for_link_batch()
    .shed(crate::working_sets::Shed::HEAVY_BUILD | crate::working_sets::Shed::LINK_BATCH);
