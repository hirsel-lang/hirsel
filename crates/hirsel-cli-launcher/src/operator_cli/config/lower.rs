//! Lower a checked `app.hirsel` release, or one standalone package, onto host registrations.
//! The checked plan is the only source of hosted roots, classes, sites and policy.
use super::{
    Class, Declaration, Error, Failure, Publication, Root, class_line, h, pins, published,
    refuse_managed_delegation,
};
use crate::operator::ClassLine;
use crate::operator::{DeploymentCondition, DeploymentDependency, Record};
use hirsel_code_admission::app::{
    CheckedPlan, Diagnostic, Fact, Kind, Protocol,
    native::{Capture, Manifests, Native, ReleaseInputs},
};
use hirsel_pkg::package_store::PackageStore;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

pub fn native_cli() -> io::Result<Native> {
    let exe = hirsel_host_tools::compiler_executable()?;
    let name = "hirsel-native";
    if let Some(installed) = hirsel_code_admission::installation::Installed::discover(&exe)? {
        let helper = hirsel_distribution::startup::generation_helper(&installed.root, name)
            .map_err(|why| io::Error::other(format!("{name}: {}", why.detail)))?;
        if let Some(helper) = helper {
            let (path, file) = helper.into_parts();
            return Ok(Native {
                path,
                executable: Some(file),
            });
        }
        let path = crate::toolchain::installed_input(installed.libexec(name), name)?;
        return Ok(Native {
            path,
            executable: None,
        });
    }
    let path = std::env::var_os("HIRSEL_NATIVE_CLI").map(std::path::PathBuf::from);
    #[cfg(any(test, feature = "host-test-fixtures"))]
    let path = path.or_else(|| {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let dir = root.join(std::env::var_os("HIRSEL_NATIVE_CLI_DIR")?);
        Some(std::path::absolute(dir).ok()?.join("hirsel-native"))
    });
    let path = path
        .filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "hirsel-native is not installed or staged",
            )
        })?;
    Ok(Native {
        path,
        executable: None,
    })
}

/// Check the composition a deploy target names. `None` when it names no `app.hirsel`:
/// a `*.hcfg` file, or a directory without one, deploys as a standalone package.
pub fn open_release(
    _compiler: hirsel_core_ids::CompilerIdentity,
    _store: &Path,
    target: &Path,
    offline: bool,
    package_store: Option<&Path>,
) -> Result<Option<(ReleaseInputs, CheckedPlan)>, Diagnostic> {
    let standalone = || match package_store {
        Some(_) => Err(Diagnostic::store(
            "--package-store requires an app.hirsel composition",
        )),
        None => Ok(None),
    };
    let workspace = if target.is_dir() {
        target
    } else if target.extension().is_some_and(|e| e == "hirsel") {
        if target.file_name().is_none_or(|name| name != "app.hirsel") {
            return Err(Diagnostic::store("native release requires app.hirsel"));
        }
        target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    } else {
        return standalone();
    };
    let store = PackageStore::new(package_store.map(Path::to_owned)).map_err(Diagnostic::store)?;
    let source = workspace.join("app.hirsel");
    match std::fs::symlink_metadata(&source) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && target.is_dir() => return standalone(),
        Ok(m) if m.is_file() => {}
        _ => return Err(Diagnostic::store("expected a regular app.hirsel")),
    }
    let workspace = workspace
        .canonicalize()
        .map_err(|e| Diagnostic::store(e.to_string()))?;
    let native = native_cli().map_err(|e| Diagnostic::store(e.to_string()))?;
    native.open_workspace(workspace, store, offline).map(Some)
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
    native_cli()?.config(bytes, path).map_err(Into::into)
}

