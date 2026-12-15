//! CAP-4 manifest grant checking during `hirsel check` for `@test` entries
//! under `tests:` and `main` under explicit `program.grants: Some(...)`.
use crate::{
    Applicability, CheckProduct, ContentHash, Edit, Fix, SecondaryRole, SecondarySpan, encode,
};
use hirsel_core_front::Program;
use hirsel_core_ids::{
    DefPath,
    launch::{GRANT_NAMES, GrantKind},
};
use hirsel_core_resolve::{Refusal, RefusalDetail};
use hirsel_core_syntax::{Span, Symbols};
use hirsel_pkg::package_dir::{Grants, MANIFEST, TestRuns};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

pub(crate) struct ManifestGrants {
    pub(crate) manifest_file: Option<(PathBuf, bytes::Bytes)>,
    decoded: Option<DeclaredGrants>,
}

struct DeclaredGrants {
    tests: Option<TestRuns>,
    program: Option<Grants>,
}

/// The grants a manifest declares, with the first error that left a list
/// undeclared.
fn parse(path: &Path, bytes: &[u8]) -> (DeclaredGrants, Option<io::Error>) {
    let _span = crate::meter::trace::span("manifest grant decode");
    crate::meter::count(crate::meter::Count::ManifestGrantParses, 1);
    let mut refused = None;
    let package = hirsel_pkg::package_manifest::Manifest::parse(bytes, path)
        .map_err(|error| refused = Some(io::Error::new(io::ErrorKind::InvalidData, error)))
        .ok()
        .and_then(|manifest| manifest.package);
    let tests = package
        .as_ref()
        .and_then(|pkg| pkg.tests.as_ref())
        .and_then(|tests| {
            TestRuns::from_config(tests, path)
                .map_err(|error| {
                    refused.get_or_insert(error);
                })
                .ok()
        });
    let program = package
        .as_ref()
        .and_then(|pkg| pkg.program.as_ref())
        .and_then(|program| program.grants.as_ref())
        .and_then(|grants| {
            hirsel_pkg::package_dir::grants::decode(grants.iter().cloned())
                .map_err(|error| {
                    refused.get_or_insert(io::Error::new(io::ErrorKind::InvalidData, error));
                })
                .ok()
        });
    (DeclaredGrants { tests, program }, refused)
}

impl crate::Driver {
    fn keyed_grants(&self, grants: ManifestGrants) -> io::Result<(ManifestGrants, ContentHash)> {
        let manifest_bytes = grants.manifest_file.as_ref().map(|(_, b)| b.as_ref());
        let key = ContentHash::of_parts(
            "hirsel.manifest-grants.v1",
            [&encode(&(
                manifest_bytes,
                &self.test_runtime_fixtures,
                self.test_runtime_env,
            ))?[..]],
        );
        Ok((grants, key))
    }

    pub(crate) fn prepare_manifest_grants(
        &self,
        manifest_dir: Option<&Path>,
    ) -> io::Result<(ManifestGrants, ContentHash)> {
        // Capture the exact bytes for request identity and diagnostics. Only
        // bound entries need their grant declarations decoded.
        let manifest_file = manifest_dir.and_then(|dir| {
            let path = dir.join(MANIFEST);
            let bytes = std::fs::read(&path).ok()?;
            Some((path, bytes.into()))
        });
        self.keyed_grants(ManifestGrants {
            manifest_file,
            decoded: None,
        })
    }

    /// The grants of a candidate's manifest. A list that does not decode
    /// fails the check rather than leaving it unchecked.
    pub(crate) fn captured_manifest_grants(
        &self,
        manifest: Option<(PathBuf, bytes::Bytes)>,
    ) -> io::Result<(ManifestGrants, ContentHash)> {
        let decoded = match &manifest {
            Some((path, bytes)) => match parse(path, bytes) {
                (grants, None) => Some(grants),
                (_, Some(refused)) => return Err(refused),
            },
            None => None,
        };
        self.keyed_grants(ManifestGrants {
            manifest_file: manifest,
            decoded,
        })
    }

