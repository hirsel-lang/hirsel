use super::*;
use hirsel_host_tools::fd_path;
use hirsel_pkg::{package_content::Id, package_files::open_directory};

pub(super) struct Prepared {
    pub id: Id,
    pub root: Option<Root>,
    pub locator: Option<SourceLocation>,
    pub ceiling: Option<u32>,
    pub needs_package: bool,
    pub entries: BTreeMap<Root, Library>,
    pub writes: Vec<ManifestWrite>,
    pub report: Report,
}

pub(super) fn binding(
    source: &Source,
    options: &Options,
    cwd: &Path,
    scope: &File,
    workspace: &Workspace,
    registry: &mut registry_select::Registry,
    checkpoint: &mut dyn FnMut(Checkpoint),
) -> Result<Prepared, Failure> {
    let root_manifest = workspace.directory.join(MANIFEST);
    let root_captured = workspace
        .captured_manifest(scope)?
        .cloned()
        .ok_or("the workspace changed while hirsel add ran")?;
    let selected = workspace.member.clone();
    if selected.is_none() && options.table != edit::Table::Workspace {
        return Err(format!(
            "{}: no package manifest here; pass --workspace to declare it for the workspace",
            root_manifest.display()
        )
        .into());
    }
    let member = selected.as_ref().map(|id| &workspace.members[id]);
    let shared = if options.table == edit::Table::Workspace {
        let declared = Manifest::parse_tolerant(&root_captured.bytes, &root_manifest)?;
        Some(declared.workspace.ok_or_else(|| {
            format!(
                "{}: no workspace record; hirsel add does not create a workspace boundary",
                member
                    .map_or(&root_manifest, |member| &member.manifest_path)
                    .display()
            )
        })?)
    } else {
        None
    };
    let member_target = member
        .map(|member| -> Result<File, Failure> {
            Ok(open_directory(&fd_path(
                &walk(&workspace.root, &member.directory)
                    .and_then(|file| file.directory())
                    .map_err(|error| error.explain("workspace", "a directory"))?,
            )?)?)
        })
        .transpose()?;

    let (mut fetched_early, mut chose) = (Vec::new(), None);
    let (archive, locator, _len, local) = match source {
        Source::Registry(query) => {
            let libs = hirsel_pkg_registry::package_resolve::registry_inputs(
                workspace,
                registry.store(),
                BTreeMap::new(),
                &mut BTreeSet::new(),
            )?;
            let chosen = registry.add_candidate(
                query,
                &libs,
                options.alias_for(&query.name),
                options.table == edit::Table::Workspace,
                workspace,
                |wait, version, age| options.cooldown(&query.name, wait, version, age),
            )?;
            let root = chosen.root;
            let len = chosen.library.encoded.len();
            let locator = SourceLocation::Registry(chosen.origin);
            let archive = PackageArchive {
                head: root,
                entries: [(root, chosen.library)].into(),
                docs: None,
            };
            (Some(archive), Some(locator), len, None)
        }
        Source::Toolchain(id) => {
            if toolchain_major(&id.name) != Some(id.major) {
                return Err(crate::receipt::no_supplier(id).into());
            }
            (None, None, 0, Some((id.clone(), None)))
        }
        Source::Member(path) => {
            let (id, found) = find_member(workspace, cwd, path)?;
            (
                None,
                None,
                0,
                Some((id.clone(), Some(found.directory.clone()))),
            )
        }
        _ => {
            let capture = acquire(source, options, workspace, cwd)?;
            fetched_early = capture.fetched;
            chose = capture.chose;
            (Some(capture.archive), capture.locator, capture.len, None)
        }
    };
    checkpoint(Checkpoint::ArchiveCaptured);
    let root = archive.as_ref().map(|archive| archive.head);
    let id = match (&archive, &local) {
        (Some(archive), _) => archive.entries[&archive.head].content.id.clone(),
        (None, Some((id, _))) => id.clone(),
        (None, None) => unreachable!("every source names an archive or a local package"),
    };

    if local.is_none() && hirsel_pkg::package_manifest::name::local(&id.name) {
        return Err(format!("{id} has a local name; only a workspace member can have one").into());
    }
    let alias = options.alias_for(&id.name);
    if matches!(source, Source::Toolchain(_)) && alias != id.name {
        return Err(format!("a toolchain package must use its bare name {id}").into());
    }
    if options.table == edit::Table::Tests
        && let Some(member) = member
    {
        if let Some((name, existing)) = member
            .aliases
            .iter()
            .find(|(name, existing)| name.as_str() == alias || **existing == id)
        {
            return Err(format!("{}: tests.dependencies.{alias}: dependencies.{name} already binds {existing} in production", member.manifest_path.display()).into());
        }
        if member.package.open_alias.as_deref() == Some(alias) {
            return Err(format!(
                "{}: tests.dependencies.{alias}: dependencies.{alias} is the driver's Open alias",
                member.manifest_path.display()
            )
            .into());
        }
    }
    if let (Some(source), Some(root)) = (&locator, root) {
        edit::check_source(workspace, source, root, &id)?;
    }
    let prior = member.and_then(|member| options.table.dependencies(&member.package).get(alias));
    let bound = member.and_then(|member| {
        let (_, bound) = workspace
            .linked_aliases(member, true)
            .find(|(name, _)| name.as_str() == alias)?;
        member.edges.get_key_value(bound)
    });
    if let Some((name, _)) = bound
        && let Some(member) = member
        && *name != id
    {
        return Err(edit::alias_taken(
            &member.manifest_path,
            if options.table == edit::Table::Tests {
                "tests.dependencies"
            } else {
                "dependencies"
            },
            alias,
            name,
        ));
    }
    let bound_root = bound.and_then(|(_, edge)| match edge {
        Edge::Published(root, _) => Some(*root),
        _ => None,
    });
    let directory = local
        .as_ref()
        .and_then(|(_, directory)| directory.as_deref());
    let edge = match (directory, root) {
        (Some(_), _) => Edge::Member,
        (None, Some(root)) => Edge::Published(root, locator.clone()),
        (None, None) => Edge::Toolchain,
    };
    let ceiling = (!matches!(edge, Edge::Toolchain)).then_some(options.allow);
    let edit_ceiling = |previous: Option<&Dependency>| {
        ceiling.filter(|mask| {
            !matches!(
                (previous, &edge),
                (Some(Dependency::Published(_, _, _, old)), Edge::Published(..))
                    | (Some(Dependency::Member(_, _, old)), Edge::Member) if old == mask
            )
        })
    };
    let mut writes = Vec::new();
    let (updated, previous_root, needs_package);
    if let Some(shared) = &shared {
        let entry = shared.dependencies.get(alias);
        let same = match (entry, &edge) {
            (
                Some(Dependency::Published(declared, old_root, old_source, mask)),
                Edge::Published(..),
            ) => {
                *declared == id
                    && Some(*old_root) == root
                    && old_source.as_ref().and_then(root_relative) == locator
                    && *mask == options.allow
            }
            (Some(Dependency::Member(declared, _, mask)), Edge::Member) => {
                *declared == id && *mask == options.allow
            }
            (Some(Dependency::Toolchain(declared)), Edge::Toolchain) => *declared == id,
            _ => false,
        };
        if let Some(entry) = entry {
            let removed = matches!(
                entry,
                Dependency::Toolchain(old) if toolchain_major(&old.name) != Some(old.major)
            );
            let existing = match entry {
                Dependency::Toolchain(id)
                | Dependency::Member(id, ..)
                | Dependency::Published(id, ..) => id,
                Dependency::Inherited => unreachable!("workspace rows cannot inherit"),
            };
            if !removed && *existing != id {
                return Err(edit::alias_taken(
                    &root_manifest,
                    "workspace.dependencies",
                    alias,
                    existing,
                ));
            }
        }
        let authority = |dependency: &Dependency| match dependency {
            Dependency::Published(_, _, _, mask) | Dependency::Member(_, _, mask) => *mask,
            _ => 0,
        };
        let own = prior.filter(|dependency| !matches!(dependency, Dependency::Inherited));
        if let (Some(dependency), Some(member), Some((name, old))) = (own, member, bound)
            && (old != &edge || authority(dependency) != entry.map_or(0, authority))
        {
            return Err(format!(
                "{}: dependencies.{} differs from the workspace binding; edit the local binding before inheriting it
  {} = {}
  {} = {}",
                member.manifest_path.display(),
                alias,
                member.manifest_path.display(),
                edit::spelling(name, old),
                root_manifest.display(),
                edit::spelling(&id, &edge),
            )
            .into());
        }
        let root_package = member.is_some_and(|member| member.directory.as_os_str().is_empty());
        let path = directory.map(|directory| relative_to(Path::new(""), directory));
        let proposed = if same && (!root_package || matches!(prior, Some(Dependency::Inherited))) {
            root_captured.clone()
        } else {
            Captured {
                bytes: edit::binding(
                    &root_captured.bytes,
                    edit::Table::Workspace,
                    alias,
                    &id,
                    &edit::form(path.as_deref(), root, locator.as_ref()),
                    edit_ceiling(entry),
                    root_package,
                )?
                .into_bytes()
                .into(),
                identity: root_captured.identity,
            }
        };
        writes.push(ManifestWrite {
            directory: scope.try_clone()?,
            relative: PathBuf::new(),
            before: root_captured.clone(),
            proposed,
        });
        if let (Some(member), Some(target)) = (member, &member_target)
            && !root_package
        {
            let before = workspace
                .captured_manifest(target)?
                .expect("the selected manifest was captured")
                .clone();
            let proposed = if matches!(prior, Some(Dependency::Inherited)) {
                before.clone()
            } else {
                Captured {
                    bytes: edit::inherit(&before.bytes, alias)?.into_bytes().into(),
                    identity: before.identity,
                }
            };
            writes.push(ManifestWrite {
                directory: target.try_clone()?,
                relative: member.directory.clone(),
                before,
                proposed,
            });
        }
        let replaced = match entry {
            Some(Dependency::Published(_, old_root, ..)) if !same => Some(*old_root),
            _ => None,
        };
        previous_root = replaced.or(own.and(bound_root));
        updated = (entry.is_some() && !same) || own.is_some();
        needs_package = member.is_some();
    } else {
        let member = member.expect("a package was selected");
        let target = member_target.as_ref().expect("a package was selected");
        let relative = &member.directory;
        let declared = match &locator {
            Some(SourceLocation::Archive(path)) => Some(SourceLocation::Archive(relative_to(
                relative,
                Path::new(path),
            ))),
            other => other.clone(),
        };
        let path = directory.map(|directory| relative_to(relative, directory));
        let inherited = matches!(prior, Some(Dependency::Inherited));
        let unchanged = match (prior, &edge) {
            (Some(Dependency::Inherited), _)
            | (Some(Dependency::Toolchain(_)), Edge::Toolchain) => true,
            (Some(Dependency::Published(_, _, _, mask)), Edge::Published(..))
            | (Some(Dependency::Member(_, _, mask)), Edge::Member) => *mask == options.allow,
            _ => false,
        } && bound.is_some_and(|(_, existing)| *existing == edge);
        if inherited && !unchanged {
            return Err(format!(
                "{}: dependencies.{} inherits the workspace binding; pass --workspace to change its declaration or run hirsel update {alias}",
                member.manifest_path.display(),
                alias
            )
            .into());
        }
        let before = workspace
            .captured_manifest(target)?
            .expect("the selected manifest was captured")
            .clone();
        let proposed = if unchanged {
            before.clone()
        } else {
            Captured {
                bytes: edit::binding(
                    &before.bytes,
                    options.table,
                    alias,
                    &id,
                    &edit::form(path.as_deref(), root, declared.as_ref()),
                    edit_ceiling(prior),
                    false,
                )?
                .into_bytes()
                .into(),
                identity: before.identity,
            }
        };
        writes.push(ManifestWrite {
            directory: target.try_clone()?,
            relative: relative.clone(),
            before,
            proposed,
        });
        previous_root = bound_root;
        updated = prior.is_some();
        needs_package = true;
    }
    let unchanged = writes.iter().all(|write| !write.changes());

    let mut report = Report {
        result: if unchanged {
            "unchanged"
        } else if updated {
            "updated"
        } else {
            "added"
        },
        alias: alias.to_owned(),
        id: id.to_string(),
        root: root.map(|root| root.to_string()),
        source: match (&locator, &local) {
            (Some(locator), _) => locator.to_string(),
            (None, Some((_, None))) => "toolchain".into(),
            (None, Some((_, Some(directory)))) => {
                let dir = directory.to_str().ok_or("member directory is not UTF-8")?;
                format!("member:{}", if dir.is_empty() { "." } else { dir })
            }
            (None, None) => "store".into(),
        },
        previous_root: previous_root.map(|root| root.to_string()),
        registry: BTreeMap::new(),
        cache: "complete",
        fetched: fetched_early.into_iter().collect(),
        closure: Vec::new(),
        chose,
    };
    let mut entries = BTreeMap::<Root, Library>::new();
    for (entry_root, library) in archive.into_iter().flat_map(|archive| archive.entries) {
        let new = if !matches!(source, Source::Store(_)) {
            options
                .store
                .cache
                .install_entry(entry_root, &library.encoded)
                .map_err(|error| format!("package store: {error}\n  cache: partial"))?
        } else {
            false
        };
        report.closure.push(ClosureRow {
            id: library.content.id.to_string(),
            root: entry_root.to_string(),
            new,
        });
        entries.insert(entry_root, library);
    }
    if let (Some(source), Some(root)) = (&locator, root) {
        let recorded = options.store.cache.record(&source.to_string(), root);
        recorded.map_err(|error| format!("package store: {error}\n  cache: partial"))?;
    }
    Ok(Prepared {
        id,
        root,
        locator,
        ceiling,
        needs_package,
        entries,
        writes,
        report,
    })
}

