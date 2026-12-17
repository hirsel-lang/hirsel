//! LANG-22: header field bounds resolve once and refuse statically known
//! constructor operands outside the inclusive interval.

use crate::tests::program_inputs;
use crate::*;
use hirsel_core_ids::PackageId;
use hirsel_core_ids::field_bounds::{BoundEndpoint, FieldBoundDecl};

fn app() -> PackageId {
    PackageId {
        name: "app".into(),
        version: "1".into(),
    }
}

fn literal(v: u64) -> BoundEndpoint {
    BoundEndpoint::Literal(v)
}

fn constant(name: &str) -> BoundEndpoint {
    BoundEndpoint::Constant {
        module: "main".into(),
        name: name.into(),
    }
}

fn bound(record: &str, field: &str, min: BoundEndpoint, max: BoundEndpoint) -> FieldBoundDecl {
    FieldBoundDecl::Unsigned {
        module: "main".into(),
        record: record.into(),
        field: field.into(),
        min,
        max,
    }
}

const RECORDS: &str = "type Limits { bytes: u64, count: u32 }
type Policy { allowance: u64 }
const COUNT_MAX: u32 = 64
const ROOT: u64 = 16777216
";

fn declared() -> Vec<FieldBoundDecl> {
    vec![
        bound("Limits", "count", literal(1), constant("COUNT_MAX")),
        bound("Limits", "bytes", literal(1), literal(4096)),
        bound("Policy", "allowance", literal(1), constant("ROOT")),
    ]
}

/// The program inputs of `source` with `rows` as `app`'s header bounds.
fn bounded(source: &str, rows: Vec<FieldBoundDecl>) -> (NameIndex, Vec<ModuleInput>) {
    let (mut index, modules) = program_inputs(source);
    let key = index
        .package(
            index.symbols.find("app").unwrap(),
            index.symbols.find("1").unwrap(),
        )
        .unwrap();
    index.field_bounds.insert(key, rows);
    (index, modules)
}

/// The source text of a site.
fn token(modules: &[ModuleInput], site: &Site) -> String {
    let m = modules.iter().find(|m| m.id == site.module).unwrap();
    let start = m.syntax.items[site.item as usize].file_offset + site.span.start;
    let end = start + (site.span.end - site.span.start);
    m.syntax.text()[start as usize..end as usize].to_owned()
}

/// The LANG-22 operands a program refuses, declarations then bodies, as written.
fn refused_operands(source: &str, rows: Vec<FieldBoundDecl>) -> Vec<String> {
    let source = format!("{RECORDS}{source}");
    let (index, modules) = bounded(&source, rows);
    let p = Program::declare(&index, &modules);
    let mut out = Vec::new();
    let mut take = |rs: &[Refusal]| {
        for r in rs {
            assert_eq!(r.rule, "LANG-22", "{source}: {r:?}");
            out.push(token(&modules, &r.primary));
        }
    };
    take(&p.refusals);
    let mut emitter = Emitter::new();
    for f in 0..p.fns.len() {
        if p.fns[f].path.package_is("app", "1") {
            take(&p.check_lower(f, &mut emitter).refusals);
        }
    }
    out
}

#[test]
fn constants_refuse_known_fields_outside_the_interval() {
    for (source, refused) in [
        ("const A: Limits = Limits(bytes: 1, count: 64)", vec![]),
        ("const A: Limits = Limits(bytes: 4096, count: 1)", vec![]),
        ("const A: Limits = Limits(bytes: 1, count: 0)", vec!["0"]),
        ("const A: Limits = Limits(count: 65, bytes: 1)", vec!["65"]),
        (
            "const A: Limits = Limits(bytes: 4097, count: 2)",
            vec!["4097"],
        ),
        (
            "const A: Limits = Limits(bytes: 1, count: COUNT_MAX + 1)",
            vec!["COUNT_MAX + 1"],
        ),
        ("const A: Policy = Policy(allowance: ROOT)", vec![]),
        ("const A: Policy = Policy(allowance: 0)", vec!["0"]),
        (
            "const A: Policy = Policy(allowance: ROOT + 1)",
            vec!["ROOT + 1"],
        ),
    ] {
        assert_eq!(refused_operands(source, declared()), refused, "{source}");
    }
}

