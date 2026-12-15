//! Build the presented inventory from the artifact bytes. The origin, operation
//! table and approvals come from the supplier. Admission still requires the
//! independent pins of the build edge.

use super::shell::image::{ShellImageRefusal, read_shell_image};
use super::{Digest, GrantSet, Kit, KitInput, Role, Side, digest};
use hirsel_core_layout::Target;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

#[derive(Debug)]
pub enum InventoryError {
    Read(KitInput, io::Error),
    Empty(KitInput),
    Shell(ShellImageRefusal),
}

impl Kit {
    /// Read each input consumed by the approved roles on this side exactly
    /// once. Paths and file metadata never enter a pin. The target shell is
    /// bound by its verified descriptor, including the image digest.
    pub fn from_artifacts(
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
