//! Build the presented inventory from the artifact bytes. The origin, operation
//! table and approvals come from the supplier. Admission still requires the
//! independent pins of the build edge.

use super::shell::image::{ShellImageRefusal, read_shell_image};
use super::{Digest, Grant, GrantSet, Kit, KitInput, Role, Side, digest};
use hirsel_core_layout::Target;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

/// Stable tags used by both the canonical inventory and installed kit records.
pub trait InventoryTag: Copy {
    fn inventory_tag(self) -> u8;
}

impl InventoryTag for Role {
    fn inventory_tag(self) -> u8 {
        self.tag()
    }
}

impl InventoryTag for Grant {
    fn inventory_tag(self) -> u8 {
        self.tag()
    }
}

impl InventoryTag for KitInput {
    fn inventory_tag(self) -> u8 {
        self.tag()
    }
}

#[derive(Debug)]
pub enum InventoryError {
    Read(KitInput, io::Error),
    Empty(KitInput),
    Shell(ShellImageRefusal),
}

/// An explicit set of artifact paths for one side of an edge. A cross build
/// supplies separate sets even when some files happen to be identical.
/// No implicit search path or fallback to the other side is permitted.
pub struct KitFiles {
    pub target: Target,
    pub inputs: BTreeMap<KitInput, PathBuf>,
}

impl KitFiles {
    /// Build a fresh presentation from the files the supplier approves for
    /// this side. The caller must still check it against the edge's pins.
    pub fn inventory(
        &self,
        side: Side,
        origin: Digest,
        operation_table: Vec<u8>,
        approved: BTreeMap<Role, GrantSet>,
    ) -> Result<Kit, InventoryError> {
        self.inventory_with(side, origin, operation_table, approved, |_, path| {
            std::fs::read(path)
        })
    }

    pub fn inventory_with(
        &self,
        side: Side,
        origin: Digest,
        operation_table: Vec<u8>,
        approved: BTreeMap<Role, GrantSet>,
        mut read: impl FnMut(KitInput, &Path) -> io::Result<Vec<u8>>,
    ) -> Result<Kit, InventoryError> {
        Kit::from_artifacts(
            origin,
            self.target,
            operation_table,
            approved,
            side,
            |input| {
                let path = self.inputs.get(&input).ok_or(io::ErrorKind::NotFound)?;
                read(input, path)
            },
        )
    }
}

impl Kit {
    /// Read each input consumed by the approved roles on this side exactly
    /// once. Paths and file metadata never enter a pin. The target shell is
    /// bound by its verified descriptor, including the image digest.
    pub(crate) fn from_artifacts(
        origin: Digest,
        target: Target,
        operation_table: Vec<u8>,
        approved: BTreeMap<Role, GrantSet>,
        side: Side,
        mut read: impl FnMut(KitInput) -> io::Result<Vec<u8>>,
    ) -> Result<Self, InventoryError> {
        let required: BTreeSet<_> = approved
            .keys()
            .flat_map(|role| role.consumes(side))
            .collect();
        let mut inputs = BTreeMap::new();
        for input in required {
            let bytes = read(input).map_err(|error| InventoryError::Read(input, error))?;
            if bytes.is_empty() {
                return Err(InventoryError::Empty(input));
            }
            let identity = match input {
                KitInput::TargetShell => read_shell_image(target, &bytes)
                    .map_err(InventoryError::Shell)?
                    .digest(),
                _ => digest(&bytes),
            };
            inputs.insert(input, identity);
        }
        Ok(Self {
            origin,
            operation_table,
            target,
            approved,
            inputs,
        })
    }
}
