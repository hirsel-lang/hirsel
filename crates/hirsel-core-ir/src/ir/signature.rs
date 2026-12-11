use super::{PlaceTy, PtId, Ty, TypeId};

/// How a parameter is passed. A pointer is never passed as a bare value: it states
/// whether the callee receives the ownership it carries or borrows what it reaches.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Param {
    /// A scalar or vector value; never a pointer.
    Value(Ty),
    /// A pointer to a place of the declared type, owned by the caller, lent for
    /// the whole call under `loan` (crate docs, "Loans").
    Address { place: PlaceTy, loan: Loan },
    /// An owned pointer: the callee receives the ownership it carries.
    Own(PtId),
    /// A borrowed pointer under `loan` (`View` or `Mut`), valid for the whole call.
    /// The callee keeps it past the call only through an anchor.
    Borrow { pt: PtId, loan: Loan },
}

impl Param {
    /// The value an argument for this parameter passes: the scalar, vector or
    /// pointer, or `None` for an address parameter.
    pub const fn value(self) -> Option<Ty> {
        match self {
            Self::Value(t) => Some(t),
            Self::Own(pt) | Self::Borrow { pt, .. } => Some(Ty::Ptr(pt)),
            Self::Address { .. } => None,
        }
    }
    /// The word block 0 receives for this parameter: the value it passes, or for an
    /// address parameter the pointer `place` names for the lent place.
    pub fn word(self, place: impl FnOnce(PlaceTy) -> Ty) -> Ty {
        match self {
            Self::Value(t) => t,
            Self::Own(pt) | Self::Borrow { pt, .. } => Ty::Ptr(pt),
            Self::Address { place: p, .. } => place(p),
        }
    }
    /// The parameter that receives a value carried as `t`: a pointer's ownership,
    /// or the scalar or vector itself.
    pub const fn carried(t: Ty) -> Self {
        match t {
            Ty::Ptr(pt) => Self::Own(pt),
            t => Self::Value(t),
        }
    }
    /// The pointee the parameter names: of a pointer it passes or lends, or of the
    /// pointer place an address parameter lends.
    pub const fn pointee(self) -> Option<PtId> {
        match self {
            Self::Value(Ty::Ptr(pt))
            | Self::Own(pt)
            | Self::Borrow { pt, .. }
            | Self::Address {
                place: PlaceTy::Value(Ty::Ptr(pt)),
                ..
            } => Some(pt),
            _ => None,
        }
    }
    /// [`Param::pointee`], to renumber.
    pub fn pointee_mut(&mut self) -> Option<&mut PtId> {
        match self {
            Self::Value(Ty::Ptr(pt))
            | Self::Own(pt)
            | Self::Borrow { pt, .. }
            | Self::Address {
                place: PlaceTy::Value(Ty::Ptr(pt)),
                ..
            } => Some(pt),
            _ => None,
        }
    }
    /// The declared row an address parameter lends.
    pub const fn row(self) -> Option<TypeId> {
        match self {
            Self::Address {
                place: PlaceTy::Declared(t),
                ..
            } => Some(t),
            _ => None,
        }
    }
    /// [`Param::row`], to renumber.
    pub fn row_mut(&mut self) -> Option<&mut TypeId> {
        match self {
            Self::Address {
                place: PlaceTy::Declared(t),
                ..
            } => Some(t),
            _ => None,
        }
    }
}

/// One result of a signature. As for [`Param`], a pointer result says whether the
/// caller receives its ownership or a borrow of an anchored parameter.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Result_ {
    /// A scalar or vector value; never a pointer.
    Value(Ty),
    /// An owned pointer handed to the caller.
    Own(PtId),
    /// A pointer borrowed from the parameters the signature's anchors name for its
    /// result (OWN-20).
    Borrow(PtId),
}

impl Result_ {
    /// The value this result returns.
    pub const fn ty(self) -> Ty {
        match self {
            Self::Value(t) => t,
            Self::Own(pt) | Self::Borrow(pt) => Ty::Ptr(pt),
        }
    }
    /// The result that hands back a value carried as `t`: a pointer's ownership,
    /// or the scalar or vector itself.
    pub const fn carried(t: Ty) -> Self {
        match t {
            Ty::Ptr(pt) => Self::Own(pt),
            t => Self::Value(t),
        }
    }
    /// The pointee of a pointer result.
    pub const fn pt(self) -> Option<PtId> {
        match self {
            Self::Own(pt) | Self::Borrow(pt) => Some(pt),
            Self::Value(_) => None,
        }
    }
    /// The pointee of a pointer result, to renumber.
    pub fn pt_mut(&mut self) -> Option<&mut PtId> {
        match self {
            Self::Own(pt) | Self::Borrow(pt) => Some(pt),
            Self::Value(_) => None,
        }
    }
}