    pub(crate) fn check_manifest_grants(
        &self,
        product: &mut CheckProduct,
        p: &Program<'_>,
        grants: ManifestGrants,
    ) {
        if product.native_entry.is_none() && product.test_entries.is_empty() {
            return;
        }
        let Some((path, bytes)) = grants.manifest_file else {
            return;
        };
        let declared = grants.decoded.unwrap_or_else(|| parse(&path, &bytes).0);
        check(
            product,
            p,
            &declared,
            &self.test_runtime_fixtures,
            self.test_runtime_env,
        );
    }
}

fn check(
    product: &mut CheckProduct,
    p: &Program<'_>,
    grants: &DeclaredGrants,
    fixtures: &BTreeMap<String, String>,
    auto_env: bool,
) {
    let mut refusals = Vec::new();
    if let Some(runs) = grants.tests.as_ref().filter(|runs| runs.from_manifest()) {
        for (test_path, binding) in &product.test_entries {
            let Ok(decl) = binding else {
                continue;
            };
            let (_, test_grants) = runs.for_test(test_path);
            let key = if runs.has_named(test_path) {
                format!("tests.runs[{test_path}].grants")
            } else {
                "tests.grants".to_owned()
            };
            check_entry(
                product,
                p,
                test_path,
                decl,
                test_grants,
                Some(fixtures),
                auto_env,
                &key,
                &mut refusals,
            );
        }
    }
    if let Some(program_grants) = &grants.program
        && let Some((entry_path, Ok(decl))) = &product.native_entry
    {
        check_entry(
            product,
            p,
            entry_path,
            decl,
            program_grants,
            None,
            false,
            "program.grants",
            &mut refusals,
        );
    }
    product.diagnostics.extend(refusals);
}

#[allow(clippy::too_many_arguments)]
fn check_entry(
    product: &CheckProduct,
    p: &Program<'_>,
    entry_path: &DefPath,
    decl: &crate::entry_binding::EntryDecl,
    grants: &Grants,
    fixtures: Option<&BTreeMap<String, String>>,
    auto_env: bool,
    manifest_key: &str,
    out: &mut Vec<Refusal>,
) {
    let Some(fd) = p.function(entry_path) else {
        return;
    };
    let mut dir_idx = 0usize;
    let mut loader_idx = 0usize;
    for (i, param) in decl.parameters.iter().enumerate() {
        let Some(kind) = hirsel_pkg::grant::kind_of_type(&param.ty).and_then(GrantKind::from_tag)
        else {
            continue;
        };
        let satisfied = match kind {
            GrantKind::Args
            | GrantKind::Places
            | GrantKind::Seed
            | GrantKind::TelemetrySource
            | GrantKind::Exec => true,
            GrantKind::Foreign => match param.foreign_interface() {
                Some(interface) if product.contains_foreign_module(interface) => {
                    grants.foreign.contains(interface)
                }
                _ => true,
            },
            GrantKind::Dir => {
                if fixtures.is_some_and(|map| map.contains_key(&param.name)) {
                    true
                } else {
                    let ok = dir_idx < grants.directories.len();
                    dir_idx += 1;
                    ok
                }
            }
            GrantKind::Hub => grants.hub_entries.contains_key(&param.name),
            GrantKind::ChildCall => grants.child_calls.contains_key(&param.name),
            GrantKind::Secret => grants.secrets.iter().any(|g| g.parameter() == param.name),
            GrantKind::Cred => grants.creds.iter().any(|g| g.parameter() == param.name),
            GrantKind::Loader => {
                let ok = loader_idx < grants.loader_pools.len();
                loader_idx += 1;
                ok
            }
            GrantKind::Cores => grants.cores.is_some(),
            GrantKind::Env => auto_env || (grants.mask() & GrantKind::Env.bit()) != 0,
            GrantKind::Net
            | GrantKind::Clock
            | GrantKind::Random
            | GrantKind::Stdout
            | GrantKind::Stderr
            | GrantKind::Stdin
            | GrantKind::Process
            | GrantKind::Tasks
            | GrantKind::Handover
            | GrantKind::Compiler
            | GrantKind::Telemetry => (grants.mask() & kind.bit()) != 0,
        };
        if satisfied {
            continue;
        }
        let capability = GRANT_NAMES[kind as usize];
        let site = fd.params.get(i).map_or(fd.site, |p| p.site);
        let remedy = match (kind, fixtures.is_some()) {
            (GrantKind::ChildCall, _) => format!(
                "add a ChildCall grant naming parameter `{}`, its manager class and its registered entry to `{manifest_key}`",
                param.name
            ),
            (GrantKind::Hub, _) => format!(
                "add a Hub grant naming parameter `{}` and its registered entry to `{manifest_key}`",
                param.name
            ),
            (GrantKind::Dir, true) => format!(
                "pass `--fixture {}=<dir>` to `hirsel test`, or add a directory grant to `{manifest_key}` in `{MANIFEST}`",
                param.name
            ),
            (GrantKind::Dir, false) => {
                format!("add `Dir(\"<dir>\")` to `{manifest_key}` in `{MANIFEST}`")
            }
            (GrantKind::Cores, _) => {
                format!("add `Cores=<N>` to `{manifest_key}` in `{MANIFEST}`")
            }
            _ => format!("add `{capability}` to `{manifest_key}` in `{MANIFEST}`"),
        };
        let message = format!(
            "grant `{capability}` for parameter `{}` is not in the run's configuration; {remedy}",
            param.name
        );
        out.push(Refusal {
            rule: "CAP-4".to_owned(),
            primary: site,
            causal: Vec::new(),
            declared: None,
            required: Some(capability.to_owned()),
            message,
            unresolved: None,
            detail: Some(Box::new(RefusalDetail::MissingGrant {
                capability: capability.to_owned(),
                param_name: param.name.clone(),
                manifest_key: manifest_key.to_owned(),
            })),
            callee: None,
            comparison: None,
        });
    }
}

