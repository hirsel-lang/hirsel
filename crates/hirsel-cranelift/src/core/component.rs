//! Each closed component supplies a private frame and local services.
//! Its single global entry settles either the validator return or a
//! streaming codec reply without linking the guest runtime.
use super::*;
mod limits;
mod protected;
mod release_zstd;
pub(super) mod window;
mod work;
use cranelift_codegen::ir::{
    InstructionData, MemFlagsData, Opcode, StackSlotData, StackSlotKind, Value, condcodes::IntCC,
};
use frame::release_zstd as z;
use hirsel_core_layout::component as frame;

/// The prefix of a service's local symbol.
pub(super) const SERVICE: &str = "hirsel.component.";

const P: Ty = RAW_PTR;
const U: Ty = Ty::Scalar(Scalar::U64);
const B: Ty = Ty::Scalar(Scalar::Bool);
const K: Ty = Ty::Scalar(Scalar::U8);
const I: Ty = Ty::Scalar(Scalar::I8);

pub(super) const ZSTD: &str = "hirsel_release_zstd_v1";
const ADMIT: &str = "hirsel_data_decode_admit";
const ALLOC: &str = "hirsel_data_decode_alloc";
const FREE: &str = "hirsel_data_decode_free";
const BLOCK: &str = "hirsel_data_decode_block";

const HOST_MEMORY: i64 = 1;
const FAULT: i64 = 4;

/// `NativeCall`, `NativeReturn` and `NativeBlock` (`data_decode/1`).
const CALL_STATE: i32 = 0;
const CALL_BYTES: [i32; 3] = [8, 24, 40];
const CALL_LIMITS: i64 = 56;
const CALL_KEY: i64 = 128;
const CALL_EXECUTE: i32 = 160;
const RETURN_STATUS: i32 = 0;
const RETURN_STEPS: i32 = 8;
const RETURN_CAPACITY: i64 = 16;
const BLOCK_BYTES: u32 = 56;

/// A `List[u8]` carrier: data, length, capacity.
const LIST_BYTES: u32 = 24;

