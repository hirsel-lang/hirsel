use super::*;

/// Whether a body makes a borrow, has a `view` parameter, holds a counted node or
/// fills a view carrier from an owned block: only then does it need the loan view
/// and this analysis.
pub(in crate::wf) fn wanted(
    m: &Module,
    b: &Body,
    views: &[bool],
    modes: &Modes,
    ats: &[crate::wf::places::Walked],
) -> bool {
    modes.buffers.contains(&true)
        || views.iter().any(|&v| v)
        || b.values.iter().any(|t| counted(m, t))
        || b.insts.iter().any(|i| match *i {
            Inst::Pointer { .. } => true,
            Inst::Call { call } => m.signatures[b.calls[call.index()].signature.index()]
                .anchors
                .iter()
                .any(|a| matches!(a.from, KeptFrom::Region(_))),
            Inst::Store { address, value } => carried::stored_owner(modes, b, address, value),
            Inst::Read { result, mode, .. } => {
                mode == ReadMode::Bits && matches!(b.values[result.index()], Ty::Ptr(_))
            }
            Inst::Carrier {
                to,
                kind: CarrierKind::Block { block, .. },
            } => modes.region_installs.contains_key(&(to, block)) || view_install(modes, to, block),
            _ => false,
        })
        || ats.iter().any(|w| w.access.shared || w.view)
        || b.insts.iter().any(|i| {
            matches!(
                i,
                Inst::Copy {
                    transfer: Transfer::Lend,
                    ..
                } | Inst::Carrier {
                    kind: CarrierKind::Slice { .. }
                        | CarrierKind::Column { .. }
                        | CarrierKind::MapGroups { .. }
                        | CarrierKind::FrozenView { .. },
                    ..
                }
            )
        })
}
