use super::*;

#[test]
fn bounded_integer_controls() {
    let errors = run_case(&root().join("fixtures/numeric-generics/consumer/integers.hirsel"));
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn bounded_numeric_words_and_diagnostics() {
    let mut errors = run_case(&root().join("fixtures/numeric-generics/consumer/words.hirsel"));
    for name in [
        "numeric-generic-root",
        "numeric-rigid-refused",
        "numeric-checked",
    ] {
        errors.extend(run_case(&root().join(format!("cases/body/{name}.hirsel"))));
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

pub(super) fn check(
    path: &Path,
    source: &str,
    module: &Module,
    functions: &HashMap<String, FuncId>,
    units: &[hirsel_core_materialize::Unit<'_>],
) {
    if !path
        .parent()
        .unwrap()
        .ends_with("numeric-generics/consumer")
    {
        return;
    }
    let costs: Vec<_> = case_source::expectations(source)
        .filter_map(|e| e.strip_prefix("cost ")?.split_once(" = "))
        .collect();
    if costs.is_empty() {
        return closed_float_code(units);
    }
    for (generic, mono) in costs {
        let calls: Vec<_> = case_source::expectations(source)
            .filter_map(|e| e.strip_prefix("run ")?.split(' ').next())
            .filter_map(|call| call.strip_prefix(generic)?.strip_prefix('('))
            .collect();
        assert!(!calls.is_empty(), "cost {generic}: no runs");
        for args in calls {
            let [g, m] = [generic, mono].map(|name| {
                let call = format!("{name}({args}");
                match residue::call_args(module, functions, &call) {
                    Some(Ok((f, words))) => eval::run(module, f, &words, 1 << 20),
                    other => panic!("cost {call}: {other:?}"),
                }
            });
            assert_eq!(
                (g.steps, g.used, m.used),
                (m.steps, 0, 0),
                "steps and admitted bytes of {generic}({args} against {mono}"
            );
        }
    }
}

fn closed_float_code(units: &[hirsel_core_materialize::Unit<'_>]) {
    use hirsel_core_ir::{BinaryOp, Callee, Inst};
    use hirsel_core_layout::Scalar;
    let mut checked = std::collections::BTreeSet::new();
    for unit in units {
        let module = unit.module;
        wf::module(module).unwrap();
        let function = &module.functions[unit.function.index()];
        let body = function.body.as_ref().unwrap();
        if !unit.identity.definition.package_is("arithmetic", "1") {
            continue;
        }
        for call in &body.calls {
            match call.callee {
                Callee::Direct(id) => {
                    let target =
                        &module.instances[module.functions[id.index()].instance.index()].definition;
                    assert!(!(target.package_is("core", "1") && target.0.modules == ["numeric"]));
                }
                Callee::Indirect(_) | Callee::Closure(_) | Callee::PackExport(_) => {
                    panic!("indirect call in {:?}", unit.identity)
                }
                Callee::Runtime(_) => {}
            }
        }
        let name = unit.identity.definition.0.name.as_str();
        if name != "separate" && name != "fused" {
            continue;
        }
        let [ty] = module.signatures[function.signature.index()]
            .results
            .as_slice()
        else {
            panic!("scalar float result")
        };
        let ty = &ty.ty();
        let width = match ty {
            Ty::Scalar(Scalar::F32) => 32,
            Ty::Scalar(Scalar::F64) => 64,
            _ => panic!("non-float result"),
        };
        let mut binary = Vec::new();
        let mut fused = 0;
        for inst in &body.insts {
            match *inst {
                Inst::Binary { result, op, .. } => {
                    assert_eq!(&body.values[result.index()], ty);
                    binary.push(op);
                }
                Inst::MulAdd { result, .. } => {
                    assert_eq!(&body.values[result.index()], ty);
                    fused += 1;
                }
                Inst::Convert { .. } => panic!("unexpected conversion in {name} at f{width}"),
                _ => {}
            }
        }
        if name == "fused" {
            assert!(binary.is_empty());
            assert_eq!(fused, 1);
        } else {
            assert_eq!(binary, [BinaryOp::Mul, BinaryOp::Sub]);
            assert_eq!(fused, 0);
        }
        checked.insert((name, width));
    }
    assert_eq!(
        checked,
        [
            ("separate", 32),
            ("separate", 64),
            ("fused", 32),
            ("fused", 64)
        ]
        .into_iter()
        .collect()
    );
}

pub(super) fn source_site(
    p: &Program,
    modules: &[ModuleInput],
    main: hirsel_core_resolve::ModuleId,
    qualified: bool,
    module: &Module,
    a: hirsel_core_ir::Anchor,
) -> String {
    let path = &module.items[a.item.index()];
    let Some(fd) = p.fns.iter().find(|fd| &fd.path == path) else {
        return format!("{path:?}");
    };
    let source = &modules[fd.at.module as usize];
    let syntax = &source.syntax;
    let at = (syntax.items[fd.at.item as usize].file_offset + a.start) as usize;
    let prefix = &syntax.source[..at];
    let line = prefix.lines().count() + usize::from(prefix.is_empty() || prefix.ends_with('\n'));
    let column = prefix.rsplit('\n').next().unwrap().chars().count() + 1;
    if source.id == main {
        format!("{line}:{column}")
    } else if !qualified {
        "core".into()
    } else {
        format!(
            "{}@{}/{}.hirsel:{line}:{column}",
            path.0.package.name,
            path.0.package.version,
            path.0.modules.join("/")
        )
    }
}
