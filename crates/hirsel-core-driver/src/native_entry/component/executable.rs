use hirsel_core_ir::renumber::{self, Renumber};
use hirsel_core_ir::*;
use std::collections::BTreeSet;

struct Functions {
    ids: Vec<Option<FuncId>>,
    missing: Option<FuncId>,
}

impl Renumber for Functions {
    fn ty(&mut self, x: TypeId) -> TypeId {
        x
    }
    fn signature(&mut self, x: SigId) -> SigId {
        x
    }
    fn pointee(&mut self, x: PtId) -> PtId {
        x
    }
    fn data(&mut self, x: StaticId) -> StaticId {
        x
    }
    fn item(&mut self, x: ItemId) -> ItemId {
        x
    }
    fn function(&mut self, id: FuncId) -> FuncId {
        self.ids
            .get(id.index())
            .copied()
            .flatten()
            .unwrap_or_else(|| {
                self.missing.get_or_insert(id);
                id
            })
    }
}

// Type metadata can name an uninstantiated codec maker. Only its metadata
// edge may disappear. All code edges pass through the checked function map.
pub(super) fn project(mut module: Module, root: FuncId) -> Result<(Module, FuncId), String> {
    if module.functions.iter().all(|f| f.body.is_some()) {
        return Ok((module, root));
    }
    let makers = module
        .types
        .iter()
        .flat_map(|t| [t.codec, t.key_codec])
        .flatten()
        .map(|f| FuncId(f.0))
        .collect::<BTreeSet<_>>();
    let mut ids = Vec::new();
    let mut symbols = Vec::new();
    for (i, (f, symbol)) in module
        .functions
        .iter()
        .zip(module.link_symbols())
        .enumerate()
    {
        let id = FuncId(i as u32);
        if f.body.is_some() {
            ids.push(Some(FuncId(symbols.len() as u32)));
            symbols.push(symbol);
        } else if makers.contains(&id) && !f.pack_export {
            ids.push(None);
        } else {
            return Err(format!(
                "the closed component reaches {symbol}, which has no body"
            ));
        }
    }
    let mut map = Functions { ids, missing: None };
    let root = map.function(root);
    module.functions.retain(|f| f.body.is_some());
    for body in module.functions.iter_mut().filter_map(|f| f.body.as_mut()) {
        renumber::body(&mut map, body);
    }
    for shape in &mut module.types {
        if shape.numbered() {
            let shape = std::sync::Arc::make_mut(shape);
            for edge in [&mut shape.codec, &mut shape.key_codec] {
                if edge.is_some_and(|id| map.ids.get(id.0 as usize) == Some(&None)) {
                    *edge = None;
                }
            }
            renumber::shape(&mut map, shape);
        }
    }
    module.code_variants = module
        .code_variants
        .into_iter()
        .map(|(id, v)| (map.function(id), v))
        .collect();
    module.descriptor_revisions = module
        .descriptor_revisions
        .into_iter()
        .map(|(id, v)| (map.function(id), v))
        .collect();
    module.placement_targets = module
        .placement_targets
        .into_iter()
        .map(|(id, targets)| {
            (
                map.function(id),
                targets.into_iter().map(|f| map.function(f)).collect(),
            )
        })
        .collect();
    if let Some(id) = map.missing {
        return Err(format!(
            "the closed component reaches {id:?}, which has no body"
        ));
    }
    wf::module(&module).map_err(|why| format!("invalid executable component: {why}"))?;
    if module.link_symbols() != symbols {
        return Err("codec metadata changes a closed component identity".into());
    }
    Ok((module, root))
}
