//! The `sig` line: parameters with their modes, results, destination and kept borrows.

use super::{Line, R, list, loan_word, place, ty};
use crate::ir::*;

/// The parameter list, result list and trailing clauses of `s`.
pub(super) fn print(s: &Signature) -> (String, String, String) {
    let params = list(&s.params, |p| match p {
        Param::Value(t) => ty(*t).into(),
        Param::Address { place: p, loan } => format!("&{} {}", loan_word(*loan), place(*p)),
        Param::Own(pt) => format!("own p{}", pt.0),
        Param::Borrow { pt, loan } => format!("borrow {} p{}", loan_word(*loan), pt.0),
    });
    let results = if s.never {
        "never".into()
    } else {
        format!(
            "({})",
            list(&s.results, |r| match r {
                Result_::Value(t) => ty(*t).into(),
                Result_::Own(pt) => format!("own p{}", pt.0),
                Result_::Borrow(pt) => format!("borrow p{}", pt.0),
            })
        )
    };
    let from: Vec<u32> = s
        .anchors
        .iter()
        .filter(|a| a.into == Held::Result)
        .map(|a| a.from)
        .collect();
    let held = list(&from, |k| k.to_string());
    let mut dest = match (s.dest, from.is_empty()) {
        (None, true) => String::new(),
        (None, false) => format!(" in ({held})"),
        (Some(t), true) => format!(" dest t{}", t.0),
        (Some(t), false) => format!(" dest view t{} in ({held})", t.0),
    };
    let keeps: Vec<(u32, u32)> = s
        .anchors
        .iter()
        .filter_map(|a| match a.into {
            Held::Param(k) => Some((k, a.from)),
            Held::Result => None,
        })
        .collect();
    if !keeps.is_empty() {
        dest += &format!(" keep ({})", list(&keeps, |(k, j)| format!("{k} from {j}")));
    }
    (params, results, dest)
}

impl Line<'_> {
    /// A `sig` line after its `g<n> =` prefix.
    pub(super) fn signature(&mut self) -> R<Signature> {
        let l = self;
        let params = l.seq("(", ")", |l| {
            if l.eat("&") {
                let loan = if l.eat("mut") {
                    Loan::Mut
                } else if l.eat("view") {
                    Loan::View
                } else if l.eat("take") {
                    Loan::Take
                } else {
                    return Err("expected `mut`, `view` or `take` after `&`".into());
                };
                Ok(Param::Address {
                    place: l.place()?,
                    loan,
                })
            } else if l.eat("own") {
                Ok(Param::Own(l.ptr_ref()?))
            } else if l.eat("borrow") {
                let loan = if l.eat("mut") {
                    Loan::Mut
                } else if l.eat("view") {
                    Loan::View
                } else {
                    return Err("expected `mut` or `view` after `borrow`".into());
                };
                Ok(Param::Borrow {
                    pt: l.ptr_ref()?,
                    loan,
                })
            } else {
                Ok(Param::Value(l.ty()?))
            }
        })?;
        l.expect("->")?;
        let never = l.eat("never");
        let results = if never {
            Vec::new()
        } else {
            l.seq("(", ")", |l| {
                if l.eat("own") {
                    Ok(Result_::Own(l.ptr_ref()?))
                } else if l.eat("borrow") {
                    Ok(Result_::Borrow(l.ptr_ref()?))
                } else {
                    Ok(Result_::Value(l.ty()?))
                }
            })?
        };
        let anchor = |l: &mut Line<'_>| -> R<u32> {
            let k = l.next()?;
            k.parse().map_err(|_| format!("bad anchor `{k}`"))
        };
        let mut anchors = Vec::new();
        let held = |l: &mut Line<'_>, anchors: &mut Vec<Kept>| -> R<()> {
            l.expect("in")?;
            for from in l.seq("(", ")", anchor)? {
                anchors.push(Kept {
                    into: Held::Result,
                    from,
                });
            }
            Ok(())
        };
        let dest = if l.eat("dest") {
            let view = l.eat("view");
            let dest = Some(TypeId(l.id('t')?));
            if view {
                held(&mut *l, &mut anchors)?;
            }
            dest
        } else {
            if l.peek() == Some("in") {
                held(&mut *l, &mut anchors)?;
            }
            None
        };
        if l.eat("keep") {
            for (k, from) in l.seq("(", ")", |l| {
                let k = anchor(l)?;
                l.expect("from")?;
                Ok((k, anchor(l)?))
            })? {
                anchors.push(Kept {
                    into: Held::Param(k),
                    from,
                });
            }
        }
        Ok(Signature {
            params,
            results,
            dest,
            anchors,
            never,
        })
    }
}
