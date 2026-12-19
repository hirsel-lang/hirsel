//! The core declarations a library reaches, read from its checked IR and
//! verified against `core/HOOK-ALLOWLIST`.
//!
//! An item reaches a core declaration two ways, and the inventory takes both:
//! - by name: every core definition its resolution finds (a function, a
//!   header-only operation that lowers to an instruction with no call row, a
//!   type written in a signature);
//! - by checked IR: every core path a checked body's rows hold without a
//!   name: an instance row (a call, a clone or finalizer hook, a compiler
//!   glue operation of `GLUE_OPERATIONS`), a type row's canonical text (a
//!   literal's String, each type argument), a dictionary, and a generic
//!   template's type and dictionary recipes. A callable adapter counts as
//!   its function.
use crate::CheckProduct;
use hirsel_core_front::GenericTemplate;
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::{ResolutionScratch, Target};
use std::collections::BTreeSet;
use std::io;

const CORE: &str = "core@1/";

/// Every core declaration the items of `package` whose module path starts
/// with `modules` reach, as `core@1/module/name`: the names each item
/// resolves to, and the rows each checked body's IR names.
pub fn core_inventory(
    product: &CheckProduct,
    package: &str,
    modules: &[String],
) -> io::Result<BTreeSet<String>> {
    let index = &product.index;
    let selected =
        |path: &DefPath| path.0.package.name == package && path.0.modules.starts_with(modules);
    let mut reached = BTreeSet::new();
    let mut scratch = ResolutionScratch::default();
    let mut items = 0;
    for file in &product.files {
        let module = index.module_path(file.module);
        if module.package.name != package || !module.modules.starts_with(modules) {
            continue;
        }
        for (ordinal, item) in file.syntax.items().enumerate() {
            items += 1;
            let resolution = scratch.resolve(index, file.module, file.file, ordinal as u32, item);
            for used in &resolution.names {
                if let Target::Definition(d) = used.target {
                    let path = index.definition_path(d);
                    if path.0.package.name == "core" {
                        reached.insert(path.to_string());
                    }
                }
            }
        }
    }
    for (path, definition) in &product.definitions {
        if !selected(path) {
            continue;
        }
        let ir = definition.ir()?;
        for key in &ir.instances {
            names(&key.definition.to_string(), &mut reached);
            key.dictionaries.iter().for_each(|d| names(d, &mut reached));
        }
        ir.types.iter().for_each(|t| names(&t.name, &mut reached));
        if let Some(template) = &definition.check.template {
            recipes(template, &mut reached);
        }
    }
    if items == 0 {
        return Err(io::Error::other(format!(
            "no item of `{package}` under `{}`",
            modules.join("/")
        )));
    }
    Ok(reached)
}

/// Every core declaration of the checked program, as `core@1/module/name`.
pub fn core_declarations(product: &CheckProduct) -> BTreeSet<String> {
    let index = &product.index;
    index
        .definitions()
        .map(|(id, _)| index.definition_path(id))
        .filter(|path| path.0.package.name == "core")
        .map(|path| path.to_string())
        .chain(
            hirsel_core_front::GLUE_OPERATIONS
                .iter()
                .map(|(module, name)| format!("{CORE}{module}/{name}")),
        )
        .collect()
}

/// The entries of `allowlist` text: one declaration per line; `#` starts a
/// comment and a `library ...` line names a gated library.
pub fn allowlist(text: &str) -> BTreeSet<String> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|line| !line.is_empty() && !line.starts_with("library "))
        .map(str::to_owned)
        .collect()
}

fn recipes(template: &GenericTemplate, reached: &mut BTreeSet<String>) {
    let parts = template
        .types
        .values()
        .map(|ty| &ty.name)
        .chain(template.calls.values().flat_map(|c| &c.dictionaries));
    for recipe in parts {
        for part in &recipe.0 {
            if let hirsel_core_front::NamePart::Text(text) = part {
                names(text, reached);
            }
        }
    }
    template.nested.values().for_each(|t| recipes(t, reached));
}

fn names(text: &str, reached: &mut BTreeSet<String>) {
    let mut rest = text;
    while let Some(at) = rest.find(CORE) {
        let tail = &rest[at..];
        let end = tail
            .find(|c: char| !(c.is_alphanumeric() || "_@/.$".contains(c)))
            .unwrap_or(tail.len());
        // A callable adapter is its function's value: the function is reached.
        let name = &tail[..end];
        reached.insert(name.strip_suffix("$callable").unwrap_or(name).to_owned());
        rest = &tail[end..];
    }
}
