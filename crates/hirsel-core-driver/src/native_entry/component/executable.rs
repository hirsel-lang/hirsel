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
    module.step_free = module
        .step_free
        .into_iter()
        .map(|(id, mut v)| {
            v.body = map.function(v.body);
            (map.function(id), v)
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bodyless_codec_is_metadata_only() {
        let ir = r#"core v1
            type t0 = own "Pair" codec f0 { a: u64 }
            type t1 = own "Codec[Pair]" { x: u64 }
            sig g0 = () -> () dest t1
            sig g1 = () -> ()
            inst n0 = app@1/main/maker [] []
            inst n1 = app@1/main/root [] []
            inst n2 = app@1/main/child [] []
            fn f0 = n0 g0 extern
            fn f1 = n1 g1 {
            b0:
                call f2 g1 ()
                return
            }
            fn f2 = n2 g1 {
            b0:
                return
            }
        "#;
        let m = text::parse(ir).unwrap();
        wf::module(&m).unwrap();
        let (local, root) = project(m.clone(), FuncId(1)).unwrap();
        assert_eq!(root, FuncId(0));
        assert_eq!(local.link_symbols(), m.link_symbols()[1..]);
        assert!(local.types[0].codec.is_none());
        assert!(project(m.clone(), FuncId(0)).is_err());
        for op in ["v0: ptr(fn g0) = fnref f0", "call f0 g0 (&a0)"] {
            let code = if op.starts_with("call") {
                ir.replace("b0:\n                call f2 g1 ()",
                    "slot s0 = t1\naddr a0 = s0 : t1\nb0:\n  live s0\n  address a0\n  call f0 g0 (&a0)\n  dead s0")
            } else {
                ir.replace("call f2 g1 ()", op)
            };
            let referenced = text::parse(&code).unwrap();
            wf::module(&referenced).unwrap();
            assert!(
                project(referenced, FuncId(1))
                    .unwrap_err()
                    .contains("has no body")
            );
        }
    }
}
