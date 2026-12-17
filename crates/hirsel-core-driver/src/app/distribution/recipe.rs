use super::Result;
use crate::app::Evaluator;
use crate::app::{Capture, CheckedPlan, Kind, grant_text};
use crate::native::{Link, NativeOptions, NativeProduct, recipe_build::foreign};
use hirsel_core_ids::{ContentHash, source};
use hirsel_core_ir::release_recipe::Recipe;
use std::collections::BTreeMap;

impl Capture {
    /// A target-compatible recipe alone does not identify a checked App member.
    /// Check the selected entry and each non-toolchain source binding against
    /// the same closed package resolution used to compute A.
    pub fn check_app_recipe(
        &self,
        evaluator: &mut Evaluator,
        plan: &CheckedPlan,
        key: &str,
        recipe: &Recipe,
    ) -> Result<()> {
        let root = plan
            .provenance
            .iter()
            .map(|(r, _)| r)
            .find(|r| {
                (matches!(r.kind, Kind::Host | Kind::Job) && r.key == key)
                    || (r.kind == Kind::Class && r.peer == key)
            })
            .ok_or("missing recipe owner")?;
        let selector = if root.kind == Kind::Class {
            &root.selector
        } else {
            &root.package
        };
        let (id, member) = self
            .resolution
            .workspace
            .members
            .iter()
            .find(|(_, m)| {
                if m.directory.as_os_str().is_empty() {
                    selector == "."
                } else {
                    m.directory == std::path::Path::new(selector)
                }
            })
            .ok_or("missing captured recipe member")?;
        let dir = self
            .resolution
            .package_dir(id, false, crate::installation::installed_packages)
            .map_err(|why| why.to_string())?;
        let mut entry = dir.entry.clone().ok_or("missing recipe entry")?;
        if root.kind != Kind::Class && !root.value.is_empty() {
            let mut segments = root.value.split('.').map(str::to_owned).collect::<Vec<_>>();
            entry.item_mut().name = segments.pop().ok_or("missing Place entry")?;
            if !segments.is_empty() {
                entry.item_mut().modules = segments;
            }
        }
        let export = recipe.serve().ok_or("missing serving export")?;
        if export.identity.definition != entry {
            return Err(format!("recipe entry differs from checked member {key}"));
        }
        if plan
            .root_limits
            .get(key)
            .is_some_and(|&n| n != recipe.launch.root_limit)
        {
            return Err(format!(
                "recipe root limit differs from checked member {key}"
            ));
        }
        let granted = plan
            .effective_grants
            .get(key)
            .ok_or("missing effective grants")?;
        let declared = member
            .package
            .program
            .as_ref()
            .and_then(|p| p.grants.as_deref())
            .unwrap_or_default();
        let effective = declared
            .iter()
            .filter(|g| granted.contains(&grant_text(g)))
            .cloned()
            .collect::<Vec<_>>();
        if effective.len() != granted.len()
            || granted
                .iter()
                .any(|g| !effective.iter().any(|decl| grant_text(decl) == *g))
        {
            return Err(format!("ambiguous program grants for {key}"));
        }
        let grants = hirsel_pkg::package_dir::grants::decode(effective)?;
        if !grants.exec.is_empty() || !grants.foreign.is_empty() {
            return Err(
                "App Exec and Foreign grants require verified policy and archive bindings".into(),
            );
        }
        let mut expected = BTreeMap::new();
        for package in std::iter::once(&dir.package)
            .chain(&dir.dependencies)
            .filter(|p| !p.toolchain)
        {
            for file in &package.sources {
                let name = package
                    .source_identity(file, None)
                    .map_err(|e| e.to_string())?;
                let data = file.captured.as_ref().ok_or("uncaptured recipe source")?;
                expected.insert(name, (&package.package, ContentHash::of_bytes(&data.bytes)));
            }
        }
        let mut owner = false;
        for row in &recipe.sources {
            let (toolchain, _, _) =
                source::split(&row.path).ok_or("invalid recipe source identity")?;
            if toolchain {
                continue;
            }
            let Some((package, digest)) = expected.get(row.path.as_ref()) else {
                return Err(format!("unexpected recipe source for {key}"));
            };
            if *digest != row.digest {
                return Err(format!("recipe source differs from checked member {key}"));
            }
            owner |= **package == dir.package.package;
        }
        if !owner {
            return Err(format!("recipe has no checked source for {key}"));
        }
        let package = dir.package.package.clone();
        let mut request = crate::CheckRequest::from_app(dir, None, &evaluator.store)
            .map_err(|why| why.to_string())?;
        request.entry = Some(entry.clone());
        let checked = evaluator
            .check_member(request, &package, None)
            .map_err(|why| why.to_string())?;
        let decl = checked.entry_decl(&entry).map_err(|why| why.to_string())?;
        let mut options = NativeOptions::development(
            evaluator.compiler,
            recipe.launch.target.clone(),
            Default::default(),
            Link::Driver(Default::default()),
            Default::default(),
            Default::default(),
        );
        options.apply_grants(&grants);
        check_grants(&entry, decl, &options, &recipe.launch.grants)
    }
}

fn check_grants(
    entry: &hirsel_core_ids::DefPath,
    decl: &crate::entry_binding::EntryDecl,
    options: &NativeOptions,
    actual: &[hirsel_core_ir::release_recipe::GrantBinding],
) -> Result<()> {
    let bound = foreign::bindings(entry, decl, options, |_| {
        Err(crate::native::NativeStop::Entry(
            "App Foreign grants require a verified archive binding".into(),
        ))
    })
    .map_err(|why| why.to_string())?;
    if bound != actual {
        return Err(format!("recipe grants differ from checked entry {entry}"));
    }
    Ok(())
}

#[test]
fn recipe_requires_exact_entry_grants() {
    use hirsel_config_schema::pkg_v1::Grant;
    use hirsel_core_ids::{DefPath, launch::GrantKind};
    use hirsel_core_ir::release_recipe::GrantBinding;
    use hirsel_pkg::package_dir::grants::decode;
    hirsel_core_eval::validate::install();
    let dir = tempfile::tempdir().unwrap();
    let product = crate::terminal_fixture::product_of(
        dir.path(),
        "pub fn main(d: Dir, c: Clock) -> Result[(), Exit] { Ok(()) }",
    );
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let decl = product.entry_decl(&entry).unwrap();
    let mut options = NativeOptions::development(
        hirsel_compiler_id::IDENTITY,
        "local".into(),
        Default::default(),
        Link::Driver(Default::default()),
        Default::default(),
        Default::default(),
    );
    options.apply_grants(&decode([Grant::Dir(".".into()), Grant::Clock]).unwrap());
    let mut actual = [
        GrantBinding {
            ordinal: 0,
            kind: GrantKind::Dir,
            values: vec![".".into()],
            archive: None,
            policy: None,
        },
        GrantBinding {
            ordinal: 1,
            kind: GrantKind::Clock,
            values: vec!["Clock".into()],
            archive: None,
            policy: None,
        },
    ];
    check_grants(&entry, decl, &options, &actual).unwrap();
    assert!(check_grants(&entry, decl, &options, &actual[..1]).is_err());
    actual[0].values[0] = "elsewhere".into();
    assert!(check_grants(&entry, decl, &options, &actual).is_err());
    actual[0].values[0] = ".".into();
    actual.swap(0, 1);
    assert!(check_grants(&entry, decl, &options, &actual).is_err());
}
