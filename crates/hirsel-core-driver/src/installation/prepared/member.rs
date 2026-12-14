//! Read the install record of one verified canonical body.
use crate::code_admission::{AdmissionError, ObjectKind, SlotContract, engine};
use hirsel_code_admission::prepared::{Constant, Debits, Edge, Entry, Member};
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::decode::{DecodeBudget, DecodeLimits, NESTING};
use hirsel_core_ir::normal::{Annex, DecodedBody, MemberAbi};
use hirsel_core_ir::{FuncId, Inst, Module, StaticValue, TypeId};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Bound<'a> {
    pub(crate) values: &'a [(DefPath, StaticValue)],
    pub(crate) hashes: &'a [ContentHash],
}

/// The constants a body binds when every constant slot has a fixed value
/// under its own path, or `None` when one is left to the application.
pub(super) fn fixed<'a>(
    decoded: &DecodedBody,
    bound: &Bound<'a>,
) -> Option<Vec<(&'a DefPath, &'a StaticValue, ContentHash)>> {
    let slots = &decoded.constant_slots;
    if bound.values.len() != slots.len() || bound.hashes.len() != slots.len() {
        return None;
    }
    slots
        .iter()
        .zip(bound.values)
        .zip(bound.hashes)
        .map(|((slot, (path, value)), &hash)| (slot == path).then_some((path, value, hash)))
        .collect()
}

fn edge(slots: &[SlotContract], module: &Module, function: FuncId) -> Edge {
    match slots.iter().position(|slot| slot.func == Some(function)) {
        Some(at) => Edge::Slot(at as u32),
        None => Edge::Local(module.code_identity(function)),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record(
    decoded: &mut DecodedBody,
    annex: &Annex,
    abi: &MemberAbi,
    fixed: &[(&DefPath, &StaticValue, ContentHash)],
    target: &str,
    used: (usize, usize),
) -> Result<Member, AdmissionError> {
    let mut requirements = Vec::new();
    let mut seen = [false; engine::ROW * 8];
    engine::visit(&decoded.module, |requirement| {
        let code = requirement.code();
        if !std::mem::replace(&mut seen[usize::from(code)], true) {
            requirements.push(code);
        }
        Ok(())
    })?;
    let module = &mut decoded.module;
    let mut constants = Vec::with_capacity(fixed.len());
    if !fixed.is_empty() {
        let recipes = hirsel_core_layout::compute(&module.types)
            .map_err(|_| AdmissionError::Malformed("a constant slot's type has no layout"))?;
        for &(path, value, hash) in fixed {
            let closure = hirsel_code_admission::bind_value(module, &recipes, path, hash, value)?;
            let object = hirsel_core_ir::static_data::encode_value_object(hash, value);
            constants.push(Constant {
                path: path.clone(),
                closure,
                value: hash,
                object: ObjectKind::Value.hash(&object),
                object_len: object.len() as u64,
            });
        }
    }
    let budget = crate::code_admission::limits::local_budget();
    hirsel_core_ir::wf::metering_with_budget(module, &budget.debit())?;
    let module = &decoded.module;
    let mut descriptors = BTreeSet::new();
    for function in &module.functions {
        for inst in function.body.iter().flat_map(|body| &body.insts) {
            if let Inst::DescriptorRef { function, .. } = inst {
                descriptors.insert(edge(&abi.slots, module, *function));
            }
        }
    }
    let drops: BTreeSet<_> = module
        .types
        .iter()
        .filter_map(|row| row.finalizer)
        .map(|f| edge(&abi.slots, module, FuncId(f.0)))
        .collect();
    let mut layout = vec![target.as_bytes().to_vec()];
    layout.extend(
        (0..module.types.len()).map(|ty| module.abi_closure_hash(TypeId(ty as u32)).0.to_vec()),
    );
    let sites: Vec<_> = annex.sites().collect();
    let sources: BTreeSet<String> = sites.iter().map(|site| site.file.to_string()).collect();
    let site_rows: Vec<Vec<u8>> = sites
        .iter()
        .map(|site| {
            let mut row = site.file.as_bytes().to_vec();
            row.extend_from_slice(&site.line.to_le_bytes());
            row.extend_from_slice(&site.column.to_le_bytes());
            row
        })
        .collect();
    let mut closures = BTreeMap::new();
    let convention = hirsel_core_ir::step_contexts::convention(
        module,
        module.functions[0].signature,
        &mut closures,
    );
    let summary =
        hirsel_core_ir::step_contexts::specialize_library(&mut module.clone(), &[FuncId(0)])
            .into_iter()
            .next()
            .ok_or(AdmissionError::Malformed(
                "a library member has no root summary",
            ))?;
    let encoded = abi.encode();
    let probe = DecodeBudget::new(DecodeLimits {
        bytes: usize::MAX,
        members: usize::MAX,
        slots: usize::MAX,
        depth: NESTING,
        deadline: None,
    });
    let held = probe.debit();
    drop(MemberAbi::decode(&encoded, &held)?);
    Ok(Member {
        entry: Entry {
            params: annex.1.is_some(),
            pack_export: abi.pack_export,
            has_pack_exports: abi.has_pack_exports,
            error_desc: annex.2.is_some(),
        },
        descriptors: descriptors.into_iter().collect(),
        layout: ContentHash::of_parts(
            "hirsel.prepared-layout.v6",
            layout.iter().map(Vec::as_slice),
        ),
        drops: drops.into_iter().collect(),
        sources: sources.into_iter().collect(),
        sites: ContentHash::of_parts(
            "hirsel.prepared-sites.v6",
            site_rows.iter().map(Vec::as_slice),
        ),
        requirements,
        metering: module.code_identity(FuncId(0)),
        debits: Debits {
            members: used.0 as u64,
            slots: used.1 as u64,
            bytes: probe.peak_bytes() as u64,
            depth: NESTING as u32,
        },
        convention,
        summary,
        constants,
        bindings: None,
        abi: encoded,
    })
}
