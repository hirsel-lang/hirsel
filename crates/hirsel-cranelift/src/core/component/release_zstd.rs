//! The private streaming codec entry. The host checks a live token against
//! its allocation ledger before entry. The token also identifies its original
//! address and owner. No user pointer reaches the typed root before validation.
use super::*;
use hirsel_core_layout::{Body as ShapeBody, Field, FieldTy, Layout, RecipeRow, Tag, TypeRef};
use std::mem::{offset_of, size_of};
use z::{Call, Reply};

const ROOT: &str = "hirsel.ai/release_zstd@1/component/component";
const CHUNK: i64 = 131072;

struct Shape {
    bytes: u64,
    codec: usize,
    at: u64,
    tag: Tag,
    result: [u64; 5],
}

fn shape(input: &c::Module, layouts: &[RecipeRow], root: FuncId) -> Option<Shape> {
    let f = input.functions.get(root.index())?;
    if input
        .instances
        .get(f.instance.index())?
        .definition
        .to_string()
        != ROOT
        || f.pack_export
        || f.body.is_none()
    {
        return None;
    }
    let sig = input.signatures.get(f.signature.index())?;
    let state = sig.params.first()?.row()?;
    let bytes = sig.params.get(1)?.row()?;
    let settled = sig.dest?;
    let address = |id, loan| Param::Address {
        place: PlaceTy::Declared(id),
        loan,
    };
    if *sig
        != c::Signature::new(
            vec![
                address(state, Loan::Mut),
                address(bytes, Loan::View),
                address(bytes, Loan::Mut),
                Param::Value(Ty::Scalar(Scalar::U32)),
                Param::Value(U),
                Param::Value(U),
                Param::Value(U),
            ],
            vec![],
            Some(settled),
        )
    {
        return None;
    }
    let fixed = |i: usize| match &layouts.get(i)?.layout {
        Layout::Fixed(f) if f.align == 8 => Some(f),
        _ => None,
    };
    let record = |id: TypeId, name: &str| {
        let row = input.types.get(id.index())?;
        let ShapeBody::Record(fields) = &row.body else {
            return None;
        };
        if row.name != name || row.finalizer.is_some() {
            return None;
        }
        Some((fields.as_slice(), fixed(id.index())?))
    };
    let (list, l) = record(bytes, "core@1/core/List[u8]")?;
    if l.size != u64::from(LIST_BYTES)
        || l.offsets != [vec![0]]
        || list
            != [Field {
                name: "items".into(),
                ty: FieldTy::Seq(Box::new(FieldTy::Scalar(Scalar::U8))),
            }]
    {
        return None;
    }
    let (session, s) = record(state, "hirsel.ai/release_zstd@1/component/Session")?;
    let FieldTy::Inline(codec) = session.first()?.ty else {
        return None;
    };
    let scalar = |name: &str, t| Field {
        name: name.into(),
        ty: FieldTy::Scalar(t),
    };
    use Scalar::{U32, U64};
    if session
        != [
            Field {
                name: "codec".into(),
                ty: FieldTy::Inline(codec),
            },
            scalar("size", U64),
            scalar("maximum", U64),
            scalar("consumed", U64),
            scalar("produced", U64),
            scalar("phase", U32),
            scalar("wire_limit", U64),
            scalar("plain_limit", U64),
        ]
    {
        return None;
    }
    let row = input.types.get(codec.index())?;
    let ShapeBody::Variant(cases) = &row.body else {
        return None;
    };
    let [empty, decode, encode] = cases.as_slice() else {
        return None;
    };
    if row.name != "hirsel.ai/release_zstd@1/component/Codec"
        || empty.name != "Empty"
        || !empty.fields.is_empty()
        || row.finalizer.is_some()
    {
        return None;
    }
    for (case, name, payload) in [
        (decode, "Decode", "std@1/zstd/Decoder"),
        (encode, "Encode", "std@1/zstd/Encoder"),
    ] {
        let [
            Field {
                ty: FieldTy::Inline(t),
                ..
            },
        ] = case.fields.as_slice()
        else {
            return None;
        };
        if case.name != name || input.types.get(t.index())?.name != payload {
            return None;
        }
    }
    let (result, r) = record(settled, "hirsel.ai/release_zstd@1/component/Settled")?;
    if result
        != [
            scalar("consumed", U64),
            scalar("produced", U64),
            scalar("size", U64),
            scalar("status", U32),
            scalar("detail", U32),
        ]
        || r.size != 32
    {
        return None;
    }
    let tag = fixed(codec.index())?.tag?;
    hirsel_core_layout::case_word(&tag, 0)?;
    Some(Shape {
        bytes: s.size.checked_add(z::SESSION)?,
        at: s.offsets[0][0],
        tag,
        codec: codec.index(),
        result: r.offsets[0].as_slice().try_into().ok()?,
    })
}

