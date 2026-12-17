use super::{
    Refusal, forwarded, homed_slots_with_sites, leaf, live_after, receive, refusal, shape,
    slot_checks,
};
use crate::{Body, Callee, FuncId, Inst, Module, RtOp};
use std::collections::{BTreeMap, BTreeSet};

pub fn waits_owned(module: &Module, f: FuncId) -> bool {
    let function = &module.functions[f.index()];
    let Some(body) = function.body.as_ref() else {
        return false;
    };
    if !body.calls.iter().any(|c| leaf(c.callee).is_some()) {
        return false;
    }
    if refusal(module, function, body).is_some() {
        return false;
    }
    let Ok(recipes) = hirsel_core_layout::compute(&module.types) else {
        return false;
    };
    let form = forwarded(body);
    let mut leaf_sites = BTreeMap::new();
    for (k, inst) in form.insts.iter().enumerate() {
        if let Inst::Call { call } = *inst
            && let Some(op) = leaf(form.calls[call.index()].callee)
        {
            leaf_sites.insert(k, Site::Leaf(RtOp::Returnable(op)));
        }
    }
    if leaf_sites.is_empty() {
        return false;
    }
    let sig = &module.signatures[function.signature.index()];
    match shape(module, &recipes, &form, sig, leaf_sites, &BTreeMap::new()) {
        Ok(_) => true,
        Err(Refusal::LiveAddress) => {
            let has_extern_view = form.calls.iter().any(|c| {
                matches!(c.callee, Callee::Direct(g) if module.functions[g.index()].body.is_none())
                    && {
                        let s = &module.signatures[c.signature.index()];
                        s.dest.is_none() && !s.anchors.is_empty()
                    }
            });
            if !has_extern_view {
                return false;
            }
            let wanted: BTreeSet<usize> = form
                .insts
                .iter()
                .enumerate()
                .filter_map(|(k, inst)| match *inst {
                    Inst::Call { call } if leaf(form.calls[call.index()].callee).is_some() => {
                        Some(k)
                    }
                    _ => None,
                })
                .collect();
            let live = live_after(&form, &wanted);
            let (homed, _) = homed_slots_with_sites(&form, &module.signatures, &wanted, &live);
            !(slot_checks::homed_slot_stores_borrow(module, sig, &form, &homed)
                || slot_checks::homed_slot_needs_storage_live(module, &form, &homed))
        }
        Err(_) => false,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Site {
    Leaf(RtOp),
    Callee(FuncId),
    Transfer(FuncId),
}

#[derive(Clone, Copy)]
pub(super) struct Calling<'a> {
    pub(super) ok: &'a [bool],
    pub(super) owned: &'a [bool],
    pub(super) transfers: &'a BTreeSet<usize>,
}

pub(super) fn sites_of(body: &Body, calling: Calling<'_>, receives: bool) -> BTreeMap<usize, Site> {
    let Calling {
        ok,
        owned,
        transfers,
    } = calling;
    let mut sites = BTreeMap::new();
    for (k, inst) in body.insts.iter().enumerate() {
        if let Inst::Call { call } = *inst {
            let c = &body.calls[call.index()];
            if let Some(op) = leaf(c.callee) {
                sites.insert(k, Site::Leaf(RtOp::Returnable(op)));
            } else if let Some(op) = receive(c.callee)
                && receives
            {
                sites.insert(k, Site::Leaf(op));
            } else if let Callee::Direct(g) = c.callee
                && ok[g.index()]
                && (receives || owned[g.index()])
            {
                sites.insert(
                    k,
                    if transfers.contains(&k) {
                        Site::Transfer(g)
                    } else {
                        Site::Callee(g)
                    },
                );
            }
        }
    }
    sites
}

pub(super) fn child_area<'a>(
    sites: impl Iterator<Item = &'a Site>,
    callee: &dyn Fn(FuncId) -> u64,
) -> (u64, BTreeMap<FuncId, u64>) {
    let callees: BTreeSet<FuncId> = sites
        .filter_map(|site| match *site {
            Site::Callee(g) => Some(g),
            Site::Leaf(_) | Site::Transfer(_) => None,
        })
        .collect();
    let mut at = BTreeMap::new();
    let mut size = 0;
    for g in callees {
        at.insert(g, super::CHILD + size);
        size += callee(g);
    }
    (size.max(8), at)
}
