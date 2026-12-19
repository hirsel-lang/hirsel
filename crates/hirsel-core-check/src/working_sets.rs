//! The compiler's memos in the process's working sets
//! ([`hirsel_working_sets`]): what a check, reach or build derives exactly and
//! a resident server may share between requests.

pub use hirsel_working_sets::*;

use hirsel_core_ids::ContentHash;
use hirsel_core_resolve::{ModuleId, Resolution, SourceId};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// A dev worker's request, whose derivations stay for the next one. Its
/// drop releases what the set no longer uses and returns free pages: the
/// worker drops it after it answers, so its client never waits on either.
#[must_use]
pub struct DevRequest(Option<DevMode>);

impl DevRequest {
    pub fn begin() -> Self {
        Self(Some(DevMode::begin()))
    }
}

impl Drop for DevRequest {
    fn drop(&mut self) {
        drop(self.0.take());
        settle_packs();
        release_unused_pages();
    }
}

/// Between requests, when no request is reading store packs: return every
/// mapped pack's resident pages, unmap unlinked packs, and drop clean pack
/// page cache.
pub fn settle_packs() {
    hirsel_code_admission::code_store::settle_packs();
    hirsel_store::packs::settle::settle_packs();
}

pub fn release_frontend() {
    if serving() {
        PARSED.release_current();
        RESOLVED.release_current();
    }
}

#[path = "working_sets/allocator.rs"]
mod allocator;
#[cfg(feature = "mimalloc")]
pub use allocator::MiMalloc;
pub use allocator::configure_allocator;

pub use hirsel_code_admission::{GENERATION_ROWS, cap_rows};

pub static MATERIALISED: Memo<
    (
        hirsel_core_ir::Identity,
        Option<hirsel_core_ids::ContentHash>,
        hirsel_core_layout::BuildTarget,
    ),
    crate::instances::Materialised,
> = Memo::for_dev().shed(Shed::MATERIALISATION);

// Intern child closures before MATERIALISED takes a reference to the children.
// Once the memo owns them the request's walk can no longer compact them in place.
static TYPE_CLOSURES: Memo<ContentHash, Arc<hirsel_core_ir::Closure>> =
    Memo::for_dev().shed(Shed::MATERIALISATION);

pub(crate) fn share_retained_closures(closures: &mut [Arc<hirsel_core_ir::Closure>]) {
    if !TYPE_CLOSURES.retains() {
        return;
    }
    for closure in closures {
        let held = TYPE_CLOSURES
            .get_or(Some(closure.hash), || {
                Ok::<_, std::convert::Infallible>(Arc::clone(closure))
            })
            .unwrap();
        // Presentation hints are outside the type hash.
        if Arc::ptr_eq(&held, closure) || *held == **closure {
            *closure = held;
        }
    }
}

pub static RECIPE_REACH: WorkingMemo<
    ContentHash,
    Arc<Mutex<Option<crate::reachability::RecipeGraph>>>,
> = WorkingMemo::for_dev().shed(Shed::FRONTEND_AND_RECIPES);

pub static REPLAY_WALKS: WorkingMemo<
    ContentHash,
    Arc<Mutex<Option<crate::reachability::RecipeGraph>>>,
> = WorkingMemo::for_dev_capped(RELEASE_TABLES_CAP).shed(Shed::FRONTEND_AND_RECIPES);

pub(crate) static COMPOSED_IMAGES: Memo<ContentHash, Arc<crate::image::CoreImage>> =
    Memo::for_dev().shed(Shed::HEAVY_BUILD);

pub static PUBLISHED_PACKS: Memo<ContentHash, hirsel_core_ir::release_recipe::ObjectRef> =
    Memo::for_dev().shed(Shed::FRONTEND_AND_RECIPES);

pub const RELEASE_TABLES_CAP: usize = 16;

const SOURCE_TEXTS_CAP: usize = 4096;
/// Only deterministic results: checker, retained code and defining policy agree.
pub(crate) static CONSTANTS: Memo<ContentHash, crate::comptime::Run> =
    Memo::new().shed(Shed::FRONTEND_AND_RECIPES);

#[derive(Clone)]
struct SourceHash {
    bytes: bytes::Bytes,
    hash: ContentHash,
}

static SOURCE_HASHES: Memo<PathBuf, SourceHash> = Memo::for_dev()
    .capped(SOURCE_TEXTS_CAP)
    .shed(Shed::FRONTEND_AND_RECIPES);

pub(crate) fn source_hash(path: &Path, bytes: &bytes::Bytes) -> ContentHash {
    if !retaining() {
        return ContentHash::of_bytes(bytes);
    }
    SOURCE_HASHES
        .fresh_or_replace(
            path,
            |prior| prior.bytes == *bytes,
            || SourceHash {
                bytes: bytes.clone(),
                hash: ContentHash::of_bytes(bytes),
            },
        )
        .hash
}

pub(crate) static SOURCE_LAYOUTS: Memo<ContentHash, ContentHash> = Memo::for_dev()
    .capped(SOURCE_TEXTS_CAP)
    .shed(Shed::FRONTEND_AND_RECIPES);

static PARSED: Memo<ContentHash, Arc<Mutex<crate::parse_cache::LocalParse>>> =
    Memo::new().shed(Shed::FRONTEND_AND_RECIPES);

pub(crate) fn parsed_file(key: &ContentHash) -> Option<Arc<Mutex<crate::parse_cache::LocalParse>>> {
    PARSED.get(key)
}

pub(crate) fn remember_parsed(key: ContentHash, parsed: crate::parse_cache::LocalParse) {
    PARSED.insert(key, Arc::new(Mutex::new(parsed)));
}

pub(crate) static RESOLVED: Memo<
    (ContentHash, ContentHash, ContentHash, ModuleId, SourceId),
    Vec<Arc<Resolution>>,
> = Memo::for_dev().shed(Shed::FRONTEND_AND_RECIPES);