/// The place or region an output may depend on after the call (OWN-20).
#[derive(
    serde::Serialize, serde::Deserialize, Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd,
)]
pub struct Kept {
    pub into: Held,
    pub from: KeptFrom,
    /// Record field path within the output. Empty describes its whole place.
    pub fields: Vec<u32>,
}

/// The identity an output borrows: storage reached from an address, or a region
/// whose allocations remain live until its opener closes it.
#[derive(
    serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd,
)]
pub enum KeptFrom {
    Place(u32),
    Region(u32),
    /// Interior region holds carried by address parameter `k`, without borrowing its place.
    RegionOf(u32),
}

impl KeptFrom {
    pub fn parameter(self) -> u32 {
        match self {
            Self::Place(k) | Self::Region(k) | Self::RegionOf(k) => k,
        }
    }

    pub fn remap(self, map: impl FnOnce(u32) -> Option<u32>) -> Option<Self> {
        let parameter = map(self.parameter())?;
        Some(match self {
            Self::Place(_) => Self::Place(parameter),
            Self::Region(_) => Self::Region(parameter),
            Self::RegionOf(_) => Self::RegionOf(parameter),
        })
    }
}

/// Where a kept borrow is held after a call.
#[derive(
    serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd,
)]
pub enum Held {
    /// The signature's one borrowed result: its `dest` view or its `Borrow` result.
    Result,
    /// The place lent as `mut` parameter `k`.
    Param(u32),
    /// On entry, the parameter's carried region must equal the formal witness.
    Input(u32),
}

/// How a by-address parameter's place is lent to the callee (OWN-7..11). The extent
/// is the call: entry to every exit, failure cleanup included.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Loan {
    /// Exclusive: during the call no other argument's place, and no other path the
    /// callee can reach, overlaps it. Its bytes may change.
    Mut,
    /// Frozen: no write anywhere touches its bytes during the call. Other views of
    /// the same place may be passed alongside it.
    View,
    /// The callee owns the value: it consumes the place by reading it into its own
    /// slot or by dropping or moving out of it in place, and neither it nor
    /// anything else writes the place during the call. A copyable value may be
    /// lent from a place other arguments still view. A refusal before the callee's
    /// commit point leaves it the caller's. See the crate docs, "Loans", for what
    /// `noalias` on it claims.
    Take,
}

/// An instantiated signature. `dest` is the declared type of a result returned
/// through a caller-provided destination, passed as a leading pointer parameter.
/// `never` (FORM v1a) is a function whose result type is `Never`: it has no results
/// and no `dest`, its body never returns, and a call of it ends its block, followed
/// by `Unreachable`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Eq, PartialEq, Hash)]
pub struct Signature {
    pub params: Vec<Param>,
    pub results: Vec<Result_>,
    pub dest: Option<TypeId>,
    /// Kept borrows (OWN-20), strictly ascending. A place anchor keeps the
    /// borrowed place live. A region anchor records the allocation lifetime
    /// of storage carried by the output.
    pub anchors: Vec<Kept>,
    pub never: bool,
}

impl Signature {
    /// A signature that returns, with no dest view.
    pub fn new(params: Vec<Param>, results: Vec<Result_>, dest: Option<TypeId>) -> Self {
        let (anchors, never) = (vec![], false);
        Signature {
            params,
            results,
            dest,
            anchors,
            never,
        }
    }
    /// Whether the borrowed result (the dest view or the `Borrow` result) may point
    /// into parameter `j`'s place.
    pub fn result_keeps(&self, j: usize) -> bool {
        u32::try_from(j).is_ok_and(|from| {
            self.anchors.contains(&Kept {
                fields: vec![],
                into: Held::Result,
                from: KeptFrom::Place(from),
            })
        })
    }
    /// The parameters the borrowed result may point into.
    pub fn result_anchors(&self) -> impl Iterator<Item = u32> + '_ {
        self.anchors.iter().filter_map(|k| match (k.into, k.from) {
            (Held::Result, KeptFrom::Place(j)) => Some(j),
            _ => None,
        })
    }
    /// Whether some result is a pointer.
    pub fn returns_pointer(&self) -> bool {
        self.results.iter().any(|r| r.pt().is_some())
    }
    pub fn has_vectors(&self) -> bool {
        self.results
            .iter()
            .any(|r| matches!(r, Result_::Value(Ty::Vector(_))))
            || self.params.iter().any(|p| {
                matches!(
                    p,
                    Param::Value(Ty::Vector(_))
                        | Param::Address {
                            place: PlaceTy::Value(Ty::Vector(_)),
                            ..
                        },
                )
            })
    }
}