thread_local! {
    /// The largest native frame defined since a closed component's emission
    /// began; `None` outside one.
    pub(super) static FRAME_PEAK: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// One closed component row: the joined module's root and the one global the
/// object defines.
pub struct Component {
    pub protected: bool,
    pub root: c::FuncId,
    pub entry: &'static str,
}

/// Emit `input`, already closed, as a closed component: one object whose only global is the
/// entry, with no task, no guest runtime and no shared cleanup.
pub fn emit_component(
    input: c::Module,
    layouts: &[hirsel_core_layout::RecipeRow],
    options: &Options<'_>,
    component: Component,
) -> Result<Vec<u8>> {
    let target = Target::from_triple(options.target)
        .ok_or_else(|| Error::Target(format!("{}: not a Hirsel target", options.target)))?;
    if component.entry == ZSTD {
        release_zstd::validate(&input, layouts, component.root, target)?;
    }
    let isas = reused_isas(target, options.codegen)?;
    let symbols = input.link_symbols();
    let mut scratch = None;
    let peak = FRAME_PEAK.replace(Some(0));
    let object = emit_with(
        std::borrow::Cow::Owned(input),
        &symbols,
        layouts,
        target,
        &isas,
        false,
        hirsel_core_ids::ContentHash([0; 32]),
        TestHooks::None,
        false,
        None,
        &(),
        &mut scratch,
        Some(&component),
    );
    let frames = FRAME_PEAK.replace(peak).unwrap_or(0);
    let object = object?;
    let ceiling = frame::FRAME_CEILING;
    if frames > ceiling {
        return Err(error(format!(
            "the closed component needs a native frame of {frames} bytes, past its {ceiling}-byte ceiling"
        )));
    }
    Ok(object.bytes)
}

/// Whether `name` is a runtime name the component turns into a local
/// service: everything but its providers and the C memory intrinsics.
pub(super) fn service(name: &str) -> bool {
    !matches!(
        name,
        "memcpy"
            | "memmove"
            | "memset"
            | ADMIT
            | ALLOC
            | FREE
            | BLOCK
            | limits::ALLOCATE
            | limits::RELEASE
    )
}

/// The C signature each service is called with.
fn row(name: &str, zstd: bool) -> Option<(&'static [Ty], &'static [Ty])> {
    Some(match name {
        limits::ENTER if zstd => (&[P, P, U], &[B, U]),
        "hirsel_core_limit_exit" if zstd => (&[P], &[]),
        work::STEP if zstd => (&[P], &[K]),
        work::ROOM if zstd => (&[P, U], &[B]),
        work::PAID if zstd => (&[P, U], &[]),
        "hirsel_core_raise_assert_message" if zstd => (&[P, U, P, P, P, P, U, U], &[]),
        "hs_ct_barrier" => (&[U], &[U]),
        "hirsel_core_alloc" => (&[P, P, U, U, U, B, K], &[P, U, U]),
        "hirsel_core_free_value" => (&[P, P, U], &[]),
        "hirsel_core_compare_bytes" => (&[P, U, P, U], &[I]),
        "hirsel_core_stack_out" => (&[P, U], &[K]),
        "hirsel_core_raise_builtin" => (&[P, K, U], &[]),
        "hirsel_core_raise_capacity" => (&[P, U, U, U], &[]),
        "hirsel_core_raise_string" => (&[P, U, P, U, U], &[]),
        "hirsel_core_raise_unwrap" => (&[P, U, U, P, U], &[]),
        "hirsel_core_null_walk" => (&[P], &[]),
        "hirsel_core_zero_bytes" => (&[P, P, U], &[]),
        "hirsel_core_work_steps" => (&[P, U, U, U, U], &[K]),
        "hirsel_core_release_buffer" => (&[P, P, U, P, P, U], &[B]),
        "hirsel_core_release_buffer_enqueue" => (&[P, P, U, P, P, U], &[]),
        _ => return None,
    })
}

/// Refuse a component body that addresses its context anywhere but the
/// stack limit: every other frame word is the services' and the entry's.
pub(super) fn frame_only(func: &ir::Function, name: &str) -> Result<()> {
    let dfg = &func.dfg;
    let mut context = Vec::new();
    for block in func.layout.blocks() {
        for inst in func.layout.block_insts(block) {
            if dfg.insts[inst].opcode() == Opcode::GetPinnedReg {
                context.extend_from_slice(dfg.inst_results(inst));
            }
        }
    }
    for block in func.layout.blocks() {
        for inst in func.layout.block_insts(block) {
            let args = dfg.inst_args(inst);
            if !args.iter().any(|a| context.contains(a)) {
                continue;
            }
            let allowed = match dfg.insts[inst] {
                InstructionData::Load {
                    opcode: Opcode::Load,
                    offset,
                    ..
                } => i64::from(offset) == frame::STACK_LIMIT as i64,
                InstructionData::Store { args, .. } => !context.contains(&args[1]),
                InstructionData::Call { .. }
                | InstructionData::CallIndirect { .. }
                | InstructionData::Unary {
                    opcode: Opcode::SetPinnedReg,
                    ..
                } => true,
                _ => false,
            };
            if !allowed {
                return Err(error(format!(
                    "the closed component's {name} addresses its frame: {}",
                    func.dfg.display_inst(inst)
                )));
            }
        }
    }
    Ok(())
}

/// Define every service the component's code reached, then the root's
/// closure thunks and the entry.
pub(super) fn define(
    object: &mut ObjectModule,
    tables: &Tables<'_>,
    component: &Component,
    observer: &impl profile::Observer,
    scratch: &mut Compilation,
) -> Result<()> {
    let services = tables.runtimes.borrow().services();
    let unknown: Vec<_> = services
        .iter()
        .filter(|(name, ..)| row(name, tables.release_zstd).is_none())
        .map(|(name, ..)| *name)
        .collect();
    if !unknown.is_empty() {
        return Err(error(format!(
            "the closed component reaches runtime services it does not have: {}",
            unknown.join(", ")
        )));
    }
    let depth = drain_depth(tables)?;
    for (name, function, clif) in services {
        let (params, results) = row(name, tables.release_zstd).unwrap();
        let signature = abi::Signature::c(object, tables.c_abi, params, results);
        if signature.clif != clif {
            return Err(error(format!(
                "the closed component calls {name} as {clif}, not as {}",
                signature.clif
            )));
        }
        let mut s = Service::new(object, tables, scratch, &signature);
        match name {
            // Cranelift compiles each function separately. The caller cannot
            // see through this local call's argument and result registers.
            "hs_ct_barrier" => s.ret(&[s.args[0]]),
            limits::ENTER => s.enter(),
            "hirsel_core_limit_exit" => s.exit(),
            work::STEP => s.debit(true),
            work::ROOM => s.room(),
            work::PAID => s.paid(),
            "hirsel_core_work_steps" if tables.release_zstd => s.debit(false),
            "hirsel_core_alloc" if tables.release_zstd => s.allocate()?,
            "hirsel_core_raise_capacity" if tables.release_zstd => s.status_return(z::CAPACITY),
            "hirsel_core_alloc" => s.alloc()?,
            "hirsel_core_free_value" => s.free_value()?,
            "hirsel_core_compare_bytes" => s.compare_bytes(),
            "hirsel_core_zero_bytes" => s.zero_bytes()?,
            "hirsel_core_work_steps" => s.answer(0),
            "hirsel_core_release_buffer" => s.release_buffer(depth)?,
            "hirsel_core_release_buffer_enqueue" => s.enqueue(),
            _ => s.fault(),
        }
        s.finish();
        tables.define(observer, object, function, &mut scratch.codegen)?;
    }
    if tables.release_zstd {
        return release_zstd::entry(object, tables, component, observer, scratch);
    }
    if component.protected {
        protected::emit(object, tables, component, observer, scratch)
    } else {
        entry(object, tables, component, observer, scratch)
    }
}

/// The most buffers a release suspends at once; a cycle or a counted edge
/// has no static bound and is refused.
fn drain_depth(tables: &Tables<'_>) -> Result<u64> {
    let mut depths = frame::Depths::new(&tables.input.types, tables.layouts);
    let mut depth = 0;
    for (field, _) in &tables.glues.buffers {
        depth = depth.max(depths.edge(field).map_err(|refusal| {
            error(format!(
                "the closed component's cleanup has no static drain bound: {refusal:?}"
            ))
        })?);
    }
    Ok(depth)
}

/// One service under construction: its C parameters, the frame word they
/// address and the calls it makes.
struct Service<'f, 'o, 't> {
    b: FunctionBuilder<'f>,
    object: &'o mut ObjectModule,
    calls: calls::Calls<'t>,
    signature: &'o abi::Signature,
    storage: Option<Value>,
    args: Vec<Value>,
    c_abi: CAbi,
}