#[test]
fn bodies_check_known_operands_and_leave_dynamic_ones_to_the_library() {
    for (source, refused) in [
        // Labelled out of declaration order: the field ordinal decides the bound.
        (
            "fn f() -> Limits { Limits(count: 64, bytes: 4096) }",
            vec![],
        ),
        (
            "fn f() -> Limits { Limits(count: 4096, bytes: 64) }",
            vec!["4096"],
        ),
        // A dynamic field beside a known one: only the known one is tested.
        (
            "fn f(n: u32) -> Limits { Limits(bytes: 1, count: n) }",
            vec![],
        ),
        (
            "fn f(n: u32) -> Limits { Limits(bytes: 0, count: n) }",
            vec!["0"],
        ),
        (
            "fn f(n: u64, m: u32) -> Limits { Limits(bytes: n, count: m) }",
            vec![],
        ),
        // Named constants and constant arithmetic are known operands.
        (
            "const TOO_MANY: u32 = 65\nfn f() -> Limits { Limits(bytes: 1, count: TOO_MANY) }",
            vec!["TOO_MANY"],
        ),
        (
            "fn f() -> Limits { Limits(bytes: 1, count: COUNT_MAX + 1) }",
            vec!["COUNT_MAX + 1"],
        ),
        (
            "fn f() -> Limits { Limits(bytes: 65536u64 + 1u64, count: 1) }",
            vec!["65536u64 + 1u64"],
        ),
        // A later operand that opens new blocks does not hide an earlier known one.
        (
            "fn f(c: bool) -> Limits { Limits(count: 0, bytes: if c { 1 } else { 2 }) }",
            vec!["0"],
        ),
        // A bounded allowance: 1 <= allowance <= ROOT.
        ("fn f(a: u64) -> Policy { Policy(allowance: a) }", vec![]),
        ("fn f() -> Policy { Policy(allowance: 0) }", vec!["0"]),
        (
            "fn f() -> Policy { Policy(allowance: 16777217) }",
            vec!["16777217"],
        ),
    ] {
        assert_eq!(refused_operands(source, declared()), refused, "{source}");
    }
}

#[test]
fn emitted_and_put_literals_check_known_operands() {
    let records = "@compact(u32)\ntype Stamp { n: u64 }\n";
    let put = |n: &str| {
        format!(
            "{records}fn f(r: Region, m: u64) -> Result[Stamp in r, BuildError] {{
    match build_in(r, bytes 8, fn(mut d: Dest[Stamp]) -> Result[Child[Stamp], BuildError] {{
        dest.put(mut d, Stamp(n: {n}))
    }}) {{
        Ok(take b) => Ok(finish(take b)),
        Error(e) => Error(e),
    }}
}}"
        )
    };
    let emit = |n: &str| {
        format!(
            "{records}fn f(r: Region, m: u64) -> Result[Stamp in r, BuildError] {{
    match build_stream_in(r, bytes 8, fn(take w: Writer[Stamp, in r]) -> Result[Child[Stamp], BuildError] {{
        emit(take w, Stamp(n: {n}))
    }}) {{
        Ok(take b) => Ok(finish(take b)),
        Error(e) => Error(e),
    }}
}}"
        )
    };
    let rows = || vec![bound("Stamp", "n", literal(1), literal(4096))];
    for (source, refused) in [
        (put("4096"), vec![]),
        (put("0"), vec!["0"]),
        (put("m"), vec![]),
        (emit("1"), vec![]),
        (emit("4097"), vec!["4097"]),
        (emit("m"), vec![]),
    ] {
        let (index, modules) = bounded(&source, rows());
        let p = Program::declare(&index, &modules);
        assert!(p.refusals.is_empty(), "{source}: {:?}", p.refusals);
        let mut emitter = Emitter::new();
        let mut out = Vec::new();
        for f in 0..p.fns.len() {
            if p.fns[f].path.package_is("app", "1") {
                for r in p.check_lower(f, &mut emitter).refusals {
                    assert_eq!(r.rule, "LANG-22", "{source}: {r:?}");
                    out.push(token(&modules, &r.primary));
                }
            }
        }
        assert_eq!(out, refused, "{source}");
    }
}

#[test]
fn a_refusal_shows_the_interval_and_the_declaring_field() {
    let source = format!("{RECORDS}const A: Limits = Limits(bytes: 1, count: 65)");
    let (index, modules) = bounded(&source, declared());
    let p = Program::declare(&index, &modules);
    let [r] = &p.refusals[..] else {
        panic!("{:?}", p.refusals)
    };
    assert_eq!(r.declared.as_deref(), Some("65"));
    assert_eq!(r.required.as_deref(), Some("1..=64"));
    assert!(r.message.contains("main.Limits.count"), "{}", r.message);
    assert_eq!(token(&modules, &r.causal[0].site), "count: u32");
}

