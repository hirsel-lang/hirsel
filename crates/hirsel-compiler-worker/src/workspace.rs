use crate::worker_dir;
use hirsel_compiler::check_library::{seal_worker, wire::STORE_ENV};
use hirsel_compiler::grant::Reply;
use hirsel_compiler::workspace::{Reader, invalid};
use hirsel_compiler::{Limit, Refusal};
use hirsel_core_check::editor_cache::completion::{self, Format, Graph, TypesAt};
use hirsel_core_check::{CheckRequest, Driver, editor_cache};
use hirsel_core_ids::{CompilerIdentity, encoding};
use hirsel_pkg::package_content::{Binding, Content, Id, Root, Source};
use hirsel_pkg::package_dir::{MANIFEST, PackageDir};
use hirsel_pkg::package_manifest::{Dependency, Manifest};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Write};
use std::path::Path;

mod inputs;
use inputs::{Manifests, Toolchain};

type Files = BTreeMap<String, Vec<u8>>;
type Inventory = BTreeMap<String, Files>;

pub struct Bounds {
    pub raw: u64,
    pub total: u64,
    pub packages: u64,
    pub output: usize,
}

fn empty(limit: usize) -> Reply {
    Reply {
        bytes: Vec::new(),
        limit,
    }
}

pub fn serve(compiler: CompilerIdentity, format: crate::module::Program) -> i32 {
    serve_bounded(
        |caps| caps.total.saturating_add(caps.output as u64),
        |store, caps, bytes| {
            run_request(
                compiler,
                store,
                caps,
                bytes,
                &|input| run(format, input),
                |_| {},
            )
        },
    )
}