impl<'f, 'o, 't> Service<'f, 'o, 't> {
    fn new(
        object: &'o mut ObjectModule,
        tables: &'t Tables<'_>,
        scratch: &'f mut Compilation,
        signature: &'o abi::Signature,
    ) -> Self {
        let context = &mut scratch.codegen;
        object.clear_context(context);
        context.func.signature = signature.clif.clone();
        let mut b = FunctionBuilder::new(&mut context.func, &mut scratch.frontend);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let mut args = b.block_params(entry).to_vec();
        let storage = signature.indirect.then(|| args.remove(0));
        Self {
            b,
            object,
            calls: calls::Calls::new(tables, 0),
            signature,
            storage,
            args,
            c_abi: tables.c_abi,
        }
    }

    fn finish(mut self) {
        self.b.seal_all_blocks();
        self.b.finalize(self.object.target_config());
    }

    fn word(&mut self, base: Value, offset: u64) -> Value {
        self.b
            .ins()
            .load(types::I64, MemFlagsData::trusted(), base, offset as i32)
    }

    fn put(&mut self, value: Value, base: Value, offset: u64) {
        self.b
            .ins()
            .store(MemFlagsData::trusted(), value, base, offset as i32);
    }

    /// Record `code` as the call's status unless one is already recorded:
    /// the first refusal is the call's.
    fn status(&mut self, frame: Value, code: i64) {
        let flags = MemFlagsData::trusted();
        let at = frame::STATUS as i32;
        let before = self.b.ins().load(types::I8, flags, frame, at);
        let code = self.b.ins().iconst(types::I8, code);
        let first = self.b.ins().icmp_imm_s(IntCC::Equal, before, 0);
        let after = self.b.ins().select(first, code, before);
        self.b.ins().store(flags, after, frame, at);
    }

    fn provider(
        &mut self,
        name: &'static str,
        params: &[Ty],
        results: &[Ty],
        args: &[Value],
    ) -> Result<Option<Value>> {
        let values =
            self.calls
                .c_named(self.object, &mut self.b, name, None, params, results, args)?;
        Ok((!results.is_empty()).then(|| values[0]))
    }

    fn ret(&mut self, values: &[Value]) {
        self.signature.return_(&mut self.b, values, self.storage);
    }

    /// Answer every result with `value` and do nothing else.
    fn answer(&mut self, value: i64) {
        let values: Vec<_> = self
            .signature
            .results
            .iter()
            .map(|&t| self.b.ins().iconst(ty(t), value))
            .collect();
        self.ret(&values);
    }

    /// A stop the guest runtime would record: the component's fault, then
    /// the failure edge.
    fn fault(&mut self) {
        self.status_return(if self.calls.release_zstd {
            z::FAULT
        } else {
            FAULT
        });
    }
    fn status_return(&mut self, status: i64) {
        self.status(self.args[0], status);
        self.answer(1);
    }

