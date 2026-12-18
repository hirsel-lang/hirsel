//! What a test body's checker facts say about its run: retained sites, view
//! reads, law sites and the first operation outside a pass.

use crate::instances::CompactSites;
use hirsel_core_ids::DefPath;
use hirsel_core_ir::{
    Callee, Inst, Module, Param, PlaceTy, Pointee, RtOp, Signature, TokenKind,
    normal::RetainedSites,
};
use hirsel_core_layout::law;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Deserialize, Serialize)]
pub struct PassFacts {
    pub sites: Arc<CompactSites>,
    pub(crate) view_reads: std::collections::BTreeSet<DefPath>,
    pub(crate) law_sites: Vec<(u64, DefPath, u32)>,
    pub outside: Option<String>,
}

impl PassFacts {
    // Site bytes are item-relative. Unlike the entry's path and child indices,
    // they survive renumbering when a different instance changes.
    pub(crate) fn read_reach<'a>(
        record: &bytes::Bytes,
        input: &'a [u8],
    ) -> std::io::Result<(Self, &'a [u8])> {
        let (sites, rest) = CompactSites::read_reach(record, input)?;
        let ((view_reads, law_sites, outside), rest) =
            hirsel_core_ids::encoding::read_compact_prefix(rest)?;
        Ok((
            Self {
                sites: Arc::new(sites),
                view_reads,
                law_sites,
                outside,
            },
            rest,
        ))
    }

    pub(crate) fn write_reach(&self, out: &mut Vec<u8>) -> std::io::Result<()> {
        let Self {
            sites,
            view_reads,
            law_sites,
            outside,
        } = self;
        sites.write_reach(out)?;
        hirsel_core_ids::encoding::write_compact_vec(out, &(view_reads, law_sites, outside))
    }

    pub fn of(module: &Module) -> Self {
        let (outside, law_sites) = Self::scan(module);
        Self {
            sites: Arc::new(CompactSites::from_sites(RetainedSites::read(module))),
            view_reads: Default::default(),
            law_sites,
            outside,
        }
    }

    pub(crate) fn take(module: Module) -> Self {
        let (outside, law_sites) = Self::scan(&module);
        Self {
            sites: Arc::new(CompactSites::from_sites(RetainedSites::take(module))),
            view_reads: Default::default(),
            law_sites,
            outside,
        }
    }

    fn scan(module: &Module) -> (Option<String>, Vec<(u64, DefPath, u32)>) {
        let mut outside_reason: Option<&'static str> = None;
        let mut law_sites = Vec::new();
        for body in module.functions.iter().filter_map(|f| f.body.as_ref()) {
            for call in &body.calls {
                if let Some(reason) = outside(call.callee) {
                    outside_reason = Some(match outside_reason {
                        Some(existing) if existing <= reason => existing,
                        _ => reason,
                    });
                }
            }
            for (inst, anchor) in body.insts.iter().zip(&body.inst_anchors) {
                let (Inst::Call { call }, Some(anchor)) = (inst, anchor) else {
                    continue;
                };
                let call = &body.calls[call.index()];
                let callee = match call.callee {
                    Callee::Direct(id) => hirsel_core_ir::law::callee(
                        &module.instances[module.functions[id.index()].instance.index()].definition,
                    ),
                    Callee::Indirect(_) | Callee::Closure(_) | Callee::PackExport(_) => {
                        indirect_law_callee(module, &module.signatures[call.signature.index()])
                    }
                    Callee::Runtime(_) => None,
                };
                if let Some(callee) = callee {
                    law_sites.push((
                        callee,
                        module.items[anchor.item.index()].clone(),
                        anchor.start,
                    ));
                }
            }
        }
        law_sites.sort_unstable();
        law_sites.dedup();
        (outside_reason.map(str::to_owned), law_sites)
    }
}

