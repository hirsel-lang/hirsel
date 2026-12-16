use super::options::allow_text;
use hirsel_cli_output::Failure as EditFailure;
use hirsel_core_driver::reachability::authority::card::{Card, names};
use hirsel_pkg::package_content::{Id, Root};
use hirsel_pkg_registry::registry_select::ReleaseFacts;
use hirsel_pkg_registry::registry_verify::Role;
use serde::Serialize;
use std::collections::BTreeMap;

const WELL_KNOWN: [&str; 3] = ["hirsel.ai", "pkg.hirsel.ai", "github.com/hirsel-lang"];

#[derive(Serialize)]
pub(crate) struct Consent {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) root: String,
    pub(crate) release: String,
    pub(crate) mode: &'static str,
    pub(crate) witnesses: Vec<String>,
    pub(crate) scope: Scope,
    pub(crate) card: Summary,
    pub(crate) age_seconds: u64,
    pub(crate) min_age_seconds: u64,
    pub(crate) status: &'static str,
    pub(crate) advisories: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) confusable: Vec<String>,
}

#[derive(Serialize)]
pub(crate) struct Scope {
    pub(crate) name: String,
    pub(crate) generation: Option<String>,
    pub(crate) proof: Proof,
    pub(crate) grants: BTreeMap<&'static str, usize>,
}

#[derive(Serialize)]
pub(crate) struct Proof {
    pub(crate) channel: &'static str,
}

#[derive(Serialize)]
pub(crate) struct Summary {
    pub(crate) reach: Vec<&'static str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) unresolved: bool,
    pub(crate) exports: usize,
}

impl Summary {
    pub(crate) fn of(card: Option<&Card>) -> Self {
        Self {
            reach: card.map_or_else(Vec::new, |card| names(card.reached.kinds)),
            unresolved: card.is_some_and(|card| card.reached.unresolved.is_some()),
            exports: card.map_or(0, |card| card.exports.len()),
        }
    }
}

fn proof(scope: &str) -> Proof {
    Proof {
        channel: if scope.contains('/') {
            "forge-org"
        } else {
            "https"
        },
    }
}

impl Consent {
    pub(crate) fn new(
        id: &Id,
        version: String,
        root: Root,
        facts: ReleaseFacts,
        card: Option<&Card>,
        bound: &[&str],
    ) -> Self {
        let mut grants = BTreeMap::new();
        for grant in facts.binding.iter().flat_map(|binding| &binding.grants) {
            let role = match grant.role {
                Role::Owner => "owner",
                Role::Publisher { .. } => "publisher",
            };
            *grants.entry(role).or_default() += 1;
        }
        Self {
            name: id.name.clone(),
            version,
            root: root.to_string(),
            release: facts.release.to_string(),
            mode: if facts.witnesses.is_empty() {
                "preview"
            } else {
                "witnessed"
            },
            witnesses: facts.witnesses,
            scope: Scope {
                proof: proof(&facts.scope),
                name: facts.scope,
                generation: facts.binding.map(|binding| binding.generation.to_string()),
                grants,
            },
            card: Summary::of(card),
            age_seconds: facts.age,
            min_age_seconds: facts.wait,
            status: facts.finding.status,
            advisories: facts.finding.advisories.into_keys().collect(),
            confusable: confusable(&id.name, bound),
        }
    }

    pub(crate) fn text(&self) -> Result<String, String> {
        crate::receipt::render(
            "consent",
            (
                (
                    &self.name,
                    &self.version,
                    &self.root,
                    &self.release,
                    &self.witnesses,
                ),
                &self.scope,
                (self.card.exports, self.card.unresolved, &self.card.reach),
                (
                    self.age_seconds,
                    self.min_age_seconds,
                    self.status,
                    &self.advisories,
                    &self.confusable,
                ),
            ),
        )
    }
}

