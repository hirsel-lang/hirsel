//! Pointers loaded from read-only capture words retain their permission when
//! forwarded in SSA or spilled. A mutable capture is a separate field form.
use super::*;

pub(super) fn read_only(
    m: &Module,
    b: &Body,
    ats: &[crate::wf::places::Walked],
    names: &Names,
    scratch: &Debit<'_>,
) -> Result<Vec<bool>, Error> {
    let mut pointers = Vec::new();
    for inst in &b.insts {
        if let Inst::Read {
            result, address, ..
        } = *inst
            && matches!(b.values[result.index()], Ty::Ptr(_))
            && ats[address.index()].view
            && matches!(
                ats[address.index()].at,
                crate::wf::places::At::Value(Ty::Ptr(_))
            )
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
    loop {
        scratch.check()?;
        let mut grew = false;
        for v in 0..pointers.len() {
            if pointers[v] || !matches!(b.values[v], Ty::Ptr(_)) {
                continue;
            }
            if names.vals[v]
                .iter()
                .chain(names.origins.get(v).into_iter().flatten())
                .any(|p| {
                    p.root
                        .checked_sub(b.slots.len())
                        .is_some_and(|r| pointers.get(r) == Some(&true))
                })
            {
                pointers[v] = true;
                grew = true;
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