fn indirect_law_callee(module: &Module, signature: &Signature) -> Option<u64> {
    let params = match signature.params.as_slice() {
        [Param::Borrow { pt, .. }, rest @ ..]
            if module.pointees[pt.index()] == Pointee::Token(TokenKind::Env) =>
        {
            rest
        }
        params => params,
    };
    let dest = signature
        .dest
        .map(|ty| module.types[ty.index()].name.as_str());
    if dest == Some("std@1/sim/world/CampaignResult")
        && params.len() == 4
        && matches!(params.get(1), Some(Param::Address { place: PlaceTy::Declared(ty), .. })
            if module.types[ty.index()].name == "std@1/sim/world/CampaignConfig")
    {
        return Some(law::CAMPAIGN);
    }
    if matches!(params.get(1), Some(Param::Address { place: PlaceTy::Declared(ty), .. })
        if module.types[ty.index()].name == "std@1/model/Bounds")
    {
        return match (dest, params.len()) {
            (Some("std@1/model/Outcome"), 3) => Some(law::MODEL_EXPLORE),
            (_, 2) => Some(law::MODEL_CHECK),
            (Some(dest), 4) if dest.starts_with("std@1/model/Conformance[") => {
                Some(law::MODEL_CONFORMS)
            }
            (_, 4) => Some(law::MODEL_CONFORMS_CHECK),
            _ => None,
        };
    }
    let config = params.iter().position(|param| {
        matches!(param, Param::Address { place: PlaceTy::Declared(ty), .. }
            if module.types[ty.index()].name == "std@1/prop/Config")
    })?;
    match (dest, config) {
        (Some("std@1/prop/AllOutcome"), 0) => Some(law::ALL),
        (Some("std@1/prop/Outcome"), 0) => Some(law::SEARCH),
        (_, 0)
            if matches!(params.get(3), Some(Param::Address { place: PlaceTy::Declared(ty), .. })
                if module.types[ty.index()].name == "core@1/core/String") =>
        {
            Some(law::CHECK_COVERAGE)
        }
        (_, 0) => Some(law::CHECK),
        (_, 1) => Some(law::CHECK_TASKS),
        (_, 2) => Some(law::CHECK_CORPUS),
        (_, 3) => Some(law::CHECK_TASKS_CORPUS),
        _ => None,
    }
}

fn outside(callee: Callee) -> Option<&'static str> {
    let op = match callee {
        Callee::Runtime(RtOp::Returnable(wait)) => wait.row(),
        Callee::Runtime(op) => op,
        Callee::PackExport(_) => return Some("loaded code"),
        Callee::Direct(_) | Callee::Indirect(_) | Callee::Closure(_) => return None,
    };
    match op {
        RtOp::SpawnUnit { .. } | RtOp::SpawnUnitOn { .. } => Some("helper unit"),
        RtOp::FrontSession | RtOp::IngressRight => Some("Front connection"),
        RtOp::LaunchWord
        | RtOp::SeatRight
        | RtOp::PrepareSession
        | RtOp::LifecycleSession
        | RtOp::StartupScratch
        | RtOp::StagedBindings { .. }
        | RtOp::InstalledBindings { .. }
        | RtOp::AdoptBindings { .. }
        | RtOp::ReleaseBindings
        | RtOp::RunnerCompute { .. }
        | RtOp::RunnerGranted { .. }
        | RtOp::RunnerTransactLocal { .. }
        | RtOp::RunnerTransactServe { .. }
        | RtOp::RunnerTransactResume { .. }
        | RtOp::RunnerTransactTrigger { .. }
        | RtOp::RunnerTransactAttempt { .. }
        | RtOp::RunnerQuery { .. }
        | RtOp::RunnerFencedAttempt { .. }
        | RtOp::PrepareFields { .. }
        | RtOp::ClassInstallFields { .. }
        | RtOp::ClassInstallReply
        | RtOp::ServingFields { .. }
        | RtOp::DescribeEmit => Some("launch metadata"),
        RtOp::CodeLoad | RtOp::CodeBind => Some("loaded code"),
        RtOp::Closed(i) if hirsel_core_ir::CLOSED.get(usize::from(i)).is_none() => {
            Some("unknown runtime operation")
        }
        _ => None,
    }
}
