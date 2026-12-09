use super::*;

/// The closed sequence instructions and `exchange` (§2.7): each names a carrier
/// place whose `seq` edge fixes the element type, and an element place of that
/// type, or two places of one fixed-size type.
pub(super) fn inst(c: &mut Ctx, inst: &Inst) -> R {
    match *inst {
        Inst::SeqPush { carrier, from } => {
            element(c, carrier, from)?;
            c.drops(from)
        }
        Inst::SeqPop { carrier, to } => {
            element(c, carrier, to)?;
            c.writes(to)
        }
        Inst::SeqTruncate { carrier, to, fail } => {
            // Each engine cleans a cut element with its row's one drop; a word
            // needs none. Any other edge would need a cleaner per field shape.
            let e = sequence(c, carrier)?;
            need(
                matches!(
                    e,
                    hirsel_core_layout::FieldTy::Inline(_)
                        | hirsel_core_layout::FieldTy::Scalar(_)
                        | hirsel_core_layout::FieldTy::Vector(_)
                ),
                || {
                    format!(
                        "a{}: seq.truncate cuts elements that are neither rows nor words",
                        carrier.0
                    )
                },
            )?;
            c.is(to, Ty::Scalar(Scalar::U64))?;
            c.fail(fail, true)
        }
        Inst::Exchange { a, b } => {
            c.writes(a)?;
            c.writes(b)?;
            let (ta, tb) = (c.place(a)?, c.place(b)?);
            need(ta == tb, || {
                format!("exchange of places of two types (a{} and a{})", a.0, b.0)
            })?;
            if let PlaceTy::Declared(t) = ta {
                need(
                    matches!(
                        c.recipes[t.index()].layout,
                        hirsel_core_layout::Layout::Fixed(_)
                    ),
                    || "exchange requires fixed-size places".into(),
                )?;
            }
            Ok(())
        }
        _ => unreachable!("not a closed instruction"),
    }
}

/// The element type of the `seq` carrier `carrier` names; the carrier is written.
fn sequence(c: &Ctx, carrier: AddressId) -> Result<hirsel_core_layout::FieldTy, String> {
    c.writes(carrier)?;
    let place = c.place(carrier)?;
    let e = match sequence_edge(&c.m.types, place) {
        Some(hirsel_core_layout::FieldTy::Seq(e)) => Some((**e).clone()),
        _ => None,
    };
    need(e.is_some(), || {
        format!(
            "a{}: a closed instruction on a place that is not a sequence carrier",
            carrier.0
        )
    })?;
    Ok(e.expect("the carrier's edge is a sequence"))
}

/// `element` is a place of `carrier`'s element type.
fn element(c: &Ctx, carrier: AddressId, element: AddressId) -> R {
    let e = sequence(c, carrier)?;
    c.place(element)?;
    let at = places::unwrap(c.m, c.ats[element.index()].at.clone());
    need(at == places::unwrap(c.m, places::field_at(c.m, &e)), || {
        format!(
            "a{}: not a place of a{}'s element type",
            element.0, carrier.0
        )
    })
}