pub(super) fn validate(
    input: &c::Module,
    layouts: &[RecipeRow],
    root: FuncId,
    target: Target,
) -> Result<()> {
    match target {
        Target::X86_64Linux | Target::Aarch64Linux | Target::Aarch64Darwin => {}
        Target::Aarch64Ios | Target::Aarch64IosSim => {
            return Err(unsupported("unsupported release_zstd/1 target"));
        }
    }
    if hirsel_core_layout::compute(&input.types).as_deref() != Ok(layouts) {
        return Err(error("release_zstd/1 requires the checked native layouts"));
    }
    let shape = shape(input, layouts, root)
        .ok_or_else(|| error("invalid release_zstd/1 signature or codec layout"))?;
    let depth = frame::Depths::new(&input.types, layouts).of(TypeRef(shape.codec as u32));
    if depth != Ok(0)
        || !z::owns_storage(&input.types, TypeRef(shape.codec as u32))
        || shape.bytes > i32::MAX as u64
    {
        return Err(error(
            "release_zstd/1 requires bounded terminal codec cleanup",
        ));
    }
    Ok(())
}

pub(super) fn entry(
    object: &mut ObjectModule,
    tables: &Tables<'_>,
    component: &Component,
    observer: &impl profile::Observer,
    scratch: &mut Compilation,
) -> Result<()> {
    let shape = shape(tables.input, tables.layouts, component.root)
        .ok_or_else(|| error("invalid release_zstd/1 layout"))?;
    let drop = tables.glues.drops[shape.codec].ok_or_else(|| error("missing codec cleanup"))?;
    let sig = &tables.signatures[tables.input.functions[component.root.index()]
        .signature
        .index()];
    if !sig.dest
        || sig.indirect
        || sig.param_records.iter().any(Option::is_some)
        || sig.results != [K]
    {
        return Err(error("release_zstd/1 needs a direct destination"));
    }
    let signature = abi::Signature::c(object, tables.c_abi, &[P, P], &[]);
    let id = object
        .declare_function(ZSTD, Linkage::Export, &signature.clif)
        .map_err(error)?;
    let mut s = Service::new(object, tables, scratch, &signature);
    s.stream(&shape, tables.functions[component.root.index()], drop)?;
    s.finish();
    tables.define(observer, object, id, &mut scratch.codegen)
}