    /// `hirsel_core_alloc(ctx, reserved, bytes, align, charge, overflow,
    /// kind) -> {pointer, requested, available}`: a block of exactly its
    /// charge from the host; null on refusal, with the status recorded.
    fn alloc(&mut self) -> Result<()> {
        let [frame, _, bytes, align, charge, overflow, _] = self.args[..] else {
            unreachable!("a service takes its row's parameters")
        };
        let zero = self.b.ins().iconst(types::I64, 0);
        let host = self.b.create_block();
        let fault = self.b.create_block();
        let sized = self.b.create_block();
        let call = self.b.create_block();
        let empty = self.b.create_block();
        let done = self.b.create_block();
        self.b.append_block_param(done, types::I64);
        self.b.ins().brif(overflow, host, &[], sized, &[]);
        self.b.switch_to_block(sized);
        let wide = self.b.ins().icmp(IntCC::UnsignedGreaterThan, bytes, charge);
        let aligned =
            self.b
                .ins()
                .icmp_imm_s(IntCC::UnsignedGreaterThan, align, frame::ALIGN as i64);
        let bad = self.b.ins().bor(wide, aligned);
        let fits = self.b.create_block();
        self.b.ins().brif(bad, fault, &[], fits, &[]);
        self.b.switch_to_block(fits);
        self.b.ins().brif(charge, call, &[], empty, &[]);
        self.b.switch_to_block(empty);
        let pinned = self.b.ins().iconst(types::I64, frame::ALIGN as i64);
        self.b.ins().jump(done, &[pinned.into()]);
        self.b.switch_to_block(call);
        let slot =
            self.b
                .create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3));
        let out = self.b.ins().stack_addr(types::I64, slot, 0);
        let state = self.word(frame, frame::STATE);
        let align = self.b.ins().iconst(types::I64, frame::ALIGN as i64);
        let refused = self
            .provider(ALLOC, &[P, U, U, P], &[K], &[state, charge, align, out])?
            .unwrap();
        let taken = self.b.create_block();
        self.b.ins().brif(refused, host, &[], taken, &[]);
        self.b.switch_to_block(taken);
        let pointer = self.word(out, 0);
        self.b.ins().jump(done, &[pointer.into()]);
        self.b.switch_to_block(host);
        self.status(frame, HOST_MEMORY);
        self.b.ins().jump(done, &[zero.into()]);
        self.b.switch_to_block(fault);
        self.status(frame, FAULT);
        self.b.ins().jump(done, &[zero.into()]);
        self.b.switch_to_block(done);
        let pointer = self.b.block_params(done)[0];
        self.ret(&[pointer, charge, zero]);
        Ok(())
    }

    /// Return a block to the host with the size its charge allocated.
    fn release(&mut self, frame: Value, pointer: Value, charge: Value) -> Result<()> {
        if self.calls.release_zstd {
            return self.refund(frame, pointer, charge);
        }
        let call = self.b.create_block();
        let done = self.b.create_block();
        self.b.ins().brif(charge, call, &[], done, &[]);
        self.b.switch_to_block(call);
        let state = self.word(frame, frame::STATE);
        let align = self.b.ins().iconst(types::I64, frame::ALIGN as i64);
        self.provider(FREE, &[P, P, U, U], &[], &[state, pointer, charge, align])?;
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(done);
        Ok(())
    }

    fn free_value(&mut self) -> Result<()> {
        let [frame, pointer, charge] = self.args[..] else {
            unreachable!("a service takes its row's parameters")
        };
        self.release(frame, pointer, charge)?;
        self.ret(&[]);
        Ok(())
    }

    /// `hirsel_core_zero_bytes(block, at, len)`: zero the range in place.
    fn zero_bytes(&mut self) -> Result<()> {
        let [_, at, len] = self.args[..] else {
            unreachable!("a service takes its row's parameters")
        };
        let byte = self.b.ins().iconst(types::I32, 0);
        let u32 = Ty::Scalar(Scalar::U32);
        self.provider("memset", &[P, u32, U], &[P], &[at, byte, len])?;
        self.ret(&[]);
        Ok(())
    }

    /// Lexicographic order of two byte ranges, a prefix first: -1, 0 or 1.
    fn compare_bytes(&mut self) {
        let [a, a_len, b, b_len] = self.args[..] else {
            unreachable!("a service takes its row's parameters")
        };
        let common = self.b.ins().umin(a_len, b_len);
        let head = self.b.create_block();
        self.b.append_block_param(head, types::I64);
        let body = self.b.create_block();
        let differ = self.b.create_block();
        let tail = self.b.create_block();
        let zero = self.b.ins().iconst(types::I64, 0);
        self.b.ins().jump(head, &[zero.into()]);
        self.b.switch_to_block(head);
        let i = self.b.block_params(head)[0];
        let more = self.b.ins().icmp(IntCC::UnsignedLessThan, i, common);
        self.b.ins().brif(more, body, &[], tail, &[]);
        self.b.switch_to_block(body);
        let flags = MemFlagsData::trusted();
        let x = self.b.ins().iadd(a, i);
        let x = self.b.ins().uload8(types::I32, flags, x, 0);
        let y = self.b.ins().iadd(b, i);
        let y = self.b.ins().uload8(types::I32, flags, y, 0);
        let next = self.b.ins().iadd_imm_s(i, 1);
        let same = self.b.ins().icmp(IntCC::Equal, x, y);
        self.b.ins().brif(same, head, &[next.into()], differ, &[]);
        self.b.switch_to_block(differ);
        let less = self.b.ins().icmp(IntCC::UnsignedLessThan, x, y);
        let order = self.order(less);
        self.ret(&[order]);
        self.b.switch_to_block(tail);
        let less = self.b.ins().icmp(IntCC::UnsignedLessThan, a_len, b_len);
        let greater = self.b.ins().icmp(IntCC::UnsignedGreaterThan, a_len, b_len);
        let order = self.order(less);
        let equal = self.b.ins().iconst(types::I8, 0);
        let any = self.b.ins().bor(less, greater);
        let order = self.b.ins().select(any, order, equal);
        self.ret(&[order]);
    }

    fn order(&mut self, less: Value) -> Value {
        let below = self.b.ins().iconst(types::I8, -1);
        let above = self.b.ins().iconst(types::I8, 1);
        self.b.ins().select(less, below, above)
    }

    /// `hirsel_core_release_buffer_enqueue(list, buffer, charge, payload,
    /// recipe, point)`: stage a buffer for the running drain.
    fn enqueue(&mut self) {
        let [list, buffer, charge, payload, recipe, point] = self.args[..] else {
            unreachable!("a service takes its row's parameters")
        };
        let none = self.b.ins().iconst(types::I64, 0);
        self.put(buffer, list, memory_layout::WORKLIST_NODE as u64);
        self.put(none, list, memory_layout::WORKLIST_DESCRIPTOR as u64);
        self.put(point, list, memory_layout::WORKLIST_POINT as u64);
        self.put(charge, list, frame::WORKLIST_CHARGE);
        self.put(payload, list, frame::WORKLIST_PAYLOAD);
        self.put(recipe, list, frame::WORKLIST_RECIPE);
        self.ret(&[]);
    }

    /// `hirsel_core_release_buffer(ctx, buffer, charge, carrier, recipe,
    /// site) -> failed`: clean the buffer's elements with its recipe, depth
    /// first through the buffers they stage, freeing each once its recipe
    /// finishes. At most `depth` buffers are suspended at once.
    fn release_buffer(&mut self, depth: u64) -> Result<()> {
        let [frame, buffer, charge, carrier, recipe, site] = self.args[..] else {
            unreachable!("a service takes its row's parameters")
        };
        let slots = depth
            .checked_mul(frame::SLOT_BYTES)
            .and_then(|bytes| u32::try_from(bytes).ok())
            .ok_or_else(|| error("the closed component's drain does not fit a frame"))?;
        let slots = self.b.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            slots.max(8),
            3,
        ));
        let list = self.b.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            frame::WORKLIST_BYTES as u32,
            3,
        ));
        let slots = self.b.ins().stack_addr(types::I64, slots, 0);
        let list = self.b.ins().stack_addr(types::I64, list, 0);
        let zero = self.b.ins().iconst(types::I64, 0);
        for offset in (0..frame::WORKLIST_BYTES).step_by(8) {
            self.put(zero, list, offset);
        }
        self.put(site, list, memory_layout::WORKLIST_SITE as u64);
        self.put(buffer, slots, frame::SLOT_BASE);
        self.put(carrier, slots, frame::SLOT_PAYLOAD);
        self.put(recipe, slots, frame::SLOT_RECIPE);
        self.put(zero, slots, frame::SLOT_CURSOR);
        self.put(charge, slots, frame::SLOT_SIZE);
        let recipe_signature = self
            .b
            .import_signature(abi::Signature::c(self.object, self.c_abi, &[P, P, P, P], &[B]).clif);
        let head = self.b.create_block();
        self.b.append_block_param(head, types::I64);
        let run = self.b.create_block();
        let finished = self.b.create_block();
        let yielded = self.b.create_block();
        let staged = self.b.create_block();
        let push = self.b.create_block();
        let fault = self.b.create_block();
        let done = self.b.create_block();
        let one = self.b.ins().iconst(types::I64, 1);
        self.b.ins().jump(head, &[one.into()]);

        self.b.switch_to_block(head);
        let top = self.b.block_params(head)[0];
        self.b.ins().brif(top, run, &[], done, &[]);

        self.b.switch_to_block(run);
        let index = self.b.ins().iadd_imm_s(top, -1);
        let offset = self.b.ins().imul_imm_s(index, frame::SLOT_BYTES as i64);
        let slot = self.b.ins().iadd(slots, offset);
        let code = self.word(slot, frame::SLOT_RECIPE);
        let payload = self.word(slot, frame::SLOT_PAYLOAD);
        let cursor = self.b.ins().iadd_imm_s(slot, frame::SLOT_CURSOR as i64);
        let call =
            self.b
                .ins()
                .call_indirect(recipe_signature, code, &[frame, payload, cursor, list]);
        let complete = self.b.inst_results(call)[0];
        self.b.ins().brif(complete, finished, &[], yielded, &[]);

        self.b.switch_to_block(finished);
        let base = self.word(slot, frame::SLOT_BASE);
        let size = self.word(slot, frame::SLOT_SIZE);
        self.release(frame, base, size)?;
        self.b.ins().jump(head, &[index.into()]);

        self.b.switch_to_block(yielded);
        let node = self.word(list, memory_layout::WORKLIST_NODE as u64);
        self.b.ins().brif(node, staged, &[], head, &[top.into()]);

        self.b.switch_to_block(staged);
        let descriptor = self.word(list, memory_layout::WORKLIST_DESCRIPTOR as u64);
        let full = self
            .b
            .ins()
            .icmp_imm_s(IntCC::UnsignedGreaterThanOrEqual, top, depth as i64);
        let refused = self.b.ins().icmp_imm_s(IntCC::NotEqual, descriptor, 0);
        let refused = self.b.ins().bor(full, refused);
        self.b.ins().brif(refused, fault, &[], push, &[]);

        self.b.switch_to_block(push);
        let offset = self.b.ins().imul_imm_s(top, frame::SLOT_BYTES as i64);
        let slot = self.b.ins().iadd(slots, offset);
        let staged_payload = self.word(list, frame::WORKLIST_PAYLOAD);
        let staged_recipe = self.word(list, frame::WORKLIST_RECIPE);
        let staged_charge = self.word(list, frame::WORKLIST_CHARGE);
        self.put(node, slot, frame::SLOT_BASE);
        self.put(staged_payload, slot, frame::SLOT_PAYLOAD);
        self.put(staged_recipe, slot, frame::SLOT_RECIPE);
        self.put(zero, slot, frame::SLOT_CURSOR);
        self.put(staged_charge, slot, frame::SLOT_SIZE);
        self.put(zero, list, memory_layout::WORKLIST_NODE as u64);
        let deeper = self.b.ins().iadd_imm_s(top, 1);
        self.b.ins().jump(head, &[deeper.into()]);

        // The blocks still suspended stay with the host, which frees every
        // block of a refused call.
        self.b.switch_to_block(fault);
        self.status(frame, FAULT);
        let failed = self.b.ins().iconst(types::I8, 1);
        self.ret(&[failed]);

        self.b.switch_to_block(done);
        let failed = self.b.ins().load(
            types::I8,
            MemFlagsData::trusted(),
            list,
            memory_layout::WORKLIST_FAILED as i32,
        );
        self.ret(&[failed]);
        Ok(())
    }
}

