use super::*;
use crate::package_manifest::DriverTarget;
use crate::package_workspace::OpenInput;

pub struct ResolvedDirectory<'a> {
    pub workspace: &'a crate::package_workspace::Workspace,
    pub libraries: &'a crate::package_store::Libraries,
    pub toolchain: &'a std::collections::BTreeSet<Id>,
    pub published: &'a BTreeMap<Id, Root>,
}

impl ResolvedDirectory<'_> {
    pub fn package_dir(
        &self,
        selected: &Id,
        include_tests: bool,
        installed: impl Fn() -> io::Result<Option<crate::installed::InstalledPackages>>,
    ) -> io::Result<PackageDir> {
        self.package_dir_cached(selected, include_tests, installed, None)
    }

    pub fn package_dir_cached(
        &self,
        selected: &Id,
        include_tests: bool,
        installed: impl Fn() -> io::Result<Option<crate::installed::InstalledPackages>>,
        mut cache: Option<&mut crate::installed::PackageCache>,
    ) -> io::Result<PackageDir> {
        use std::collections::BTreeSet;

        let selected_member = self.workspace.members.get(selected);
        let selected_test_bindings = include_tests
            .then(|| self.workspace.test_bindings.get(selected))
            .flatten();
        let mut ceilings = BTreeMap::<&Id, Vec<(PackageId, String, u32)>>::new();
        for (consumer, member) in &self.workspace.members {
            for (alias, ceiling) in &member.ceilings {
                ceilings.entry(&member.aliases[alias]).or_default().push((
                    consumer.compiler_id(),
                    format!("{}: dependencies.{alias}", member.manifest_path.display()),
                    *ceiling,
                ));
            }
        }
        // A driver selection is a row on the selected driver: its code runs
        // under the selection's ceiling, whatever kind of target it is. What the
        // driver reaches depends on the client bound to it, so only the selected
        // application's own selection applies; another client's is its own check.
        if let Some((member, selection)) =
            selected_member.and_then(|member| Some((member, member.package.driver.as_ref()?)))
        {
            ceilings.entry(selection.target.id()).or_default().push((
                selected.compiler_id(),
                format!("{}: program.driver", member.manifest_path.display()),
                selection.ceiling,
            ));
        }
        if let (Some(member), Some(tests)) = (selected_member, selected_test_bindings) {
            for (alias, ceiling) in &tests.ceilings {
                ceilings.entry(&tests.aliases[alias]).or_default().push((
                    selected.compiler_id(),
                    format!(
                        "{}: tests.dependencies.{alias}",
                        member.manifest_path.display()
                    ),
                    *ceiling,
                ));
            }
        }
        // The selected application's driver joins its closure, and the driver's Open
        // alias binds that application for this selection only (DRV-2). A toolchain or
        // published driver that is not a member is read from its installed content.
        let mut drivers = BTreeMap::<Id, (Content, Option<Root>)>::new();
        let open = match selected_member.and_then(|member| member.package.driver.as_ref()) {
            Some(selection) => {
                let id = selection.target.id();
                let driver = match &selection.target {
                    _ if self.workspace.members.contains_key(id) => None,
                    DriverTarget::Member(..) => None,
                    DriverTarget::Toolchain(_) => Some((
                        crate::installed::InstalledPackages::read_cached(
                            id,
                            &installed,
                            cache.as_deref_mut(),
                        )?,
                        None,
                    )),
                    DriverTarget::Published(_, root, _) => (self.libraries.get(root))
                        .map(|library| (library.content.clone(), Some(*root))),
                };
                if let Some(driver) = driver {
                    drivers.insert(id.clone(), driver);
                }
                let open = self
                    .workspace
                    .open_target(
                        selected,
                        drivers
                            .values()
                            .map(|(content, _)| OpenInput::content(content)),
                    )
                    .map_err(io::Error::other)?;
                Some(open.ok_or_else(|| {
                    io::Error::other(format!("{selected}: program.driver: no Open target"))
                })?)
            }
            None => None,
        };
        let mut seen = BTreeSet::new();
        let mut pending = vec![selected.clone()];
        pending.extend(open.iter().map(|open| open.driver.clone()));
        let mut served = served::Served::default();
        let mut dependencies = Vec::new();
        let mut main = None;
        while let Some(id) = pending.pop() {
            if id.name == "std" || !seen.insert(id.clone()) {
                continue;
            }
            let driver = drivers.get(&id);
            let root = driver.map_or_else(|| self.published.get(&id).copied(), |(_, root)| *root);
            let toolchain_package;
            let mut supplied = false;
            let (content, mut bindings) = if let Some(member) = self.workspace.members.get(&id) {
                supplied = member.toolchain;
                let bindings = self
                    .workspace
                    .linked_aliases(member, include_tests && &id == selected)
                    .map(|(alias, id)| (alias.as_str(), id))
                    .collect::<Vec<_>>();
                (&member.content, bindings)
            } else {
                let content = if let Some((content, root)) = driver {
                    supplied = root.is_none();
                    content
                } else if self.toolchain.contains(&id) {
                    toolchain_package = crate::installed::InstalledPackages::read_cached(
                        &id,
                        &installed,
                        cache.as_deref_mut(),
                    )?;
                    supplied = true;
                    &toolchain_package
                } else {
                    &self.libraries[&root.unwrap()].content
                };
                (content, content_bindings(content))
            };
            if let Some(open) = open.as_ref().filter(|open| open.driver == id) {
                bindings.push((open.alias.as_str(), selected));
            }
            pending.extend(bindings.iter().map(|(_, id)| (**id).clone()));
            let serves = open.as_ref().is_some_and(|open| open.driver == id);
            served.visit(&id, content, root, serves, &bindings)?;
            let tests = if include_tests && &id == selected {
                selected_member.map(|member| &member.tests)
            } else {
                None
            };
            let mut package =
                PackageDir::manifest_from_content(content, Some(selected), root, bindings, tests);
            package.toolchain = supplied;
            if self.workspace.root.is_some()
                && let Some(member) = self.workspace.members.get(&id)
            {
                let directory = self.workspace.directory.join(&member.directory);
                for source in &mut package.sources {
                    let capture = source.captured.as_mut().unwrap();
                    source.file = directory.join(source.package_path.as_ref().unwrap());
                    capture.on_disk = true;
                }
            }
            if let Some(rows) = ceilings.remove(&id) {
                package.namespace.as_mut().unwrap().authority = rows;
            }
            if let Some(member) = self.workspace.members.get(&id) {
                let namespace = package.namespace.as_mut().unwrap();
                namespace.stated_loops = member.package.stated_loops;
                namespace.test_aliases = member.package.test_dependencies.keys().cloned().collect();
            }
            if &id == selected {
                if let Some(member) = selected_member {
                    let namespace = package.namespace.as_mut().unwrap();
                    namespace.program_exports = member.package.exports.clone();
                    let driver = open.as_ref().map(|open| {
                        let content = match self.workspace.members.get(&open.driver) {
                            Some(driver) => &driver.content,
                            None => &drivers[&open.driver].0,
                        };
                        (open, content)
                    });
                    namespace.host_functions = self.workspace.host_functions(member, driver);
                    namespace.driver = driver.and_then(|(open, content)| {
                        let driver = content.extension.driver.as_ref()?;
                        Some(self.workspace.driver_program(open, driver))
                    });
                }
                main = Some(package);
            } else {
                dependencies.push(package);
            }
        }
        served.bind(main.as_mut())?;
        let tests = if include_tests && self.workspace.root.is_some() {
            selected_member
                .and_then(|member| {
                    member
                        .package
                        .tests
                        .as_ref()
                        .map(|tests| TestRuns::from_config(tests, &member.manifest_path))
                })
                .transpose()?
        } else {
            None
        };
        let program = selected_member
            .and_then(|member| {
                let grants = member.package.program.as_ref()?.grants.as_ref()?;
                Some(ProgramGrants::new(grants.clone()).map_err(|e| {
                    io::Error::other(format!("{}: {e}", member.manifest_path.display()))
                }))
            })
            .transpose()?;
        Ok(PackageDir {
            package: main.expect("the selection is a non-toolchain package"),
            dependencies,
            entry: match open.as_ref() {
                // A driven program enters at its driver's process entry; a
                // host-only driver has none (DRV-3). The client's own `main`
                // is ordinary library code.
                Some(open) => {
                    let content = match self.workspace.members.get(&open.driver) {
                        Some(driver) => &driver.content,
                        None => &drivers[&open.driver].0,
                    };
                    let process = content.extension.driver.as_ref().is_some_and(|driver| {
                        matches!(driver.entry, crate::package_manifest::DriverEntry::Process)
                    });
                    process.then(|| match self.workspace.members.get(&open.driver) {
                        Some(driver) => driver.package.entry.clone(),
                        None => PackageDir::archive_entry(&open.driver),
                    })
                }
                None => Some(selected_member.map_or_else(
                    || PackageDir::archive_entry(selected),
                    |member| member.package.entry.clone(),
                )),
            },
            manifest: self.workspace.root.as_ref().map(|_| {
                selected_member.map_or_else(
                    || self.workspace.directory.clone(),
                    |member| member.manifest_path.parent().unwrap().to_owned(),
                )
            }),
            tests,
            refusal_cases: selected_member
                .filter(|_| include_tests)
                .map(|member| member.refusal_cases.clone())
                .unwrap_or_default(),
            program,
            launch: selected_member
                .map(|member| member.package.launch.clone())
                .unwrap_or_default(),
            driver: open.as_ref().and_then(|open| {
                let content = match self.workspace.members.get(&open.driver) {
                    Some(driver) => &driver.content,
                    None => &drivers[&open.driver].0,
                };
                content.extension.driver.clone()
            }),
        })
    }
}