#[test]
fn malformed_bound_declarations_are_refused_and_bind_nothing() {
    let extra = "type Signed { n: i32 }
type Small { n: u8 }
fn width() -> u32 { 3 }
const WIDE: u64 = 7
const HIGH: u32 = 100
const LOW: u32 = 200
const CALLED: u32 = width()
";
    for (row, why) in [
        (bound("Limits", "count", literal(5), literal(1)), "reversed"),
        (
            bound("Limits", "count", constant("LOW"), constant("HIGH")),
            "reversed",
        ),
        (
            bound("Limits", "missing", literal(1), literal(2)),
            "no field",
        ),
        (
            bound("Absent", "count", literal(1), literal(2)),
            "no record",
        ),
        (bound("Signed", "n", literal(1), literal(2)), "unsigned"),
        (
            bound("Small", "n", literal(1), literal(256)),
            "does not fit",
        ),
        (
            bound("Limits", "count", literal(1), constant("WIDE")),
            "has type u64",
        ),
        (
            bound("Limits", "count", literal(1), constant("CALLED")),
            "not known",
        ),
        (
            bound("Limits", "count", literal(1), constant("ABSENT")),
            "not a constant",
        ),
        (
            FieldBoundDecl::Unsigned {
                module: "elsewhere".into(),
                record: "Limits".into(),
                field: "count".into(),
                min: literal(1),
                max: literal(2),
            },
            "no module",
        ),
    ] {
        // The row is refused; a constructor it would have refused is accepted.
        let source = format!("{RECORDS}{extra}const A: Limits = Limits(bytes: 1, count: 0)");
        let (index, modules) = bounded(&source, vec![row.clone()]);
        let p = Program::declare(&index, &modules);
        let [r] = &p.refusals[..] else {
            panic!("{row:?}: {:?}", p.refusals)
        };
        assert_eq!(r.rule, "LANG-22", "{row:?}: {r:?}");
        assert!(r.message.contains(why), "{row:?}: {}", r.message);
        assert!(p.field_bounds().is_empty(), "{row:?}");
    }
    // Two rows on one field: the second is refused, the first still binds.
    let source = format!("{RECORDS}const A: Limits = Limits(bytes: 1, count: 0)");
    let rows = vec![
        bound("Limits", "count", literal(1), literal(2)),
        bound("Limits", "count", literal(0), literal(2)),
    ];
    let (index, modules) = bounded(&source, rows);
    let p = Program::declare(&index, &modules);
    let messages: Vec<&str> = p.refusals.iter().map(|r| r.message.as_str()).collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(messages[0].contains("two bounds"), "{messages:?}");
    assert!(
        messages[1].contains("allowed range is 1..=2"),
        "{messages:?}"
    );
}

#[test]
fn resolved_bounds_extract_to_canonical_header_rows() {
    let (index, modules) = bounded(RECORDS, declared());
    let p = Program::declare(&index, &modules);
    assert!(p.refusals.is_empty(), "{:?}", p.refusals);
    let resolved: Vec<(&str, u32, u64, u64, Vec<&str>)> = p
        .field_bounds()
        .iter()
        .map(|b| {
            (
                p.decls[b.record.index()].path.0.name.as_str(),
                b.field,
                b.min,
                b.max,
                b.dependencies.iter().map(|d| d.0.name.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        resolved,
        [
            ("Limits", 1, 1, 64, vec!["COUNT_MAX"]),
            ("Limits", 0, 1, 4096, vec![]),
            ("Policy", 0, 1, 16777216, vec!["ROOT"]),
        ]
    );
    // Extraction writes the rows as declared, in the header's key order, so the
    // ABI record accepts them unchanged.
    let rows = p.bound_declarations(&app());
    let canonical = hirsel_core_layout::driver_abi::ExtendedDeclarations {
        bounds: declared(),
        ..Default::default()
    }
    .canonical()
    .unwrap();
    assert_eq!(rows, canonical.bounds);
    assert!(
        p.bound_declarations(&PackageId {
            name: "other".into(),
            version: "1".into(),
        })
        .is_empty()
    );
}
