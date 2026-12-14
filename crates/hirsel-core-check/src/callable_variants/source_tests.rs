use super::*;
use crate::{Driver, Meter};
#[test]
fn scoped_source_forwarding_binds_code_without_binding_capture_values() {
    let dir = tempfile::tempdir().unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(
            crate::test_requests::request(
                r#"
fn apply[T: plain](x: T, f: scoped fn(T) -> T) -> T { f(x) }
fn forward[T: plain](x: T, f: scoped fn(T) -> T) -> T { apply(x, f) }
fn root() -> u64 { let delta:u64=1; forward(41u64, fn(x:u64)->u64 {x+delta}) }
"#,
                dir.path(),
            ),
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let entry = DefPath::from_full("app@1/main/root").unwrap();
    let reached = product.reachable(&entry, InstanceLimit::fixed(64)).unwrap();
    let keys = reached.require().unwrap();
    let mut modules = keys
        .iter()
        .map(|k| Cow::Borrowed(reached.materialized.get(k).ir().unwrap()))
        .collect();
    prepare(
        &mut modules,
        keys,
        &reached.materialized,
        Roots::Entry(&entry),
        InstanceLimit::fixed(64),
    )
    .unwrap();
    assert_eq!(
        modules.len(),
        keys.len() + 2,
        "{}",
        modules
            .iter()
            .map(|m| hirsel_core_ir::text::print(m))
            .collect::<String>()
    );
}
#[test]
fn known_source_callables_get_private_bodies_unknown_parameters_keep_the_shared_body() {
    let dir = tempfile::tempdir().unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(
            crate::test_requests::request(
                r#"
fn apply[T: plain](x: T, f: fn(T) -> T) -> T { f(x) }
fn forward[T: plain](x: T, f: fn(T) -> T) -> T { apply(x, f) }
fn inc(x: u64) -> u64 { x + 1 }
fn root() -> u64 { forward(41u64, inc) }
fn unknown(f: fn(u64) -> u64) -> u64 { forward(41u64, f) }
"#,
                dir.path(),
            ),
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    for (entry, expected) in [("root", 2), ("unknown", 0)] {
        let entry = DefPath::from_full(&format!("app@1/main/{entry}")).unwrap();
        let reached = product.reachable(&entry, InstanceLimit::fixed(64)).unwrap();
        let keys = reached.require().unwrap();
        let mut modules: Vec<_> = keys
            .iter()
            .map(|k| Cow::Borrowed(reached.materialized.get(k).ir().unwrap()))
            .collect();
        let carried: BTreeSet<_> = modules
            .iter()
            .flat_map(|m| m.code_variants.values().copied())
            .collect();
        prepare(
            &mut modules,
            keys,
            &reached.materialized,
            Roots::Entry(&entry),
            InstanceLimit::fixed(64),
        )
        .unwrap();
        assert_eq!(
            modules
                .iter()
                .flat_map(|m| m
                    .functions
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.body.is_some())
                    .filter_map(|(i, _)| m.code_variants.get(&FuncId(i as u32)))
                    .filter(|code| !carried.contains(code)))
                .count(),
            expected
        );
        assert_eq!(keys.len(), reached.instances.as_ref().unwrap().len());
    }
}

fn reached_calls(source: &str, entry: &str, name: &str) -> Vec<Vec<Option<String>>> {
    let dir = tempfile::tempdir().unwrap();
    let req = crate::test_requests::request(source, dir.path());
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(req, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let entry = DefPath::from_full(&format!("app@1/main/{entry}")).unwrap();
    let reached = product.reachable(&entry, InstanceLimit::fixed(64)).unwrap();
    let keys = reached.require().unwrap();
    let mut modules: Vec<_> = keys
        .iter()
        .map(|k| Cow::Borrowed(reached.materialized.get(k).ir().unwrap()))
        .collect();
    prepare(
        &mut modules,
        keys,
        &reached.materialized,
        Roots::Entry(&entry),
        InstanceLimit::fixed(64),
    )
    .unwrap();
    let name = format!("app@1/main/{name}");
    let mut bodies = vec![];
    for m in &modules {
        for f in &m.functions {
            let Some(body) = &f.body else { continue };
            if m.identity(f.instance).definition.to_string() != name {
                continue;
            }
            let direct_name = |g: FuncId| {
                m.identity(m.functions[g.index()].instance)
                    .definition
                    .to_string()
            };
            let calls = body
                .calls
                .iter()
                .filter_map(|c| match c.callee {
                    Callee::Direct(g) => Some(Some(direct_name(g))),
                    Callee::Indirect(_) | Callee::Closure(_) | Callee::PackExport(_) => Some(None),
                    Callee::Runtime(..) => None,
                })
                .collect();
            bodies.push(calls);
        }
    }
    bodies
}
#[test]
fn closed_loops_share_one_body_while_small_callees_still_bind_known_code() {
    let source = r#"
scoped type Ops {
    step: scoped fn(u64) -> u64,
    flag: bool
}
fn drive(ops: Ops, n: u64) -> u64 {
    let mut acc: u64 = 0
    let mut i: u64 = 0
    while i < n {
        acc = ops.step(acc)
        i = i + 1
    }
    acc
}
fn countdown(ops: Ops, n: u64) -> u64 {
    if n == 0u64 { return ops.step(0u64) }
    countdown(ops, n - 1u64)
}
fn once(ops: Ops, x: u64) -> u64 { ops.step(x) }
fn first() -> u64 {
    let ops = Ops(step: scoped fn(x: u64) -> u64 { x + 1 }, flag: true)
    drive(ops, 3u64) + countdown(ops, 2u64) + once(ops, 41u64)
}
fn second() -> u64 {
    let ops = Ops(step: scoped fn(x: u64) -> u64 { x * 2 + 1 }, flag: true)
    drive(ops, 3u64) + countdown(ops, 2u64) + once(ops, 41u64)
}
"#;
    let direct = |to: &str| Some(format!("app@1/main/{to}"));
    for entry in ["first", "second"] {
        assert_eq!(
            reached_calls(source, entry, "drive"),
            [vec![None]],
            "{entry}"
        );
        assert_eq!(
            reached_calls(source, entry, "countdown"),
            [vec![None, direct("countdown")]],
            "{entry}"
        );
        assert_eq!(
            reached_calls(source, entry, "once"),
            [vec![direct(&format!("{entry}$closure0"))]],
            "{entry}"
        );
    }
}
#[test]
fn record_carried_code_is_direct_only_where_every_write_agrees() {
    let source = r#"
scoped type Pair {
    first: scoped fn(u64) -> u64,
    second: scoped fn(u64) -> u64,
    flag: bool
}
fn call_second(p: Pair, x: u64) -> u64 { p.second(x) }
fn forward(p: Pair, x: u64) -> u64 { call_second(p, x) }
fn known() -> u64 {
    let p = Pair(first: scoped fn(x: u64) -> u64 { x + 1 }, second: scoped fn(x: u64) -> u64 { x * 2 }, flag: true)
    forward(p, 20u64)
}
fn captured() -> u64 {
    let factor: u64 = 2
    let p = Pair(first: scoped fn(x: u64) -> u64 { x + 1 }, second: scoped fn(x: u64) -> u64 { x * factor }, flag: true)
    forward(p, 20u64)
}
fn unknown(p: Pair) -> u64 { forward(p, 20u64) }
fn swap(mut p: Pair) { p.second = p.first }
fn lent() -> u64 {
    let mut p = Pair(first: scoped fn(x: u64) -> u64 { x + 1 }, second: scoped fn(x: u64) -> u64 { x * 2 }, flag: true)
    swap(mut p)
    forward(p, 20u64)
}
fn reassigned() -> u64 {
    let mut p = Pair(first: scoped fn(x: u64) -> u64 { x + 1 }, second: scoped fn(x: u64) -> u64 { x * 2 }, flag: true)
    p.second = fn(x: u64) -> u64 { x + 1 }
    forward(p, 20u64)
}
"#;
    let direct = |to: &str| Some(format!("app@1/main/{to}"));
    let known = reached_calls(source, "known", "call_second");
    assert!(!known.is_empty());
    assert!(
        known
            .iter()
            .all(|calls| calls == &[direct("known$closure1")]),
        "{known:?}"
    );
    for (entry, why) in [
        ("unknown", "no caller knows the code"),
        ("captured", "indirect call carries the capture env"),
    ] {
        let calls = reached_calls(source, entry, "call_second");
        assert_eq!(calls, [vec![None]], "{why}");
    }
    for entry in ["lent", "reassigned"] {
        let calls = reached_calls(source, entry, "call_second");
        assert!(!calls.is_empty());
        assert!(
            calls
                .iter()
                .flatten()
                .all(|c| c != &direct(&format!("{entry}$closure1"))),
            "{entry}: {calls:?}"
        );
    }
}

#[test]
fn only_a_non_repeating_function_that_carries_known_code_binds_it() {
    let source = r#"
scoped type Ops {
    step: scoped fn(u64) -> u64,
    flag: bool
}
fn drive(ops: Ops, n: u64) -> u64 {
    let mut acc: u64 = 0
    let mut i: u64 = 0
    while i < n {
        acc = ops.step(acc)
        i = i + 1
    }
    acc
}
fn once(ops: Ops, x: u64) -> u64 { ops.step(x) }
fn relay(x: u64, step: scoped fn(u64) -> u64) -> u64 { step(x) + 1u64 }
fn apply(ops: Ops, x: u64, through: scoped fn(Ops, u64) -> u64) -> u64 { through(ops, x) }
fn root() -> u64 {
    let ops = Ops(step: scoped fn(x: u64) -> u64 { x + 1 }, flag: true)
    drive(ops, 3u64) + once(ops, 1u64) + relay(2u64, fn(x: u64) -> u64 { x * 3 })
        + apply(ops, 4u64, fn(o: Ops, x: u64) -> u64 { o.step(x) })
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(
            crate::test_requests::request(source, dir.path()),
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let entry = DefPath::from_full("app@1/main/root").unwrap();
    let reached = product.reachable(&entry, InstanceLimit::fixed(64)).unwrap();
    let mut seen = BTreeMap::new();
    for key in reached.require().unwrap() {
        let body = reached.materialized.get(key);
        let m = body.ir().unwrap();
        let name = key.definition.to_string();
        if let Some(name) = name.strip_prefix("app@1/main/") {
            seen.insert(name.to_owned(), binds_code(m, body.function));
        }
    }
    for (name, binds) in [
        ("drive", false),
        ("once", true),
        ("relay", false),
        ("apply", true),
    ] {
        assert_eq!(seen.get(name), Some(&binds), "{name}: {seen:?}");
    }
}
