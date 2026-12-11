//! Pointers loaded from read-only capture words retain their permission when
//! forwarded in SSA or spilled. A mutable capture is a separate field form.
//! Reading a box or a counted holder begins a new walk, matching `permission`.
use super::*;

pub(super) fn read_only(
    m: &Module,
    b: &Body,
    ats: &[crate::wf::places::Walked],
    modes: &Modes,
    names: &Names,
    scratch: &Debit<'_>,
) -> Result<Vec<bool>, Error> {
    use crate::wf::places::At;
    let mut pointers = Vec::new();
    for inst in &b.insts {
        if let Inst::Read {
            result, address, ..
        } = *inst
            && matches!(b.values[result.index()], Ty::Ptr(_))
            && ats[address.index()].view
            && matches!(ats[address.index()].at, At::Value(Ty::Ptr(_)))
        {
            if pointers.is_empty() {
                scratch.reserve(&mut pointers, b.values.len())?;
                pointers.resize(b.values.len(), false);
            }
            pointers[result.index()] = true;
        }
    }
    if pointers.is_empty() {
        return Ok(pointers);
    }
    let from_ro_origin = |pointers: &[bool], v: usize| {
        names.origins.get(v).into_iter().flatten().any(|p| {
            p.root
                .checked_sub(b.slots.len())
                .is_some_and(|r| pointers.get(r) == Some(&true))
        })
    };
    loop {
        scratch.check()?;
        let mut grew = false;
        for inst in &b.insts {
            match *inst {
                Inst::Pointer { result, address }
                    if !pointers[result.index()]
                        && matches!(b.values[result.index()], Ty::Ptr(_))
                        && (!ats[address.index()].access.barrier
                            || ats[address.index()].access.shared)
                        && modes.base[address.index()].is_some_and(|u| pointers[u.index()]) =>
                {
                    pointers[result.index()] = true;
                    grew = true;
                }
                Inst::Read {
                    result, address, ..
                } if !pointers[result.index()]
                    && matches!(b.values[result.index()], Ty::Ptr(_))
                    && !matches!(ats[address.index()].at, At::Pointer(_) | At::Counted(_)) =>
                {
                    let data = b.addresses[address.index()]
                        .steps
                        .get(&b.pools.steps)
                        .and_then(|s| s.last())
                        == Some(&Step::Seq(SeqWord::Data));
                    let from_data =
                        data && modes.base[address.index()].is_some_and(|u| pointers[u.index()]);
                    if from_data || from_ro_origin(&pointers, result.index()) {
                        pointers[result.index()] = true;
                        grew = true;
                    }
                }
                Inst::Call { call } => {
                    let results = b.calls[call.index()]
                        .results
                        .get(&b.pools.values)
                        .unwrap_or_default();
                    for &r in results {
                        if !pointers[r.index()]
                            && matches!(b.values[r.index()], Ty::Ptr(_))
                            && from_ro_origin(&pointers, r.index())
                        {
                            pointers[r.index()] = true;
                            grew = true;
                        }
                    }
                }
                _ => {}
            }
        }
        for e in &b.edges {
            for (a, p) in ptr_args(b, e) {
                if pointers[a.index()] && !pointers[p.index()] {
                    pointers[p.index()] = true;
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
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
    Ok(pointers)
}