pub(crate) fn manifest_secondary(product: &CheckProduct, r: &Refusal) -> Option<SecondarySpan> {
    let RefusalDetail::MissingGrant { manifest_key, .. } = r.detail.as_deref()? else {
        return None;
    };
    let (_, bytes) = product.manifest_file.as_ref()?;
    let (span, _, _) = find_grants_list(bytes, manifest_key)?;
    Some(SecondarySpan {
        site: crate::diagnostics::new_source_site(MANIFEST.to_owned(), span, Some(bytes)),
        role: SecondaryRole::DeclaredHere,
        label: Some(manifest_key.clone()),
    })
}

pub(crate) fn manifest_fixes(product: &CheckProduct, r: &Refusal) -> Vec<Fix> {
    let Some(RefusalDetail::MissingGrant {
        capability,
        manifest_key,
        ..
    }) = r.detail.as_deref()
    else {
        return Vec::new();
    };
    if !matches!(
        capability.as_str(),
        "Clock"
            | "Random"
            | "Stdout"
            | "Stderr"
            | "Stdin"
            | "Process"
            | "Tasks"
            | "Handover"
            | "Compiler"
            | "Telemetry"
    ) {
        return Vec::new();
    }
    let Some((_, bytes)) = product.manifest_file.as_ref() else {
        return Vec::new();
    };
    grant_insertion(bytes, manifest_key, capability)
        .map(|edit| Fix {
            verified: None,
            applicability: Applicability::Safe,
            signature: None,
            edits: vec![Edit {
                module: MANIFEST.to_owned(),
                ..edit
            }],
        })
        .into_iter()
        .collect()
}

/// The edit that appends `literal` to the grant list at `manifest_key` (`program.grants`,
/// `tests.grants`) of a `hirsel.hcfg`, or `None` when that list is not written as an
/// editable list. Its `module` is empty for the caller to name.
pub fn grant_insertion(bytes: &[u8], manifest_key: &str, literal: &str) -> Option<Edit> {
    let (span, has_items, editable) = find_grants_list(bytes, manifest_key)?;
    if !editable || span.end <= span.start + 1 {
        return None;
    }
    let insert_at = span.end - 1;
    let text = if has_items {
        format!(", {literal}")
    } else {
        literal.to_owned()
    };
    Some(Edit {
        module: String::new(),
        span: hirsel_envelope::Span {
            start: insert_at,
            end: insert_at,
        },
        line: None,
        column: None,
        end_line: None,
        end_column: None,
        old: String::new(),
        text,
    })
}

