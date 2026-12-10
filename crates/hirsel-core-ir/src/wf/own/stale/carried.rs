//! A view carrier's hold of the block it was filled from: where copies of its
//! words carry it, and which of them a caller keeps past an exit.

use super::*;

/// Whether installing `block` at `to` fills a view carrier from an owned block.
pub(super) fn view_install(modes: &Modes, to: AddressId, block: ValueId) -> bool {
    modes.owned(block) && !modes.installs(to, block)
}

/// Add to `stores` a hold for each `copy` or `move` (`copies`, as (to, from)) of a
/// view carrier's words: a copy from behind the carrier's `deref` copies
/// elements, not the words, so it holds nothing.
pub(super) fn copied(
    l: &Names,
    copies: &[(usize, usize)],
    stores: &mut Vec<(usize, usize)>,
    carried: &mut Vec<bool>,
    scratch: &Debit<'_>,
) -> Result<(), Error> {
    let mut k = 0;
    while k < stores.len() {
        scratch.check()?;
        let (a, v) = stores[k];
        k += 1;
        if !carried[k - 1] {
            continue;
        }
        for &(to, from) in copies {
            let words = l.addrs[from].iter().any(|f| {
                l.addrs[a].iter().any(|t| {
                    f.root == t.root
                        && overlap(f, t)
                        && !f
                            .steps
                            .iter()
                            .skip(t.steps.len())
                            .any(|&(k, ..)| matches!(k, 6 | 7))
                })
            });
            if words && !stores.contains(&(to, v)) {
                scratch.reserve(stores, 1)?;
                scratch.reserve(carried, 1)?;
                stores.push((to, v));
                carried.push(true);
            }
        }
    }
    Ok(())
}

/// The view carriers' holds whose word lies in a place the caller keeps, checked
/// at each exit: (hold, armed, whether that place is the `dest`).
pub(super) fn exits(
    sig: &Signature,
    own: &Own<'_>,
    entry: &[ValueId],
    l: &Names,
    stores: &[(usize, usize)],
    carried: &[bool],
    scratch: &Debit<'_>,
) -> Result<Vec<(Id, Id, bool)>, Error> {
    let skip = usize::from(own.has_dest);
    let kept = |root: usize| -> Option<bool> {
        let k = entry.iter().position(|v| own.slots + v.index() == root)?;
        let Some(k) = k.checked_sub(skip) else {
            return Some(true);
        };
        matches!(
            sig.params.get(k),
            Some(
                Param::Address {
                    loan: Loan::Mut,
                    ..
                } | Param::Borrow {
                    loan: Loan::Mut,
                    ..
                }
            )
        )
        .then_some(false)
    };
    let mut exits = Vec::new();
    for (e, &(a, _)) in stores.iter().enumerate() {
        if !carried[e] {
            continue;
        }
        if let Some(dest) = l.addrs[a].iter().find_map(|t| kept(t.root)) {
            scratch.reserve(&mut exits, 1)?;
            exits.push((Id::Hold(e as u32), Id::Armed(e as u32), dest));
        }
    }
    Ok(exits)
}
