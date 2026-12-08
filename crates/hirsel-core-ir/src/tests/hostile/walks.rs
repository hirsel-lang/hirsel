//! Hostile modules for the refusals of `wf/`'s walks and checks beside `wf.rs`.

use super::*;

const ADMISSION: &str = include_str!("../../../samples/admission.core");
const CLEANUP: &str = include_str!("../../../samples/cleanup.core");
const SEQ_CHAIN: &str = include_str!("../../../samples/seq-chain.core");

/// The first step of a body's pool that `pick` accepts, and the body that holds it.
fn step(m: &mut Module, pick: impl Fn(&Body, &Step) -> bool) -> (&mut Body, usize) {
    for b in m.functions.iter_mut().filter_map(|f| f.body.as_mut()) {
        if let Some(i) = b.pools.steps.iter().position(|s| pick(b, s)) {
            return (b, i);
        }
    }
    panic!("the sample has no such step")
}

/// Sets the constant that defines `v` to `bits`.
fn set(b: &mut Body, v: ValueId, bits: u64) {
    for x in &mut b.insts {
        if let Inst::Const { result, bits: old } = x
            && *result == v
        {
            *old = bits;
            return;
        }
    }
    panic!("v{} is no constant", v.0)
}

/// Adds pointee `p` to the module's rows.
fn pointee(m: &mut Module, p: Pointee) {
    m.pointees.push(p);
}

const PACKETS: &str = include_str!("../../../samples/packet-pointers.core");
const CUSTODY: &str = include_str!("../../../samples/custody.core");

pub(super) const MUTATIONS: &[(&str, &str, fn(&mut Module))] = &[
    ("index is not an integer", SEQ_CHAIN, |m| {
        let (b, i) = step(m, |_, s| matches!(s, Step::Index(_)));
        b.pools.steps[i] = Step::Index(fresh(b, BOOL));
    }),
    // Constants.
    ("does not fit its type", ARITH, |m| {
        let result = fresh(body(m), BOOL);
        prepend(m, Inst::Const { result, bits: 2 });
    }),
    ("is a NaN other than the canonical one", ARITH, |m| {
        let result = fresh(body(m), Ty::Scalar(Scalar::F64));
        prepend(
            m,
            Inst::Const {
                result,
                bits: 0x7ff8_0000_0000_0001,
            },
        );
    }),
    // Descriptors.
    ("unknown type", CALLS, |m| {
        let spawn = Some(SpawnTypes {
            x: TypeId(9999),
            r: TypeId(0),
        });
        first!(m, b, Inst::DescriptorRef { spawn: s, .. } => *s = spawn)
    }),
    (
        "bad descriptor reference",
        CALLS,
        |m| first!(m, b, Inst::DescriptorRef { identity, .. } => *identity = StaticId(9999)),
    ),
    // Pointee and signature rows.
    ("unknown type", BRANCH, |m| {
        pointee(m, Pointee::Place(PlaceTy::Declared(TypeId(9999))))
    }),
    ("unknown pointee", BRANCH, |m| {
        pointee(m, Pointee::Place(PlaceTy::Value(Ty::Ptr(PtRef(9999)))))
    }),
    ("unknown env type", BRANCH, |m| {
        pointee(m, Pointee::Env(TypeId(9999)))
    }),
    ("invalid storage pointee form", BRANCH, |m| {
        pointee(m, Pointee::Storage(FieldTy::Scalar(Scalar::U64)))
    }),
    ("unknown static", BRANCH, |m| {
        pointee(m, Pointee::Static(StaticId(9999)))
    }),
    ("unknown signature", BRANCH, |m| {
        pointee(m, Pointee::Function(SigId(9999)))
    }),
    ("g0: unknown type", BRANCH, |m| {
        m.signatures[0].params.push(Param::Address {
            place: PlaceTy::Declared(TypeId(9999)),
            loan: Loan::View,
        })
    }),
    ("g0: unknown type", BRANCH, |m| {
        m.signatures[0].dest = Some(TypeId(9999))
    }),
    ("g0: a never signature has results", BRANCH, |m| {
        m.signatures[0].never = true
    }),
    // Raises.
    (
        "assert operands need one scalar or declared type",
        CUSTODY,
        |m| {
            let b = m.functions.iter_mut().filter_map(|f| f.body.as_mut());
            for b in b {
                for t in &mut b.terminators {
                    if let Terminator::Raise {
                        cause: c @ RaiseCause::Fail(_),
                        ..
                    } = t
                    {
                        *c = RaiseCause::Assert {
                            text: AddressId(1),
                            left: AddressId(1),
                            right: AddressId(2),
                            op: CompareOp::Eq,
                        };
                        return;
                    }
                }
            }
        },
    ),
    ("unwrap needs a Result place", CUSTODY, |m| {
        let b = m.functions.iter_mut().filter_map(|f| f.body.as_mut());
        for b in b {
            for t in &mut b.terminators {
                if let Terminator::Raise {
                    cause: c @ RaiseCause::Fail(_),
                    ..
                } = t
                {
                    *c = RaiseCause::Unwrap(Some(AddressId(1)));
                    return;
                }
            }
        }
    }),
    // Packets.
    (
        "vector operand types",
        PACKET,
        |m| first!(m, b, Inst::Simd { second, .. } => *second = Some(ValueId(0))),
    ),
    (
        "invalid vector shuffle",
        PACKETS,
        |m| first!(m, b, Inst::SimdShuffle { lanes, .. } => *lanes = LaneMap::Two([0, 1])),
    ),
    (
        "invalid vector index",
        PACKETS,
        |m| first!(m, b, Inst::SimdExtract { index, .. } => *index = 99),
    ),
    ("put_lanes operand types", PACKET, |m| {
        let b = body(m);
        b.addresses.push(address(
            AddressBase::Slot(SlotId(0)),
            PlaceTy::Declared(TypeId(0)),
        ));
        let a = AddressId(b.addresses.len() as u32 - 1);
        first!(m, b, Inst::PutLanes { to, .. } => *to = a)
    }),
    ("put_lanes count v2 exceeds vector byte size", PACKET, |m| {
        set(body(m), ValueId(2), 17)
    }),
    ("a0: put_lanes exceeds inline array length", PACKET, |m| {
        set(body(m), ValueId(1), 20)
    }),
    ("a1: put_lanes exceeds fixed place", PACKET, |m| {
        set(body(m), ValueId(9), 20)
    }),
    ("a2: simd load exceeds inline array length", PACKET, |m| {
        set(body(m), ValueId(10), 20)
    }),
    ("a3: simd load exceeds fixed place", PACKET, |m| {
        set(body(m), ValueId(11), 20)
    }),
    (
        "v7: simd load requires 16 bytes, pointer place has 1",
        PACKET,
        |m| {
            let load = |b: &Body, x: &Inst| matches!(x, Inst::Simd { first, .. } if matches!(b.values[first.index()], Ty::Ptr(_)));
            first!(m, b, load, Inst::Simd { first, .. } => *first = ValueId(7))
        },
    ),
];
