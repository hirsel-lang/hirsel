use hirsel_core_ir::{
    AddressBase, AddressId, AddressInfo, Arg, Block, Body, CallId, CallSite, Callee, CarrierKind,
    FuncId, Inst, Loan, Module, Param, PlaceTy, Pointee, PoolRange, ReadMode, Result_, RtOp,
    Scalar, SeqWord, Signature, SlotId, Static, StaticId, Step, Terminator, Ty, TypeId, ValueId,
};
use hirsel_core_layout::{Carried, Field, FieldTy, Repr, Shape};
use std::sync::Arc;

pub(crate) fn address(
    body: &mut Body,
    base: AddressBase,
    ty: PlaceTy,
    steps: &[Step],
) -> AddressId {
    let address = AddressId(body.addresses.len() as u32);
    body.addresses.push(AddressInfo {
        base,
        steps: PoolRange::push(&mut body.pools.steps, steps.iter().copied()),
        ty,
    });
    body.insts.push(Inst::Address {
        address,
        fail: None,
    });
    address
}

pub(crate) fn finish(module: &mut Module, entry: FuncId, mut body: Body, inputs: u32) {
    body.blocks.push(Block {
        params: PoolRange::push(&mut body.pools.values, (0..inputs).map(ValueId)),
        insts: PoolRange::new(0, body.insts.len() as u32),
        decision: false,
        anchor: None,
    });
    body.inst_anchors.resize(body.insts.len(), None);
    body.terminators.push(Terminator::Return(PoolRange::EMPTY));
    module.functions[entry.index()].body = Some(body);
}

pub fn install(module: &mut Module, entry: FuncId, bytes: Vec<u8>) {
    let dest = module.signatures[module.functions[entry.index()].signature.index()]
        .dest
        .unwrap();
    let result = module.intern_pointee(Pointee::Place(PlaceTy::Declared(dest)));
    let field = FieldTy::Seq(Box::new(FieldTy::Scalar(Scalar::U8)));
    let storage = module.intern_pointee(Pointee::Storage(field.clone()));
    let data = StaticId(module.statics.len() as u32);
    let len = bytes.len() as u64;
    module.statics.push(Static::Bytes { align: 1, bytes });
    let row = TypeId(module.types.len() as u32);
    module.types.push(Arc::new(Shape {
        name: "$startup_literal".into(),
        repr: Repr::Own,
        carried: Carried::Address,
        body: hirsel_core_layout::Body::Record(vec![Field {
            name: "bytes".into(),
            ty: field,
        }]),
        presentation: Default::default(),
        finalizer: None,
        clone: None,
        codec: None,
        key_codec: None,
        held: None,
        send: true,
        grant: 0,
    }));
    let word = Ty::Scalar(Scalar::U64);
    let ptr = Ty::Ptr(storage);
    let mut body = Body::default();
    body.values = vec![Ty::Ptr(result), ptr, word, ptr, word];
    body.slots.push(PlaceTy::Declared(row));
    let slot = SlotId(0);
    body.insts.push(Inst::Step { fail: None });
    body.insts.push(Inst::StorageLive { slot });
    let source = address(
        &mut body,
        AddressBase::Slot(slot),
        PlaceTy::Declared(row),
        &[],
    );
    body.insts.push(Inst::Carrier {
        to: source,
        kind: CarrierKind::Static { data, len },
    });
    let from = address(
        &mut body,
        AddressBase::Address(source),
        PlaceTy::Value(ptr),
        &[Step::Seq(SeqWord::Data)],
    );
    body.insts.push(Inst::Read {
        result: ValueId(1),
        address: from,
        mode: ReadMode::Bits,
    });
    body.insts.push(Inst::Const {
        result: ValueId(2),
        bits: len,
    });
    let signature = module.intern_signature(Signature::new(
        vec![
            Param::Borrow {
                pt: storage,
                loan: Loan::View,
            },
            Param::Value(word),
        ],
        vec![Result_::Own(storage), Result_::Value(word)],
        None,
    ));
    body.calls.push(CallSite {
        callee: Callee::Runtime(RtOp::StaticFrozen),
        signature,
        args: PoolRange::push(
            &mut body.pools.args,
            [Arg::Value(ValueId(1)), Arg::Value(ValueId(2))],
        ),
        results: PoolRange::push(&mut body.pools.values, [ValueId(3), ValueId(4)]),
        fail: None,
        cold: false,
    });
    body.insts.push(Inst::Call { call: CallId(0) });
    body.insts.push(Inst::StorageDead { slot });
    for (index, value) in [3, 4, 2].into_iter().enumerate() {
        let ty = body.values[value];
        let to = address(
            &mut body,
            AddressBase::Value(ValueId(0)),
            PlaceTy::Value(ty),
            &[Step::Field(0), Step::Field(index as u32)],
        );
        body.insts.push(Inst::Store {
            address: to,
            value: ValueId(value as u32),
        });
    }
    finish(module, entry, body, 1);
}

#[test]
fn emitted_frozen_configuration_has_no_user_calls_and_returns_exact_bytes() {
    let mut m = hirsel_core_ir::text::parse(
        r#"core v1
type t0 = own "FrozenBytes" send held frozen_bytes { bytes: frozen_bytes }
sig g0 = () -> () dest t0
inst n0 = app@1/main/startup [] []
fn f0 = n0 g0 {
b0(v0: ptr(place t0)):
  unreachable
}
"#,
    )
    .unwrap();
    let bytes = vec![0, 0, 0, 0];
    install(&mut m, FuncId(0), bytes.clone());
    hirsel_core_ir::wf::module(&m)
        .unwrap_or_else(|e| panic!("{e}\n{}", hirsel_core_ir::text::print(&m)));
    let result = super::evaluate_startup_frozen_bytes(&m, FuncId(0), Default::default()).unwrap();
    assert_eq!(result.bytes, bytes);
}
