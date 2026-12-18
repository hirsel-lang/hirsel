use super::*;
use crate::wf::permission::Permission;
use crate::wf::places::{At as PlaceAt, BoxAccess};

fn add_spilled(spilled: &mut Vec<Pl>, place: Pl, scratch: &Debit<'_>) -> Result<bool, Error> {
    if spilled
        .iter()
        .any(|existing| existing == &place || over(existing, &place))
    {
        return Ok(false);
    }
    scratch.reserve(spilled, 1)?;
    scratch.allocation::<(u8, u32, u32)>(place.steps.len())?;
    spilled.push(place);
    Ok(true)
}

fn propagate(
    m: &Module,
    b: &Body,
    ats: &[crate::wf::places::Walked],
    modes: &Modes,
    names: &Names,
    pointers: &mut [bool],
    spilled: &mut Vec<Pl>,
    scratch: &Debit<'_>,
) -> Result<(), Error> {
    let base_read_only = |pointers: &[bool], a: AddressId| {
        !ats[a.index()].access.barrier && modes.base[a.index()].is_some_and(|v| pointers[v.index()])
    };
    let from_ro_origin = |pointers: &[bool], v: ValueId| {
        names.origins.get(v.index()).into_iter().flatten().any(|p| {
            p.root
                .checked_sub(b.slots.len())
                .is_some_and(|r| pointers.get(r) == Some(&true))
        })
    };
    let read_from_ro = |pointers: &[bool], result: ValueId, a: AddressId| {
        if matches!(ats[a.index()].at, PlaceAt::Pointer(_) | PlaceAt::Counted(_)) {
            return false;
        }
        let data = b.addresses[a.index()]
            .steps
            .get(&b.pools.steps)
            .and_then(|s| s.last())
            == Some(&Step::Seq(SeqWord::Data));
        (data && modes.base[a.index()].is_some_and(|u| pointers[u.index()]))
            || from_ro_origin(pointers, result)
    };
    let place_spilled = |spilled: &[Pl], a: AddressId| {
        names.addrs[a.index()]
            .iter()
            .any(|p| spilled.iter().any(|s| overlap(p, s)))
    };

    loop {
        scratch.check()?;
        let mut grew = false;
        for inst in &b.insts {
            match *inst {
                Inst::Pointer { result, address } => {
                    if !pointers[result.index()]
                        && (base_read_only(pointers, address)
                            || (ats[address.index()].access.shared
                                && modes.base[address.index()]
                                    .is_some_and(|u| pointers[u.index()])))
                    {
                        pointers[result.index()] = true;
                        grew = true;
                    }
                }
                Inst::Store { address, value } => {
                    if matches!(b.values[value.index()], Ty::Ptr(_)) && pointers[value.index()] {
                        for place in &names.addrs[address.index()] {
                            grew |= add_spilled(spilled, place.clone(), scratch)?;
                        }
                    }
                }
                Inst::Copy { to, from, .. } | Inst::Move { to, from, .. } => {
                    let count = spilled.len();
                    for idx in 0..count {
                        let s = spilled[idx].clone();
                        for f in &names.addrs[from.index()] {
                            if !overlap(f, &s) {
                                continue;
                            }
                            for t in &names.addrs[to.index()] {
                                let next = if f.root == s.root
                                    && !f.cut
                                    && s.steps.starts_with(&f.steps)
                                {
                                    extend(t, &s.steps[f.steps.len()..], s.cut)
                                } else {
                                    Pl {
                                        root: t.root,
                                        steps: t.steps.clone(),
                                        cut: true,
                                    }
                                };
                                grew |= add_spilled(spilled, next, scratch)?;
                            }
                        }
                    }
                }
                Inst::Read {
                    result, address, ..
                } if matches!(b.values[result.index()], Ty::Ptr(_))
                    && !pointers[result.index()] =>
                {
                    if ((!modes.holder[address.index()]
                        || ats[address.index()].box_access == BoxAccess::Frozen)
                        && (base_read_only(pointers, address) || place_spilled(spilled, address)))
                        || read_from_ro(pointers, result, address)
                    {
                        pointers[result.index()] = true;
                        grew = true;
                    }
                }
                Inst::Call { call } => {
                    let site = &b.calls[call.index()];
                    let sig = &m.signatures[site.signature.index()];
                    let args = site.args.get(&b.pools.args).unwrap_or_default();
                    let dest = usize::from(sig.dest.is_some());
                    let env = usize::from(matches!(site.callee, Callee::Closure(_)));
                    let arg_at = |j: u32| match (site.callee, j) {
                        (Callee::Closure(c), 0) => Some(Arg::Address(c)),
                        _ => (j as usize)
                            .checked_sub(env)
                            .and_then(|i| args.get(i + dest))
                            .copied(),
                    };
                    for &r in site.results.get(&b.pools.values).unwrap_or_default() {
                        if matches!(b.values[r.index()], Ty::Ptr(_))
                            && !pointers[r.index()]
                            && from_ro_origin(pointers, r)
                        {
                            pointers[r.index()] = true;
                            grew = true;
                        }
                    }
                    for keep in &sig.anchors {
                        let KeptFrom::Place(j) = keep.from else {
                            continue;
                        };
                        let arg_ro = match arg_at(j) {
                            Some(Arg::Value(v)) => pointers[v.index()],
                            Some(Arg::Address(a)) => {
                                base_read_only(pointers, a) || place_spilled(spilled, a)
                            }
                            None => false,
                        };
                        if !arg_ro {
                            continue;
                        }
                        let steps: Vec<_> = keep.fields.iter().map(|&f| (0, f, 0)).collect();
                        match keep.into {
                            Held::Result if dest == 0 => {
                                for &r in site.results.get(&b.pools.values).unwrap_or_default() {
                                    if matches!(b.values[r.index()], Ty::Ptr(_))
                                        && !pointers[r.index()]
                                    {
                                        pointers[r.index()] = true;
                                        grew = true;
                                    }
                                }
                            }
                            Held::Result => {
                                if let Some(Arg::Address(out)) = args.first() {
                                    for p in &names.addrs[out.index()] {
                                        grew |=
                                            add_spilled(spilled, extend(p, &steps, true), scratch)?;
                                    }
                                }
                            }
                            Held::Param(k) => match arg_at(k) {
                                Some(Arg::Address(out)) => {
                                    for p in &names.addrs[out.index()] {
                                        grew |=
                                            add_spilled(spilled, extend(p, &steps, true), scratch)?;
                                    }
                                }
                                Some(Arg::Value(out)) => {
                                    for p in &names.vals[out.index()] {
                                        grew |=
                                            add_spilled(spilled, extend(p, &steps, true), scratch)?;
                                    }
                                }
                                None => {}
                            },
                            Held::Input(_) => {}
                        }
                    }
                }
                _ => {}
            }
        }
        for e in &b.edges {
            for (arg, param) in ptr_args(b, e) {
                if pointers[arg.index()] && !pointers[param.index()] {
                    pointers[param.index()] = true;
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    Ok(())
}

pub(super) fn shared_pointers(
    m: &Module,
    b: &Body,
    ats: &[crate::wf::places::Walked],
    modes: &Modes,
    names: &Names,
    shared_places: &[Permission],
    scratch: &Debit<'_>,
) -> Result<Vec<bool>, Error> {
    let mut pointers = Vec::new();
    let ensure = |pointers: &mut Vec<bool>| -> Result<(), Error> {
        if pointers.is_empty() {
            scratch.reserve(pointers, b.values.len())?;
            pointers.resize(b.values.len(), false);
        }
        Ok(())
    };

    let is_view_ptr = |a: AddressId| {
        ats[a.index()].view && matches!(ats[a.index()].at, PlaceAt::Value(Ty::Ptr(_)))
    };

    let collect = |captures: bool, pointers: &mut Vec<bool>| -> Result<(), Error> {
        let mut spilled = Vec::new();
        for inst in &b.insts {
            if let Inst::Read {
                result, address, ..
            } = *inst
            {
                let i = address.index();
                let frozen = shared_places[i] == Permission::Frozen;
                let shared = if captures {
                    is_view_ptr(address) || frozen && ats[i].box_access == BoxAccess::Frozen
                } else {
                    frozen && !modes.holder[i]
                };
                if shared && matches!(b.values[result.index()], Ty::Ptr(_)) {
                    ensure(pointers)?;
                    pointers[result.index()] = true;
                }
            } else if let Some((to, from, lend)) = carried::copy_source(b, inst) {
                let shared = if captures {
                    matches!(inst, Inst::Copy { .. } | Inst::Move { .. }) && is_view_ptr(from)
                } else {
                    lend && shared_places[from.index()] == Permission::Frozen
                };
                if shared {
                    ensure(pointers)?;
                    for place in &names.addrs[to.index()] {
                        add_spilled(&mut spilled, place.clone(), scratch)?;
                    }
                }
            }
        }
        if !pointers.is_empty() {
            propagate(m, b, ats, modes, names, pointers, &mut spilled, scratch)?;
        }
        Ok(())
    };

    // A view capture forbids passing the pointer on as mutable. Shared
    // storage alone can still contain an independent mutable borrow.
    collect(true, &mut pointers)?;
    if !pointers.is_empty() {
        for i in &b.insts {
            if let Inst::Call { call } = *i {
                let site = &b.calls[call.index()];
                let sig = &m.signatures[site.signature.index()];
                let args = site.args.get(&b.pools.args).unwrap_or_default();
                let first = usize::from(sig.dest.is_some());
                let env = usize::from(matches!(site.callee, Callee::Closure(_)));
                for (p, arg) in sig.params[env..].iter().zip(&args[first..]) {
                    if let Arg::Value(v) = *arg
                        && pointers[v.index()]
                    {
                        refuse(
                            matches!(
                                p,
                                Param::Borrow {
                                    loan: Loan::View,
                                    ..
                                }
                            ),
                            Kind::WriteThroughShared,
                            || format!("v{}: a mutable argument through a read-only capture", v.0),
                        )
                        .map_err(Error::Own)?;
                    }
                }
            }
        }
    }
    collect(false, &mut pointers)?;
    Ok(pointers)
}