impl Service<'_, '_, '_> {
    fn slot(&mut self, n: u32) -> Value {
        let slot =
            self.b
                .create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, n, 3));
        self.b.ins().stack_addr(types::I64, slot, 0)
    }
    fn clear(&mut self, dst: Value, bytes: Value) -> Result<()> {
        let zero = self.b.ins().iconst(types::I32, 0);
        self.provider(
            "memset",
            &[P, Ty::Scalar(Scalar::U32), U],
            &[P],
            &[dst, zero, bytes],
        )?;
        Ok(())
    }
    fn reject_if(&mut self, bad: Value, fail: ir::Block) {
        let pass = self.b.create_block();
        self.b.ins().brif(bad, fail, &[], pass, &[]);
        self.b.switch_to_block(pass);
    }
    fn require_same(&mut self, a: Value, b: Value, fail: ir::Block) {
        let bad = self.b.ins().icmp(IntCC::NotEqual, a, b);
        self.reject_if(bad, fail);
    }
    fn stream(
        &mut self,
        shape: &Shape,
        root: cranelift_module::FuncId,
        drop: cranelift_module::FuncId,
    ) -> Result<()> {
        let [call, reply] = self.args[..] else {
            unreachable!("the private entry takes exactly Call and Reply pointers")
        };
        let flags = MemFlagsData::trusted();
        let zero = self.icon(0);
        let empty = self.icon(frame::ALIGN);
        let f = self.slot(z::FRAME_BYTES as u32);
        for at in (0..z::FRAME_BYTES).step_by(8) {
            self.put(zero, f, at);
        }
        for at in (0..size_of::<Reply>()).step_by(8) {
            self.put(zero, reply, at as u64);
        }
        macro_rules! field {
            ($name:ident) => {
                self.word(call, offset_of!(Call, $name) as u64)
            };
        }
        let owner = field!(owner);
        let session = field!(session);
        let work = field!(work_left);
        let op = self
            .b
            .ins()
            .load(types::I32, flags, call, offset_of!(Call, op) as i32);
        let reserved =
            self.b
                .ins()
                .load(types::I32, flags, call, offset_of!(Call, reserved) as i32);
        self.put(owner, f, frame::STATE);
        self.lend(f, work);
        let sp = self.b.ins().get_stack_pointer(types::I64);
        let limit = self.b.ins().iadd_imm_s(sp, -(frame::STACK_BUDGET as i64));
        self.put(limit, f, frame::STACK_LIMIT);
        let invalid = self.b.create_block();
        let capacity = self.b.create_block();
        let stopped = self.b.create_block();
        let done = self.b.create_block();
        let status = self.b.append_block_param(done, types::I32);
        let close = self.b.ins().icmp_imm_s(IntCC::Equal, op, z::CLOSE);
        let closed = self.b.ins().iconst(types::I32, z::CLOSED);
        let none = self.b.ins().icmp_imm_s(IntCC::Equal, owner, 0);
        self.reject_if(none, invalid);
        self.reject_if(reserved, invalid);
        let index = self.b.ins().iadd_imm_s(op, -1);
        let bad = self
            .b
            .ins()
            .icmp_imm_s(IntCC::UnsignedGreaterThan, index, z::CLOSE - 1);
        self.reject_if(bad, invalid);
        let len = field!(len);
        let cap = field!(cap);
        let src = field!(src);
        let dst = field!(dst);
        for n in [len, cap] {
            let large = self
                .b
                .ins()
                .icmp_imm_s(IntCC::UnsignedGreaterThan, n, CHUNK);
            self.reject_if(large, invalid);
        }
        let src = self.b.ins().select(len, src, empty);
        let dst = self.b.ins().select(cap, dst, empty);
        for ptr in [src, dst] {
            let null = self.b.ins().icmp_imm_s(IntCC::Equal, ptr, 0);
            self.reject_if(null, invalid);
        }
        let opening = self
            .b
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThanOrEqual, op, 2);
        let opening = self.b.ins().uextend(types::I64, opening);
        self.put(opening, f, z::OPENING);
        self.put(src, f, z::INPUT);
        self.put(dst, f, z::OUTPUT);
        let size = self.icon(shape.bytes);
        let existing = self.b.create_block();
        let fresh = self.b.create_block();
        let ready = self.b.create_block();
        let token = self.b.append_block_param(ready, types::I64);
        self.b.ins().brif(session, existing, &[], fresh, &[]);
        self.b.switch_to_block(existing);
        let saved = self.word(session, z::OWNER);
        self.require_same(saved, owner, invalid);
        let original = self.word(session, z::SELF);
        self.require_same(original, session, invalid);
        self.b.ins().jump(ready, &[session.into()]);
        self.b.switch_to_block(fresh);
        let open = self.b.create_block();
        self.b.ins().brif(close, done, &[closed.into()], open, &[]);
        self.b.switch_to_block(open);
        let late = self.b.ins().icmp_imm_s(IntCC::UnsignedGreaterThan, op, 2);
        self.reject_if(late, invalid);
        let out = self.slot(8);
        let failed = self
            .provider(
                limits::ALLOCATE,
                &[P, U, U, P],
                &[K],
                &[owner, size, empty, out],
            )?
            .unwrap();
        self.reject_if(failed, capacity);
        let new = self.word(out, 0);
        let null = self.b.ins().icmp_imm_s(IntCC::Equal, new, 0);
        self.reject_if(null, capacity);
        self.clear(new, size)?;
        self.put(owner, new, z::OWNER);
        self.put(new, new, z::SELF);
        let unbounded = self.icon(u64::MAX);
        self.put(unbounded, new, z::ROOT);
        let codec = self.b.ins().iadd_imm_s(new, (z::SESSION + shape.at) as i64);
        case::set_case(&mut self.b, &shape.tag, 0, codec, flags);
        self.b.ins().jump(ready, &[new.into()]);
        self.b.switch_to_block(ready);
        self.put(token, f, z::TOKEN);
        let payer = self.b.ins().iadd_imm_s(token, z::ROOT as i64);
        self.put(payer, f, z::CURRENT);
        let state = self.b.ins().iadd_imm_s(token, z::SESSION as i64);
        let destroy = self.b.create_block();
        let run = self.b.create_block();
        self.b.ins().brif(close, destroy, &[], run, &[]);
        self.b.switch_to_block(destroy);
        let addr = self.b.ins().iadd_imm_s(state, shape.at as i64);
        let saved = abi::install_context(&mut self.b, f);
        let glue = self.object.declare_func_in_func(drop, self.b.func);
        let drop_call = self.b.ins().call(glue, &[addr, zero]);
        let failed = self.b.inst_results(drop_call)[0];
        self.b.ins().set_pinned_reg(saved);
        self.reject_if(failed, stopped);
        let sticky = self.word(f, frame::STATUS);
        self.reject_if(sticky, stopped);
        let room = self.word(payer, 0);
        let outstanding = self.b.ins().icmp_imm_s(IntCC::NotEqual, room, -1);
        self.reject_if(outstanding, stopped);
        self.provider(
            limits::RELEASE,
            &[P, P, U, U],
            &[],
            &[owner, token, size, empty],
        )?;
        self.b.ins().jump(done, &[closed.into()]);
        self.b.switch_to_block(run);
        let input = self.slot(LIST_BYTES);
        let output = self.slot(LIST_BYTES);
        for (carrier, data, n, c) in [(input, src, len, len), (output, dst, zero, cap)] {
            self.put(data, carrier, 0);
            self.put(n, carrier, 8);
            self.put(c, carrier, 16);
        }
        let pledge = field!(pledge);
        let wire = field!(wire_limit);
        let plain = field!(plain_limit);
        let result = self.slot(32);
        let reference = self.object.declare_func_in_func(root, self.b.func);
        let called = self.b.ins().call(
            reference,
            &[
                f, result, state, input, output, op, pledge, wire, plain, zero,
            ],
        );
        let failed = self.b.inst_results(called)[0];
        self.reject_if(failed, stopped);
        let sticky = self.word(f, frame::STATUS);
        self.reject_if(sticky, stopped);
        let current = self.word(f, z::CURRENT);
        self.require_same(current, payer, stopped);
        for (carrier, at, value) in [
            (input, 0, src),
            (input, 8, len),
            (input, 16, len),
            (output, 0, dst),
            (output, 16, cap),
        ] {
            let actual = self.word(carrier, at);
            self.require_same(actual, value, stopped);
        }
        let [used, produced, size, code, detail] = shape.result;
        let used = self.word(result, used);
        let produced = self.word(result, produced);
        let size = self.word(result, size);
        let code = self.b.ins().load(types::I32, flags, result, code as i32);
        let detail = self.b.ins().load(types::I32, flags, result, detail as i32);
        let initialized = self.word(output, 8);
        let failed = self
            .b
            .ins()
            .icmp_imm_s(IntCC::UnsignedGreaterThanOrEqual, code, 16);
        let commit = self.b.ins().select(failed, zero, initialized);
        self.require_same(commit, produced, stopped);
        for (n, bound) in [(used, len), (initialized, cap)] {
            let over = self.b.ins().icmp(IntCC::UnsignedGreaterThan, n, bound);
            self.reject_if(over, stopped);
        }
        let used = self.b.ins().select(failed, zero, used);
        let size = self.b.ins().select(failed, zero, size);
        self.put(token, reply, offset_of!(Reply, session) as u64);
        self.put(used, reply, offset_of!(Reply, consumed) as u64);
        self.put(produced, reply, offset_of!(Reply, produced) as u64);
        self.put(size, reply, offset_of!(Reply, size) as u64);
        self.put(detail, reply, offset_of!(Reply, detail) as u64);
        self.b.ins().jump(done, &[code.into()]);
        for (block, code) in [(invalid, z::CONTRACT), (capacity, z::CAPACITY)] {
            self.b.switch_to_block(block);
            let code = self.b.ins().iconst(types::I32, code);
            self.b.ins().jump(done, &[code.into()]);
        }
        self.b.switch_to_block(stopped);
        let sticky = self
            .b
            .ins()
            .uload8(types::I32, flags, f, frame::STATUS as i32);
        let fault = self.b.ins().iconst(types::I32, z::FAULT);
        let code = self.b.ins().select(sticky, sticky, fault);
        self.b.ins().jump(done, &[code.into()]);
        self.b.switch_to_block(done);
        let left = self.remaining(f);
        let spent = self.b.ins().isub(work, left);
        self.put(spent, reply, offset_of!(Reply, work_used) as u64);
        self.put(status, reply, offset_of!(Reply, status) as u64);
        self.ret(&[]);
        Ok(())
    }
}