fn condition(value: &str) -> Result<DeploymentCondition, Error> {
    Ok(match value {
        "started" => DeploymentCondition::DependencyStarted,
        "healthy" => DeploymentCondition::DependencyHealthy,
        "completed_job" => DeploymentCondition::DependencyCompletedJob,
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
        let mut claimed = BTreeSet::new();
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
                if matches!(fact.kind, Kind::Class | Kind::Assets | Kind::PlaceAssets)
                    && !claimed.insert((key.as_str(), fact.kind, fact.slot.as_str()))
                {
                    return Err(format!("duplicate reviewed slot {key}.{}", fact.slot).into());
                }
                if fact.kind == Kind::Class {
                    let path = Path::new(&fact.selector).join("hirsel.hcfg");
                    let dir = hirsel_pkg::package_files::open_directory(&capture.root)?;
                    let live = hirsel_pkg::package_files::walk(&dir, &path)
                        .and_then(|file| file.read(4 << 20))
                        .map_err(|why| why.explain("workspace", "a template manifest"))?;
                    if live.bytes.as_ref() != capture.manifest(&fact.selector)?.as_ref() {
                        return Err(format!(
                            "APP-STALE: class ceiling changed for {}",
                            fact.selector
                        )
                        .into());
                    }
                }
                lower(&mut root, fact, plan, &manifest)?;
            }
            roots.push(root);
        }
        for (fact, _) in &plan.provenance {
            if matches!(fact.kind, Kind::Class | Kind::Assets | Kind::PlaceAssets)
                && roots.iter().any(|root| root.name == fact.key)
                && !claimed.contains(&(fact.key.as_str(), fact.kind, fact.slot.as_str()))
            {
                return Err(format!("unbound reviewed slot {}.{}", fact.key, fact.slot).into());
            }
        }
        for file in &plan.ship.files {
            if matches!(file.reason, Kind::Assets | Kind::PlaceAssets)
                && !file
                    .destination
                    .strip_prefix("assets/")
                    .and_then(|path| path.split_once('/'))
                    .is_some_and(|(slot, _)| {
                        claimed.contains(&(file.owner.as_str(), file.reason, slot))
                    })
            {
                return Err(format!("unbound reviewed asset {}", file.destination).into());
            }
        }
        let digest = hirsel_core_ids::hex::decode_lower_32(&plan.desired_state_digest)
            .ok_or("invalid desired state digest")?;
        Self::new(
            roots,
            plan.release.recipes.clone(),
            (plan.desired_bytes(), digest),
            Some(plan.key.clone()),
            capture.root.clone(),
            Some(capture.store.clone()),
            assignments,
        )
    }
}

fn captured_manifest(
    capture: &impl Manifests,
    selector: &str,
) -> Result<(h::Package, [u8; 32]), Error> {
    let bytes = capture.manifest(selector)?;
    let path = Path::new(selector).join("hirsel.hcfg");
    Ok((package(&bytes, &path)?, sha256(&bytes)))
}