pub(crate) mod options {
    use super::super::{Failure, edit::Table, git};
    use hirsel_cli_args::{AddOption as Opt, Request};
    use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
    use hirsel_pkg::package_content::{Id, Root};
    use hirsel_pkg::package_manifest::{capability_mask, name::Version};
    use hirsel_pkg_registry::{package_sources::PackageSources, registry_select::Query};
    use std::path::PathBuf;

    pub(crate) fn refused(first: &str) -> Failure {
        format!("{first}\n{}", hirsel_cli_args::ADD_SOURCES.trim_end()).into()
    }

    pub(crate) enum Source {
        Registry(Query),
        Archive(String),
        Url(String),
        Git(git::Request),
        Store(Root),
        Toolchain(Id),
        Member(String),
    }

    #[derive(serde::Deserialize)]
    enum Wire {
        Registry(String, Option<u32>, Option<(u32, u32, u32, String)>),
        Archive(String),
        Url(String),
        Git(u8, String),
        Store([u8; 32]),
        Toolchain(String, u32),
        Member(String),
    }

    fn run(input: Vec<u8>) -> Result<Vec<u8>, Failure> {
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.package-add-options.v1",
            include_bytes!(concat!("../../package-add-options.", "ir")),
            include_bytes!(concat!("../../package-add-options.", "digest")),
            input,
        )?;
        match bytes.split_first() {
            Some((0, payload)) => Ok(payload.to_vec()),
            Some((1, msg)) => Err(std::str::from_utf8(msg)?.to_owned().into()),
            Some((2, msg)) => Err(refused(std::str::from_utf8(msg)?)),
            _ => Err("invalid package-add-options result".into()),
        }
    }

    fn decode(wire: Wire) -> Result<Source, Failure> {
        Ok(match wire {
            Wire::Registry(name, major, exact) => {
                let exact = exact.map(|(major, minor, patch, pre)| Version {
                    major,
                    minor,
                    patch,
                    pre,
                });
                Source::Registry(Query { name, major, exact })
            }
            Wire::Archive(s) => Source::Archive(s),
            Wire::Url(s) => Source::Url(s),
            Wire::Git(0, s) => Source::Git(git::Request::parse_git(&s)?),
            Wire::Git(1, s) => Source::Git(git::Request::parse_github(&s)?),
            Wire::Git(_, s) => Source::Git(git::Request::parse_path(&s)?),
            Wire::Store(bytes) => Source::Store(Root(bytes)),
            Wire::Toolchain(name, major) => Source::Toolchain(Id { name, major }),
            Wire::Member(s) => Source::Member(s),
        })
    }

    impl Source {
        pub(crate) fn parse(text: String) -> Result<Self, Failure> {
            decode(read_fixed(&run(encode_fixed(&(0u8, text))?)?)?)
        }
    }

    pub(crate) struct Options {
        pub(crate) sources: Vec<Source>,
        pub(crate) expected: Option<Root>,
        pub(crate) store: PackageSources,
        pub(crate) libraries: Option<PathBuf>,
        pub(crate) alias: Option<String>,
        pub(crate) table: Table,
        pub(crate) plan: bool,
        pub(crate) allow: u32,
    }

    impl Options {
        pub(crate) fn read(inv: Request<Opt>, json: bool) -> Result<Self, Failure> {
            let mut settings = hirsel_config_schema::launch::Assignments::default();
            let mut opts: Vec<(u8, String)> = Vec::new();
            for opt in inv.options {
                match opt {
                    Opt::Setting(v) => settings.insert(&v)?,
                    Opt::AddAllow(v) => {
                        let m = capability_mask(&v).map_err(|e| format!("--allow: {e}"))?;
                        opts.push((4, m.to_string()));
                    }
                    Opt::Json => {}
                    Opt::Locked => opts.push((0, String::new())),
                    Opt::Frozen => opts.push((1, String::new())),
                    Opt::AddRoot(v) => opts.push((2, v)),
                    Opt::AddAs(v) => opts.push((3, v)),
                    Opt::AddWorkspace => opts.push((5, String::new())),
                    Opt::PackagePlan => opts.push((6, String::new())),
                    Opt::Offline => opts.push((7, String::new())),
                    Opt::PackageStore(v) => opts.push((8, v)),
                    Opt::Libraries(v) => opts.push((9, v)),
                    Opt::TestDependency => opts.push((10, String::new())),
                }
            }
            let input = encode_fixed(&(1u8, opts, inv.positional, inv.arguments))?;
            let (raw, expected, store, libraries, alias, workspace, tests, plan, offline, allow): (
                Vec<Wire>,
                Option<[u8; 32]>,
                Option<String>,
                Option<String>,
                Option<String>,
                bool,
                bool,
                bool,
                bool,
                u32,
            ) = read_fixed(&run(input)?)?;
            let sources = raw.into_iter().map(decode).collect::<Result<Vec<_>, _>>()?;
            let mode = hirsel_pkg::package_lock::Mode {
                locked: false,
                offline,
            };
            let tx = crate::progress::transport("add", mode, json);
            Ok(Self {
                sources,
                expected: expected.map(Root),
                store: PackageSources::with_transport(store.map(PathBuf::from), tx)?
                    .bind_registry(settings)?,
                libraries: libraries.map(PathBuf::from),
                alias,
                table: if tests {
                    Table::Tests
                } else if workspace {
                    Table::Workspace
                } else {
                    Table::Package
                },
                plan,
                allow,
            })
        }

        pub(crate) fn alias_for<'a>(&'a self, name: &'a str) -> &'a str {
            self.alias
                .as_deref()
                .unwrap_or_else(|| hirsel_core_resolve::short_name(name))
        }

        pub(crate) fn cooldown(&self, name: &str, wait: u64, ver: &Version, age: u64) -> Failure {
            let facts = (
                name,
                wait,
                ver.to_string(),
                age,
                &self.alias,
                self.table == Table::Workspace,
                self.table == Table::Tests,
            );
            match crate::receipt::render("cooldown", facts) {
                Ok(t) => hirsel_cli_output::Failure::blocked(
                    hirsel_envelope::RefusalCode::RegistryCooldown,
                    &t,
                )
                .into(),
                Err(error) => error.into(),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use hirsel_cli_args::{Action, Invocation, parse};

        fn add_req(args: &[&str]) -> Request<Opt> {
            let argv = std::iter::once("add")
                .chain(args.iter().copied())
                .map(str::to_owned);
            let Action::Invoke(Invocation::Add(req)) = parse(argv).expect("valid add argv") else {
                panic!("expected add invocation");
            };
            req
        }

        #[test]
        fn sealed_source_parse_covers_all_forms_and_refusals() {
            let root_hex = "sha256:".to_owned() + &"0".repeat(64);
            assert!(matches!(
                Source::parse("https://example.com/a.hpkg".into()).unwrap(),
                Source::Url(_)
            ));
            assert!(matches!(
                Source::parse("git+https://example.com/o/r#main".into()).unwrap(),
                Source::Git(_)
            ));
            assert!(matches!(
                Source::parse("github:o/r@main".into()).unwrap(),
                Source::Git(_)
            ));
            assert!(matches!(
                Source::parse("./repo@0123456789abcdef0123456789abcdef01234567".into()).unwrap(),
                Source::Git(_)
            ));
            assert!(matches!(
                Source::parse(root_hex).unwrap(),
                Source::Store(r) if r == Root([0; 32])
            ));
            assert!(matches!(
                Source::parse("a.hpkg".into()).unwrap(),
                Source::Archive(_)
            ));
            assert!(
                matches!(Source::parse("example.com/pkg@1.2.3-rc.1".into()).unwrap(), Source::Registry(q) if q.exact.is_some())
            );
            assert!(
                matches!(Source::parse("example.com/pkg@2".into()).unwrap(), Source::Registry(q) if q.major == Some(2) && q.exact.is_none())
            );
            assert!(
                matches!(Source::parse("std@1".into()).unwrap(), Source::Toolchain(id) if id.name == "std" && id.major == 1)
            );
            assert!(matches!(
                Source::parse("member_dir".into()).unwrap(),
                Source::Member(_)
            ));
            assert!(Source::parse("sha256:bad".into()).is_err());
            assert!(Source::parse("http://example.com/a.hpkg".into()).is_err());
            assert!(Source::parse("example.com/pkg@01".into()).is_err());
            assert!(Source::parse("std@99999999999".into()).is_err());
        }

        #[test]
        fn sealed_options_read_validates_flags_and_compatibility() {
            let root = "sha256:".to_owned() + &"a".repeat(64);
            assert!(Options::read(add_req(&["--locked", "a.hpkg"]), false).is_err());
            assert!(Options::read(add_req(&["--frozen", "a.hpkg"]), false).is_err());
            assert!(Options::read(add_req(&["--as", "core", "a.hpkg"]), false).is_err());
            assert!(Options::read(add_req(&["--allow", "Net", "std@1"]), false).is_err());
            assert!(
                Options::read(add_req(&["--root", &root, "example.com/pkg@1"]), false).is_err()
            );
            assert!(Options::read(add_req(&["--root", &root, "a.hpkg", "b.hpkg"]), false).is_err());
            let ok = Options::read(
                add_req(&[
                    "--root",
                    &root,
                    "--as",
                    "dep",
                    "--allow",
                    "Net",
                    "--workspace",
                    "--plan",
                    "--offline",
                    "a.hpkg",
                ]),
                true,
            )
            .unwrap();
            assert_eq!(ok.sources.len(), 1);
            assert_eq!(ok.expected, Some(Root([0xaa; 32])));
            assert_eq!(ok.alias.as_deref(), Some("dep"));
            assert!(ok.table == Table::Workspace && ok.plan && ok.allow != 0);
        }
    }
}