/// A grant list a manifest edit changed, named by the declaration that holds it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct GrantChange {
    /// `program.grants`, `tests.grants` or `tests.runs[<test>].grants`.
    pub declaration: String,
    /// The test a `tests.runs` entry configures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// The `grant_change` variant of a `tests.runs` entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// The editable grant lists of `before` that hold one of `edits`, with their
/// items before and in `after`.
pub fn grant_changes<'e>(
    before: &[u8],
    after: &[u8],
    edits: impl IntoIterator<Item = &'e Edit>,
) -> Vec<GrantChange> {
    let edits = edits.into_iter().collect::<Vec<_>>();
    let mut changes = Vec::new();
    for (declaration, run, variant, span) in grant_lists(before) {
        if !edits
            .iter()
            .any(|edit| edit.span.start >= span.start && edit.span.end < span.end)
        {
            continue;
        }
        let Some((after_span, _, true)) = find_grants_list(after, &declaration) else {
            continue;
        };
        changes.push(GrantChange {
            before: list_items(before, span),
            after: list_items(after, after_span),
            declaration,
            run,
            variant,
        });
    }
    changes
}

type GrantList = (String, Option<String>, Option<String>, Span);

fn grant_lists(bytes: &[u8]) -> Vec<GrantList> {
    let mut lists = Vec::new();
    for key in ["program.grants", "tests.grants"] {
        if let Some((span, _, true)) = find_grants_list(bytes, key) {
            lists.push((key.to_owned(), None, None, span));
        }
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return lists;
    };
    let toks = tokens(text);
    let Some(runs) = find_top_call_parens(&toks)
        .and_then(|top| find_field_value(&toks, top, "tests"))
        .and_then(|tests| find_inner_parens(&toks, tests, "Tests"))
        .and_then(|inner| find_field_value(&toks, inner, "runs"))
    else {
        return lists;
    };
    for i in runs.0..runs.1 {
        let (token, _) = toks[i];
        let Some(test) = token
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        else {
            continue;
        };
        if toks.get(i + 1).map(|t| t.0) != Some(",")
            || toks.get(i + 2).map(|t| t.0) != Some("TestRun")
        {
            continue;
        }
        let key = format!("tests.runs[{test}].grants");
        if let Some((span, _, true)) = find_grants_list(bytes, &key)
            && let Some(open) = toks.iter().position(|t| t.1.start == span.start)
            && open >= 2
            && toks[open - 1].0 == "("
        {
            let variant = toks[open - 2].0.to_owned();
            lists.push((key, Some(test.to_owned()), Some(variant), span));
        }
    }
    lists
}

