//! v11 ownership modes (COREIR-OWNERSHIP-AND-LIFETIMES §2.9): what a copy transfers,
//! where a scoped row may sit, that a pointer parameter states its mode, and that a
//! v10 body is not read.

use super::*;
use crate::decode::DecodeBudget;
use crate::wf::{Error, RefusalKind};

/// The kind `wf` refuses `text` with, if it refuses it by an ownership rule.
fn own_refusal(text: &str) -> Result<(), Option<RefusalKind>> {
    let m = parse(text).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
    match wf::module_with_budget(&m, &DecodeBudget::built().debit()) {
        Ok(()) => Ok(()),
        Err(Error::Own(refusal)) => Err(Some(refusal.kind)),
        Err(_) => Err(None),
    }
}

/// Bug (a): a plain copy of a row holding a box duplicates the box, so dropping
/// both places frees it twice. A move gives the box to the copy alone.
#[test]
pub(super) fn a_plain_copy_of_owning_bytes_is_refused() {
    let module = |transfer: &str, drops: &str| {
        format!(
            "core v1
type t0 = own \"app@1/main/Leaf\" {{ x: u64 }}
type t1 = own \"app@1/main/Holder\" {{ b: box t0 }}
sig g0 = (&take t1) -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {{
  slot s0 = t1
  addr a0 = v0 : t1
  addr a1 = s0 : t1
b0(v0: ptr(place t1)):
  live s0
  address a0
  address a1
  copy a1, a0, whole{transfer}
{drops}  dead s0
  return
}}
"
        )
    };
    let both = "  drop a0 t1\n  drop a1 t1\n";
    assert_eq!(
        own_refusal(&module("", both)),
        Err(Some(RefusalKind::OwningCopy))
    );
    assert_eq!(own_refusal(&module(" move", "  drop a1 t1\n")), Ok(()));
}

/// Bug (b): a box keeps its scoped row past the frame whose place the row's
/// pointer names. Inline in another scoped row, it stays in that frame.
#[test]
pub(super) fn a_scoped_row_escapes_no_frame() {
    let module = |holder: &str| {
        format!(
            "core v1
type t0 = scoped \"app@1/main/View\" {{ p: ptr p0 }}
type t1 = {holder}
pointee p0 = place u64
sig g0 = () -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {{
b0:
  return
}}
"
        )
    };
    assert_eq!(
        own_refusal(&module("own \"app@1/main/Holder\" { b: box t0 }")),
        Err(Some(RefusalKind::ScopedEscape))
    );
    assert_eq!(
        own_refusal(&module("scoped \"app@1/main/Outer\" { v: t0 }")),
        Ok(())
    );
}

/// Bug (c): a pointer parameter or result with no mode leaves unstated whether the
/// callee or the caller owns the pointee.
#[test]
pub(super) fn a_pointer_parameter_states_its_mode() {
    let text = "core v1
pointee p0 = place u64
sig g0 = (borrow view p0) -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 extern
";
    let mut m = parse(text).unwrap();
    wf::module(&m).expect("a borrowed pointer parameter");
    let mut bare = m.clone();
    bare.signatures[0].params = vec![Param::Value(Ty::Ptr(PtRef(0)))];
    let err = wf::module(&bare).unwrap_err();
    assert!(err.contains("a pointer parameter states no mode"), "{err}");
    m.signatures[0].results = vec![Result_::Value(Ty::Ptr(PtRef(0)))];
    let err = wf::module(&m).unwrap_err();
    assert!(err.contains("a pointer result states no mode"), "{err}");
}

/// Bug (d): a v10 body read as v11 (PROG-10 fixed bytes of `() -> u64` returning 7,
/// published before the v11 bump).
#[test]
pub(super) fn a_v10_body_is_not_read() {
    let v10 = [
        "484952424f4459000a00",
        "00010001000900000000",
        "010c61707040312f6d61696e2f66000000",
        "01000000010100010000",
        "0700000000000000",
        "0301000001000900000000",
    ]
    .concat();
    let bytes: Vec<u8> = (0..v10.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&v10[i..i + 2], 16).unwrap())
        .collect();
    let decoded = normal::decode(&bytes, &DecodeBudget::fixture().debit());
    assert_eq!(
        decoded.err(),
        Some(crate::decode::DecodeError::Unsupported(
            "code frame version"
        ))
    );
}
