use super::{Line, R};
use crate::ir::*;

impl Line<'_> {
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
                    fields: vec![],
                    into: Held::Result,
                    from: KeptFrom::Place(from),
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
            anchors.extend(l.seq("(", ")", |l| {
                let into = if l.eat("input") {
                    Held::Input(anchor(l)?)
                } else if l.eat("result") {
                    Held::Result
                } else {
                    Held::Param(anchor(l)?)
                };
                let mut fields = Vec::new();
                while l.eat("field") {
                    fields.push(anchor(l)?);
                }
                l.expect("from")?;
                let from = if l.eat("region") {
                    KeptFrom::Region(anchor(l)?)
                } else if l.eat("regions") {
                    KeptFrom::RegionOf(anchor(l)?)
                } else {
                    KeptFrom::Place(anchor(l)?)
                };
                Ok(Kept { into, from, fields })
            })?);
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