pub fn serve_bounded(
    limit: impl FnOnce(&Bounds) -> u64,
    check: impl FnOnce(&Path, &Bounds, &[u8]) -> Result<Vec<u8>, Refusal>,
) -> i32 {
    let run = || {
        seal_worker().map_err(internal)?;
        let mut stdin = io::stdin().lock();
        let mut header = [0; 32];
        stdin.read_exact(&mut header).map_err(internal)?;
        let mut header = Reader(&header);
        let caps = Bounds {
            raw: header.word()?,
            total: header.word()?,
            packages: header.word()?,
            output: header.word()? as usize,
        };
        let mut bytes = Vec::new();
        let limit = limit(&caps);
        stdin
            .take(limit.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(internal)?;
        if bytes.len() as u64 > limit {
            return Err(Refusal::Limit(Limit::Input));
        }
        let store = worker_dir(STORE_ENV).map_err(internal)?;
        check(&store, &caps, &bytes)
    };
    let (tag, bytes) = match run() {
        Ok(bytes) => (0, bytes),
        Err(Refusal::Limit(Limit::Input)) => (3, vec![]),
        Err(Refusal::Limit(Limit::Memory)) => (6, vec![]),
        Err(Refusal::Limit(Limit::Output)) => (7, vec![]),
        Err(Refusal::Rejected(reason)) => (1, reason.into_bytes()),
        Err(Refusal::Unavailable(_)) => (16, vec![]),
        Err(Refusal::Unsupported(reason)) => (2, reason.into_bytes()),
        Err(error) => (10, format!("{error:?}").into_bytes()),
    };
    let mut stdout = hirsel_guard::output::stdout().lock();
    match stdout
        .write_all(&[tag])
        .and_then(|()| stdout.write_all(&bytes))
        .and_then(|()| stdout.flush())
    {
        Ok(()) => 0,
        Err(_) => 2,
    }
}

fn internal(error: io::Error) -> Refusal {
    Refusal::Internal(error.to_string())
}

fn path(reader: &mut Reader<'_>) -> Result<String, Refusal> {
    let text = std::str::from_utf8(reader.component()?).map_err(|_| invalid())?;
    if text.contains(['\0', '\\']) || text.split('/').any(|p| matches!(p, "" | "." | "..")) {
        return Err(invalid());
    }
    Ok(text.to_owned())
}

fn file(reader: &mut Reader<'_>, caps: &Bounds) -> Result<Vec<u8>, Refusal> {
    let bytes = reader.component()?;
    if bytes.len() as u64 > caps.raw {
        return Err(Refusal::Limit(Limit::Input));
    }
    Ok(bytes.to_vec())
}

pub fn run_request(
    compiler: CompilerIdentity,
    store: &Path,
    caps: &Bounds,
    input: &[u8],
    format: Format<'_>,
    mut checked: impl FnMut(&str),
) -> Result<Vec<u8>, Refusal> {
    let mut reader = Reader(input.strip_prefix(b"HIRSELWS").ok_or_else(invalid)?);
    let mut inventory = Inventory::new();
    let mut reuse = BTreeMap::new();
    let mut cursor = None;
    let identity = compiler.0.to_string();
    let (tests, target) = match reader.byte()? {
        0 => {
            let tests = reader.byte()?;
            let target = std::str::from_utf8(reader.component()?).map_err(|_| invalid())?;
            let count = reader.word()?;
            if count > caps.packages {
                return Err(Refusal::Limit(Limit::Input));
            }
            for _ in 0..count {
                let directory = path(&mut reader)?;
                let mut files = Files::new();
                for _ in 0..reader.word()? {
                    let name = path(&mut reader)?;
                    if files.insert(name, file(&mut reader, caps)?).is_some() {
                        return Err(invalid());
                    }
                }
                if inventory.insert(directory, files).is_some() {
                    return Err(invalid());
                }
            }
            (tests, target)
        }
        1 => {
            let restored = restore(
                Reader(reader.component()?),
                &identity,
                &mut inventory,
                &mut reuse,
            )?;
            let mut edited = BTreeSet::new();
            for _ in 0..reader.word()? {
                let tag = reader.byte()?;
                let directory = path(&mut reader)?;
                let name = path(&mut reader)?;
                if !edited.insert(format!("{directory}/{name}")) {
                    return Err(invalid());
                }
                let files = inventory.entry(directory).or_default();
                match tag {
                    0 => {
                        files.insert(name, file(&mut reader, caps)?);
                    }
                    1 if files.remove(&name).is_some() => {}
                    _ => return Err(invalid()),
                }
            }
            restored
        }
        3 => {
            let restored = restore(
                Reader(reader.component()?),
                &identity,
                &mut inventory,
                &mut reuse,
            )?;
            if reader.byte()? != 6 {
                return Err(invalid());
            }
            let path = path(&mut reader)?;
            let offset = u32::try_from(reader.word()?).map_err(|_| invalid())?;
            reader.word()?;
            cursor = Some((path, offset));
            restored
        }
        _ => return Err(invalid()),
    };
    reader.finish()?;
    if tests > 1 || inventory.is_empty() {
        return Err(invalid());
    }
    if inventory.len() as u64 > caps.packages {
        return Err(Refusal::Limit(Limit::Input));
    }
    let host = hirsel_core_check::reachability::default_target().triple();
    if target != "host" && target != host {
        return Err(Refusal::Unsupported(format!("workspace target {target}")));
    }
    let mut paths = BTreeSet::new();
    let mut total = 0u64;
    let mut members = BTreeMap::new();
    let mut ids = BTreeMap::<Id, &str>::new();
    let mut digests = BTreeMap::new();
    let mut manifests = Manifests::default();
    let mut toolchain = Toolchain::new(compiler);
    for (directory, files) in &inventory {
        if directory.starts_with('@')
            && (directory.contains('/') || files.keys().any(|name| name != "content"))
        {
            return Err(invalid());
        }
        for (name, bytes) in files {
            if !paths.insert(format!("{directory}/{name}")) {
                return Err(invalid());
            }
            total = total.saturating_add((name.len() + directory.len() + 1 + bytes.len()) as u64);
            if total > caps.total {
                return Err(Refusal::Limit(Limit::Input));
            }
        }
        manifests.parse(directory, files);
    }
    for (directory, files) in &inventory {
        let mut stamps = Vec::new();
        if !manifests.workspace_only(directory) {
            let member = Member::read(directory, files, tests != 0, &manifests);
            if let Ok(member) = &member
                && ids.insert(member.content.id.clone(), directory).is_some()
            {
                return Err(Refusal::Rejected(format!(
                    "duplicate package {}",
                    member.content.id
                )));
            }
            if let Ok(member) = &member {
                stamps = toolchain.stamps(member);
            }
            members.insert(directory.as_str(), member);
        }
        digests.insert(
            directory.as_str(),
            encoding::hash_fixed("hirsel.workspace.files", &(files, stamps)).map_err(internal)?,
        );
    }
    let mut driver = Driver::for_package_check(compiler);
    if let Some((path, offset)) = cursor {
        let mut out = empty(caps.output);
        let found = inventory.iter().find_map(|(dir, files)| {
            let name = path.strip_prefix(dir.as_str())?.strip_prefix('/')?;
            let source = files.get(name)?;
            let member = members.get(dir.as_str())?.as_ref().ok()?;
            let packages = manifests
                .root_status(dir)
                .unwrap_or(Ok(()))
                .and_then(|()| closure(dir, &members, &ids))
                .ok()?;
            Some((dir.as_str(), source, member, packages))
        });
        let items = match found {
            Some((dir, source, member, packages)) => {
                let request = member.request(
                    store,
                    dir,
                    &packages,
                    &members,
                    &mut toolchain,
                    caps.output,
                    &mut checked,
                );
                match request {
                    Ok(Prepared::Source(request)) => {
                        checked(dir);
                        let mut check = editor_cache::Check::default();
                        driver
                            .check_for_editor(
                                request,
                                &mut editor_cache::Cache::default(),
                                &mut check,
                            )
                            .ok()
                            .and_then(|product| {
                                complete(&product, &check, &path, source, offset, format)
                            })
                    }
                    _ => None,
                }
            }
            None => None,
        };
        let Some((start, end, items)) = items else {
            out.count(0)?;
            return Ok(out.bytes);
        };
        out.count(items.len())?;
        for item in items {
            out.text(&item.label)?;
            out.text(item.role)?;
            out.write(&[u8::from(item.imported)])?;
            out.optional(item.detail.as_deref())?;
            out.optional(item.documentation.as_deref())?;
            out.count(start as usize)?;
            out.count(end as usize)?;
        }
        return Ok(out.bytes);
    }
    let revision = encoding::hash_fixed("hirsel.workspace", &(&identity, host, tests, &digests))
        .map_err(internal)?;
    let mut out = empty(caps.output);
    out.text(&identity)?;
    out.text(&revision.to_string())?;
    out.write(&[tests])?;
    out.text(host)?;
    out.count(inventory.len())?;
    for (directory, files) in &inventory {
        let dir = directory.as_str();
        let pinned = members
            .get(dir)
            .and_then(|m| m.as_ref().ok())
            .filter(|m| m.root.is_some());
        out.text(directory)?;
        out.count(files.len() + pinned.map_or(0, |m| m.content.files.len()))?;
        if let Some(member) = pinned {
            for (name, source) in &member.content.files {
                out.text(&format!("{dir}/sources/{name}"))?;
                out.count(source.bytes.len())?;
                out.write(&source.bytes)?;
            }
        }
        for (name, bytes) in files {
            out.text(&format!("{directory}/{name}"))?;
            out.count(bytes.len())?;
            out.write(bytes)?;
        }
        let mut facts = empty(caps.output);
        let root_status = manifests.root_status(dir);
        if manifests.workspace_only(dir) {
            out.text("")?;
            facts.text("")?;
            match root_status.unwrap() {
                Ok(()) => {
                    facts.write(&[0])?;
                    facts.text("")?;
                    facts.count(12)?;
                    facts.write(&[0; 24])?;
                }
                Err(error) => unavailable(&mut facts, dir, &error)?,
            }
            out.count(facts.bytes.len())?;
            out.write(&facts.bytes)?;
            continue;
        }
        let closure = root_status
            .unwrap_or(Ok(()))
            .and_then(|()| closure(dir, &members, &ids));
        let fingerprint = match &closure {
            Ok(packages) => {
                let stamps: Vec<_> = packages
                    .iter()
                    .map(|&p| {
                        let root = members[p].as_ref().unwrap().workspace.as_deref();
                        (p, digests[p], root.map(|r| (r, digests[r])))
                    })
                    .collect();
                encoding::hash_fixed("hirsel.workspace.inputs", &(&identity, host, tests, stamps))
                    .map_err(internal)?
                    .to_string()
            }
            Err(_) => String::new(),
        };
        if let Some(&(key, prior)) = reuse.get(dir)
            && !key.is_empty()
            && key == fingerprint
        {
            out.text(&fingerprint)?;
            out.count(prior.len())?;
            out.write(prior)?;
            continue;
        }
        let result = closure.and_then(|packages| {
            let member = members[dir].as_ref().unwrap();
            // Return the previous owner's scratch pages before opening the
            // next closure under the worker's writable-memory limit.
            hirsel_core_check::working_sets::release_unused_pages();
            let request = match member.request(
                store,
                dir,
                &packages,
                &members,
                &mut toolchain,
                caps.output,
                &mut checked,
            )? {
                Prepared::Facts(rows) => return Ok(rows),
                Prepared::Source(request) => request,
            };
            checked(dir);
            let mut check = editor_cache::Check::default();
            let product = driver
                .check_for_workspace(request, &mut check)
                .map_err(|e| e.to_string())?;
            let mut rows = empty(caps.output);
            let result = project(
                &mut rows,
                &product,
                &check,
                &member.content.id.compiler_id(),
                None,
            )
            .map(|()| rows.bytes);
            Ok(result)
        });
        // An unavailable check may have failed for a transient reason.
        out.text(if result.is_ok() { &fingerprint } else { "" })?;
        let id = members[dir]
            .as_ref()
            .ok()
            .map(|m| m.content.id.compiler_id());
        facts.text(
            &id.as_ref()
                .map(|id| format!("{}@{}", id.name, id.version))
                .unwrap_or_default(),
        )?;
        match result {
            Err(error) => unavailable(&mut facts, dir, &error)?,
            Ok(rows) => facts.write(&rows?)?,
        }
        out.count(facts.bytes.len())?;
        out.write(&facts.bytes)?;
    }
    Ok(out.bytes)
}

type Reuse<'a> = BTreeMap<&'a str, (&'a str, &'a [u8])>;

fn restore<'a>(
    mut state: Reader<'a>,
    identity: &str,
    inventory: &mut Inventory,
    reuse: &mut Reuse<'a>,
) -> Result<(u8, &'a str), Refusal> {
    if state.text()? != identity {
        return Err(Refusal::Unavailable("evicted".into()));
    }
    state.text()?;
    let tests = state.byte()?;
    let target = state.text()?;
    for _ in 0..state.count()? {
        let directory = state.text()?;
        let prefix = format!("{directory}/");
        let mut files = Files::new();
        for _ in 0..state.count()? {
            let name = state.text()?.strip_prefix(&prefix).ok_or_else(invalid)?;
            let bytes = state.bytes()?;
            // Expanded pin sources are for byte-position lookup only. The
            // canonical content is the sole input to the next revision.
            if !directory.starts_with('@') || !name.starts_with("sources/") {
                files.insert(name.to_owned(), bytes.to_vec());
            }
        }
        inventory.insert(directory.to_owned(), files);
        reuse.insert(directory, (state.text()?, state.bytes()?));
    }
    state.finish()?;
    Ok((tests, target))
}

