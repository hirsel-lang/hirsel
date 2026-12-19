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
    let (span, _, _) = hirsel_pkg::grant_lists::grants_list(bytes, manifest_key)?;
    Some(SecondarySpan {
        site: crate::diagnostics::new_source_site(
            MANIFEST.to_owned(),
            hirsel_core_syntax::Span {
                start: span.start,
                end: span.end,
            },
            Some(bytes),
        ),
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
    hirsel_pkg::grant_lists::grant_insertion(bytes, manifest_key, capability)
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
