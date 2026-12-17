use super::*;
use hirsel_core_ir::FuncId;
use hirsel_core_ir::release_recipe::{MemberBinding, Serve};

#[allow(clippy::too_many_arguments)]
pub(super) fn activation(
    recipe: &Recipe,
    export: &Export,
    root: MemberIndex,
    groups: &[std::sync::Arc<Group>],
    index: &GroupIndex,
    bodies: &[BodySummary],
    entry_candidate: Option<(usize, &DecodedBody)>,
    load_body: &mut impl FnMut(usize, &Debit<'_>) -> Result<std::sync::Arc<DecodedBody>, AdmissionError>,
    budget: &Debit<'_>,
) -> Result<Option<(MemberIndex, MemberIndex)>, AdmissionError> {
    let Role::Serve(variant) = &export.role else {
        return Ok(None);
    };
    let toolchain = |pkg: &_| recipe.toolchain.binary_search(pkg).is_ok();
    let body_idx = |at: MemberIndex| {
        let hash = groups[at.group].members[at.member].body;
        index.members[at.group][at.member]
            .body
            .ok_or(AdmissionError::Missing(hash))
    };
    let body = |at: MemberIndex| body_idx(at).map(|i| &bodies[i]);
    let main_idx = body_idx(root)?;
    let main = &bodies[main_idx];
    let main_scratch = budget.scratch();
    let owned_main;
    let main_decoded = match entry_candidate.filter(|(idx, _)| *idx == main_idx) {
        Some((_, decoded)) => decoded,
        None => {
            owned_main = load_body(main_idx, &main_scratch)?;
            &*owned_main
        }
    };
    let descriptors =
        crate::placement::from_root(&main_decoded.module, FuncId(0), toolchain, budget)?;
    let (binding, [registration, schema, configure, factory]) = match (variant, descriptors) {
        (Serve::Program, None) => return Ok(None),
        (Serve::Place(_), None) => {
            return Err(AdmissionError::Binding("Program root carries a placement"));
        }
        (Serve::Program, Some(_)) => {
            return Err(AdmissionError::Binding("Place root recorded as Program"));
        }
        (Serve::Place(binding), Some(descriptors)) => (binding, descriptors),
    };

    let mismatch = || AdmissionError::Binding("Place identities differ from Serve root");
    let member = |bound: &MemberBinding| {
        let at = *index
            .addresses
            .get(&bound.address)
            .ok_or(AdmissionError::Missing(bound.address))?;
        let body = body(at)?;
        if bound.identity != *body.identity {
            return Err(mismatch());
        }
        Ok((at, body))
    };
    let address = |at: MemberIndex, func: FuncId| {
        let body = body(at)?;
        if func == FuncId(0) {
            return Ok(index.members[at.group][at.member].address);
        }
        for (slot, binding) in body
            .slots
            .iter()
            .zip(&groups[at.group].members[at.member].slots)
        {
            budget.check()?;
            if slot.func != Some(func) {
                continue;
            }
            return match binding {
                Binding::External(address) => Ok(*address),
                Binding::Internal(i) => index.members[at.group]
                    .get(*i as usize)
                    .map(|m| m.address)
                    .ok_or_else(mismatch),
                _ => Err(mismatch()),
            };
        }
        Err(mismatch())
    };
    for (descriptor, bound) in [
        (&registration, &binding.registration),
        (&schema, &binding.schema),
        (&factory, &binding.factory),
    ] {
        if main_decoded.identity(descriptor.source, budget)? != bound.identity
            || address(root, descriptor.source)? != bound.address
        {
            return Err(mismatch());
        }
        member(bound)?;
    }
    let config_address = address(root, configure.source)?;
    let config = MemberBinding {
        identity: main_decoded.identity(configure.source, budget)?,
        address: config_address,
    };
    member(&config)?;
    let (_, server) = member(&binding.factory)?;
    let declaration = server.export_decl.as_ref().ok_or(AdmissionError::Binding(
        "serving factory lacks its checked declaration",
    ))?;
    let ordinary = recipe.launch.grants.len();
    let scratch = budget.scratch();
    scratch.allocation::<hirsel_core_ir::Param>(ordinary + 1)?;
    scratch.allocation::<u8>(server.identity.definition.definition_identity_len())?;
    budget.check()?;
    let expected = crate::placement::factory_signature(&main_decoded.module, FuncId(0));
    if declaration.capability_kinds & hirsel_core_ir::normal::ExportDeclaration::SERVING_ENTRY == 0
        || declaration.parameters as usize != ordinary + 1
        || expected.params.len() != ordinary + 1
        || crate::placement::ordinary_header(factory.name, &server.identity.definition, ordinary)
            .is_none()
        || server.signature
            != hirsel_core_ir::normal::abi_signature(&main_decoded.module, &expected)
        || server.identity.definition.0.package != main.identity.definition.0.package
        || *server.identity != Identity::plain(server.identity.definition.clone())
    {
        return Err(AdmissionError::Binding(
            "serving factory differs from the entry ABI",
        ));
    }
    let mut expected = binding.registration.identity.clone();
    expected
        .definition
        .item_mut()
        .name
        .push_str("$pack_place_bind");
    if binding.activation.identity != expected {
        return Err(mismatch());
    }
    let pinned = |identity: &Identity| -> Result<MemberIndex, AdmissionError> {
        let mut found = None;
        let serve = &main_decoded.module.functions[0];
        for inst in &serve.body.as_ref().ok_or_else(mismatch)?.insts {
            budget.check()?;
            if let hirsel_core_ir::Inst::FunctionRef { function, .. } = *inst
                && main_decoded.identity(function, budget)? == *identity
            {
                let addr = address(root, function)?;
                let at = index.addresses.get(&addr).copied().ok_or_else(mismatch)?;
                if found.replace(at).is_some() {
                    return Err(mismatch());
                }
            }
        }
        found.ok_or_else(mismatch)
    };
    let activation_row = pinned(&expected)?;
    if index.members[activation_row.group][activation_row.member].address
        != binding.activation.address
    {
        return Err(mismatch());
    }
    let factory_adapter = pinned(&crate::placement::adapter_identity(
        &binding.factory.identity,
    ))?;
    let wrapper_idx = body_idx(factory_adapter)?;
    if !bodies[wrapper_idx].pack_export {
        return Err(mismatch());
    }
    let wrapper_scratch = budget.scratch();
    let wrapper_decoded = load_body(wrapper_idx, &wrapper_scratch)?;
    let wrapper = &wrapper_decoded.module;
    let function = &wrapper.functions[0];
    let body = function.body.as_ref().ok_or_else(mismatch)?;
    let [call] = body.calls.as_slice() else {
        return Err(mismatch());
    };
    let args = call.args.get(&body.pools.args).ok_or_else(mismatch)?;
    let parameters = body.blocks[0]
        .params
        .get(&body.pools.values)
        .ok_or_else(mismatch)?;
    if !matches!(call.callee, Callee::Direct(f) if address(factory_adapter, f)? == binding.factory.address)
        || wrapper.signatures[function.signature.index()].params.len() != ordinary + 1
        || !matches!(args.last(), Some(hirsel_core_ir::Arg::Value(v)) if Some(v) == parameters.last())
    {
        return Err(mismatch());
    }
    let mut descriptor = None;
    for inst in &body.insts {
        budget.check()?;
        if let hirsel_core_ir::Inst::DescriptorRef {
            function: FuncId(0),
            identity,
            ..
        } = *inst
        {
            let name = wrapper.statics[identity.index()]
                .literal_bytes()
                .ok_or_else(mismatch)?;
            if descriptor.replace(name).is_some() {
                return Err(mismatch());
            }
        }
    }
    if descriptor != Some(factory.name) {
        return Err(mismatch());
    }
    drop((wrapper_decoded, wrapper_scratch));
    let (at, activation) = member(&binding.activation)?;
    let source = &binding.registration.identity;
    if !activation.pack_export {
        return Err(mismatch());
    }
    let act_idx = body_idx(at)?;
    let act_scratch = budget.scratch();
    let act_decoded = load_body(act_idx, &act_scratch)?;
    let module = &act_decoded.module;
    let descriptor = crate::placement::activation_registration(module, toolchain, budget)?
        .ok_or_else(mismatch)?;
    if descriptor.name != registration.name
        || act_decoded.identity(descriptor.source, budget)? != *source
        || address(at, descriptor.source)? != binding.registration.address
    {
        return Err(mismatch());
    }
    drop((act_decoded, act_scratch));
    Ok(Some((at, factory_adapter)))
}
