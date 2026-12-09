//! Exhaustive u8-triple oracle tests for the closed lemma function (§4.1).

use super::*;

/// Independent exhaustive oracle over all `u8` triples (COREIR-POINTER-PROVENANCE §4.1):
/// verifies every lemma implemented in `close_lemmas` against exact arithmetic.
#[test]
fn lemma_oracle_all_u8_triples() {
    for a in 0u8..=255 {
        for b in 0u8..=255 {
            // Lemma: antisymmetry
            assert_eq!(a <= b && b <= a, a == b);
            // Lemma: Le && Ne => Lt
            assert_eq!(a <= b && a != b, a < b);
            // Lemma: integer step bounds (a < b <=> a + 1 <= b <=> a <= b - 1)
            if a < 255 {
                assert_eq!(a < b, a + 1 <= b);
            }
            if b > 0 {
                assert_eq!(a < b, a <= b - 1);
            }
            // Lemma: difference d = hi - lo (with hi = a, lo = b)
            if b <= a {
                let d = a - b;
                assert!(d <= a);
                assert!(u16::from(b) + u16::from(d) <= u16::from(a));
                if d != 0 {
                    assert!(b < a);
                }
                if b >= 1 {
                    assert!(d < a);
                }
            }
            if b < a {
                let d = a - b;
                assert!(d >= 1 && d <= a);
            }
            // Lemma: min / max / bitand / shr / rem
            let mn = a.min(b);
            assert!(mn <= a && mn <= b);
            let mx = a.max(b);
            assert!(a <= mx && b <= mx);
            let ba = a & b;
            assert!(ba <= a && ba <= b);
            if b != 0 {
                assert!(a % b < b);
            }
            if b < 8 {
                assert!((a >> b) <= a);
            }
            for c in 0u8..=255 {
                // Lemma: transitivity
                if a <= b && b <= c {
                    assert!(a <= c);
                }
                if a < b && b <= c {
                    assert!(a < c);
                }
                if a <= b && b < c {
                    assert!(a < c);
                }
                // Lemma: successor (a + 1 <= c when a < c)
                if a < c {
                    let s = a.checked_add(1).expect("a < c <= 255 implies a + 1 fits");
                    assert!(s <= c && a < s);
                }
                // Lemma: non-wrapping sum range
                if let Some(e) = a.checked_add(b)
                    && e <= c
                {
                    assert!(u16::from(a) + u16::from(b) <= u16::from(c));
                    assert!(a <= c && b <= c);
                    if b >= 1 {
                        assert!(a < c);
                    }
                }
                // Lemma: RangeIn monotonicity with subtraction
                if a <= c {
                    let room = c - a;
                    if b <= room {
                        assert!(u16::from(a) + u16::from(b) <= u16::from(c));
                        if b >= 1 {
                            assert!(a < c);
                        }
                    }
                }
            }
        }
    }
}

/// Direct smoke test of `close_lemmas` matching the oracle properties symbolically.
#[test]
fn close_lemmas_proves_range_and_reverse_index() {
    // require_copy_range: at <= len, room = len - at, count <= room => RangeIn(at, count, len)
    let mut f = ValueFacts::default();
    let (at, len, room, count) = (0u32, 1, 2, 3);
    f.add_le(Term::Val(at), Term::Val(len));
    f.add_le(Term::Val(count), Term::Val(room));
    f.add_ne(Term::Val(count), Term::Const(0));
    let subs = vec![SubDef {
        result: room,
        left: Term::Val(len),
        right: Term::Val(at),
    }];
    close_lemmas(&mut f, &[], &subs);
    assert!(f.proves_range_in(Term::Val(at), Term::Val(count), Term::Val(len)));
    assert!(f.proves_lt(Term::Val(at), Term::Val(len)));

    // decode_inline reverse drop loop: index < N, i < index, rem = index - i, earlier = rem - 1 => earlier < N
    let mut f2 = ValueFacts::default();
    let (index, i, rem, earlier) = (0u32, 1, 2, 3);
    f2.add_lt(Term::Val(index), Term::Const(8));
    f2.add_lt(Term::Val(i), Term::Val(index));
    let subs2 = vec![
        SubDef {
            result: rem,
            left: Term::Val(index),
            right: Term::Val(i),
        },
        SubDef {
            result: earlier,
            left: Term::Val(rem),
            right: Term::Const(1),
        },
    ];
    close_lemmas(&mut f2, &[], &subs2);
    assert!(f2.proves_lt(Term::Val(earlier), Term::Const(8)));
}