fn complete(
    product: &hirsel_core_check::CheckProduct,
    check: &editor_cache::Check,
    path: &str,
    source: &[u8],
    offset: u32,
    format: Format<'_>,
) -> Option<(u32, u32, Vec<completion::Suggestion>)> {
    let file_id = product
        .files
        .iter()
        .position(|file| file.name.as_deref() == Some(path))?;
    let types = TypesAt::file(check, &product.files[file_id], source.len());
    let graph = Graph {
        index: &product.index,
        files: &product.files,
        resolutions: &check.resolutions,
        callables: &check.callables,
        field_types: &check.field_types,
    };
    let found = completion::complete(&graph, file_id, source, offset, Some(&types), format)?;
    Some((found.span.start, found.span.end, found.items))
}

struct Member {
    content: Content,
    tests: BTreeMap<String, Source>,
    dependencies: BTreeMap<String, Dependency>,
    test_dependencies: BTreeMap<String, Dependency>,
    root: Option<Root>,
    workspace: Option<String>,
    stated_loops: bool,
}

type Facts = Result<Vec<u8>, Refusal>;

enum Prepared {
    Source(CheckRequest),
    Facts(Facts),
}

impl Member {
    fn read(
        dir: &str,
        files: &Files,
        tests: bool,
        manifests: &Manifests<'_>,
    ) -> Result<Self, String> {
        if let Some(pin) = dir.strip_prefix('@') {
            let bytes = files.get("content").ok_or("missing pinned content")?;
            let root = Root::of(bytes);
            if files.len() != 1 || Root::parse(&format!("sha256:{pin}")) != Some(root) {
                return Err(format!("invalid pinned content at {dir}"));
            }
            let content = Content::decode_as(&bytes.clone().into(), false)?;
            let dependencies = content
                .bindings
                .iter()
                .map(|(alias, (id, binding))| {
                    let edge = match binding {
                        Binding::Toolchain => Dependency::Toolchain(id.clone()),
                        Binding::Exact(root) => Dependency::Published(id.clone(), *root, None, 0),
                        Binding::Floor { tested, .. } => {
                            Dependency::Published(id.clone(), *tested, None, 0)
                        }
                    };
                    (alias.clone(), edge)
                })
                .collect();
            return Ok(Self {
                content,
                dependencies,
                root: Some(root),
                workspace: None,
                tests: BTreeMap::new(),
                test_dependencies: BTreeMap::new(),
                stated_loops: false,
            });
        }
        let (package, workspace) = manifests.package(dir, tests)?;
        if package.driver.is_some() || package.open_alias.is_some() || !package.foreign.is_empty() {
            return Err(format!(
                "{dir}/{MANIFEST}: requires a driver or foreign input"
            ));
        }
        let sources = |names: &BTreeMap<String, Vec<String>>| {
            names
                .iter()
                .map(|(path, module)| {
                    let bytes = files
                        .get(path)
                        .ok_or_else(|| format!("missing {dir}/{path}"))?;
                    Ok((
                        path.clone(),
                        Source {
                            module: module.clone(),
                            bytes: bytes.clone().into(),
                        },
                    ))
                })
                .collect::<Result<BTreeMap<_, _>, String>>()
        };
        let content = Content {
            id: package.id.clone(),
            version: package.version.clone(),
            min_hirsel: package
                .min_hirsel
                .unwrap_or(hirsel_core_ids::hirsel_version::Core::LOCAL),
            comptime: package.comptime,
            files: sources(&package.sources)?,
            extension: package.content_extension(),
            assets: Default::default(),
            foreign: Default::default(),
            bindings: Default::default(),
        };
        Ok(Self {
            content,
            root: None,
            workspace: workspace.map(str::to_owned),
            stated_loops: package.stated_loops,
            dependencies: package.dependencies,
            tests: if tests {
                sources(&package.test_sources)?
            } else {
                Default::default()
            },
            test_dependencies: package.test_dependencies,
        })
    }