/// The root's closure parameters, in order, and the thunk each binds.
#[derive(Clone, Copy)]
enum Thunk {
    Admit,
    Emit,
    Mirror,
}
const THUNKS: [Thunk; 3] = [Thunk::Admit, Thunk::Emit, Thunk::Mirror];

/// `hirsel_data_decode_component(call, ret)`: build the frame and the
/// root's arguments on this stack, call the root, and settle `ret`. A call
/// that stops without returning answers its recorded status, or a fault.
fn entry(
    object: &mut ObjectModule,
    tables: &Tables<'_>,
    component: &Component,
    observer: &impl profile::Observer,
    scratch: &mut Compilation,
) -> Result<()> {
    let input = tables.input;
    let root = &input.functions[component.root.index()];
    let core = &input.signatures[root.signature.index()];
    let public = &tables.signatures[root.signature.index()];
    let wrong = || {
        error(format!(
            "the closed component's root is not (plan, ops, input, limits, key, execute, admit, emit, mirror) -> Settled: {}",
            public.clif
        ))
    };
    let shape: Vec<_> = public.clif.params.iter().map(|p| p.value_type).collect();
    let mut expected = vec![types::I64; 11];
    expected[6] = types::I8;
    if shape != expected || public.indirect || public.dest || core.params.len() != 9 {
        return Err(wrong());
    }
    let returned: Vec<_> = public.clif.returns.iter().map(|r| r.value_type).collect();
    let (status_at, steps_at) = match returned[..] {
        [types::I8, types::I64, types::I8] => (0, 1),
        [types::I64, types::I8, types::I8] => (1, 0),
        _ => return Err(wrong()),
    };
    let mut thunks = Vec::new();
    for (k, thunk) in THUNKS.into_iter().enumerate() {
        let callable = core.params[6 + k]
            .row()
            .and_then(|t| match &input.types[t.index()].body {
                hirsel_core_layout::Body::Record(fields) => match fields[..] {
                    [
                        hirsel_core_layout::Field {
                            ty: hirsel_core_layout::FieldTy::ScopedFn(g),
                            ..
                        },
                    ] => Some(g.index()),
                    _ => None,
                },
                _ => None,
            })
            .ok_or_else(wrong)?;
        let signature = &tables.signatures[callable];
        let id = object
            .declare_function(
                &format!("{SERVICE}thunk.{k}"),
                Linkage::Local,
                &signature.clif,
            )
            .map_err(error)?;
        define_thunk(object, tables, observer, scratch, thunk, signature, id)?;
        thunks.push(id);
    }

    let mut signature = object.make_signature();
    signature.params.push(AbiParam::new(types::I64));
    signature.params.push(AbiParam::new(types::I64));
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
    let [call, ret] = b.block_params(start)[..] else {
        unreachable!("the entry takes the call and its return")
    };
    let flags = MemFlagsData::trusted();
    let slot = |b: &mut FunctionBuilder<'_>, bytes: u32| {
        let slot =
            b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, bytes, 3));
        b.ins().stack_addr(types::I64, slot, 0)
    };
    let f = slot(&mut b, frame::FRAME_BYTES as u32);
    let zero = b.ins().iconst(types::I64, 0);
    for offset in (0..frame::FRAME_BYTES).step_by(8) {
        b.ins().store(flags, zero, f, offset as i32);
    }
    let state = b.ins().load(types::I64, flags, call, CALL_STATE);
    b.ins().store(flags, state, f, frame::STATE as i32);
    b.ins().store(flags, ret, f, frame::RETURN as i32);
    let sp = b.ins().get_stack_pointer(types::I64);
    let budget = frame::STACK_BUDGET as i64;
    let low = b.ins().icmp_imm_s(IntCC::UnsignedLessThan, sp, budget);
    let limit = b.ins().iadd_imm_s(sp, -budget);
    let limit = b.ins().select(low, zero, limit);
    b.ins().store(flags, limit, f, frame::STACK_LIMIT as i32);
    let lists = slot(&mut b, 3 * LIST_BYTES);
    let mut args = vec![f];
    for (k, at) in CALL_BYTES.into_iter().enumerate() {
        let data = b.ins().load(types::I64, flags, call, at);
        let len = b.ins().load(types::I64, flags, call, at + 8);
        let list = b.ins().iadd_imm_s(lists, (k as u32 * LIST_BYTES) as i64);
        b.ins().store(flags, data, list, 0);
        b.ins().store(flags, len, list, 8);
        b.ins().store(flags, len, list, 16);
        args.push(list);
    }
    args.push(b.ins().iadd_imm_s(call, CALL_LIMITS));
    args.push(b.ins().iadd_imm_s(call, CALL_KEY));
    args.push(b.ins().load(types::I8, flags, call, CALL_EXECUTE));
    let closures = slot(&mut b, 16 * THUNKS.len() as u32);
    for (k, &thunk) in thunks.iter().enumerate() {
        let reference = object.declare_func_in_func(thunk, b.func);
        let code = b.ins().func_addr(types::I64, reference);
        let closure = b.ins().iadd_imm_s(closures, 16 * k as i64);
        b.ins().store(flags, code, closure, 0);
        b.ins().store(flags, f, closure, 8);
        args.push(closure);
    }
    args.push(zero);
    let reference = object.declare_func_in_func(tables.functions[component.root.index()], b.func);
    let called = b.ins().call(reference, &args);
    let results = b.inst_results(called).to_vec();
    let sticky = b.ins().load(types::I8, flags, f, frame::STATUS as i32);
    let stopped = b.ins().bor(results[2], sticky);
    let stop = b.create_block();
    let settle = b.create_block();
    let done = b.create_block();
    b.append_block_param(done, types::I8);
    b.append_block_param(done, types::I64);
    b.ins().brif(stopped, stop, &[], settle, &[]);
    b.switch_to_block(stop);
    let fault = b.ins().iconst(types::I8, FAULT);
    let recorded = b.ins().icmp_imm_s(IntCC::NotEqual, sticky, 0);
    let status = b.ins().select(recorded, sticky, fault);
    let steps = b.ins().load(types::I64, flags, f, frame::STEPS as i32);
    b.ins().jump(done, &[status.into(), steps.into()]);
    b.switch_to_block(settle);
    b.ins()
        .jump(done, &[results[status_at].into(), results[steps_at].into()]);
    b.switch_to_block(done);
    let [status, steps] = b.block_params(done)[..] else {
        unreachable!("the settled block takes a status and the steps")
    };
    b.ins().store(flags, status, ret, RETURN_STATUS);
    b.ins().store(flags, steps, ret, RETURN_STEPS);
    b.ins().return_(&[]);
    b.seal_all_blocks();
    b.finalize(object.target_config());
    tables.define(observer, object, id, context)
}

