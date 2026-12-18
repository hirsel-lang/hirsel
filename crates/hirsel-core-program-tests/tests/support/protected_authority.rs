/// `core/core/protected.authority` is exactly the rows the kit's protected form
/// sites generate, over the production modules and every `// test-of:`
/// compilation: a missing, extra, altered or unsorted row fails here before a
/// host denies the entry at Invoke.
#[test]
fn protected_authority_is_generated_from_the_kit() {
    use hirsel_core_program_tests::Checked;
    let repo = hirsel_core_program_tests::repo();
    let mut checked = vec![Checked::source("", None)];
    let mut tests: Vec<_> = std::fs::read_dir(repo.join("core/core/tests"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|x| x == "hirsel"))
        .collect();
    tests.sort();
    for path in tests {
        let source = std::fs::read_to_string(&path).unwrap();
        let module = source
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("// test-of: core."));
        if let Some(module) = module {
            checked.push(Checked::core_with_fixture(module, &source));
        }
    }
    let mut rows = std::collections::BTreeSet::new();
    for c in &checked {
        if let Some(d) = c.product.diagnostics.first() {
            panic!("{}", c.product.render_refusal(d).unwrap());
        }
        rows.extend(c.product.protected_authority.iter().cloned());
    }
    let generated: String = rows.into_iter().map(|row| row + "\n").collect();
    let file = std::fs::read_to_string(repo.join("core/core/protected.authority")).unwrap();
    assert!(
        file == generated,
        "core/core/protected.authority differs from the generated inventory:\n{generated}"
    );
}

/// Changes within the closure require fresh implementation evidence.
/// Only a change to reviewed semantics changes the operator grant.
#[test]
fn protected_identity_binds_the_kernel_closure() {
    use hirsel_core_program_tests::Checked;
    let fixture = |shift: &str, step: &str, extra: &str| {
        format!(
            r#"
const PROBE_SHIFT: u64 = {shift}

@private_kernel
fn probe_step(ikm: Bytes, mut result: Bytes) noalloc {{
    for i in 0u64 .. list.len(result) {{
        result[i] = {step}
    }}
}}

@private_kernel
fn probe(source: Bytes, witness: Bytes, a: Bytes, b: Bytes, mut scratch: Bytes, mut result: Bytes) noalloc {{
    let _ = list.len(witness) + list.len(a) + list.len(b) + list.len(scratch)
    probe_step(source, mut result)
}}

const PROBE: protected.Contract = protected.Contract(
    meaning: "1111111111111111111111111111111111111111111111111111111111111111",
    inputs: "ikm kdf existing 0",
    disclosure: "-",
    output: "inherit_narrowed",
    witness: 0,
    scratch: 0,
    result: 0,
    steps: 1,
    per: 0,
    block: 0,
    record: 1,
)

pkg secret fn probe_seal(s: Secret[Bytes], len: u64) -> Result[Secret[Bytes], SecretError] {{
    protected.seal(probe, PROBE, s, b"", b"", len, "mac")
}}
{extra}
"#
        )
    };
    let kit: std::collections::BTreeSet<_> = Checked::source("", None)
        .product
        .protected_authority
        .iter()
        .cloned()
        .collect();
    let row = |source: String| {
        let checked = Checked::core_with_fixture("protected_hkdf_sha256", &source);
        if let Some(d) = checked.product.diagnostics.first() {
            panic!("{}", checked.product.render_refusal(d).unwrap());
        }
        let rows: Vec<_> = checked
            .product
            .protected_authority
            .iter()
            .filter(|row| !kit.contains(*row))
            .cloned()
            .collect();
        assert_eq!(rows.len(), 1, "{rows:?}");
        use hirsel_core_ir::{Identity, wf::private_kernel};
        let root = Identity::plain(
            hirsel_core_ids::DefPath::from_full("core@1/protected_hkdf_sha256/probe_seal").unwrap(),
        );
        let units = checked
            .product
            .units(
                [root.clone()],
                hirsel_core_driver::InstanceLimit::fixed(65536),
            )
            .unwrap();
        let (module, _) = units.joined(&root).unwrap();
        let bindings = private_kernel::bindings(&module).unwrap();
        let [(kernel, entry)] = bindings.as_slice() else {
            panic!("expected one atomic invoke")
        };
        let digest =
            hirsel_core_eval::protected::coreir_digest(&module, *kernel, &entry[..]).unwrap();
        assert_eq!(hirsel_core_ids::hex::encode(&entry[96..128]), rows[0][..64]);
        (rows[0].clone(), entry[128..].to_vec(), digest)
    };
    let step = "ikm[i + PROBE_SHIFT]";
    let base = row(fixture("0", step, ""));
    assert!(base.0.ends_with(" - inherit_narrowed 1 ikm kdf existing 0"));
    assert_eq!(
        row(fixture("0", step, "")),
        base,
        "same closure, same identity"
    );
    assert_eq!(
        row(fixture("0", step, "fn unrelated() -> u64 { 7 }")),
        base,
        "an item outside the closure"
    );
    let shifted = row(fixture("1", step, ""));
    let rewritten = row(fixture("0", "ikm[i + PROBE_SHIFT] ^ 1u8", ""));
    for changed in [&shifted, &rewritten] {
        assert_eq!(changed.0, base.0);
        assert_ne!(changed.1, base.1);
        assert_ne!(changed.2, base.2);
    }
    assert_ne!(shifted.1, rewritten.1);
    let broader = row(fixture("0", step, "").replace("inherit_narrowed", "exact_uses:1:1..32"));
    assert_ne!(broader.0, base.0);
    let pair = row(fixture("0", step, "")
        .replace("record: 1", "record: 0")
        .replace("inherit_narrowed", "exact_uses:1:1..32")
        .replace(
            "source: Bytes, witness",
            "source: Bytes, second: Bytes, witness",
        )
        .replace(
            "let _ = list.len(witness)",
            "let _ = list.len(second) + list.len(witness)",
        )
        .replace(
            "ikm kdf existing 0",
            "left combine operator-provisioned 32 right combine operator-provisioned 32",
        )
        .replace(
            "s: Secret[Bytes], len",
            "s: Secret[Bytes], t: Secret[Bytes], len",
        )
        .replace(
            "protected.seal(probe, PROBE, s,",
            "protected.seal2(probe, PROBE, s, t,",
        ));
    assert!(pair.0.ends_with(
        " 2 left combine operator-provisioned 32 right combine operator-provisioned 32"
    ));
}