    fn edges(&self, selected: bool) -> impl Iterator<Item = (&String, &Dependency)> {
        self.dependencies
            .iter()
            .chain(self.test_dependencies.iter().filter(move |_| selected))
    }

    fn request(
        &self,
        store: &Path,
        dir: &str,
        packages: &BTreeSet<&str>,
        members: &Members<'_>,
        toolchain: &mut Toolchain,
        limit: usize,
        checked: &mut impl FnMut(&str),
    ) -> Result<Prepared, String> {
        let mut request = CheckRequest::library_request(None, store).map_err(|e| e.to_string())?;
        let mut ceilings = BTreeMap::<Id, Vec<_>>::new();
        let mut bound = BTreeSet::new();
        let mut directories = BTreeMap::new();
        let mut needs_std = false;
        for &path in packages {
            let member = members[path].as_ref().unwrap();
            let selected = path == dir;
            let mut bindings = Vec::new();
            for (name, dep) in member.edges(selected) {
                let id = match dep {
                    Dependency::Toolchain(id) => {
                        bound.insert(id);
                        id
                    }
                    Dependency::Member(id, _, ceiling)
                    | Dependency::Published(id, _, _, ceiling) => {
                        if member.root.is_none() {
                            ceilings.entry(id.clone()).or_default().push((
                                member.content.id.compiler_id(),
                                format!("{path}/{MANIFEST}: dependencies.{name}"),
                                *ceiling,
                            ));
                        }
                        id
                    }
                    Dependency::Inherited => {
                        return Err(format!("{path}: missing inherited dependency {name}"));
                    }
                };
                bindings.push((name.as_str(), id));
            }
            let mut package = PackageDir::manifest_from_content(
                &member.content,
                self.root.is_none().then_some(&self.content.id),
                member.root,
                bindings,
                selected.then_some(&member.tests),
            );
            let namespace = package.namespace.as_mut().unwrap();
            namespace.stated_loops = member.stated_loops;
            if selected {
                namespace.test_aliases = member.test_dependencies.keys().cloned().collect();
            }
            directories.insert(package.package.clone(), path);
            for source in &package.sources {
                let captured = source.captured.as_ref().unwrap();
                needs_std |= [b"hub_call".as_slice(), b"child_call"]
                    .iter()
                    .any(|needle| captured.bytes.windows(needle.len()).any(|s| s == *needle));
            }
            request.inputs.packages.push(package);
        }
        toolchain.add(&bound, &mut request)?;
        needs_std |= request.inputs.packages.iter().any(|p| {
            p.dependencies
                .contains(&hirsel_core_ids::PackageId::v1("std"))
        });
        request
            .inputs
            .packages
            .retain(|p| needs_std || p.package.name != "std");
        for (id, rows) in ceilings {
            if let Some(namespace) = request
                .inputs
                .packages
                .iter_mut()
                .find(|p| p.package == id.compiler_id())
                .and_then(|p| p.namespace.as_mut())
            {
                namespace.authority = rows;
            }
        }
        if ((needs_std && !bound.is_empty()) || packages.iter().any(|p| p.starts_with('@')))
            && let Some(rows) = toolchain.use_images(
                &mut request,
                &self.content.id,
                &directories,
                limit,
                checked,
            )?
        {
            return Ok(Prepared::Facts(rows));
        }
        if request.library.image().is_none() {
            toolchain.images.release_composition();
        }
        // Image stamps include diagnostic names. Keep the package-relative names
        // through image selection so an exact pin shared with the toolchain
        // doesn't invalidate every installed image above it. Only sources still
        // checked here (including any fallback) need snapshot paths.
        for package in &mut request.inputs.packages {
            let Some(path) = directories.get(&package.package) else {
                continue;
            };
            for source in &mut package.sources {
                let file = source.package_path.as_deref().unwrap();
                let name = if path.starts_with('@') {
                    format!("{path}/sources/{file}")
                } else {
                    format!("{path}/{file}")
                };
                source.captured.as_mut().unwrap().name = Some(name.clone());
                source.file = name.into();
            }
        }
        Ok(Prepared::Source(request))
    }
}

