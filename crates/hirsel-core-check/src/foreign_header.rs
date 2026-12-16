//! Checked facts for foreign interface inspection.
use hirsel_code_admission::foreign_header::contained_state_refusal;
pub use hirsel_code_admission::foreign_header::{Abi, Argument, Return};
use hirsel_core_front::{AbiParameter, AbiResult, ModuleInput, Program};
use hirsel_core_ids::encoding;
use hirsel_core_ids::{DefPath, ForeignThread};
use hirsel_core_resolve::{CorpusManifest, ModulePath, SourceId};
use std::collections::{BTreeMap, BTreeSet};
use std::io;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Print {
    Header,
    Abi,
}

/// A foreign module's symbol prefix, thread declaration, whether it is
/// contained, and a contained module's bound namespaces (FFI-2, FFI-10, FFI-11).
pub struct Manifested {
    pub prefix: String,
    pub binding: hirsel_core_ids::WasmBinding,
    pub contained: bool,
    pub thread: ForeignThread,
    pub imports: BTreeMap<String, Vec<String>>,
}

pub fn symbol_prefix<'a>(
    content: impl Iterator<Item = &'a hirsel_pkg::package_content::Content>,
    module: &DefPath,
) -> io::Result<Manifested> {
    let path = &module.0;
    let parts = module_parts(module);
    content
        .filter(|content| content.id.compiler_id() == path.package)
        .find_map(|content| content.foreign.get(&parts))
        .map(|foreign| Manifested {
            prefix: foreign.symbols.clone(),
            binding: foreign.binding().cloned().unwrap_or_default(),
            contained: foreign.wasm().is_some(),
            thread: foreign.thread(),
            imports: foreign.imports().cloned().unwrap_or_default(),
        })
        .ok_or_else(|| io::Error::other(format!("{module} is not a foreign module")))
}

fn module_parts(module: &DefPath) -> Vec<String> {
    let mut parts = module.0.modules.clone();
    parts.push(module.0.name.clone());
    parts
}

/// FFI-12: a contained interface's host state, from the import targets its
/// bound namespaces can name. Admission refuses targets that disagree on `S`
/// and a bound namespace that the module does not import, so when every
/// candidate takes one `S`, that is the state of any module that admits. With
/// no namespace bound, no import binds and the state is unit. Otherwise the
/// state rests on which targets the module imports, which no header says.
fn host_state(
    program: &Program<'_>,
    module: &DefPath,
    imports: &BTreeMap<String, Vec<String>>,
    allocator: bool,
) -> io::Result<Option<String>> {
    if imports.is_empty() {
        return Ok(None);
    }
    let bound: BTreeSet<&Vec<String>> = imports.values().collect();
    let states: BTreeSet<Option<String>> = (program.fns.iter())
        .filter(|function| {
            function.path.0.package == module.0.package && bound.contains(&function.path.0.modules)
        })
        .filter_map(|function| program.contained_callback(function).ok())
        .map(|lanes| {
            if allocator && lanes.is_allocator() {
                None
            } else {
                lanes.state
            }
        })
        .collect();
    let mut states = states.into_iter();
    match (states.next(), states.next()) {
        (Some(state), None) => Ok(state),
        (None, _) => Err(io::Error::other(format!(
            "FFI-12: {module} has no import target in its bound modules, so no header \
             can say whether it takes host state"
        ))),
        (Some(first), Some(second)) => {
            let takes = |state: Option<String>| {
                state.map_or("no host state".to_owned(), |s| format!("host state {s}"))
            };
            let mut taken = vec![takes(first), takes(second)];
            taken.extend(states.map(takes));
            Err(io::Error::other(format!(
                "FFI-12: the import targets of {module} take {}, so its host state \
                 depends on which of them its module imports",
                taken.join(" and ")
            )))
        }
    }
}

