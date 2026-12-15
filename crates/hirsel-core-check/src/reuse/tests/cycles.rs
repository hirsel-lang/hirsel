//! Signature closures over a cycle of type headers (`Keys::closure`).
use super::*;

const SOURCE: &str = "pub type A { bs: List[B] }\n\
                      pub type B { all: List[A], n: u64 }\n\
                      pub type C { b: List[B] }\n\
                      pub type D { n: u64 }\n";
const OUTER: &str = "pub fn use_a(take x: client.A) -> client.A { x }\n\
                     pub fn use_b(take x: client.B) -> client.B { x }\n\
                     pub fn use_c(take x: client.C) -> client.C { x }\n\
                     pub fn use_d(take x: client.D) -> client.D { x }\n\
                     fn plain() -> u64 { 1u64 }\n";

/// `pair` with a core package holding the one prelude type the cycle needs.
fn request(dir: &Path, source: &str) -> CheckRequest {
    let mut request = pair(dir, "sample", source, OUTER);
    let mut core = member(dir, "core", "pub opaque type List[T]\n", &[]);
    core.namespace = None;
    core.sources[0].signatures = true;
    request.inputs.packages.push(core);
    for p in &mut request.inputs.packages[..2] {
        p.dependencies.push(package("core"));
    }
    request
}

/// Each type's closure hash from a fresh `Keys`, entered in `order`: the
/// first query walks from its own entry, so `A` first and `B` first push the
/// shared component's members onto the stack in opposite orders.
fn closures(
    product: &CheckProduct,
    order: [&'static str; 4],
) -> BTreeMap<&'static str, ContentHash> {
    let keys = Keys::bare(&product.index, (*product.headers).clone());
    order
        .into_iter()
        .map(|name| {
            let path = DefPath::from_full(&format!("sample@1/sample/{name}")).unwrap();
            let id = product.headers.id(&path).unwrap();
            (name, keys.closure(&product.index, id.0 as usize).unwrap())
        })
        .collect()
}

/// The closure hashes of `product`, required equal from every entry.
fn hashes(product: &CheckProduct) -> BTreeMap<&'static str, ContentHash> {
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let via_a = closures(product, ["A", "B", "C", "D"]);
    assert_eq!(
        via_a,
        closures(product, ["B", "A", "D", "C"]),
        "entered via B"
    );
    assert_eq!(
        via_a,
        closures(product, ["C", "D", "B", "A"]),
        "entered via C"
    );
    via_a
}

/// The incremental product agrees with a cold check of the same text: closure
/// hashes, and every consumer's key and record.
fn fresh_parity(product: &CheckProduct, source: &str) {
    let dir = tempfile::tempdir().unwrap();
    let fresh = check(
        &mut Driver::new(hirsel_compiler_id::IDENTITY),
        request(dir.path(), source),
    );
    assert_eq!(hashes(product), hashes(&fresh));
    for name in ["use_a", "use_b", "use_c", "use_d", "plain"] {
        let path = DefPath::from_full(&format!("outer@1/outer/{name}")).unwrap();
        let (warm, cold) = (&product.definitions[&path], &fresh.definitions[&path]);
        assert_eq!(warm.key, cold.key, "{name} key");
        assert_eq!(warm.record, cold.record, "{name} record");
    }
}

#[test]
fn cyclic_header_closures_are_entry_independent_and_edit_exactly_their_readers() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let edited = SOURCE.replace("n: u64 }\npub type C", "n: bool }\npub type C");
    assert_ne!(edited, SOURCE);
    let mut step = |source: &str| check(&mut driver, request(dir.path(), source));

    let first = step(SOURCE);
    assert_eq!(
        checked(&first),
        ["plain", "use_a", "use_b", "use_c", "use_d"]
    );
    fresh_parity(&first, SOURCE);
    let original = hashes(&first);
    assert_eq!(original["A"], original["B"], "A and B share one component");
    assert_ne!(original["C"], original["A"]);

    let edit = step(&edited);
    assert_eq!(checked(&edit), ["use_a", "use_b", "use_c"]);
    fresh_parity(&edit, &edited);
    let changed = hashes(&edit);
    for name in ["A", "B", "C"] {
        assert_ne!(changed[name], original[name], "{name} reads B's header");
    }
    assert_eq!(changed["D"], original["D"], "D reads nothing of the cycle");

    // The restored keys are the first check's, so every body is a store hit.
    let revert = step(SOURCE);
    assert!(checked(&revert).is_empty(), "{:?}", checked(&revert));
    fresh_parity(&revert, SOURCE);
    assert_eq!(hashes(&revert), original);
    for (path, product) in &first.definitions {
        assert_eq!(revert.definitions[path].key, product.key, "{path:?}");
    }
}
