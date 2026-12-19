use super::{CapturedSource, CheckRequest, DefPath, ModuleSource, PackageId, PackageManifest};
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_core_resolve::PackageNamespace;
use hirsel_core_syntax::{DocExample, Symbols, parse_bytes};
use std::collections::BTreeMap;
use std::io;

fn plan<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> io::Result<T> {
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.doc-examples.v1",
        include_bytes!(concat!("../../doc-examples.", "ir")),
        include_bytes!(concat!("../../doc-examples.", "digest")),
        encode_fixed(&input)?,
    )
    .map_err(io::Error::other)?;
    read_fixed(&bytes)
}

pub(in crate::request) fn examples(
    package: &PackageManifest,
) -> io::Result<Vec<(&ModuleSource, DocExample)>> {
    let mut sources: Vec<_> = package.sources.iter().collect();
    sources.sort_by_key(|s| &s.file);
    let mut rows = Vec::new();
    for s in &sources {
        let test = s.captured.as_ref().is_some_and(|c| c.test);
        rows.push((&s.modules, &s.package_path, test));
    }
    let mut examples = Vec::new();
    let mut symbols = Symbols::default();
    for index in plan::<Vec<usize>>((false, rows))? {
        let source = sources[index];
        let bytes = source.read()?;
        if !bytes.windows(3).any(|window| window == b"//!") {
            continue;
        }
        let parsed = parse_bytes(
            &bytes,
            hirsel_core_resolve::source_mode(source),
            &mut symbols,
        );
        if let Ok(Some(doc)) = parsed.syntax.module_doc()
            && let Some(example) = doc.example
        {
            examples.push((source, example));
        }
    }
    Ok(examples)
}

#[derive(serde::Deserialize)]
struct Plan {
    package: PackageId,
    aliases: BTreeMap<String, PackageId>,
    tests: Vec<(DefPath, String, String, Vec<u8>)>,
}

pub(super) fn add_examples(
    request: &mut CheckRequest,
    owner: &mut Option<PackageId>,
) -> io::Result<BTreeMap<DefPath, String>> {
    let packages = &request.inputs.packages;
    let subject = packages
        .iter()
        .find(|p| Some(&p.package) == owner.as_ref())
        .ok_or_else(|| io::Error::other("test --doc requires a package directory"))?;
    let ids: Vec<_> = packages.iter().map(|p| &p.package).collect();
    let examples = examples(subject)?;
    let mut rows = Vec::new();
    for (source, example) in &examples {
        let name = source
            .name(request.manifest.as_deref())?
            .unwrap_or_else(|| source.file.display().to_string());
        rows.push((&source.modules, name, example.line, &example.text));
    }
    let plan: Plan = plan((true, &subject.package, &subject.dependencies, ids, rows))?;
    let mut locations = BTreeMap::new();
    let mut sources = Vec::new();
    for ((source, _), (path, location, name, bytes)) in examples.into_iter().zip(plan.tests) {
        sources.push(ModuleSource {
            captured: Some(CapturedSource {
                bytes: bytes.into(),
                name: Some(name),
                on_disk: false,
                test: true,
            }),
            ..ModuleSource::disk(source.file.clone(), path.0.modules.clone(), false)
        });
        locations.insert(path, location);
    }
    *owner = Some(plan.package.clone());
    request.inputs.packages.push(PackageManifest {
        package: plan.package,
        comptime: Default::default(),
        dependencies: plan.aliases.values().cloned().collect(),
        namespace: Some(PackageNamespace {
            aliases: plan.aliases,
            ..Default::default()
        }),
        sources,
        toolchain: false,
    });
    Ok(locations)
}

#[cfg(test)]
#[path = "doc_examples_tests.rs"]
mod tests;
