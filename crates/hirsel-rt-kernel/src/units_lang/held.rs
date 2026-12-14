use super::{LangUnit, Map, map};
use crate::sim_hooks::SimEventSeq;
pub use crate::unit::ledger::charge::Held;
use std::collections::BTreeMap;

/// Charges retained by a Unit for resources that can outlive their creator.
///
/// Entries are indexed by their runtime pointer/handle key for O(1) refund on
/// release, and stored in `BTreeMap<SimEventSeq, _>` so survivor handover and
/// teardown order never depend on heap pointer addresses or hash seeds.
pub struct UnitCharges {
    next_seq: u64,
    /// Header and unused room of cleaned connections, until the last release;
    /// likewise the bytes of an ended helper's live `Shared` nodes.
    retained: BTreeMap<SimEventSeq, (usize, Held)>,
    retained_by_key: Map<usize, SimEventSeq>,
    /// Each live `Shared` node made here, with the bytes it holds (CONC-15).
    homed: BTreeMap<SimEventSeq, (usize, u64)>,
    homed_by_key: Map<usize, SimEventSeq>,
    /// Run-owned grants paid from helper reservations, held until this unit ends.
    pub(super) run_grants: Vec<Held>,
    pub(super) resources: Vec<crate::funding::charge::ResourceCharge>,
}

impl Default for UnitCharges {
    fn default() -> Self {
        Self {
            next_seq: 0,
            retained: BTreeMap::new(),
            retained_by_key: map(),
            homed: BTreeMap::new(),
            homed_by_key: map(),
            run_grants: Vec::new(),
            resources: Vec::new(),
        }
    }
}

impl UnitCharges {
    pub(super) fn track_resource(&mut self, resource: crate::funding::charge::ResourceCharge) {
        if self.resources.len() == self.resources.capacity() {
            self.resources.retain(|r| r.live());
            self.resources.reserve(self.resources.len());
        }
        self.resources.push(resource);
    }

    fn alloc_seq(&mut self) -> SimEventSeq {
        let seq = SimEventSeq(self.next_seq);
        self.next_seq += 1;
        seq
    }

    pub(super) fn insert_retained(&mut self, key: usize, held: Held) {
        if let Some(prev) = self.retained_by_key.remove(&key) {
            self.retained.remove(&prev);
        }
        let seq = self.alloc_seq();
        self.retained_by_key.insert(key, seq);
        self.retained.insert(seq, (key, held));
    }

    pub(super) fn remove_retained(&mut self, key: usize) -> Option<Held> {
        let seq = self.retained_by_key.remove(&key)?;
        self.retained.remove(&seq).map(|(_, held)| held)
    }

    pub(super) fn insert_homed(&mut self, node: usize, bytes: u64) {
        if let Some(prev) = self.homed_by_key.remove(&node) {
            self.homed.remove(&prev);
        }
        let seq = self.alloc_seq();
        self.homed_by_key.insert(node, seq);
        self.homed.insert(seq, (node, bytes));
    }

    pub(super) fn remove_homed(&mut self, node: usize) -> Option<u64> {
        let seq = self.homed_by_key.remove(&node)?;
        self.homed.remove(&seq).map(|(_, bytes)| bytes)
    }

    /// Drain surviving retained and homed charges in deterministic `SimEventSeq`
    /// insertion order (never heap-address or hash-bucket order).
    pub(super) fn drain_survivors(&mut self) -> Vec<(usize, u64)> {
        self.retained_by_key.clear();
        self.homed_by_key.clear();
        std::mem::take(&mut self.retained)
            .into_values()
            .map(|(k, h)| (k, h.bytes()))
            .chain(std::mem::take(&mut self.homed).into_values())
            .collect()
    }
}

impl LangUnit {
    pub(crate) fn refund_retained(&mut self, id: usize) {
        if let Some(charges) = self
            .ctx
            .lang_operations_mut()
            .and_then(|ops| ops.charges.as_mut())
        {
            charges.remove_retained(id);
        }
    }

    pub(super) fn charges(&mut self) -> &mut UnitCharges {
        self.operations().charges.get_or_insert_with(Box::default)
    }

    pub(crate) fn home_node(&mut self, node: usize, bytes: u64) {
        self.charges().insert_homed(node, bytes);
    }

    pub(crate) fn release_node(&mut self, node: usize) {
        if let Some(charges) = self
            .ctx
            .lang_operations_mut()
            .and_then(|ops| ops.charges.as_mut())
        {
            charges.remove_homed(node);
            charges.remove_retained(node);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context;

    #[test]
    fn drain_survivors_preserves_deterministic_seq_order_across_pointer_layouts() {
        let mut ctx = context::new(1 << 20);
        ctx.limit_enter(1 << 16).unwrap();

        // Two distinct simulated address layouts (descending vs scrambled high addresses).
        let layout_a = [0x7fff_0000_9000usize, 0x1000, 0x5555_0000_0040, 0x2000];
        let layout_b = [
            0x0000_0000_0080usize,
            0xffff_0000_0010,
            0x0000_4000,
            0x9000_0000,
        ];

        let run = |keys: [usize; 4]| -> Vec<(usize, u64)> {
            let mut charges = UnitCharges::default();
            charges.insert_retained(keys[0], Held::admit(&ctx, 100).unwrap());
            charges.insert_retained(keys[1], Held::admit(&ctx, 200).unwrap());
            charges.insert_retained(keys[2], Held::admit(&ctx, 300).unwrap());
            charges.remove_retained(keys[1]);
            charges.insert_retained(keys[3], Held::admit(&ctx, 400).unwrap());

            charges.insert_homed(keys[2] + 8, 50);
            charges.insert_homed(keys[0] + 8, 60);
            charges.insert_homed(keys[1] + 8, 70);
            charges.remove_homed(keys[0] + 8);

            charges.drain_survivors()
        };

        let a = run(layout_a);
        let b = run(layout_b);

        // Order matches exact logical insertion sequence, independent of raw pointer values.
        assert_eq!(
            a,
            vec![
                (layout_a[0], 100),
                (layout_a[2], 300),
                (layout_a[3], 400),
                (layout_a[2] + 8, 50),
                (layout_a[1] + 8, 70),
            ]
        );
        let bytes_a: Vec<u64> = a.iter().map(|&(_, bytes)| bytes).collect();
        let bytes_b: Vec<u64> = b.iter().map(|&(_, bytes)| bytes).collect();
        assert_eq!(bytes_a, vec![100, 300, 400, 50, 70]);
        assert_eq!(bytes_a, bytes_b);

        ctx.limit_exit();
    }
}
