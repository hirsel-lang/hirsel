//! The value types a function's entry block receives from its signature.

use crate::*;

/// The value types a signature's entry block receives.
pub fn entry_params(m: &Module, s: &Signature) -> Vec<Ty> {
    let place_ptr = |place: PlaceTy| {
        let pt = m
            .pointees
            .iter()
            .position(|p| *p == Pointee::Place(place))
            .map_or(PtRef(u32::MAX), |i| PtRef(i as u32));
        Ty::Ptr(pt)
    };
    s.dest
        .map(|t| place_ptr(PlaceTy::Declared(t)))
        .into_iter()
        .chain(s.params.iter().map(|p| match *p {
            Param::Value(t) => t,
            Param::Address { place, .. } => place_ptr(place),
        }))
        .collect()
}

/// The value types a signature's entry block receives, interning any missing place pointees.
pub fn entry_params_mut(m: &mut Module, s: &Signature) -> Vec<Ty> {
    let mut out = Vec::with_capacity(usize::from(s.dest.is_some()) + s.params.len());
    if let Some(t) = s.dest {
        out.push(Ty::Ptr(
            m.intern_pointee(Pointee::Place(PlaceTy::Declared(t))),
        ));
    }
    for p in &s.params {
        out.push(match *p {
            Param::Value(t) => t,
            Param::Address { place, .. } => Ty::Ptr(m.intern_pointee(Pointee::Place(place))),
        });
    }
    out
}