pub fn header_facts(
    inputs: CorpusManifest,
    module: &DefPath,
    manifested: &Manifested,
    print: Print,
    paths: &crate::diagnostics::DiagnosticPaths,
) -> io::Result<Vec<u8>> {
    let Manifested {
        prefix,
        binding,
        contained,
        thread,
        imports,
    } = manifested;
    let corpus = inputs.load()?;
    let parsed = corpus.parse();
    let inputs: Vec<_> = corpus
        .manifest
        .packages
        .iter()
        .flat_map(|p| &p.sources)
        .collect();
    for ((source, output), input) in corpus.sources.iter().zip(&parsed.files).zip(&inputs) {
        if let Some(error) = &output.resource_refusal {
            return Err(io::Error::other(format!(
                "{}: {error}",
                paths.display(&source.file, input.disk_path())
            )));
        }
        if let Some(error) = output.diagnostics.first() {
            return Err(io::Error::other(format!(
                "{}: {}: {}",
                paths.render_span(
                    &source.file,
                    input.disk_path(),
                    source.text.as_bytes(),
                    error.primary
                ),
                error.rule,
                error.message,
            )));
        }
    }
    let index = corpus.index(&parsed);
    let id = index
        .module(&ModulePath {
            package: module.0.package.clone(),
            modules: module_parts(module),
        })
        .ok_or_else(|| io::Error::other(format!("{module} is outside the package closure")))?;
    let modules = corpus
        .sources
        .iter()
        .zip(parsed.files)
        .enumerate()
        .map(|(i, (source, output))| ModuleInput {
            id: index.module(&source.module).unwrap(),
            source: SourceId(i as u32),
            syntax: output.syntax.into(),
        })
        .collect::<Vec<_>>();
    let program = Program::declare(&index, &modules);
    if let Some(refusal) = program.refusals.first() {
        let site = refusal.primary;
        let at = if let Some(file) = site.source {
            let file = file.0 as usize;
            let source = &corpus.sources[file];
            let base = modules[file]
                .syntax
                .items
                .get(site.item as usize)
                .map_or(0, |item| item.file_offset);
            let span = hirsel_core_syntax::Span {
                start: base + site.span.start,
                end: base + site.span.end,
            };
            paths.render_span(
                &source.file,
                inputs[file].disk_path(),
                source.text.as_bytes(),
                span,
            )
        } else {
            module.to_string()
        };
        return Err(io::Error::other(format!(
            "{at}: {}: {}",
            refusal.rule, refusal.message
        )));
    }
    if let Some(gap) = program.gaps.first() {
        return Err(io::Error::other(gap.what));
    }
    if let Some(error) = program.resource_refusals.first() {
        return Err(io::Error::other(error.message.clone()));
    }
    let mut signatures = program
        .foreign_abi(id)
        .ok_or_else(|| io::Error::other(format!("{module} is not a checked foreign module")))?;
    signatures.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    let state = if *contained {
        host_state(&program, module, imports, binding.host_allocator.is_some())?
    } else {
        None
    };
    let mut facts = encoding::encode_fixed(&(
        print == Print::Abi,
        contained,
        thread.as_str(),
        signatures.len(),
    ))?;
    for signature in signatures {
        let symbol = binding.symbol(prefix, &signature.name);
        // FFI-12: a contained header's `mut s: S` is its interface's host
        // state, never an operand, whatever ABI form `S` also has.
        let operands = if *contained {
            let abi = Abi::parse(&signature.header, true, state.as_deref()).ok_or_else(|| {
                let why = contained_state_refusal(&signature.header, state.as_deref())
                    .unwrap_or_else(|| "is not a contained foreign header".into());
                io::Error::other(format!("FFI-12: {} {why}", signature.path))
            })?;
            if matches!(abi.result, Return::Bytes) != binding.byte_result(&signature.name).is_some()
            {
                return Err(io::Error::other(format!(
                    "FFI-12: {} requires matching Bytes header and byte_results declaration",
                    signature.path
                )));
            }
            abi.arguments().count()
        } else {
            signature.params.len()
        };
        let skipped = signature.params.len() - operands;
        encoding::write_fixed_vec(&mut facts, &(symbol, signature.waits, operands))?;
        for (name, parameter) in &signature.params[skipped..] {
            encoding::write_fixed_vec(&mut facts, name)?;
            match parameter {
                AbiParameter::Scalar(s) => encoding::write_fixed_vec(&mut facts, &(0u8, s.name()))?,
                AbiParameter::List { element, mutable } => {
                    encoding::write_fixed_vec(&mut facts, &(1u8, element.name(), mutable))?
                }
                AbiParameter::Handle { kind, release } => encoding::write_fixed_vec(
                    &mut facts,
                    &(2u8, kind.definition_identity(), release),
                )?,
                AbiParameter::Dir => facts.push(3),
            }
        }
        match signature.result {
            AbiResult::Scalar(s) => encoding::write_fixed_vec(&mut facts, &(0u8, s.name()))?,
            AbiResult::New(kind) => {
                encoding::write_fixed_vec(&mut facts, &(1u8, kind.definition_identity()))?
            }
            AbiResult::Bytes => facts.push(2),
            AbiResult::Unit => facts.push(3),
        }
    }
    Ok(facts)
}