#[test]
fn checked_hirsel_component_is_independent_of_application_code() {
    use hirsel_core_driver::{
        InstanceLimit,
        native::{Backend, protected::generate},
    };
    use hirsel_core_ids::{CodegenProfile, DefPath};
    use hirsel_core_ir::Identity;
    use hirsel_core_layout::Target;
    use hirsel_core_program_tests::Checked;
    let root =
        Identity::plain(DefPath::from_full("core@1/protected_hkdf_sha256/derive_secret").unwrap());
    let first = Checked::source("", None);
    let next = Checked::source("fn unrelated() -> u64 { 7 }", None);
    let mut failures = Vec::new();
    for backend in [Backend::Cranelift, Backend::Llvm] {
        for target in Target::ALL {
            for profile in [
                CodegenProfile::Dev,
                CodegenProfile::Size,
                CodegenProfile::Speed,
            ] {
                let candidate = |checked: &Checked| {
                    generate(
                        &checked.product,
                        root.clone(),
                        InstanceLimit::fixed(65536),
                        backend,
                        target,
                        profile,
                    )
                };
                let (unit, records) = match candidate(&first) {
                    Ok(candidate) => candidate,
                    Err(e) => {
                        failures.push((backend, target, profile, e));
                        continue;
                    }
                };
                assert!(unit.len() > 4096);
                assert_eq!(
                    u64::from_le_bytes(unit[72..80].try_into().unwrap()),
                    unit.len() as u64
                );
                assert_eq!(records.lines().count(), 2);
                if profile == CodegenProfile::Speed {
                    let (other, evidence) = candidate(&next).unwrap();
                    assert!(unit == other);
                    assert_eq!(records, evidence);
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn protected_pair_has_exact_roles_layout_and_disclosure() {
    use hirsel_core_program_tests::Checked;
    let source = std::fs::read_to_string(
        hirsel_core_program_tests::repo().join("core/core/tests/protected_pair.hirsel"),
    )
    .unwrap();
    let check = |text: &str| Checked::core_with_fixture("protected_hkdf_sha256", text);
    let ok = check(&source);
    if let Some(d) = ok.product.diagnostics.first() {
        panic!("{}", ok.product.render_refusal(d).unwrap());
    }
    for (name, form, count) in [("combine", 5, 2), ("update", 6, 1)] {
        let path = format!("core@1/protected_hkdf_sha256/{name}");
        let root =
            hirsel_core_ir::Identity::plain(hirsel_core_ids::DefPath::from_full(&path).unwrap());
        let units = ok
            .product
            .units(
                [root.clone()],
                hirsel_core_driver::InstanceLimit::fixed(65536),
            )
            .unwrap();
        let (module, _) = units.joined(&root).unwrap();
        hirsel_core_ir::wf::module(&module).unwrap();
        let [(_, row)] = hirsel_core_ir::wf::private_kernel::bindings(&module).unwrap()[..] else {
            panic!("missing invoke for {name}")
        };
        assert_eq!((row[0], row[8], row[32]), (form, count, 4));
    }
    for (before, after, reason) in [
        (
            "COMBINE, left, right,",
            "COMBINE, right, left,",
            "protected operands",
        ),
        ("status:1", "status:2", "protected result or disclosure"),
        (
            "left: Bytes, right: Bytes",
            "right: Bytes, left: Bytes",
            "protected result or disclosure",
        ),
        (
            "Secret[Pair]",
            "Secret[Bytes]",
            "protected result or disclosure",
        ),
        (
            "secret fn combine(",
            "fn combine(",
            "a protected invocation requires a secret fn",
        ),
    ] {
        let bad = check(&source.replacen(before, after, 1));
        let errors = bad
            .product
            .diagnostics
            .iter()
            .map(|d| bad.product.render_refusal(d).unwrap())
            .collect::<Vec<_>>();
        assert!(
            errors.iter().any(|e| e.contains(reason)),
            "{before} => {after}: {errors:?}"
        );
    }
}

#[test]
fn private_credential_operations_stay_in_the_checked_module() {
    use hirsel_core_ir::{Callee, HostOp, Identity, RtOp, wf};
    use hirsel_core_program_tests::Checked;
    let checked = Checked::source("", None);
    if let Some(d) = checked.product.diagnostics.first() {
        panic!("{}", checked.product.render_refusal(d).unwrap());
    }
    for (name, expected) in [
        ("acquire", &[HostOp::CredBegin, HostOp::CredCommit][..]),
        (
            "renew",
            &[HostOp::CredBegin, HostOp::CredCommit, HostOp::CredReference][..],
        ),
        (
            "use_access",
            &[HostOp::CredReference, HostOp::CredUseChecked][..],
        ),
    ] {
        let path = format!("core@1/cred/{name}");
        let root = Identity::plain(hirsel_core_ids::DefPath::from_full(&path).unwrap());
        let units = checked
            .product
            .units(
                [root.clone()],
                hirsel_core_driver::InstanceLimit::fixed(65536),
            )
            .unwrap();
        let (mut module, _) = units.joined(&root).unwrap();
        wf::module(&module).unwrap();
        let mut sites = Vec::new();
        for f in &module.functions {
            let Some(b) = &f.body else { continue };
            for call in &b.calls {
                if let Callee::Runtime(RtOp::Host(op)) = call.callee
                    && op.cred_intake()
                {
                    sites.push((op, f.instance));
                }
            }
        }
        assert_eq!(sites.len(), expected.len());
        for &op in expected {
            assert!(
                sites.iter().any(|&(actual, _)| actual == op),
                "{name} lacks {op:?}"
            );
        }
        module.instances[sites[0].1.index()].definition =
            hirsel_core_ids::DefPath::from_full("app@1/main/ordinary").unwrap();
        let err = wf::module(&module).unwrap_err();
        assert!(err.contains("private credential operation"), "{err}");
    }
}