/// A one-case row is in case 0 wherever it is read: there is no other case whose
/// layout a `case_field 0` could misread. The quic laws regressed on a constant
/// `UdpOptions(..)` lowered to a static aggregate and read field by field without a
/// `set_case` or `case` in the body, and on a `UdpTx` built in list storage whose
/// `set_case` fact a write through a field pointer killed. A row with a second case
/// still needs the fact.
#[test]
fn case_field_of_a_one_case_row_needs_no_case_fact() {
    let module = |row: &str, base: &str| {
        format!(
            "core v1\ntype t0 = own \"Opts\" {row}\nstatic d0 = aggregate t0 case 0 [64, 1536]\nsig g0 = (borrow mut(place t0)) -> (u32)\ninst n0 = p@0/m/f [] []\nfn f0 = n0 g0 {{\n  addr a0 = v1 : t0\n  addr a1 = {base} : t0\n  addr a2 = a1 case 0 1 : u32\nb0(v0: ptr(place t0)):\n  v1: ptr(static d0) = static d0\n  address a0\n  v2: ptr(place t0) = pointer a0\n  address a1\n  address a2\n  v3: u32 = read a2\n  return v3\n}}\n"
        )
    };
    let one = "| Opts { slots: u32, bytes: u32 }";
    let two = "| Opts { slots: u32, bytes: u32 } | Closed { }";
    for base in ["v2", "v0"] {
        let m = crate::text::parse(&module(one, base)).unwrap();
        crate::wf::module(&m).unwrap_or_else(|e| panic!("one-case row through {base}: {e}"));
    }
    for base in ["v0"] {
        let m = crate::text::parse(&module(two, base)).unwrap();
        let err = crate::wf::module(&m).expect_err("a two-case row needs Case(P, 0)");
        assert!(
            err.contains("case_field 0 where the case is not known"),
            "{base}: {err}"
        );
    }
}

/// `Case(P, k)` is a fact about the element an `index` step reaches, keyed by its
/// index value. Before, an `index` cut the place, so every element of a list
/// shared one key: a store into `a[i]`'s payload killed `Case(a[i])` (the handoff
/// seed's `fleet/laws/partition_phase` and a variant list literal broke), and a
/// `set_case` on `a[i]` let `case_field` read `a[j]` as that case.
#[test]
fn case_facts_hold_of_the_indexed_element() {
    let check = |(i, j): (&str, &str), body: &str| {
        let text = format!(
            "core v1\ntype t0 = own \"Ev\" | A {{ x: u32 }} | B {{ y: u32 }}\ntype t1 = own \"List\" {{ items: seq t0 }}\nsig g0 = (&mut t1, u64, u64) -> (u32)\ninst n0 = p@0/m/f [] []\nfn f0 = n0 g0 {{\n  addr a0 = v0 field 0 seq len : u64\n  addr a1 = v0 field 0 deref index {i} : t0\n  addr a2 = v0 field 0 deref index {j} : t0\n  addr a3 = a1 case 1 0 : u32\n  addr a4 = a2 case 1 0 : u32\n  addr a5 = v0 field 0 deref index {i} case 1 0 : u32\n  addr a6 = a2 case 0 0 : u32\nb0(v0: ptr(place t1), v1: u64, v2: u64):\n  v3: u64 = const 0\n  v4: u64 = const 1\n  address a0\n  v5: u64 = read a0\n  v6: bool = lt {i}, v5\n  branch v6, b1, b3\nb1:\n  v7: bool = lt {j}, v5\n  branch v7, b2, b3\nb2:\n  address a1\n  address a2\n  set_case a1, 1\n{body}b3:\n  v8: u32 = const 0\n  return v8\n}}\n"
        );
        crate::wf::module(&crate::text::parse(&text).unwrap())
    };
    let unknown = "case_field 1 where the case is not known";
    // A store into `a[i]`'s payload leaves `Case(a[i], 1)`, read through `a[i]` or
    // one walk from the list.
    for at in ["a3", "a5"] {
        let body = format!(
            "  address a3\n  v9: u32 = const 5\n  store a3, v9\n  address {at}\n  v10: u32 = read {at}\n  return v10\n"
        );
        check(("v1", "v2"), &body).unwrap_or_else(|e| panic!("{at}: {e}"));
    }
    // `a[j]` may be another element: its case is unknown.
    let other = "  address a4\n  v9: u32 = read a4\n  return v9\n";
    let err = check(("v1", "v2"), other).expect_err("a[j] is not a[i]");
    assert!(err.contains(unknown), "{err}");
    // Two constant indices are two elements, as a variant list literal is built:
    // `set_case a[1]` and a store into its payload leave `Case(a[0], 1)`.
    let literal = |second: &str| {
        format!(
            "  address a3\n  v9: u32 = const 5\n  store a3, v9\n  set_case {second}, 0\n  address a6\n  v10: u32 = const 6\n  store a6, v10\n  address a3\n  v11: u32 = read a3\n  return v11\n"
        )
    };
    check(("v3", "v4"), &literal("a2")).expect("a[0] keeps its case");
    let err = check(("v3", "v3"), &literal("a2")).expect_err("a[0] is a[0]");
    assert!(err.contains(unknown), "{err}");
    // A whole write of `a[0]` leaves `a[1]`; a run of elements from `a[0]` may
    // reach it.
    let ranged = |len: &str| {
        format!(
            "  v9: u64 = const 2\n  move a2, a2, {len}\n  address a3\n  v10: u32 = read a3\n  return v10\n"
        )
    };
    check(("v4", "v3"), &ranged("whole")).expect("a[0] alone");
    let err = check(("v4", "v3"), &ranged("elements v9")).expect_err("a[0..2] holds a[1]");
    assert!(err.contains(unknown), "{err}");
}
