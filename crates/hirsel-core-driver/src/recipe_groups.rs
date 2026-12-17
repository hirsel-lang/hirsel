//! The previous resident build's release units and canonical recipe groups.

use crate::instances::{Adapter, CodeSignatures, InstanceMeta, InstanceSet};
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::release_recipe::{BodyRef, InlineGroup};
use hirsel_core_ir::{Identity, address::GroupPlan};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What one entry's last local publication prepared, so the next one
/// prepares only the units an edit touched. Each table holds one build's
/// closure: a build replaces its rows and group classes with its own, and a
/// changed package image starts the rows again.
#[derive(Default)]
pub(crate) struct ReleaseTable {
    pub(super) image: Option<ContentHash>,
    pub(super) files: Vec<(Arc<str>, ContentHash, bool)>,
    instances: Vec<Identity>,
    pub(super) rows: Vec<Option<Box<UnitRow>>>,
    pub(super) roots: BTreeMap<Identity, RootBody>,
    pub(super) classes: Vec<(ContentHash, Option<InlineGroup>)>,
    pub(super) groups: Option<Groups>,
}

impl ReleaseTable {
    /// Rows and the plan's address mask use the same positions. A changed
    /// closure invalidates the plan, but surviving identities can still
    /// supply units after the normal record, value and source checks.
    pub(super) fn align(&mut self, instances: &[Identity]) {
        if self.instances == instances {
            return;
        }
        self.groups = None;
        if !self.rows.is_empty() {
            let mut old = self
                .instances
                .iter()
                .zip(std::mem::take(&mut self.rows))
                .peekable();
            self.rows = instances
                .iter()
                .map(|id| {
                    while old.next_if(|(prior, _)| *prior < id).is_some() {}
                    old.next_if(|(prior, _)| *prior == id)
                        .and_then(|(_, row)| row)
                })
                .collect();
        }
        instances.clone_into(&mut self.instances);
    }
}

/// Entry and factory annexes carry request-specific declarations. Retain
/// only the unbound code and sites of these roots, never their annexes.
pub(super) struct RootBody {
    pub(super) record: ContentHash,
    pub(super) function: hirsel_core_ir::FuncId,
    pub(super) body: ContentHash,
    pub(super) code: crate::instances::BodyCode,
    pub(super) sites: Arc<crate::instances::CompactSites>,
}

impl RootBody {
    pub(super) fn matches(&self, meta: InstanceMeta<'_>) -> bool {
        meta.record == Some(self.record) && meta.body == self.body && meta.function == self.function
    }
}

/// A release unit's inputs and what its preparation made. These are the
/// inputs of its memo key (`memo_key`): the instance's definition record,
/// body, function and value hashes, and the files its anchored items are in.
/// Equal inputs make an equal annex, as sites resolve by file path and offset.
pub(super) struct UnitRow {
    pub(super) record: Option<ContentHash>,
    pub(super) body: ContentHash,
    pub(super) function: hirsel_core_ir::FuncId,
    pub(super) values: crate::instances::Bindings,
    pub(super) value_hashes: Vec<ContentHash>,
    pub(super) files: Box<[u32]>,
    pub(super) memo: ContentHash,
    pub(super) made: Option<Made>,
}

/// Unchanged packs are republished by hash. Keep compact code and unbound
/// sites for units anchored in requested files so even the first edit
/// can relocate them without repeating specialisation.
pub(super) struct Made {
    pub(super) code: BodyRef,
    pub(super) rebind: Option<(
        crate::instances::BodyCode,
        Arc<crate::instances::CompactSites>,
    )>,
}

impl UnitRow {
    pub(super) fn same_instance(&self, instance: InstanceMeta<'_>) -> bool {
        // An unframed definition has no record yet to compare.
        self.record != Some(ContentHash::default())
            && instance.record == self.record
            && instance.body == self.body
            && instance.function == self.function
            && *instance.values == self.values
            && instance.signatures.values == self.value_hashes
    }
}

pub(crate) struct Groups {
    roots: Vec<Identity>,
    pub(super) addressed: Vec<bool>,
    rows: Vec<Row>,
    foreign: BTreeMap<Identity, ContentHash>,
    pub(super) plan: GroupPlan,
}

struct Row {
    record: Option<ContentHash>,
    body: ContentHash,
    slots: Arc<[Identity]>,
    signatures: Arc<CodeSignatures>,
    adapters: Arc<[Adapter]>,
}

pub(super) fn addressed(
    instances: &[Identity],
    addresses: &BTreeMap<Identity, ContentHash>,
) -> Vec<bool> {
    let mut keys = addresses.keys().peekable();
    instances
        .iter()
        .map(|id| {
            while keys.next_if(|key| *key < id).is_some() {}
            keys.peek() == Some(&id)
        })
        .collect()
}

impl Groups {
    pub(super) fn new(
        roots: &[Identity],
        instances: &[Identity],
        materialized: &InstanceSet,
    ) -> Option<Self> {
        let plan = materialized.group_plan(roots, instances)?;
        let rows = instances
            .iter()
            .map(|identity| {
                let meta = materialized.meta(identity);
                Row {
                    record: meta.record,
                    body: meta.body,
                    slots: Arc::clone(meta.slots),
                    signatures: Arc::clone(meta.signatures),
                    adapters: Arc::clone(meta.adapters),
                }
            })
            .collect();
        Some(Self {
            roots: roots.to_vec(),
            addressed: addressed(instances, &plan.addresses()),
            rows,
            foreign: materialized.foreign_addresses.clone(),
            plan,
        })
    }

    /// The same slots, signatures and shared adapters keep the prior
    /// validation and the prior strongly connected components. Read those
    /// fields only on changed definitions; a materialised instance is a
    /// function of its identity and published definition record.
    pub(super) fn update(
        &mut self,
        roots: &[Identity],
        instances: &[Identity],
        materialized: &InstanceSet,
    ) -> bool {
        if self.roots != roots || self.foreign != materialized.foreign_addresses {
            return false;
        }
        let mut changed = Vec::new();
        for (i, (identity, row)) in instances.iter().zip(&self.rows).enumerate() {
            let meta = materialized.meta_at(i, identity);
            let live = meta.record;
            // A constant's value can change under an unchanged record; the
            // signatures carry the value hashes the group binds. Placement
            // adapters have `record == None`, so compare `body` too.
            if live == row.record
                && live != Some(ContentHash::default())
                && meta.body == row.body
                && meta.signatures.values == row.signatures.values
            {
                continue;
            }
            if *meta.slots != row.slots
                || *meta.signatures != row.signatures
                || *meta.adapters != row.adapters
            {
                return false;
            }
            changed.push((i, identity, meta.body, &meta.signatures.values, live));
        }
        self.plan.update(
            changed
                .iter()
                .map(|(_, identity, body, values, _)| (*identity, *body, &values[..])),
        );
        for (i, _, body, _, live) in changed {
            self.rows[i].record = live;
            self.rows[i].body = body;
        }
        true
    }
}
