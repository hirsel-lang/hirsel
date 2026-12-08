//! Sufficient evidence only. A declaration-authority card stops at the defining package
//! of a lent implementation. Here an unexamined or indirect implementation is not proof.
use crate::CheckProduct;
use hirsel_core_front::{
    CODEC, DeclBody, FnDecl, INERT, Kind, Mode, Program, Repr, TyId, TyKind, has_bounds,
};
use hirsel_core_ids::{DefPath, PackageId};
use hirsel_core_ir::{Callee, RtOp};
use hirsel_core_resolve::{CorpusManifest, DefinitionKind};
use std::collections::{BTreeMap, BTreeSet};
use std::io;

fn data(p: &Program<'_>, ty: TyId) -> bool {
    // Validate even phantom arguments. Neither `inert` nor layout erasure implies
    // an instantiated API took only owned codec data.
    use hirsel_core_front::Role;
    let mut seen = BTreeSet::new();
    let mut todo = vec![ty];
    while let Some(ty) = todo.pop() {
        if !seen.insert(ty) {
            continue;
        }
        match p.types.kind(ty) {
            TyKind::Unit | TyKind::Scalar(_) => (),
            TyKind::Array(t, _) => todo.push(*t),
            TyKind::Tuple(ts) => todo.extend(ts),
            TyKind::Adt(id, ts) => {
                let d = &p.decls[id.index()];
                todo.extend(ts);
                if d.structural || matches!(d.role, Some(Role::List | Role::String | Role::Map)) {
                    // Core-owned data containers; every element/argument is checked below.
                } else if d.role.is_none()
                    && !d.opaque
                    && d.generics.is_empty()
                    && d.repr == Repr::Own
                    && d.finalizer.is_none()
                    && d.clone_body.is_none()
                    && d.extra.as_ref().is_none_or(|e| e.validate.is_none())
                {
                    todo.extend(d.all_fields().map(|f| f.ty));
                    if let DeclBody::Alias(t) = d.body {
                        todo.push(t);
                    }
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        if !matches!(p.kind(ty), Kind::Plain | Kind::Own)
            || has_bounds(&p.decls, &p.types, ty, &[]) & (CODEC | INERT) != (CODEC | INERT)
        {
            return false;
        }
    }
    true
}

fn boundary(p: &Program<'_>, f: &FnDecl) -> bool {
    f.generics.is_empty()
        && f.anchors.is_empty()
        && f.region_anchors.is_empty()
        && data(p, f.result)
        && f.params.iter().all(|param| {
            data(p, param.ty)
                && (param.mode == Mode::Take
                    || param.mode == Mode::View
                        && matches!(p.types.kind(param.ty), TyKind::Scalar(_) | TyKind::Unit))
        })
}

/// Accept a closed direct body and walk *all* its checked call, reference, computed
/// constant and hook links. Unknown operations, opaque specialization, function-pointer
/// calls and missing bodies require approval, rather than inheriting an empty reach set.
fn body(product: &CheckProduct, path: &DefPath) -> io::Result<Option<BTreeSet<DefPath>>> {
    let Some(record) = product.definitions.get(path) else {
        return Ok(None);
    };
    if record.check.function.is_none()
        || record.check.template.is_some()
        || !record.check.refusals.is_empty()
        || !record.incomplete.is_empty()
        || record.check.resource_refusal.is_some()
    {
        return Ok(None);
    }
    let ir = record.ir()?;
    if ir
        .functions
        .iter()
        .filter_map(|f| f.body.as_ref())
        .flat_map(|b| &b.calls)
        .any(|c| !matches!(c.callee, Callee::Direct(_) | Callee::Runtime(_)))
        || ir.instances.iter().any(|key| !key.dictionaries.is_empty())
    {
        return Ok(None);
    }
    let deps = &record.authority;
    if !deps.body.bound.is_empty()
        || deps.calls.iter().any(|c| !c.arguments.is_empty())
        || deps.runtime.iter().any(|op| {
            !matches!(
                op,
                RtOp::CompareBytes
                    | RtOp::StaticString
                    | RtOp::ZeroBytes
                    | RtOp::Sha256Blocks
                    | RtOp::Sha512Blocks
                    | RtOp::StaticFrozen
                    | RtOp::CheckCancel
            )
        })
    {
        return Ok(None);
    }
    Ok(Some(
        deps.calls
            .iter()
            .map(|call| call.definition.clone())
            .chain(record.check.computed.iter().cloned())
            .collect(),
    ))
}

pub(crate) fn proven(
    p: &Program<'_>,
    product: &CheckProduct,
    inputs: &CorpusManifest,
    entry: &DefPath,
) -> io::Result<BTreeSet<PackageId>> {
    if !product.accepted() {
        return Ok(BTreeSet::new());
    }
    let mut inventory = BTreeMap::<_, Vec<_>>::new();
    for (key, def) in product.index.definitions() {
        let path = product.index.definition_path(key);
        inventory
            .entry(path.0.package.clone())
            .or_default()
            .push((path, *def));
    }
    let constants: BTreeMap<_, _> = p.constants.iter().map(|c| (&c.path, c)).collect();
    let types: BTreeMap<_, _> = p.decls.iter().map(|d| (&d.path, d)).collect();
    let packages: BTreeMap<_, _> = inputs
        .packages
        .iter()
        .map(|pkg| (&pkg.package, pkg))
        .collect();
    let mut safe = BTreeSet::new();
    let mut bodies = BTreeMap::<DefPath, Option<BTreeSet<DefPath>>>::new();
    'candidate: for package in &inputs.packages {
        if package.package == entry.0.package
            || package.toolchain
            || package.namespace.as_ref().is_none_or(|n| n.root.is_none())
        {
            continue;
        }
        let mut closure = BTreeSet::new();
        let mut todo = vec![&package.package];
        while let Some(next) = todo.pop() {
            if !closure.insert(next) {
                continue;
            }
            let Some(pkg) = packages.get(next) else {
                continue 'candidate;
            };
            if pkg.sources.iter().any(|s| s.foreign.is_some())
                || pkg.namespace.as_ref().is_some_and(|n| {
                    !n.foreign_inputs.is_empty()
                        || n.authority.iter().any(|(_, _, mask)| *mask != 0)
                })
            {
                continue 'candidate;
            }
            todo.extend(&pkg.dependencies);
        }
        let Some(defs) = inventory.get(&package.package) else {
            continue;
        };
        let mut roots = Vec::new();
        for (path, def) in defs {
            match def.kind {
                DefinitionKind::Constant => {
                    let Some(c) = constants.get(path) else {
                        continue 'candidate;
                    };
                    if !data(p, c.ty) || c.value.is_none() && !c.computed {
                        continue 'candidate;
                    }
                    if c.computed {
                        roots.push(path.clone())
                    }
                }
                DefinitionKind::Function => {
                    let Some(f) = p.function(path) else {
                        continue 'candidate;
                    };
                    if !f.generics.is_empty()
                        || f.is_test
                        || def.visibility.is_public() && !boundary(p, f)
                    {
                        continue 'candidate;
                    }
                    roots.push(path.clone());
                }
                DefinitionKind::Type => {
                    let Some(d) = types.get(path) else {
                        continue 'candidate;
                    };
                    if !d.generics.is_empty()
                        || d.repr != Repr::Own
                        || d.opaque
                        || d.finalizer.is_some()
                        || d.clone_body.is_some()
                        || d.summary.holds != 0
                        || d.extra.as_ref().is_some_and(|e| e.validate.is_some())
                    {
                        continue 'candidate;
                    }
                    if def.visibility.is_public()
                        && (d.declared & CODEC == 0
                            || !d.all_fields().all(|f| data(p, f.ty))
                            || matches!(d.body,DeclBody::Alias(t) if !data(p,t)))
                    {
                        continue 'candidate;
                    }
                }
                DefinitionKind::Clone => continue 'candidate,
            }
        }
        let mut seen = BTreeSet::new();
        while let Some(path) = roots.pop() {
            if !seen.insert(path.clone()) {
                continue;
            }
            if !closure.contains(&path.0.package) {
                continue 'candidate;
            }
            let next = match bodies.entry(path.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => e.insert(body(product, &path)?),
            };
            let Some(next) = next else {
                continue 'candidate;
            };
            for child in next.iter() {
                if path.0.package != child.0.package
                    && !p.function(child).is_some_and(|f| boundary(p, f))
                    && !constants.get(child).is_some_and(|c| data(p, c.ty))
                {
                    continue 'candidate;
                }
                roots.push(child.clone());
            }
        }
        safe.insert(package.package.clone());
    }
    // A pure scalar signature alone doesn't show whether the wrapper called it or
    // transported its code pointer. Inspect the checked incoming references too.
    for (caller, record) in &product.definitions {
        if safe.is_empty() {
            break;
        }
        // A descriptor can cross without there being a direct call in this body.
        // Inspect its instance inventory rather than using the called-functions filter.
        if inputs
            .packages
            .iter()
            .any(|pkg| pkg.toolchain && pkg.package == caller.0.package)
        {
            continue;
        }
        let ir = record.ir()?;
        for f in &ir.functions {
            let Some(body) = &f.body else { continue };
            for inst in &body.insts {
                if let hirsel_core_ir::Inst::FunctionRef { function, .. }
                | hirsel_core_ir::Inst::DescriptorRef { function, .. } = inst
                {
                    let callee = &ir.instances[ir.functions[function.index()].instance.index()]
                        .definition
                        .0
                        .package;
                    if *callee != caller.0.package {
                        safe.remove(callee);
                    }
                }
            }
        }
    }
    Ok(safe)
}