fn list_items(bytes: &[u8], span: Span) -> Vec<String> {
    let inner = &bytes[span.start as usize + 1..span.end as usize - 1];
    let mut items = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (i, byte) in inner.iter().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                items.push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    items.push(&inner[start..]);
    items
        .into_iter()
        .map(|item| String::from_utf8_lossy(item).trim().to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

fn tokens(text: &str) -> Vec<(&str, Span)> {
    let mut symbols = Symbols::default();
    let lexed = hirsel_core_syntax::lex(text, &mut symbols);
    lexed
        .tokens
        .iter()
        .filter(|t| !t.kind.is_trivia() && t.span.end > t.span.start)
        .map(|t| (&text[t.span.start as usize..t.span.end as usize], t.span))
        .collect()
}

fn find_grants_list(bytes: &[u8], manifest_key: &str) -> Option<(Span, bool, bool)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let toks = tokens(text);
    let top_parens = find_top_call_parens(&toks)?;
    if manifest_key == "tests.grants" {
        let tests_val = find_field_value(&toks, top_parens, "tests")?;
        let inner = find_inner_parens(&toks, tests_val, "Tests")?;
        let grants_val = find_field_value(&toks, inner, "grants")?;
        let (span, has_items) = bracket_span(&toks, grants_val)?;
        return Some((span, has_items, true));
    }
    if manifest_key == "program.grants" {
        let prog_val = find_field_value(&toks, top_parens, "program")?;
        let inner = find_inner_parens(&toks, prog_val, "Program")?;
        let grants_val = find_field_value(&toks, inner, "grants")?;
        let some_parens = find_inner_parens(&toks, grants_val, "Some")?;
        let (span, has_items) = bracket_span(&toks, some_parens)?;
        return Some((span, has_items, true));
    }
    if let Some(rest) = manifest_key.strip_prefix("tests.runs[")
        && let Some(test_name) = rest.strip_suffix("].grants")
    {
        let tests_val = find_field_value(&toks, top_parens, "tests")?;
        let inner = find_inner_parens(&toks, tests_val, "Tests")?;
        let runs_val = find_field_value(&toks, inner, "runs")?;
        if let Some(run_parens) = find_named_run_parens(&toks, runs_val, test_name)
            && let Some(gc_val) = find_field_value(&toks, run_parens, "grant_change")
        {
            for variant in ["ReplaceAll", "ReplaceNonDir", "Add"] {
                if let Some(var_parens) = find_inner_parens(&toks, gc_val, variant)
                    && let Some((span, has_items)) = bracket_span(&toks, var_parens)
                {
                    return Some((span, has_items, true));
                }
            }
            return Some((toks[gc_val.0].1, false, false));
        }
        let grants_val = find_field_value(&toks, inner, "grants")?;
        let (span, has_items) = bracket_span(&toks, grants_val)?;
        return Some((span, has_items, false));
    }
    None
}

fn match_close(toks: &[(&str, Span)], open: usize, open_ch: &str, close_ch: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, (t, _)) in toks.iter().enumerate().skip(open) {
        if *t == open_ch {
            depth += 1;
        } else if *t == close_ch {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn find_top_call_parens(toks: &[(&str, Span)]) -> Option<(usize, usize)> {
    let open = toks.iter().position(|(t, _)| *t == "(")?;
    let close = match_close(toks, open, "(", ")")?;
    Some((open + 1, close))
}

fn find_field_value(
    toks: &[(&str, Span)],
    range: (usize, usize),
    field: &str,
) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut i = range.0;
    while i < range.1 {
        let t = toks[i].0;
        if matches!(t, "(" | "[" | "{") {
            depth += 1;
        } else if matches!(t, ")" | "]" | "}") {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && t == field && i + 1 < range.1 && toks[i + 1].0 == ":" {
            let start = i + 2;
            let mut end = start;
            let mut d = 0usize;
            while end < range.1 {
                let u = toks[end].0;
                if matches!(u, "(" | "[" | "{") {
                    d += 1;
                } else if matches!(u, ")" | "]" | "}") {
                    d = d.saturating_sub(1);
                } else if d == 0 && u == "," {
                    break;
                }
                end += 1;
            }
            return Some((start, end));
        }
        i += 1;
    }
    None
}

fn find_inner_parens(
    toks: &[(&str, Span)],
    range: (usize, usize),
    ctor: &str,
) -> Option<(usize, usize)> {
    for i in range.0..range.1 {
        if toks[i].0 == ctor && i + 1 < range.1 && toks[i + 1].0 == "(" {
            let close = match_close(toks, i + 1, "(", ")")?;
            return Some((i + 2, close));
        }
    }
    None
}

fn find_named_run_parens(
    toks: &[(&str, Span)],
    runs_val: (usize, usize),
    test_name: &str,
) -> Option<(usize, usize)> {
    let quoted = format!("\"{test_name}\"");
    for i in runs_val.0..runs_val.1 {
        if toks[i].0 == quoted {
            for j in (i + 1)..runs_val.1 {
                if toks[j].0 == "(" {
                    let close = match_close(toks, j, "(", ")")?;
                    return Some((j + 1, close));
                }
            }
        }
    }
    None
}

fn bracket_span(toks: &[(&str, Span)], range: (usize, usize)) -> Option<(Span, bool)> {
    let open = (range.0..range.1).find(|&i| toks[i].0 == "[")?;
    let close = match_close(toks, open, "[", "]")?;
    let has_items = close > open + 1;
    Some((
        Span {
            start: toks[open].1.start,
            end: toks[close].1.end,
        },
        has_items,
    ))
}
