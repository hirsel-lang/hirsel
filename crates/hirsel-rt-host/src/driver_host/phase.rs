//! Host-side phase selection and per-phase input acquisition (DRV-4 1).
//!
//! The host chooses one admitted Host export by private transport before any
//! guest code runs. Only that export's slots are acquired, in slot order. An
//! input whose source is absent stops the start with the PROG-3 not-started
//! status before either call of the pair; already acquired inputs are released.

use super::admit::{Admitted, InputClass};
use hirsel_core_layout::driver_abi::inventory::{Call, Entry, GrantSlot};

/// PROG-3: the entry did not start because a declared input was unavailable.
pub const NOT_STARTED_STATUS: u8 = 103;

/// Why the host refused to select an operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectError {
    /// No export has this key.
    Unknown(String),
    /// The export is Public; the host invokes only Host exports.
    NotHost(String),
    /// The export is Host; a public caller invokes only Public exports.
    NotPublic(String),
    /// The admitted image does not serve this root.
    NotInImage(String),
    /// The release has no process entry; a direct process launch is refused.
    HostOnly,
}

/// One selected operation: the image-local address of its host-callable root
/// and the slots it acquires. The paired primary's root is its launch thunk.
#[derive(Debug)]
pub struct Selection<'a> {
    pub key: &'a str,
    pub address: u64,
    pub slots: Vec<(&'a GrantSlot, &'a InputClass)>,
}

impl Admitted {
    fn export_address(&self, key: &str) -> u64 {
        self.addresses
            .binary_search_by(|(k, _)| k.as_str().cmp(key))
            .map(|i| self.addresses[i].1)
            .expect("admitted export has an address")
    }

    /// Select the Host export `key`. The primary acquires every launch slot,
    /// another export its projection onto the primary's inputs, and an export
    /// without a projection nothing.
    pub fn select(&self, key: &str) -> Result<Selection<'_>, SelectError> {
        let export = self
            .inventory
            .export(key)
            .ok_or_else(|| SelectError::Unknown(key.to_owned()))?;
        if export.call != Call::Host {
            return Err(SelectError::NotHost(key.to_owned()));
        }
        if !self.roots.iter().any(|r| r == key) || self.provider.phase_bit(key).is_none() {
            return Err(SelectError::NotInImage(key.to_owned()));
        }
        let primary = matches!(&self.inventory.entry, Entry::Hosted { key: k, .. } if k == key);
        let slots = match &self.inventory.launch {
            Some(launch) if primary => launch.grants.slots.iter().zip(&self.classes).collect(),
            Some(launch) => launch
                .grants
                .projections
                .iter()
                .find(|p| p.key == key)
                .map(|p| {
                    p.primary_ordinals
                        .iter()
                        .map(|&o| (&launch.grants.slots[o as usize], &self.classes[o as usize]))
                        .collect()
                })
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let address = match self.thunk {
            Some(thunk) if primary => thunk,
            _ => self.export_address(key),
        };
        Ok(Selection {
            key: &export.key,
            address,
            slots,
        })
    }

    /// Select the Public export `key`. Refuses Host private entries symmetrically
    /// to [`Admitted::select`] refusing Public exports; public calls never
    /// acquire host grant slots or run a launch thunk.
    pub fn select_public(&self, key: &str) -> Result<Selection<'_>, SelectError> {
        let export = self
            .inventory
            .export(key)
            .ok_or_else(|| SelectError::Unknown(key.to_owned()))?;
        if export.call != Call::Public {
            return Err(SelectError::NotPublic(key.to_owned()));
        }
        Ok(Selection {
            key: &export.key,
            address: self.export_address(key),
            slots: Vec::new(),
        })
    }

    /// A direct process launch: refused unless the release has a process entry.
    pub fn process_entry(&self) -> Result<(), SelectError> {
        match self.inventory.entry {
            Entry::Process => Ok(()),
            _ => Err(SelectError::HostOnly),
        }
    }
}

/// A start that never reached guest code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotStarted {
    pub status: u8,
    /// The parameter whose source was absent.
    pub parameter: String,
}

/// Acquire the selection's inputs in slot order. `source` returns `None` for an
/// absent source; every value acquired before it is dropped and the start
/// reports [`NOT_STARTED_STATUS`].
pub fn acquire<V>(
    selection: &Selection<'_>,
    mut source: impl FnMut(&GrantSlot, &InputClass) -> Option<V>,
) -> Result<Vec<V>, NotStarted> {
    let mut values = Vec::with_capacity(selection.slots.len());
    for (slot, class) in &selection.slots {
        match source(slot, class) {
            Some(value) => values.push(value),
            None => {
                return Err(NotStarted {
                    status: NOT_STARTED_STATUS,
                    parameter: slot.name.clone(),
                });
            }
        }
    }
    Ok(values)
}
