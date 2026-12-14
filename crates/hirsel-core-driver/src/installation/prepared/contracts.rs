//! Compute canonical group frames only for the closed part of the verified
//! library, with each group's members and the groups it reaches.
use crate::code_admission::SlotContract;
use hirsel_code_admission::prepared::{Bound, GroupRow};
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::address::{Binding, CodeRow, Group, builtin_semantics_number, code_groups};
use hirsel_core_ir::decode::{Debit, DecodeResult};
use hirsel_core_ir::normal::DecodedBody;
use hirsel_core_ir::{FuncId, Identity};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Contract {
    hash: ContentHash,
    pub(super) signature: ContentHash,
    pub(super) slots: Vec<SlotContract>,
    values: Vec<ContentHash>,
}

impl Contract {
    pub(super) fn read(
        body: &mut DecodedBody,
        hash: ContentHash,
        budget: &Debit<'_>,
        bound: &super::Bound<'_>,
    ) -> DecodeResult<Self> {
        let signature = body.signature(FuncId(0), budget)?;
        let slots = SlotContract::read_all(body, budget)?;
        Ok(Self {
            hash,
            signature,
            slots,
            values: bound.hashes.to_vec(),
        })
    }
}

pub(super) struct Groups {
    pub(super) objects: Vec<(ContentHash, Vec<u8>)>,
    decoded: BTreeMap<ContentHash, Group>,
    owner: BTreeMap<ContentHash, (ContentHash, u32)>,
}

impl Groups {
    /// The bindings of `body`'s slots as its group binds them, naming an
    /// internal member by its ordinal in the library.
    pub(super) fn bindings(
        &self,
        body: ContentHash,
        ordinals: &BTreeMap<ContentHash, usize>,
    ) -> Option<Vec<Bound>> {
        let &(group, at) = self.owner.get(&body)?;
        let group = &self.decoded[&group];
        let mut values = 0;
        let row = &group.members[at as usize];
        Some(
            row.slots
                .iter()
                .map(|slot| match *slot {
                    Binding::Internal(i) => {
                        Bound::Internal(ordinals[&group.members[i as usize].body] as u32)
                    }
                    Binding::External(address) => Bound::External(address),
                    Binding::Builtin(n) => Bound::Builtin(n),
                    Binding::Value(_) => {
                        values += 1;
                        Bound::Value(values - 1)
                    }
                })
                .collect(),
        )
    }

    /// One row per group with its member bodies and the groups it reaches
    /// through external bindings, itself included.
    pub(super) fn rows(&self) -> std::io::Result<Vec<GroupRow>> {
        let mut addresses = BTreeMap::new();
        let mut reached = BTreeMap::<ContentHash, BTreeSet<ContentHash>>::new();
        for (hash, _) in &self.objects {
            let group = &self.decoded[hash];
            let mut closure = BTreeSet::from([*hash]);
            for (i, row) in group.members.iter().enumerate() {
                addresses.insert(Group::member_address(*hash, i as u32), *hash);
                for slot in &row.slots {
                    if let Binding::External(address) = slot {
                        let child = addresses.get(address).ok_or_else(|| {
                            std::io::Error::other("prepared group depends on an open member")
                        })?;
                        closure.extend(reached[child].iter().copied());
                    }
                }
            }
            reached.insert(*hash, closure);
        }
        Ok(self
            .objects
            .iter()
            .map(|(hash, bytes)| GroupRow {
                hash: *hash,
                len: bytes.len() as u64,
                members: self.decoded[hash].members.iter().map(|m| m.body).collect(),
                projection: reached[hash].iter().copied().collect(),
            })
            .collect())
    }
}

pub(super) fn groups(bodies: &BTreeMap<Identity, Contract>) -> std::io::Result<Groups> {
    let mut callers = BTreeMap::<&Identity, Vec<&Identity>>::new();
    let mut open = BTreeSet::new();
    for (identity, body) in bodies {
        for slot in &body.slots {
            let target = &slot.identity;
            match slot.signature {
                Some(signature) if bodies.get(target).is_some_and(|b| b.signature == signature) => {
                    callers.entry(target).or_default().push(identity);
                }
                None if !bodies.contains_key(target)
                    && builtin_semantics_number(&target.definition).is_some() => {}
                _ => {
                    open.insert(identity);
                }
            }
        }
    }
    // A caller of an application-dependent specialization remains application-dependent.
    let mut pending: Vec<_> = open.iter().copied().collect();
    while let Some(target) = pending.pop() {
        for &caller in callers.get(target).into_iter().flatten() {
            if open.insert(caller) {
                pending.push(caller);
            }
        }
    }
    let mut groups = Vec::new();
    let mut seen = BTreeSet::new();
    code_groups(
        bodies.keys().filter(|id| !open.contains(*id)).cloned(),
        |id| {
            bodies.get(id).map(|body| CodeRow {
                body: body.hash,
                slots: body
                    .slots
                    .iter()
                    .map(|slot| slot.identity.clone())
                    .collect(),
                values: body.values.clone(),
            })
        },
        |hash, bytes| {
            if seen.insert(hash) {
                groups.push((hash, bytes));
            }
        },
    )
    .ok_or_else(|| std::io::Error::other("incomplete prepared library group"))?;
    let budget = crate::code_admission::limits::local_budget();
    let mut decoded = BTreeMap::new();
    let mut owner = BTreeMap::new();
    for (hash, bytes) in &groups {
        let group = Group::decode(bytes, &budget.debit())?;
        for (i, row) in group.members.iter().enumerate() {
            owner.insert(row.body, (*hash, i as u32));
        }
        decoded.insert(*hash, group);
    }
    Ok(Groups {
        objects: groups,
        decoded,
        owner,
    })
}
