use super::{CheckProduct, DefPath, R, snapshot::Snapshot};
use hirsel_core_ir::{FuncId, Identity, Module, source::SourceMap};
use hirsel_core_layout::Target;
use std::collections::BTreeMap;

pub(super) fn capture(
    product: &CheckProduct,
    prefix: &str,
    names: &[String],
    target: Target,
) -> R<Snapshot> {
    let (module, roots, sources) = link(product, prefix, names)?;
    Snapshot::capture(module, roots, target, None, &sources)
}

pub(super) fn write_residue(
    product: &CheckProduct,
    prefix: &str,
    names: &[String],
    output: &std::path::Path,
) -> R<()> {
    use hirsel_core_ids::encoding::write_fixed_vec;
    use hirsel_core_ir::residue;
    use std::io::Write;

    let (linked, roots, sources) = link(product, prefix, names)?;
    let positions = sources.positions();
    let render = crate::request::output::diagnostic_program()?;
    super::write_output(output, |file| {
        let mut facts = vec![4, 1];
        let mut flush = |facts: &mut Vec<u8>, finished: bool| {
            if !finished && facts.len() < 64 * 1024 {
                return Ok(());
            }
            let bytes = render(std::mem::replace(facts, vec![4, 0]))?;
            file.write_all(&bytes).map_err(|e| e.to_string())
        };
        let mut planned = residue::specialize_with_report(&linked, &roots, |row, outcome| {
            let site = row
                .anchor
                .and_then(|a| positions.position(&linked.items[a.item.index()], a.start))
                .map(|(f, l, c)| (&f.path, u64::from(l), u64::from(c)));
            let name = linked.render_instance(linked.functions[row.function.index()].instance);
            let point = (name, row.headers, row.block, row.instruction, site);
            let check = (row.kind, row.proven, outcome.label(), row.fact, row.reason);
            write_fixed_vec(&mut facts, &(false, point, check)).map_err(|e| e.to_string())?;
            flush(&mut facts, false)
        })?;
        residue::version(&mut planned);
        for function in &planned.functions {
            let Some(body) = &function.body else { continue };
            for (checked, fast) in residue::guarded_loops(body) {
                let name = planned.render_instance(function.instance);
                write_fixed_vec(&mut facts, &(true, name, checked, fast))
                    .map_err(|e| e.to_string())?;
                flush(&mut facts, false)?;
            }
        }
        flush(&mut facts, true)
    })
}

fn link(
    product: &CheckProduct,
    prefix: &str,
    names: &[String],
) -> R<(Module, Vec<FuncId>, SourceMap)> {
    let roots = names
        .iter()
        .map(|name| {
            let path = DefPath::from_full(&format!("{prefix}/{name}"))
                .ok_or_else(|| format!("{name}: invalid definition path"))?;
            Ok(Identity::plain(path))
        })
        .collect::<R<Vec<_>>>()?;
    let first = roots.first().ok_or("no functions named")?;
    let units = product
        .units(
            roots.iter().cloned(),
            hirsel_core_driver::InstanceLimit::fixed(hirsel_core_driver::DEFAULT_INSTANCE_LIMIT),
        )
        .map_err(|error| error.to_string())?;
    let (module, _) = units.joined(first).map_err(|error| error.to_string())?;
    drop(units);
    let functions: BTreeMap<_, _> = module
        .functions
        .iter()
        .enumerate()
        .filter(|(_, function)| function.body.is_some())
        .map(|(index, _)| {
            let function = FuncId(index as u32);
            (module.code_identity(function), function)
        })
        .collect();
    let roots = roots
        .iter()
        .map(|root| {
            functions
                .get(&root.digest())
                .copied()
                .ok_or_else(|| format!("{}: no linked definition", root.definition))
        })
        .collect::<R<Vec<_>>>()?;
    let sources = product
        .native_sources(&module.items)
        .map_err(|error| error.to_string())?;
    Ok((module, roots, sources))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_driver::{CheckRequest, Driver, LibraryInput, Meter};
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::path::Path;
    use std::time::Instant;

    #[test]
    fn linked_langarena_round_trips_as_checked_coreir() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let directory = tempfile::tempdir().unwrap();
        let mut inputs = hirsel_driver_fixtures::langarena_inputs(
            &root,
            &root.join("core/core"),
            &root.join("core/langarena"),
        );
        inputs
            .packages
            .last_mut()
            .unwrap()
            .sources
            .retain(|source| source.modules.len() == 1);
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(
                CheckRequest {
                    manifest: None,
                    inputs,
                    store: directory.path().join("store"),
                    library: LibraryInput::Sources,
                    entry: None,
                },
                &mut Meter::new(false),
            )
            .unwrap();
        assert!(product.accepted(), "{:?}", product.diagnostics);

        let start = Instant::now();
        let snapshot = capture(
            &product,
            "langarena@1/template",
            &["main".into()],
            Target::X86_64Linux,
        )
        .unwrap();
        let mut bytes = Vec::new();
        snapshot.write(&mut bytes).unwrap();
        let decoded = Snapshot::read(bytes.as_slice()).unwrap();
        let printed = decoded.print();
        assert_eq!(printed, hirsel_core_ir::text::print(&snapshot.module));
        assert_eq!(snapshot, decoded);
        let hash = |module: &hirsel_core_ir::Module| {
            let mut state = DefaultHasher::new();
            module.hash(&mut state);
            state.finish()
        };
        assert_eq!(hash(&snapshot.module), hash(&decoded.module));
        eprintln!(
            "LangArena template/main: {} functions, {} instructions, {} bytes, {:?}",
            snapshot.module.functions.len(),
            snapshot
                .module
                .functions
                .iter()
                .filter_map(|function| function.body.as_ref())
                .map(|body| body.insts.len())
                .sum::<usize>(),
            bytes.len(),
            start.elapsed(),
        );
    }
}