/// A closure the root calls back through, under the closure call ABI
/// `(ctx, env, params.., site) -> (results.., status)`; its environment is
/// the frame.
fn define_thunk(
    object: &mut ObjectModule,
    tables: &Tables<'_>,
    observer: &impl profile::Observer,
    scratch: &mut Compilation,
    thunk: Thunk,
    signature: &abi::Signature,
    id: cranelift_module::FuncId,
) -> Result<()> {
    let mut s = Service::new(object, tables, scratch, signature);
    if s.storage.is_some() || signature.dest {
        return Err(error("a component closure returns through memory"));
    }
    let frame = s.args[1];
    let flags = MemFlagsData::trusted();
    let mut params = Vec::new();
    let mut parts = s.args[2..s.args.len() - 1].iter().copied();
    for record in &signature.param_records[1..] {
        if let Some(record) = *record {
            let fields: Vec<_> = parts.by_ref().take(record.fields().len()).collect();
            let at = abi::record_place(&mut s.b, record, 8);
            abi::store_record(&mut s.b, record, at, &fields);
            params.push(at);
        } else {
            params.push(parts.next().unwrap());
        }
    }
    let ok = s.b.ins().iconst(types::I8, 0);
    let answer = match (thunk, &params[..]) {
        (Thunk::Admit, &[n]) => {
            let state = s.word(frame, frame::STATE);
            let ret = s.word(frame, frame::RETURN);
            let capacity = s.b.ins().iadd_imm_s(ret, RETURN_CAPACITY);
            let refused = s
                .provider(ADMIT, &[P, U, P], &[K], &[state, n, capacity])?
                .unwrap();
            Some(s.b.ins().icmp_imm_s(IntCC::Equal, refused, 0))
        }
        (Thunk::Emit, &[bytes, align, charge, graph, parent, offset]) => {
            let block = s.b.create_sized_stack_slot(StackSlotData::new(
                StackSlotKind::ExplicitSlot,
                BLOCK_BYTES,
                3,
            ));
            let block = s.b.ins().stack_addr(types::I64, block, 0);
            let data = s.word(bytes, 0);
            let len = s.word(bytes, 8);
            for (value, at) in [
                (data, 0),
                (len, 8),
                (align, 16),
                (charge, 24),
                (parent, 40),
                (offset, 48),
            ] {
                s.put(value, block, at);
            }
            s.b.ins().store(flags, graph, block, 32);
            let state = s.word(frame, frame::STATE);
            let refused = s.provider(BLOCK, &[P, P], &[K], &[state, block])?.unwrap();
            Some(s.b.ins().icmp_imm_s(IntCC::Equal, refused, 0))
        }
        (Thunk::Mirror, &[steps]) => {
            s.put(steps, frame, frame::STEPS);
            None
        }
        _ => return Err(error("a component closure has an unexpected signature")),
    };
    let values: Vec<_> = answer.into_iter().chain([ok]).collect();
    if values.len() != signature.results.len() {
        return Err(error("a component closure has an unexpected signature"));
    }
    s.ret(&values);
    s.finish();
    tables.define(observer, object, id, &mut scratch.codegen)
}

#[cfg(test)]
mod tests;
