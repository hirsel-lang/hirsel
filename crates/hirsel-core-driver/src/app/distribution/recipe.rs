use super::Result;
use crate::app::{Capture, CheckedPlan, Kind, grant_text};
use hirsel_core_ids::{ContentHash, source};
use hirsel_core_ir::release_recipe::Recipe;
use std::collections::BTreeMap;

impl Capture {
    /// A target-compatible recipe alone does not identify a checked App member.
    /// Check the selected entry and each non-toolchain source binding against
    /// the same closed package resolution used to compute A.
    pub fn check_app_recipe(&self, plan: &CheckedPlan, key: &str, recipe: &Recipe) -> Result<()> {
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
        let mut entry = dir.entry.ok_or("missing recipe entry")?;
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
        let grants = member
            .package
            .program
            .as_ref()
            .and_then(|p| p.grants.as_ref())
            .into_iter()
            .flatten()
            .map(grant_text)
            .collect::<Vec<_>>();
        if plan.effective_grants.get(key) != Some(&grants) {
            return Err(format!(
                "recipe requires exact supported program grants for {key}"
            ));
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
        Ok(())
    }
}
