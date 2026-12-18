use super::*;

pub(super) fn emit(
    object: &mut ObjectModule,
    tables: &Tables<'_>,
    component: &Component,
    observer: &impl profile::Observer,
    scratch: &mut Compilation,
) -> Result<()> {
    let root = &tables.input.functions[component.root.index()];
    let core = &tables.input.signatures[root.signature.index()];
    let public = &tables.signatures[root.signature.index()];
    if public.indirect
        || public.dest
        || root.body.is_none()
        || public.clif.params.len() != core.params.len() + 2
        || public
            .clif
            .params
            .iter()
            .any(|p| p.value_type != types::I64)
        || public.clif.returns.len() != 1
        || public.clif.returns[0].value_type != types::I8
    {
        return Err(error("invalid protected component kernel ABI"));
    }
    let mut signature = object.make_signature();
    signature.params.push(AbiParam::new(types::I64));
    signature.returns.push(AbiParam::new(types::I8));
    let id = object
        .declare_function(component.entry, Linkage::Export, &signature)
        .map_err(error)?;
    let context = &mut scratch.codegen;
    object.clear_context(context);
    context.func.signature = signature;
    let mut b = FunctionBuilder::new(&mut context.func, &mut scratch.frontend);
    let start = b.create_block();
    b.append_block_params_for_function_params(start);
    b.switch_to_block(start);
    let views = b.block_params(start)[0];
    let flags = MemFlagsData::trusted();
    let slot = b.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        frame::FRAME_BYTES as u32,
        3,
    ));
    let f = b.ins().stack_addr(types::I64, slot, 0);
    let zero = b.ins().iconst(types::I64, 0);
    for offset in (0..frame::FRAME_BYTES).step_by(8) {
        b.ins().store(flags, zero, f, offset as i32);
    }
    let sp = b.ins().get_stack_pointer(types::I64);
    let budget = frame::STACK_BUDGET as i64;
    let low = b.ins().icmp_imm_s(IntCC::UnsignedLessThan, sp, budget);
    let limit = b.ins().iadd_imm_s(sp, -budget);
    let limit = b.ins().select(low, zero, limit);
    b.ins().store(flags, limit, f, frame::STACK_LIMIT as i32);
    let mut args = vec![f];
    for i in 0..core.params.len() {
        args.push(b.ins().iadd_imm_s(views, i as i64 * i64::from(LIST_BYTES)));
    }
    args.push(zero);
    let reference = object.declare_func_in_func(tables.functions[component.root.index()], b.func);
    let called = b.ins().call(reference, &args);
    let status = b.inst_results(called)[0];
    let sticky = b.ins().load(types::I8, flags, f, frame::STATUS as i32);
    let stopped = b.ins().bor(status, sticky);
    b.ins().return_(&[stopped]);
    b.seal_all_blocks();
    b.finalize(object.target_config());
    tables.define(observer, object, id, context)
}
