use crate::{Checked, package};
use hirsel_core_ids::DefPath;
use hirsel_core_ir::{FuncId, Identity, Module};
use std::{collections::HashMap, ops::Deref};

pub struct SourceProgram {
    pub modules: Vec<Module>,
    joined: Module,
    pub sites: Vec<u64>,
    _checked: Checked,
}
impl Deref for SourceProgram {
    type Target = Module;
    fn deref(&self) -> &Module {
        &self.joined
    }
}
impl SourceProgram {
    pub fn lower(source: &str, entry: Option<&str>) -> (Self, HashMap<String, FuncId>) {
        Self::lower_with_core(source, entry, &crate::repo().join("core/core"))
    }
    pub fn lower_with_core(
        source: &str,
        entry: Option<&str>,
        core: &std::path::Path,
    ) -> (Self, HashMap<String, FuncId>) {
        let entry = entry.map(|name| DefPath::from_full(&format!("app@1/main/{name}")).unwrap());
        let checked = Checked::source_with_core(source, entry, core);
        let product = &checked.product;
        let mut expected = source
            .lines()
            .filter_map(|l| l.trim().strip_prefix("// expect: refuse "))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut actual = product
            .diagnostics
            .iter()
            .filter(|r| product.index.module_path(r.primary.module).package == package("app"))
            .map(|r| {
                let path = product.index.module_path(r.primary.module);
                let file = checked
                    .corpus
                    .sources
                    .iter()
                    .find(|s| s.module == path)
                    .unwrap();
                let parsed = checked.corpus.parse();
                let at = checked
                    .corpus
                    .sources
                    .iter()
                    .position(|s| s.module == path)
                    .unwrap();
                let syntax = &parsed.files[at].syntax;
                let offset =
                    syntax.items[r.primary.item as usize].file_offset + r.primary.span.start;
                let before = &file.text[..offset as usize];
                format!(
                    "{} at {}:{}",
                    r.rule,
                    before.matches('\n').count() + 1,
                    before.rsplit('\n').next().unwrap().chars().count() + 1
                )
            })
            .collect::<Vec<_>>();
        actual.sort();
        expected.sort();
        assert_eq!(actual, expected, "source refusal rules and sites");
        let app_gaps = product
            .incomplete
            .iter()
            .filter(|r| product.index.module_path(r.primary.module).package == package("app"))
            .collect::<Vec<_>>();
        assert!(app_gaps.is_empty(), "{app_gaps:?}");
        assert!(product.resources.is_empty(), "{:?}", product.resources);
        let roots = product
            .definitions
            .values()
            .filter(|d| {
                d.definition.package_is("app", "1")
                    && d.check.function.is_some()
                    && d.check.refusals.is_empty()
                    && d.incomplete.is_empty()
                    && d.check
                        .template
                        .as_ref()
                        .is_none_or(|t| t.parameters.is_empty())
            })
            .map(|d| Identity::plain(d.definition.clone()))
            .collect::<Vec<_>>();
        Self::checked(checked, roots)
    }
    pub(super) fn checked(
        checked: Checked,
        roots: Vec<Identity>,
    ) -> (Self, HashMap<String, FuncId>) {
        let units = checked
            .product
            .units(
                roots.clone(),
                hirsel_core_driver::InstanceLimit::fixed(65_536),
            )
            .unwrap();
        let reached = units.modules().unwrap();
        let mut joined = hirsel_core_materialize::join(
            &reached,
            roots.first().expect("source fixture has a concrete root"),
        )
        .unwrap()
        .0;
        joined.toolchain_cursors = checked
            .product
            .index
            .supplied_by_toolchain(&package("core"));
        if let Err(error) = hirsel_core_ir::wf::module(&joined) {
            let listing = hirsel_core_ir::text::print(&joined);
            let function = error.split(':').next().unwrap();
            let id = function
                .strip_prefix('f')
                .and_then(|n| n.parse::<usize>().ok());
            let name = id
                .and_then(|i| joined.functions.get(i))
                .map(|f| &joined.instances[f.instance.index()]);
            let code = listing
                .split(&format!("\nfn {function} = "))
                .nth(1)
                .unwrap_or("")
                .split("\n}")
                .next()
                .unwrap_or("");
            panic!("{error} {name:?}\n{code}");
        }
        let names = joined
            .functions
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let key = &joined.instances[f.instance.index()];
                (roots.iter().any(|r| r.definition == key.definition)
                    && key.arguments.is_empty()
                    && f.body.is_some())
                .then(|| (key.definition.0.name.clone(), FuncId(i as u32)))
            })
            .collect();
        let modules = reached
            .iter()
            .map(|u| {
                let mut module = u.module.clone();
                module.toolchain_cursors = joined.toolchain_cursors;
                module
            })
            .collect();
        (
            Self {
                modules,
                sites: sites(&checked, &joined),
                joined,
                _checked: checked,
            },
            names,
        )
    }
}

fn sites(checked: &Checked, joined: &Module) -> Vec<u64> {
    let anchored = hirsel_core_ir::source::anchored_items(joined);
    checked
        .product
        .native_sources(&anchored)
        .unwrap()
        .item_sites(&joined.items)
        .unwrap()
}
