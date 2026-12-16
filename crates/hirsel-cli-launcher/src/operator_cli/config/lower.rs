//! Lower a checked `app.hirsel` release, or one standalone package, onto host registrations.
//! The checked plan is the only source of hosted roots, classes, sites and policy.
use super::{
    Class, Declaration, Error, Failure, Publication, Root, class_line, h, pins, published,
    refuse_managed_delegation,
};
use crate::operator::ClassLine;
use crate::operator::{Record, StackCondition, StackDependency};
use hirsel_config_schema::{Config, Limits};
use hirsel_core_driver::app::{
    self, Capture, CheckedPlan, Command, Diagnostic, Discovery, Evaluator, Fact, Kind, Protocol,
    Selection,
};
use hirsel_pkg_registry::package_sources::PackageSources;
use std::collections::BTreeMap;
use std::path::Path;

/// Check the composition a deploy target names. `None` when it names no `app.hirsel`:
/// a `*.hcfg` file, or a directory without one, deploys as a standalone package.
pub fn open_release(
    compiler: hirsel_core_ids::CompilerIdentity,
    store: &Path,
    target: &Path,
    offline: bool,
    package_store: Option<&Path>,
) -> Result<Option<(Evaluator, CheckedPlan)>, Diagnostic> {
    let store_error = |message: &str| Diagnostic {
        category: "APP-STORE".into(),
        message: message.into(),
        key: String::new(),
        slot: String::new(),
        sites: Vec::new(),
    };
    let standalone = || match package_store {
        Some(_) => Err(store_error(
            "--package-store requires an app.hirsel composition",
        )),
        None => Ok(None),
    };
    let (invocation, position) = if target.is_dir() {
        (target, Path::new("."))
    } else if target.extension().is_some_and(|e| e == "hirsel") && target.is_file() {
        let parent = target.parent().unwrap_or(Path::new("/"));
        (parent, Path::new(target.file_name().unwrap_or_default()))
    } else {
        return standalone();
    };
    let sources = PackageSources::new(package_store.map(Path::to_owned)).map_err(store_error)?;
    let Discovery::Composition(capture) =
        app::discover_with_sources(invocation, position, sources)?
    else {
        return standalone();
    };
    let mut evaluator = Evaluator::new(compiler, store).map_err(|e| store_error(&e.to_string()))?;
    let selection = Selection {
        command: Command::Deploy,
        offline,
        ..Default::default()
    };
    let plan = evaluator.check(&capture, &selection)?;
    Ok(Some((evaluator, plan)))
}