type Members<'a> = BTreeMap<&'a str, Result<Member, String>>;

fn relative(dir: &str, path: &str) -> Option<String> {
    let mut base: Vec<_> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for component in path.split('/') {
        match component {
            ".." => {
                base.pop()?;
            }
            "." => {}
            "" => return None,
            part => base.push(part),
        }
    }
    Some(base.join("/"))
}

fn closure<'a>(
    dir: &'a str,
    members: &Members<'a>,
    ids: &BTreeMap<Id, &'a str>,
) -> Result<BTreeSet<&'a str>, String> {
    let mut packages = BTreeSet::new();
    let mut pending = vec![dir];
    while let Some(path) = pending.pop() {
        if !packages.insert(path) {
            continue;
        }
        let member = members[path].as_ref().map_err(Clone::clone)?;
        for (alias, dep) in member.edges(path == dir) {
            let id = match dep {
                Dependency::Member(id, _, _) | Dependency::Published(id, _, _, _) => id,
                Dependency::Toolchain(_) => continue,
                _ => return Err(format!("{path}: missing binding for {alias}")),
            };
            let &target = ids
                .get(id)
                .ok_or_else(|| format!("{path}: missing dependency {id}"))?;
            match dep {
                Dependency::Member(_, location, _)
                    if location == target && !target.starts_with('@') => {}
                Dependency::Published(_, root, _, _)
                    if members[target].as_ref().unwrap().root == Some(*root) => {}
                _ => return Err(format!("{path}: binding mismatch for {alias}")),
            }
            pending.push(target);
        }
    }
    Ok(packages)
}