fn class(plan: &CheckedPlan, fact: &Fact, package: h::Package) -> Result<Class, Error> {
    use hirsel_core_ids::launch::{ClassAdmission, ClassFront};
    let front = plan
        .approved_class_front(&fact.key, &fact.slot)?
        .cloned()
        .map(|policy| {
            let admission = |a| match a {
                ClassAdmission::ByHub(slot) => crate::operator::ClassAdmission::ByHub(slot),
                ClassAdmission::ChildManaged => crate::operator::ClassAdmission::ChildManaged,
            };
            match policy {
                ClassFront::WireOnly {
                    surface,
                    path,
                    origins,
                    wake,
                    admission: a,
                } => crate::operator::ClassFront::WireOnly(
                    surface,
                    path,
                    origins,
                    wake,
                    admission(a),
                ),
                ClassFront::BrowserAssets {
                    surface,
                    path,
                    origins,
                    wake,
                    admission: a,
                } => crate::operator::ClassFront::BrowserAssets(
                    surface,
                    path,
                    origins,
                    wake,
                    admission(a),
                ),
            }
        });
    Ok(Class {
        front,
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

/// Immutable template bindings shared by all Place members of one dev session.
/// Each root is read before review and then admitted by the launcher under its class policy.
#[derive(Clone, Default)]
pub struct DevRecipes {
    roots: BTreeMap<String, hirsel_core_ids::ContentHash>,
    pub(crate) store: Option<hirsel_code_admission::code_store::CodeStore>,
}

impl DevRecipes {
    pub fn open<'a>(
        plan: &CheckedPlan,
        capture: &impl Manifests,
        bindings: impl Iterator<Item = &'a str>,
        directory: Option<&Path>,
    ) -> Result<Self, Error> {
        use hirsel_code_admission::{code_store::CodeStore, read_stored_recipe};
        use hirsel_core_ir::release_recipe::{Role, Serve};
        let mut roots = BTreeMap::new();
        for binding in bindings {
            let (key, hash) = binding
                .split_once('=')
                .ok_or("--recipe requires MEMBER=HASH")?;
            let root = hirsel_code_admission::parse_root(hash)?;
            if roots.insert(key.to_owned(), root).is_some() {
                return Err(format!("duplicate --recipe binding for {key}").into());
            }
        }
        let templates = plan
            .own
            .configuration
            .iter()
            .filter(|f| f.kind == Kind::Class && f.required)
            .map(|f| (f.peer.as_str(), f))
            .collect::<BTreeMap<_, _>>();
        for key in roots.keys() {
            if !templates.contains_key(key.as_str()) {
                return Err(format!("no selected pinned template named {key}").into());
            }
        }
        if templates.is_empty() {
            if directory.is_some() {
                return Err("--code-store requires a pinned template".into());
            }
            return Ok(Self::default());
        }
        let store = match directory {
            Some(path) => CodeStore::new(path),
            None => CodeStore::cache(&hirsel_config_schema::user_config::compiler_store()?)?,
        };
        let limits = crate::launcher::admit::launcher_envelope(&mut Default::default(), None)?;
        for (key, fact) in templates {
            let root = roots.get(key).ok_or_else(|| missing_recipe(fact))?;
            let recipe = read_stored_recipe(&store, *root, &limits)
                .map_err(|why| format!("template {key} recipe {root}: {why}"))?;
            if recipe.launch.target != hirsel_code::TARGET.triple() {
                return Err(
                    format!("template {key}: attested recipe cannot run on this host").into(),
                );
            }
            let package = captured_manifest(capture, &fact.selector)?.0;
            let major = package.version.split('.').next().unwrap_or_default();
            if !recipe.serve().is_some_and(|serve| {
                matches!(serve.role, Role::Serve(Serve::Place(_)))
                    && serve
                        .identity
                        .definition
                        .0
                        .package
                        .package_is(&package.name, major)
            }) {
                return Err(format!(
                    "template {key}: recipe does not serve Place package {}",
                    package.name
                )
                .into());
            }
        }
        Ok(Self {
            roots,
            store: Some(store),
        })
    }

    pub(crate) fn contains(&self, root: hirsel_core_ids::ContentHash) -> bool {
        self.roots.values().any(|r| *r == root)
    }
}

fn missing_recipe(fact: &Fact) -> String {
    format!(
        "Places `{}`: missing attested recipe for {}; pass --recipe {}=HASH",
        fact.slot, fact.peer, fact.peer
    )
}

pub fn dev_class_lines(
    plan: &CheckedPlan,
    capture: &impl Manifests,
    member: &str,
    recipes: &DevRecipes,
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
            let class = class(plan, fact, captured_manifest(capture, &fact.selector)?.0)?;
            let code = if class.pinned {
                let root = recipes
                    .roots
                    .get(&class.template)
                    .ok_or_else(|| missing_recipe(fact))?;
                crate::operator::Code::Pinned(root.0)
            } else {
                published(&class)?
            };
            class_line(&class, code)
        })
        .collect()
}

fn lower(
    root: &mut Root,
    fact: &Fact,
    plan: &CheckedPlan,
    manifest: &dyn Fn(&str) -> Result<(h::Package, [u8; 32]), Error>,
) -> Result<(), Error> {
    let files = &plan.ship.files;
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
        Kind::Readiness => root.dependencies.push(DeploymentDependency {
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
            root.classes
                .push(class(plan, fact, manifest(&fact.selector)?.0)?)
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
