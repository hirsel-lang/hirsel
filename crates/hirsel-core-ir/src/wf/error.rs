//! What `wf` refuses: a structural rule's diagnostic, an ownership refusal of a kind
//! the pass names (`own.rs`, `own_flow.rs`, `own_names.rs`), or a verification limit.

use crate::decode::DecodeLimit;

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Invalid(String),
    Own(Refusal),
    Limit(DecodeLimit),
}

impl Error {
    /// The error under the item `prefix` names (`f3`).
    pub(super) fn within(self, prefix: impl std::fmt::Display) -> Self {
        match self {
            Self::Invalid(msg) => Self::Invalid(format!("{prefix}: {msg}")),
            Self::Own(refusal) => Self::Own(refusal.within(prefix)),
            Self::Limit(limit) => Self::Limit(limit),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::Own(refusal) => refusal.fmt(f),
            Self::Limit(limit) => write!(f, "verification limit: {limit:?}"),
        }
    }
}

impl std::error::Error for Error {}

/// The rule a refused body breaks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefusalKind {
    /// A use of a place that may be dropped (R2).
    UseDropped,
    /// A use or drop, through a borrow, of a place that may be dropped while the
    /// borrow lives (§3.1).
    UseDroppedThrough,
    /// A packet read of a place that may be dropped (R2).
    PacketReadDropped,
    /// A drop of a `view` parameter's place (R3).
    DropViewParam,
    /// A drop of a place a `view` parameter's payload was copied into (R3).
    DropDerived,
    /// A drop of a place that may be dropped already (R1).
    DoubleDrop,
    /// A use of a slot after its storage ends.
    SlotAfterEnd,
    /// A carrier slice into a place some drop reaches.
    SliceIntoDropping,
    /// A return of a pointer into a local slot.
    ReturnsSlotPointer,
    /// A return of a dest view anchored on a local slot.
    ReturnsLocalAnchor,
    /// A return of a dest view whose anchor may be dropped.
    ReturnsDroppedAnchor,
    /// An edge into the entry block that rebinds a pointer parameter.
    EntryEdgePointer,
    /// A `mut` argument overlapping another argument.
    MutOverlapsArgument,
    /// A `mut` argument overlapping the closure called.
    MutOverlapsCallee,
    /// A `move` of a place that is not plain bytes.
    MoveNotPlain,
    /// A signature anchoring a result it has no `dest` for.
    AnchorsNoDest,
    /// A signature whose anchors are not ascending.
    AnchorsNotAscending,
    /// A signature anchoring a parameter that is not an address.
    AnchorNotAddress,
    /// A `Plain` copy of a place whose bytes own something (§2.5).
    OwningCopy,
    /// An own row reaching a scoped row that holds a borrow (SCOPE-1).
    ScopedEscape,
    /// A use of an owned pointer that may be consumed already (§2.4).
    UseAfterConsume,
    /// A consume of an owned pointer that may be consumed already (§2.4).
    DoubleConsume,
    /// A holder word stored, or a block freed or released, from a pointer that
    /// owns nothing (§2.4).
    ForgedOwner,
    /// A block parameter joining an owned pointer with one that owns nothing (§2.1).
    ModeJoin,
    /// A borrow kept past the call that lent it, without an anchor (§3.8).
    BorrowEscape,
    /// A use of a borrow whose place may have died since it was taken, or a load of a
    /// word that may hold one (§3.1, §3.4).
    StaleBorrow,
    /// A write through a borrow of a place lent shared (§3.1).
    WriteThroughShared,
    /// A write to a counted payload that may have another holder (§3.7).
    SharedPayloadWrite,
    /// An owning carrier's `len`, `cap` or `data` word written other than by a closed
    /// length instruction, `grow` or a whole-carrier move, or a closed instruction or
    /// block install whose length precondition no fact proves (§2.7).
    LenWord,
    /// An element of an owning carrier read, reached or left dead while an element
    /// place is dead (§3.5).
    ElementHole,
}

/// A refusal of the ownership pass: its kind, the block whose check fails (for the
/// flow's checks), and the diagnostic.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refusal {
    pub kind: RefusalKind,
    pub block: Option<u32>,
    text: String,
}

impl Refusal {
    pub(super) fn new(kind: RefusalKind, text: String) -> Self {
        Self {
            kind,
            block: None,
            text,
        }
    }

    /// The refusal of block `bi`'s check.
    pub(super) fn in_block(self, bi: usize) -> Self {
        Self {
            block: Some(bi as u32),
            text: format!("b{bi}: {}", self.text),
            ..self
        }
    }

    /// The refusal under the item `prefix` names (`f3`, `g1`).
    pub(super) fn within(self, prefix: impl std::fmt::Display) -> Self {
        Self {
            text: format!("{prefix}: {}", self.text),
            ..self
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// `Ok` when `ok`, else the refusal of `kind` with the text `msg` gives.
#[cfg_attr(test, track_caller)]
pub(super) fn refuse(
    ok: bool,
    kind: RefusalKind,
    msg: impl FnOnce() -> String,
) -> Result<(), Refusal> {
    #[cfg(test)]
    let ok = ok || super::guard_kill::silenced(std::panic::Location::caller());
    if ok {
        Ok(())
    } else {
        Err(Refusal::new(kind, msg()))
    }
}
