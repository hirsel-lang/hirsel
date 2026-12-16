use super::*;

pub(super) fn run_request(
    invocation: Request<Opt>,
    mut check_fn: impl FnMut(&Path, &Path) -> R<Arc<CheckProduct>>,
) -> R<String> {
    let mut inputs = None;
    let mut store = None;
    for option in invocation.options {
        match option {
            Opt::Inputs(value) => inputs = Some(value),
            Opt::Store(value) => store = Some(value),
            Opt::Output(_) | Opt::Target(_) | Opt::CoreIr => {}
        }
    }
    let inputs = inputs.as_deref().ok_or("--inputs is required")?;
    let store = store.as_deref().ok_or("--store is required")?;
    if let Some(unexpected) = invocation.positional.as_deref() {
        bail!("unexpected argument `{unexpected}` for lean probe; pass definitions after `--`");
    }
    if invocation.arguments.is_empty() {
        bail!("at least one definition is required after `--`");
    }
    let paths = invocation
        .arguments
        .iter()
        .map(|arg| DefPath::from_full(arg).ok_or_else(|| format!("{arg}: invalid definition path")))
        .collect::<R<Vec<_>>>()?;
    let product = check_fn(Path::new(inputs), Path::new(store))?;
    probe(&product, &paths)
}

pub(super) fn probe(product: &CheckProduct, paths: &[DefPath]) -> R<String> {
    let mut out = String::new();
    let mut modules = BTreeMap::new();
    for path in paths {
        let full = path.to_string();
        let (prefix, name) = full
            .rsplit_once('/')
            .ok_or_else(|| format!("{path}: not a definition path"))?;
        let bindings = match modules.entry(prefix.to_owned()) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => e.insert(Bindings::load(prefix)?),
        };
        probe_one(product, path, prefix, name, bindings, &mut out)?;
    }
    Ok(out)
}

fn probe_one(
    product: &CheckProduct,
    path: &DefPath,
    prefix: &str,
    name: &str,
    bindings: &Bindings,
    out: &mut String,
) -> R<()> {
    let (_, file) = item_of(product, path).ok_or_else(|| format!("{path}: no syntax item"))?;
    let mut names = vec![name.to_owned()];
    let mut i = 0;
    while i < names.len() {
        let at = DefPath::from_full(&format!("{prefix}/{}", names[i]))
            .ok_or_else(|| format!("{}: bad path", names[i]))?;
        i += 1;
        let def = product
            .definitions
            .get(&at)
            .ok_or_else(|| format!("{at}: not a checked function"))?;
        let ir = def.ir().map_err(|e| e.to_string())?;
        for g in &ir.functions {
            let Some(body) = &g.body else { continue };
            if ir.instances[g.instance.index()].definition != at {
                continue;
            }
            for call in &body.calls {
                let Callee::Direct(c) = call.callee else {
                    continue;
                };
                let callee = &ir.instances[ir.functions[c.index()].instance.index()].definition;
                let callee_path = callee.to_string();
                let Some(rest) = callee_path.strip_prefix(&format!("{prefix}/")) else {
                    continue;
                };
                let same_file_fn = item_of(product, callee).is_some_and(|(item, fi)| {
                    fi == file && Src { item }.kind(item.root) == K::Function
                });
                if bindings.local(&names[i - 1], rest).is_some() {
                    continue;
                }
                if same_file_fn && !names.iter().any(|n| n == rest) {
                    names.push(rest.to_owned());
                }
            }
        }
    }
    let extracted = extract(product, prefix, &names, bindings)?;
    let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for r in &extracted.refusals {
        let reason = r
            .rsplit_once(" at ")
            .filter(|(_, at)| !at.contains(' '))
            .map_or(r.as_str(), |x| x.0);
        *reasons.entry(reason).or_default() += 1;
    }
    writeln!(out, "{path}: {} refusals", extracted.refusals.len()).unwrap();
    for (r, n) in reasons {
        writeln!(out, "  {n} x {r}").unwrap();
    }
    Ok(())
}