pub(crate) fn needs_allow(id: &Id, reach: u32, allow: u32) -> Option<EditFailure> {
    (reach & !allow != 0).then(|| {
        let ceiling = names(reach)
            .iter()
            .map(|kind| format!("\"{kind}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let allow_arg = allow_text(reach | allow);
        let detail = format!(
            "{id} reaches {}; its binding's ceiling would be authority = [{ceiling}]; rerun with --allow {allow_arg}",
            names(reach & !allow).join(", "),
        );
        let refusal = hirsel_envelope::Refusal::new(
            hirsel_envelope::RefusalCode::NeedsAllow,
            hirsel_envelope::ExitClass::NeedsFlag,
            detail,
            hirsel_envelope::RetryPolicy::None,
            Some("allow".to_owned()),
        );
        let mut diag = hirsel_envelope::Diagnostic::from_refusal(&refusal);
        diag.kind = hirsel_envelope::DiagnosticKind::Authority;
        diag.repair = Some(hirsel_envelope::RepairFact::NeedsConsentFlag {
            flag: "--allow".to_owned(),
            values: names(reach | allow).into_iter().map(str::to_owned).collect(),
        });
        EditFailure::with_diagnostics(refusal, vec![diag])
            .with_rerun(&["--allow"], vec!["--allow".to_owned(), allow_arg])
    })
}

pub(crate) fn authority_denied(
    detail: &str,
    violations: &[hirsel_core_driver::reachability::authority::AuthorityViolation],
    cwd: &std::path::Path,
) -> EditFailure {
    if violations.is_empty() {
        return EditFailure::negative(hirsel_envelope::RefusalCode::AuthorityDenied, detail);
    }
    let refusal = hirsel_envelope::Refusal::new(
        hirsel_envelope::RefusalCode::AuthorityDenied,
        hirsel_envelope::ExitClass::Negative,
        detail,
        hirsel_envelope::RetryPolicy::None,
        None,
    );
    let mut edits = Vec::new();
    let diagnostics = violations
        .iter()
        .map(|violation| {
            let mut diag = violation.to_diagnostic();
            if let Some(fix) = super::edit::ceiling(cwd, violation) {
                diag.fixes.push(fix.clone());
                edits.push(hirsel_envelope::NextAction::Edit {
                    fix,
                    summary: Some(format!("widen the ceiling of {}", violation.row)),
                });
            }
            diag
        })
        .collect();
    EditFailure::with_diagnostics(refusal, diagnostics).with_edits(edits)
}

pub(crate) fn skeleton(name: &str) -> String {
    let mut folded: String = name
        .chars()
        .filter(|c| !matches!(c, '-' | '_'))
        .map(|c| match c.to_ascii_lowercase() {
            '0' => 'o',
            '1' => 'l',
            other => other,
        })
        .collect();
    for (from, to) in [("rn", "m"), ("vv", "w"), ("cl", "d")] {
        folded = folded.replace(from, to);
    }
    folded
}

fn confusable(name: &str, bound: &[&str]) -> Vec<String> {
    let mine = skeleton(name);
    let scope = name.rsplit_once('/').map_or(name, |(scope, _)| scope);
    let mut found: Vec<String> = bound
        .iter()
        .filter(|other| **other != name && skeleton(other) == mine)
        .map(|other| (*other).to_owned())
        .collect();
    found.extend(
        WELL_KNOWN
            .iter()
            .filter(|known| **known != scope && skeleton(known) == skeleton(scope))
            .map(|known| (*known).to_owned()),
    );
    found.sort();
    found.dedup();
    found
}

pub(crate) fn bound_names<'a>(
    workspace: &'a hirsel_pkg::package_workspace::Workspace,
    shared: Option<&'a hirsel_pkg::package_manifest::Workspace>,
) -> Vec<&'a str> {
    use hirsel_pkg::package_manifest::Dependency;
    workspace
        .members
        .values()
        .flat_map(|member| member.edges.keys())
        .chain(shared.into_iter().flat_map(|shared| {
            shared
                .dependencies
                .values()
                .filter_map(|dependency| match dependency {
                    Dependency::Published(id, ..)
                    | Dependency::Member(id, ..)
                    | Dependency::Toolchain(id) => Some(id),
                    Dependency::Inherited => None,
                })
        }))
        .map(|bound| bound.name.as_str())
        .collect()
}

pub(crate) fn refusal(
    id: &Id,
    card: Option<&Card>,
    allow: u32,
    authority: &[String],
    violations: &[hirsel_core_driver::reachability::authority::AuthorityViolation],
    cwd: &std::path::Path,
) -> Box<dyn std::error::Error> {
    if let Some(mut failure) = card
        .filter(|card| card.reached.unresolved.is_none())
        .and_then(|card| needs_allow(id, card.reached.kinds, allow))
    {
        if !violations.is_empty() {
            failure
                .diagnostics
                .extend(violations.iter().map(|v| v.to_diagnostic()));
        }
        return failure.into();
    }
    authority_denied(&authority.join("\n"), violations, cwd).into()
}

#[cfg(test)]
#[test]
fn consent_text_keeps_scope_witnesses_and_the_exact_version_warning() {
    let card = Consent {
        name: "fixture.test/json".into(),
        version: "1.2.3".into(),
        root: "root".into(),
        release: "7".into(),
        mode: "witnessed",
        witnesses: vec!["first".into(), "second".into()],
        scope: Scope {
            name: "fixture.test".into(),
            generation: Some("3".into()),
            proof: Proof { channel: "https" },
            grants: [("owner", 1), ("publisher", 2)].into(),
        },
        card: Summary {
            reach: vec!["fs", "net"],
            unresolved: false,
            exports: 4,
        },
        age_seconds: 3599,
        min_age_seconds: 3600,
        status: "active",
        advisories: vec!["one".into(), "two".into()],
        confusable: vec!["fixture.test/js0n".into()],
    };
    assert_eq!(
        card.text().unwrap(),
        concat!(
            "fixture.test/json 1.2.3   root   release #7 (witnessed by first, second)\n",
            "  scope      fixture.test · https · generation 3 · grants: 1 owner, 2 publisher\n",
            "  card       4 exports · reaches fs, net\n",
            "  age        3599 s (< 1 h, named exactly)   status active   advisories one, two\n",
            "warning    confusable: fixture.test/json looks like fixture.test/js0n\n",
        )
    );
}