fn span(out: &mut Reply, file: &str, positions: [usize; 4]) -> Result<(), Refusal> {
    out.text(file)?;
    for value in positions {
        out.write(&(value as u64).to_le_bytes())?;
    }
    Ok(())
}

fn unavailable(out: &mut Reply, dir: &str, error: &str) -> Result<(), Refusal> {
    out.write(&[2])?;
    out.text(error)?;
    let mut report = empty(out.limit);
    report.write(&0u64.to_le_bytes())?;
    report.count(1)?;
    report.text("workspace")?;
    span(&mut report, &format!("{dir}/{MANIFEST}"), [1; 4])?;
    report.text(error)?;
    report.optional(None)?;
    report.optional(None)?;
    report.count(0)?;
    report.count(0)?;
    out.count(report.bytes.len())?;
    out.write(&report.bytes)?;
    out.write(&[0; 12])
}

fn report(product: &hirsel_core_check::CheckProduct, out: &mut Reply) -> Result<(), Refusal> {
    use hirsel_core_check::Applicability;
    let mut diagnostics = product.machine_diagnostics().map_err(internal)?;
    diagnostics.extend(product.machine_resources().map_err(internal)?);
    diagnostics.extend(product.machine_incomplete().map_err(internal)?);
    out.write(&0u64.to_le_bytes())?;
    out.count(diagnostics.len())?;
    for row in diagnostics {
        out.text(row.rule.as_deref().unwrap_or("workspace"))?;
        if let Some(primary) = &row.primary {
            let (path, positions) = crate::module::span(product, primary);
            span(out, path, positions)?;
        } else {
            span(out, MANIFEST, [1; 4])?;
        }
        out.text(&row.message)?;
        out.optional(row.declared.as_deref())?;
        out.optional(row.required.as_deref())?;
        out.count(row.secondary.len())?;
        for related in row.secondary {
            let (path, positions) = crate::module::span(product, &related.site);
            span(out, path, positions)?;
            out.text(related.role.label())?;
        }
        out.count(row.fixes.len())?;
        for fix in row.fixes {
            out.write(&[match fix.applicability {
                Applicability::Safe => 0,
                Applicability::Maybe => 1,
                Applicability::Placeholder => 2,
            }])?;
            out.count(fix.edits.len())?;
            for edit in fix.edits {
                span(
                    out,
                    &edit.module,
                    product
                        .span_positions(&edit.module, edit.span)
                        .unwrap_or_default(),
                )?;
                out.text(&edit.text)?;
            }
        }
    }
    Ok(())
}

