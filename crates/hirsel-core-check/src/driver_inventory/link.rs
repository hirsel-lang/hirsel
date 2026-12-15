//! What links one checked driver release (DRV-3, DRV-4): the functions its
//! module roots and the release it yields.

use super::{
    CheckedDriverError, CheckedHeader, CheckedLaunch, ClosedType, DriverAbiError, DriverInventory,
    ProviderImport,
};
use crate::{ExportSelection, NativeStop};
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_pkg::package_content::DriverContent;
use std::collections::{BTreeMap, BTreeSet};

/// What a driver link takes beside the checked product: the driver's package
/// content and what its check resolved, as [`CheckedDriver`](super::CheckedDriver) names them.
pub struct DriverLink<'a> {
    pub content: &'a DriverContent,
    pub producer: Option<&'a DefPath>,
    pub launch: Option<&'a DefPath>,
    pub references: &'a BTreeMap<String, DefPath>,
    pub phases: &'a BTreeSet<String>,
    pub headers: &'a BTreeMap<DefPath, CheckedHeader>,
    pub unit: &'a ClosedType,
    pub provider_root: Option<[u8; 32]>,
    pub imports: &'a [ProviderImport],
}

/// One linked driver release: its inventory, its encoded release recipe, and
/// the module that serves it, whose header root is `root`.
pub struct LinkedDriver {
    pub inventory: DriverInventory,
    pub recipe: Vec<u8>,
    /// The code-store `Recipe` hash of `recipe`.
    pub root: ContentHash,
    pub module: Vec<u8>,
}

/// Why a checked driver has no linked release.
#[derive(Debug)]
pub enum DriverLinkError {
    Native(NativeStop),
    Inventory(CheckedDriverError),
    Recipe(DriverAbiError),
    Reach(String),
}

impl CheckedLaunch {
    /// The link of the driver whose content is `content`, from what its
    /// program's check resolved.
    pub fn link<'a>(
        &'a self,
        content: &'a DriverContent,
        imports: &'a [ProviderImport],
    ) -> DriverLink<'a> {
        DriverLink {
            content,
            producer: self.producer.as_ref(),
            launch: self.launch.as_ref(),
            references: &self.references,
            phases: &self.phases,
            headers: &self.headers,
            unit: &self.unit,
            provider_root: self.provider_root,
            imports,
        }
    }
}

impl DriverLink<'_> {
    /// Every function the release names, once each. A check given these
    /// selections binds each as a module root: a Host or Public export under
    /// the PACK-14 host-output admission, and a producer or protocol reference
    /// the driver calls only in its host process
    /// ([`DriverProgram::in_process`](hirsel_core_resolve::DriverProgram::in_process))
    /// as an in-process root.
    pub fn selections(&self) -> Vec<ExportSelection> {
        let callables = self.content.callables.values().map(|c| &c.path);
        let paths: BTreeSet<&DefPath> = callables
            .chain(self.references.values())
            .chain(self.producer)
            .chain(self.launch)
            .collect();
        paths
            .into_iter()
            .map(|path| ExportSelection::plain(path.clone()))
            .collect()
    }
}