/// Bind each root's effective grants to the grants it requests.
/// Recipe verification stays with the caller that read and checked each object.
pub fn settle(plan: &mut CheckedPlan) -> Result<(), String> {
    let grants = plan
        .requested_grants
        .iter()
        .filter(|(k, _)| !plan.effective_grants.contains_key(*k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<BTreeMap<_, _>>();
    plan.bind_effective_grants(&grants)
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    <sha2::Sha256 as sha2::Digest>::digest(bytes).into()
}

fn package(bytes: &[u8], path: &Path) -> Result<h::Package, Error> {
    h::Package::read(bytes, Limits::default())
        .map_err(|report| report.render(Some(path), bytes).into())
}

fn condition(value: &str) -> Result<StackCondition, Error> {
    Ok(match value {
        "started" => StackCondition::StackStarted,
        "healthy" => StackCondition::StackHealthy,
        "completed_job" => StackCondition::StackCompletedJob,
        other => return Err(format!("unknown readiness condition {other}").into()),
    })
}

impl Declaration {
    /// Open a deploy target for a resumed or inspected release with the saved recipe bindings.
    pub fn open(
        compiler: hirsel_core_ids::CompilerIdentity,
        target: &Path,
        assignments: &[String],
        recipes: &BTreeMap<String, String>,
        package_store: Option<&Path>,
    ) -> Result<Self, Failure> {
        let input = |why: String| Failure::input("manifest", why);
        let store = hirsel_config_schema::user_config::compiler_store().map_err(Failure::io)?;
        let Some((evaluator, mut plan)) =
            open_release(compiler, &store, target, false, package_store)
                .map_err(|d| input(d.to_string()))?
        else {
            let manifest = if target.is_dir() {
                target.join("hirsel.hcfg")
            } else {
                target.to_owned()
            };
            return Self::standalone(&manifest, assignments).map_err(|e| input(e.to_string()));
        };
        let pairs = recipes
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect::<Vec<_>>();
        plan.bind_recipes(&pairs).map_err(input)?;
        settle(&mut plan).map_err(input)?;
        let capture = evaluator
            .revalidate(&plan)
            .map_err(|d| input(d.to_string()))?;
        Self::from_plan(&plan, &capture, assignments).map_err(|e| input(e.to_string()))
    }

    /// One package without a composition: its Program's grants and nothing else. Sites,
    /// classes, limits and readiness belong in an `app.hirsel`.
    pub fn standalone(manifest: &Path, assignments: &[String]) -> Result<Self, Error> {
        hirsel_core_eval::validate::install();
        let bytes = hirsel_config_schema::read_bounded(std::fs::File::open(manifest)?)?;
        let package = package(&bytes, manifest)?;
        let grants = package
            .program
            .as_ref()
            .ok_or("a standalone deploy needs the package's Program")?
            .grants
            .clone()
            .unwrap_or_default();
        hirsel_pkg::package_dir::grants::decode(grants.clone())?;
        let name = package.name.rsplit('/').next().unwrap_or(&package.name);
        let root = Root {
            name: name.to_owned(),
            job: false,
            grants,
            pins: pins(&package)?,
            recipe: None,
            memory: None,
            record: None,
            spread: None,
            publications: Vec::new(),
            classes: Vec::new(),
            dependencies: Vec::new(),
            assets: Vec::new(),
            manifest_digest: sha256(&bytes),
        };
        let digest =
            hirsel_core_ids::ContentHash::of_parts("hirsel.app.standalone.v1", [bytes.as_slice()]);
        let base = manifest.parent().map(Path::to_owned).unwrap_or_default();
        Self::new(
            vec![root],
            BTreeMap::new(),
            (bytes, digest.0),
            None,
            base,
            None,
            assignments,
        )
    }

    /// Lower each hosted root and job of a checked plan. A fact this host cannot carry
    /// refuses by name rather than deploying a release that differs from its review.
    pub fn from_plan(
        plan: &CheckedPlan,
        capture: &Capture,
        assignments: &[String],
    ) -> Result<Self, Error> {
        let manifest = |selector: &str| captured_manifest(capture, selector);
        let selector = |key: &str, kinds: &[Kind]| {
            plan.provenance
                .iter()
                .find(|(f, _)| f.key == key && kinds.contains(&f.kind))
                .map(|(f, _)| f.package.clone())
                .ok_or_else(|| format!("{key}: no package declares this root"))
        };
        let hosted = plan
            .release
            .roots
            .iter()
            .map(|k| (k, false))
            .chain(plan.release.jobs.iter().map(|k| (k, true)));
        let mut roots = Vec::new();
        for (key, job) in hosted {
            let (package, manifest_digest) = manifest(&selector(key, &[Kind::Host, Kind::Job])?)?;
            let grants = package
                .program
                .as_ref()
                .and_then(|p| p.grants.clone())
                .unwrap_or_default();
            let mut root = Root {
                name: key.clone(),
                job,
                grants,
                pins: pins(&package)?,
                recipe: plan.release.recipes.get(key).cloned().flatten(),
                memory: None,
                record: None,
                spread: None,
                publications: Vec::new(),
                classes: Vec::new(),
                dependencies: Vec::new(),
                assets: Vec::new(),
                manifest_digest,
            };
            for fact in plan.release.configuration.iter().filter(|f| &f.key == key) {
                lower(&mut root, fact, &plan.ship.files, &manifest)?;
            }
            roots.push(root);
        }
        let digest = hirsel_core_ids::hex::decode_lower_32(&plan.desired_state_digest)
            .ok_or("invalid desired state digest")?;
        Self::new(
            roots,
            plan.release.recipes.clone(),
            (plan.desired_bytes(), digest),
            Some(plan.key.clone()),
            capture.root().to_owned(),
            Some(capture.resolution().store.cache.clone()),
            assignments,
        )
    }
}

/// The manifest of the workspace package at `selector`, as `capture` read it.
fn captured_manifest(capture: &Capture, selector: &str) -> Result<(h::Package, [u8; 32]), Error> {
    let workspace = &capture.resolution().workspace;
    let member = workspace.members.values().find(|m| {
        let d = m.directory.to_string_lossy();
        (if d.is_empty() { "." } else { d.as_ref() }) == selector
    });
    let path = capture.root().join(selector).join("hirsel.hcfg");
    let external;
    let bytes = match member {
        Some(m) => workspace
            .member_manifest(m)
            .ok_or("missing captured manifest")?,
        None => {
            external = capture.ceiling_manifest(selector)?;
            &external
        }
    };
    Ok((package(bytes, &path)?, sha256(bytes)))
}

fn class(fact: &Fact, package: h::Package) -> Result<Class, Error> {
    Ok(Class {
        param: fact.slot.clone(),
        template: fact.peer.clone(),
        pinned: fact.required,
        publications: fact.publications,
        policy: fact
            .class_policy
            .clone()
            .ok_or("missing checked class policy")?,
        package,
    })
}

/// The hosted lines of the classes Hub `member` of a checked dev plan declares, lowered as a
/// release lowers them. A dev session runs only Published classes: a Pinned template needs an
/// attested recipe.
pub fn dev_class_lines(
    plan: &CheckedPlan,
    capture: &Capture,
    member: &str,
) -> Result<Vec<ClassLine>, Error> {
    let mut classes = plan.own.classes_for(member).peekable();
    if classes.peek().is_none() {
        return Ok(Vec::new());
    }
    let hub = plan
        .ship
        .slots
        .iter()
        .find(|f| f.key == member && matches!(f.kind, Kind::Host | Kind::Local))
        .ok_or_else(|| format!("{member}: no package declares this Hub"))?;
    let hub = captured_manifest(capture, &hub.package)?
        .0
        .program
        .and_then(|p| p.grants)
        .unwrap_or_default();
    classes
        .map(|fact| {
            refuse_managed_delegation(&hub, &fact.slot)?;
            if fact.required {
                return Err(format!(
                    "Places `{}`: a Pinned class needs an attested recipe; dev runs Published classes",
                    fact.slot
                )
                .into());
            }
            let class = class(fact, captured_manifest(capture, &fact.selector)?.0)?;
            class_line(&class, published(&class)?)
        })
        .collect()
}

fn lower(
    root: &mut Root,
    fact: &Fact,
    files: &[app::File],
    manifest: &dyn Fn(&str) -> Result<(h::Package, [u8; 32]), Error>,
) -> Result<(), Error> {
    let unsupported = |what: &str| -> Error {
        format!("{}: {what} is not supported by this host", root.name).into()
    };
    match fact.kind {
        Kind::Publish => root.publications.push(match fact.protocol {
            Protocol::Http => Publication::Http {
                host: fact.slot.clone(),
                prefix: (fact.value != "/").then(|| fact.value.clone()),
                private: fact.required,
            },
            Protocol::Stream => Publication::Stream(fact.slot.clone()),
            Protocol::Turn => Publication::Turn(fact.slot.clone(), u32::try_from(fact.amount)?),
            other => return Err(unsupported(&format!("a {other:?} site"))),
        }),
        Kind::Limits if root.memory.is_none() => root.memory = Some(fact.amount),
        Kind::Retention if root.record.is_none() => {
            root.record = Some(Record {
                retention_s: fact.amount,
            })
        }
        Kind::Limits | Kind::Retention => {
            return Err(format!("{}: duplicate {:?}", root.name, fact.kind).into());
        }
        Kind::Placement => {
            let region = &fact.value;
            if region.len() > 128 || region.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
                return Err(format!(
                    "{}: spread region must be a single line of at most 128 UTF-8 bytes",
                    root.name
                )
                .into());
            }
            let spread = root.spread.get_or_insert_with(Vec::new);
            if region.is_empty() || spread.contains(region) {
                return Err(format!("{}: empty or duplicate spread region", root.name).into());
            }
            spread.push(region.clone());
        }
        Kind::Readiness => root.dependencies.push(StackDependency {
            group: fact.peer.clone(),
            condition: condition(&fact.value)?,
            optional: false,
        }),
        Kind::Assets | Kind::PlaceAssets => {
            // Keep the reviewed root even when it contains no files. The prefix includes
            // the separator so similarly named slots never share an inventory.
            let prefix = format!("assets/{}/", fact.slot);
            let files = files
                .iter()
                .filter(|file| file.owner == fact.key && file.reason == fact.kind)
                .filter_map(|file| {
                    Some(h::ReviewedAsset {
                        path: file.destination.strip_prefix(&prefix)?.to_owned(),
                        len: file.len,
                        digest: file.digest.clone(),
                    })
                })
                .collect();
            root.assets.push(h::Asset::LocalAssets {
                from: fact.value.clone(),
                to: fact.slot.clone(),
                files,
            });
        }
        Kind::Class => {
            refuse_managed_delegation(&root.grants, &fact.slot)?;
            root.classes.push(class(fact, manifest(&fact.selector)?.0)?)
        }
        Kind::Export | Kind::ProgramExport | Kind::Bundle | Kind::Link | Kind::Default => {}
        Kind::Policy => return Err(unsupported(&format!("policy `{}`", fact.slot))),
        Kind::Argument | Kind::PrivateEnv | Kind::ProgramInput => {
            return Err(unsupported(&format!("endpoint input `{}`", fact.slot)));
        }
        other => return Err(unsupported(&format!("{other:?}"))),
    }
    Ok(())
}
