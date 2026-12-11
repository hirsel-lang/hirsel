use super::*;

/// Read an element and store its current value back. Even this write requires a writable buffer.
fn element_access(row: &str, params: &str, entry: &str, setup: &str, base: &str) -> String {
    format!(
        r#"core v1
type t0 = {row}
sig g0 = ({params}) -> ()
inst n0 = core@1/list/f [] []
fn f0 = n0 g0 {{
  addr a0 = {base} field 0 seq len : u64
  addr a1 = {base} field 0 deref index v2 : u64
{setup}  v2: u64 = const 0
  address a0
  v3: u64 = read a0
  v4: bool = lt v2, v3
  branch v4, b1, b2
b1:
  address a1
  v5: u64 = read a1
  store a1, v5
  return
b2:
  return
}}
"#
    )
    .replace("ENTRY", entry)
}

const LIST: &str = r#"own "List" { items: seq u64 }"#;
const WINDOW: &str = r#"scoped "Window" { xs: view seq u64 }"#;
const BUFFER: &str = r#"scoped "Buffer" { xs: mut seq u64 }"#;
const ENTRY: &str = "b0(v0: ptr(place t0), v1: u64):\n";

#[test]
pub(in crate::tests) fn a_view_parameters_storage_is_not_written() {
    for row in [LIST, BUFFER] {
        let body = |loan| element_access(row, &format!("&{loan} t0, u64"), ENTRY, "ENTRY", "v0");
        assert_eq!(refusal("mut_list", &body("mut")), Ok(()));
        assert_eq!(
            refusal("view_list", &body("view")),
            Err((RefusalKind::WriteThroughShared, Some(1)))
        );
    }
}

#[test]
pub(in crate::tests) fn a_view_in_a_mut_place_is_not_written_through() {
    for (row, want) in [
        (WINDOW, Err((RefusalKind::WriteThroughShared, Some(1)))),
        (BUFFER, Ok(())),
    ] {
        let body = element_access(row, "&mut t0, u64", ENTRY, "ENTRY", "v0");
        assert_eq!(refusal("mutable_place", &body), want);
    }
}

#[test]
pub(in crate::tests) fn a_lend_copy_of_a_view_is_shared_until_it_is_refilled() {
    let source = |refill| {
        element_access(
            LIST,
            "&view t0, &mut t0",
            "b0(v0: ptr(place t0), v1: ptr(place t0)):\n",
            &format!(
                "  addr a2 = v0 : t0\n  addr a3 = v1 : t0\nENTRY  address a2\n  address a3\n  copy a3, a2, whole lend\n{refill}"
            ),
            "v1",
        )
    };
    assert_eq!(
        refusal("lent_list", &source("")),
        Err((RefusalKind::WriteThroughShared, Some(1)))
    );
    assert_eq!(
        refusal("replaced_list", &source("  carrier a3 empty\n")),
        Ok(())
    );
}
