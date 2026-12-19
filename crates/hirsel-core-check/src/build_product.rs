//! What a native build delivers: its executable, record and the work it counted.
use hirsel_core_ids::ContentHash;
use serde::Serialize;
use std::{path::PathBuf, sync::Arc};

#[derive(Debug, Serialize)]
pub struct BuildProduct {
    /// Native implementation copies, never semantic type instances.
    pub private_variants: usize,
    pub executable: PathBuf,
    /// The detached symbols delivered by this native link, if any.
    #[serde(skip)]
    pub debug_file: Option<PathBuf>,
    /// The executable's key: its objects' identities, the entry plan, the
    /// sources digest and the link inputs. Its record is stored under it.
    pub identity: ContentHash,
    /// The entry's PROG-10 code address.
    pub address: ContentHash,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recipe: Option<ContentHash>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assembly: Option<AssemblyRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<crate::module_placement::ModulePlacement>,
    /// The entry's PROG-9 revision.
    pub revision: ContentHash,
    pub compiled: usize,
    pub linked: bool,
    /// True means diagnostic instrumentation; timings are not performance samples.
    pub observation_mode: bool,
    pub debug_lines: bool,
    /// The walk's and the link's work counters.
    pub reach: crate::reach::ReachCounters,
    /// A coverage build's site map: the fragments of its linked objects,
    /// one record per id (`docs/coverage.md`, "The site map").
    #[serde(skip)]
    pub coverage: Option<Arc<hirsel_core_ir::coverage::Fragment>>,
}

impl BuildProduct {
    pub fn coverage(&self) -> Option<&hirsel_core_ir::coverage::Fragment> {
        self.coverage.as_deref()
    }
}

pub use hirsel_code_admission::AssemblyRecord;