fn project(
    out: &mut Reply,
    product: &hirsel_core_check::CheckProduct,
    check: &editor_cache::Check,
    owner: &hirsel_core_ids::PackageId,
    pin: Option<&str>,
) -> Result<(), Refusal> {
    use hirsel_core_check::analysis::{self, Key};
    use hirsel_core_check::reachability::authority::card::{carried_names, names};
    let complete = analysis::complete(product, check);
    out.write(&[u8::from(!complete)])?;
    out.text(if complete {
        ""
    } else {
        "incomplete source or name resolution"
    })?;
    let mut rows = empty(out.limit);
    report(product, &mut rows)?;
    out.count(rows.bytes.len())?;
    out.write(&rows.bytes)?;
    let references = analysis::member_references(product, check, owner);
    out.count(references.len())?;
    // A pin has package-relative diagnostic names while it is checked as
    // an image. Give its sites and binder identities their snapshot names.
    let prefix = pin.map(|dir| (dir, format!("{}@{}/", owner.name, owner.version)));
    let path_name = |path: &Path| -> Result<String, Refusal> {
        let path = path.to_str().ok_or_else(invalid)?;
        match &prefix {
            None => Ok(path.to_owned()),
            Some((dir, prefix)) => {
                let file = path.strip_prefix(prefix).ok_or_else(invalid)?;
                Ok(format!("{dir}/sources/{file}"))
            }
        }
    };
    for (key, site) in references {
        let identity = match key {
            Key::Definition(def, _) => def.to_string(),
            Key::Binder(path, ordinal, id) => format!("{}@{ordinal}:{id}", path_name(&path)?),
            _ => return Err(Refusal::Internal("unexpected reference kind".into())),
        };
        out.text(&identity)?;
        out.text(&path_name(&site.path)?)?;
        out.count(site.start as usize)?;
        out.count(site.end as usize)?;
        out.write(&[u8::from(site.declaration)])?;
    }
    let edges: BTreeSet<_> = analysis::reads(product, owner).collect();
    out.count(edges.len())?;
    for (caller, callee) in edges {
        out.text(&caller.to_string())?;
        out.text(&callee.to_string())?;
    }
    let Some(card) = product
        .authority_cards()
        .get(owner)
        .filter(|_| complete && product.authority_refusal().is_none())
    else {
        return out.count(0);
    };
    out.count(card.exports.len())?;
    for (name, export) in &card.exports {
        out.text(&format!("{}@{}/{name}", owner.name, owner.version))?;
        let mut row = empty(out.limit);
        row.strings(carried_names(export.carried.takes).into_iter())?;
        row.strings(carried_names(export.carried.returns).into_iter())?;
        let reached = &export.reached;
        row.strings(names(reached.kinds).into_iter())?;
        row.strings(reached.operations.iter())?;
        row.strings(names(reached.provided).into_iter())?;
        row.strings(reached.contained.iter())?;
        row.optional(reached.unresolved.as_deref())?;
        row.count(reached.witnesses.len())?;
        for (kind, path) in reached.witnesses() {
            row.text(kind)?;
            row.text(path)?;
        }
        out.count(row.bytes.len())?;
        out.write(&row.bytes)?;
    }
    Ok(())
}

/// Run the program the worker executable pins.
fn run(program: crate::module::Program, input: Vec<u8>) -> Option<Vec<u8>> {
    let reply = hirsel_core_eval::validate::run_program(
        "hirsel.lsp-format.v1",
        program.code,
        program.digest,
        input,
    )
    .ok()?;
    reply.strip_prefix(&[0]).map(<[u8]>::to_vec)
}
