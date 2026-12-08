//! EMB-3 & EMB-7 embedded grant parsing, directory base resolution, secret
//! source validation, and descriptor-derived `StoreOverlapsDir` enforcement.
//!
//! Reads zero environment variables, zero current working directory, and zero
//! inherited file descriptors.
use super::inputs::{Budget, Inputs, StartError};
use hirsel_core_ids::launch::{GrantKind, XDG_FORMS, valid_app};
use hirsel_core_layout::{Os, Target};
use hirsel_core_net::{GrantRule, exec};
use hirsel_rt_host::os::directory_grant::{self, Directory, ancestor_identities};
use hirsel_rt_kernel::entry::Requirement;
use std::{
    collections::BTreeMap,
    io,
    os::fd::{AsRawFd, OwnedFd},
    path::{Path, PathBuf},
};

/// Parsed `dir_bases` lines (`config=`, `cache=`, `data=`, `state=`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct DirBases {
    pub(crate) config: Option<PathBuf>,
    pub(crate) cache: Option<PathBuf>,
    pub(crate) data: Option<PathBuf>,
    pub(crate) state: Option<PathBuf>,
}

impl DirBases {
    pub(crate) fn parse(raw: &[u8]) -> Result<Self, String> {
        let text =
            std::str::from_utf8(raw).map_err(|_| "DirBases: dir_bases is not UTF-8".to_owned())?;
        let mut out = Self::default();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Some((key, val)) = trimmed.split_once('=') else {
                return Err(format!("DirBases: invalid line {trimmed:?}"));
            };
            let path = PathBuf::from(val);
            if !path.is_absolute() || val.as_bytes().contains(&0) {
                return Err(format!("DirBases: base {key} must be an absolute path"));
            }
            let slot = match key {
                "config" => &mut out.config,
                "cache" => &mut out.cache,
                "data" => &mut out.data,
                "state" => &mut out.state,
                _ => return Err(format!("DirBases: unknown key {key:?}")),
            };
            if slot.is_some() {
                return Err(format!("DirBases: duplicate base {key}"));
            }
            *slot = Some(path);
        }
        Ok(out)
    }

    fn for_form(&self, form: usize) -> Option<&Path> {
        match form {
            0 => self.config.as_deref(),
            1 => self.cache.as_deref(),
            2 => self.data.as_deref(),
            3 => self.state.as_deref(),
            _ => None,
        }
    }
}

/// Validated directory grant, opened and pinned via an owned directory fd.
pub(crate) struct OpenedDir {
    pub(crate) spec: String,
    pub(crate) path: PathBuf,
    pub(crate) fd: OwnedFd,
    pub(crate) read_only: bool,
}

/// Validated embedded secret grant (`Secret:<param>=file:<abs> <uses>`).
#[derive(Clone, Debug)]
pub(crate) struct ParsedSecret {
    pub(crate) param: String,
    pub(crate) path: PathBuf,
    pub(crate) policy: String,
}

/// Validated embedded launch grants ready for [`super::launch`].
pub(crate) struct ResolvedGrants {
    pub(crate) grant_mask: u64,
    pub(crate) store_dir: OpenedDir,
    pub(crate) extra_dirs: Vec<OpenedDir>,
    pub(crate) net_rules: Vec<String>,
    pub(crate) exec_grants: Vec<exec::Request>,
    pub(crate) secrets: Vec<hirsel_rt_host::secret::Granted>,
    pub(crate) has_foreign: bool,
}

/// Validate `target`, `store_dir`, `dir_bases`, `grants`, and `parameters`
/// per EMB-3 and EMB-7.
pub(crate) fn resolve_embedded_grants(
    target_triple: &str,
    store_dir_raw: &[u8],
    dir_bases_raw: &[u8],
    grants_raw: &[u8],
    parameters: &[Requirement],
    parameter_names: &[&str],
    ops: &super::EmbedGrantOps,
    inputs: &mut Inputs,
    allowance: u64,
) -> Result<ResolvedGrants, StartError> {
    let target = Target::from_triple(target_triple)
        .ok_or_else(|| format!("TargetUnknown({target_triple})"))?;
    let store_dir_str = std::str::from_utf8(store_dir_raw)
        .map_err(|_| "DirSource(store_dir is not UTF-8)".to_owned())?;
    let store_path = Path::new(store_dir_str);
    let mut handles = std::mem::take(&mut inputs.dirs);
    let store_handle = take_slot(&mut handles, 0);
    if store_handle
        .as_ref()
        .is_some_and(|d| d.read_only || !store_dir_str.is_empty())
        || (store_handle.is_none() && (!store_path.is_absolute() || store_dir_raw.contains(&0)))
    {
        return Err("DirSource(store_dir)".into());
    }
    let bases = DirBases::parse(dir_bases_raw)?;
    let grants_text = std::str::from_utf8(grants_raw)
        .map_err(|_| "GrantSyntax(grants is not UTF-8)".to_owned())?;
    // SAFETY: `ops` holds immutable pointers to static grant operation tables.
    let net_ops = unsafe { ops.net.as_ref() };
    let secret_ops = unsafe { ops.secret.as_ref() };
    let exec_ops = unsafe { ops.exec.as_ref() };
    let valid_secret_policy = secret_ops.map(|o| o.valid_policy);
    let check_net_rule = |rule: &str| match net_ops {
        Some(o) => (o.check_target_rule)(target, rule),
        None => check_target_net_rule_minimal(target, rule),
    };

    let mut grant_mask: u64 = 0;
    let mut dir_specs = Vec::new();
    let mut net_rules: Vec<String> = Vec::new();
    let mut exec_grants = Vec::new();
    let mut secrets: Vec<ParsedSecret> = Vec::new();
    let mut has_foreign = false;

    for raw_line in grants_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Support either one grant per line or space-separated tokens, while
        // keeping `Secret:<param>=<src> <uses>` on its own line cleanly.
        if let Some(rest) = line.strip_prefix("Secret:") {
            let secret = parse_secret_grant(rest, valid_secret_policy)?;
            secrets.push(secret);
            grant_mask |= GrantKind::Secret.bit();
            continue;
        }
        if let Some(spec) = directory_spec(line) {
            dir_specs.push(spec);
            continue;
        }
        if let Some(rule) = line.strip_prefix("Net=") {
            check_net_rule(rule)?;
            net_rules.extend(rule.split(';').map(str::to_owned));
            grant_mask |= GrantKind::Net.bit();
            continue;
        }
        if let Some(request) = line.strip_prefix("Exec=") {
            check_target_exec(target, line)?;
            let Some(exec_ops) = exec_ops else {
                return Err("GrantOutsideWants(Exec)".into());
            };
            let request = (exec_ops.parse_request)(request)?;
            if !Path::new(&request.file).is_absolute() {
                return Err(format!("ExecSource({})", request.file).into());
            }
            exec_grants.push(request);
            grant_mask |= GrantKind::Exec.bit();
            continue;
        }
        if line.starts_with("Env") {
            return Err(format!("EnvSource({line})").into());
        }
        for token in line.split_whitespace() {
            if let Some(spec) = directory_spec(token) {
                dir_specs.push(spec);
            } else if let Some(rule) = token.strip_prefix("Net=") {
                check_net_rule(rule)?;
                net_rules.extend(rule.split(';').map(str::to_owned));
                grant_mask |= GrantKind::Net.bit();
            } else if token == "Exec" || token.starts_with("Exec=") {
                check_target_exec(target, token)?;
                return Err(exec::GRANT_SYNTAX.into());
            } else if token.starts_with("Env") {
                return Err(format!("EnvSource({token})").into());
            } else if let Some(rest) = token.strip_prefix("Secret:") {
                let secret = parse_secret_grant(rest, valid_secret_policy)?;
                secrets.push(secret);
                grant_mask |= GrantKind::Secret.bit();
            } else {
                match token {
                    "Compiler" => grant_mask |= GrantKind::Compiler.bit(),
                    "Clock" => grant_mask |= GrantKind::Clock.bit(),
                    "Telemetry" => grant_mask |= GrantKind::Telemetry.bit(),
                    "Random" => grant_mask |= GrantKind::Random.bit(),
                    "Tasks" => grant_mask |= GrantKind::Tasks.bit(),
                    "Process" => grant_mask |= GrantKind::Process.bit(),
                    "Stdout" => grant_mask |= GrantKind::Stdout.bit(),
                    "Stderr" => grant_mask |= GrantKind::Stderr.bit(),
                    "Stdin" => grant_mask |= GrantKind::Stdin.bit(),
                    "Foreign" => {
                        grant_mask |= GrantKind::Foreign.bit();
                        has_foreign = true;
                    }
                    "Net" => grant_mask |= GrantKind::Net.bit(),
                    _ => return Err(format!("GrantUnknown({token})").into()),
                }
            }
        }
    }

    // EMB-7: embedded runs always grant Process (in-process stop hook) when
    // the program requests Process.
    // EMB-3: "an ungranted want is refused". Only explicit grants in `grants`
    // (plus `store_dir` as Dir 0 and `Process` via embed stop provider if declared)
    // satisfy wants.
    let dir_params = parameters.iter().filter(|r| r.is(GrantKind::Dir)).count();
    let mut paths = dir_specs.into_iter();
    let mut extra = Vec::new();
    let mut typed_secrets = std::mem::take(&mut inputs.secrets);
    let mut file_secrets = BTreeMap::new();
    for file in secrets {
        if file_secrets.insert(file.param.clone(), file).is_some() {
            return Err("Duplicate Secret source".into());
        }
    }
    let mut ordered_secrets = Vec::new();
    let mut secret_sources = Vec::new();
    let mut budget = Budget(allowance - inputs.charge);
    for (idx, req) in parameters.iter().enumerate() {
        let name = parameter_names.get(idx).copied().unwrap_or("");
        match req.grant() {
            Some(GrantKind::Dir) if req.index != 0 => {
                if let Some(dir) = take_slot(&mut handles, req.index) {
                    extra.push((dir.spec, dir.read_only, dir.path, Directory::Open(dir.fd)));
                } else {
                    let (spec, read_only) = paths
                        .next()
                        .ok_or_else(|| format!("GrantMissing(Dir:{name})"))?;
                    let path = resolve_dir_spec(spec, read_only, &bases)?;
                    let directory = if read_only {
                        directory_grant::open(&path).map(Directory::Open)
                    } else {
                        Directory::prepare(&path)
                    }
                    .map_err(|e| unavailable(&path, e))?;
                    extra.push((spec.into(), read_only, path, directory));
                }
            }
            Some(GrantKind::Args | GrantKind::Dir) => {}
            Some(GrantKind::Process) => {
                // Embedded stop is always delivered through the in-process Process capability.
                grant_mask |= GrantKind::Process.bit();
            }
            Some(GrantKind::Exec) => {
                check_target_exec(target, "Exec")?;
                if exec_grants.get(req.index).is_none() {
                    return Err(format!("GrantMissing(Exec:{name})").into());
                }
            }
            Some(GrantKind::Env) if inputs.env.is_some() => {}
            Some(GrantKind::Env) => return Err(format!("GrantMissing(Env:{name})").into()),
            Some(GrantKind::Cred) => return Err(format!("GrantMissing(Cred:{name})").into()),
            Some(GrantKind::Secret) => {
                let file = file_secrets.remove(name);
                let grant = match (take_slot(&mut typed_secrets, req.index), file) {
                    (Some(grant), None) => grant,
                    (None, Some(file)) => {
                        let ops = secret_ops.ok_or("GrantOutsideWants(Secret)")?;
                        let (grant, chain) = (ops.file)(req.index, &file, &mut budget)?;
                        secret_sources.push(chain);
                        grant
                    }
                    (Some(_), Some(_)) => return Err("Conflicting Secret sources".into()),
                    (None, None) => return Err(format!("GrantMissing(Secret:{name})").into()),
                };
                ordered_secrets.push(grant);
            }
            Some(GrantKind::Net) => {
                if grant_mask & GrantKind::Net.bit() == 0 {
                    return Err(format!("GrantMissing(Net:{name})").into());
                }
            }
            Some(
                GrantKind::Clock
                | GrantKind::Random
                | GrantKind::Tasks
                | GrantKind::Stdout
                | GrantKind::Stderr
                | GrantKind::Stdin
                | GrantKind::Foreign
                | GrantKind::Compiler
                | GrantKind::Telemetry,
            ) => {
                if grant_mask & (1 << req.kind) == 0 {
                    return Err(format!("GrantMissing({name})").into());
                }
            }
            _ => return Err(format!("GrantUnsupported(kind={})", req.kind).into()),
        }
    }

    if exec_grants.len()
        > parameters
            .iter()
            .filter(|req| req.is(GrantKind::Exec))
            .count()
    {
        return Err("GrantOutsideWants(Exec)".into());
    }

    if !file_secrets.is_empty() {
        return Err("GrantOutsideWants(Secret)".into());
    }
    if paths.next().is_some() {
        return Err("GrantOutsideWants(Dir)".into());
    }
    inputs.charge = allowance - budget.0;
    let store_fd = match store_handle {
        Some(dir) => dir.fd,
        None => directory_grant::open(store_path).map_err(|e| unavailable(store_path, e))?,
    };
    let store_ancestors =
        ancestor_identities(store_fd.as_raw_fd()).map_err(|e| unavailable(store_path, e))?;
    let store_id = store_ancestors[0];
    let exposes = |spec: &str, fd: &OwnedFd, path: &Path| match directory_grant::exposed_secret(
        fd.as_raw_fd(),
        &secret_sources,
    ) {
        Ok(None) => Ok(()),
        Ok(Some(_)) => Err(format!("DirSecretOverlap({spec})")),
        Err(e) => Err(unavailable(path, e)),
    };
    exposes(&store_path.display().to_string(), &store_fd, store_path)?;

    // Check the pinned directories before any missing grant is created.
    let mut pending = Vec::with_capacity(dir_params.saturating_sub(1));
    for (spec, read_only, path, directory) in extra {
        let (parent, exists) = match &directory {
            Directory::Open(fd) => (fd, true),
            Directory::Missing { parent, .. } => (parent, false),
        };
        let ancestors =
            ancestor_identities(parent.as_raw_fd()).map_err(|e| unavailable(&path, e))?;
        if ancestors.contains(&store_id) || (exists && store_ancestors.contains(&ancestors[0])) {
            return Err(format!("StoreOverlapsDir({spec})").into());
        }
        if let Directory::Open(fd) = &directory {
            exposes(&spec, fd, &path)?;
        }
        pending.push((spec, read_only, path, directory));
    }

    let mut extra_dirs = Vec::with_capacity(pending.len());
    for (spec, read_only, path, directory) in pending {
        let fd = directory.finish().map_err(|e| unavailable(&path, e))?;
        let ancestors = ancestor_identities(fd.as_raw_fd()).map_err(|e| unavailable(&path, e))?;
        if ancestors.contains(&store_id) || store_ancestors.contains(&ancestors[0]) {
            return Err(format!("StoreOverlapsDir({spec})").into());
        }
        exposes(&spec, &fd, &path)?;
        extra_dirs.push(OpenedDir {
            spec,
            path,
            fd,
            read_only,
        });
    }

    Ok(ResolvedGrants {
        grant_mask,
        store_dir: OpenedDir {
            spec: store_dir_str.to_owned(),
            path: store_path.to_owned(),
            fd: store_fd,
            read_only: false,
        },
        extra_dirs,
        net_rules,
        exec_grants,
        secrets: ordered_secrets,
        has_foreign,
    })
}

fn take_slot<T>(slots: &mut Vec<(usize, T)>, index: usize) -> Option<T> {
    let pos = slots.iter().position(|(i, _)| *i == index)?;
    Some(slots.swap_remove(pos).1)
}

fn unavailable(path: &Path, error: io::Error) -> String {
    format!("DirUnavailable({}, {})", path.display(), errno_of(&error))
}

fn check_target_exec(target: Target, grant: &str) -> Result<(), String> {
    match target.os() {
        Os::Ios => Err(format!(
            "TargetCapabilityUnsupported(ios, {grant}: iOS apps cannot create processes)"
        )),
        Os::Linux | Os::Macos => Ok(()),
    }
}

pub(crate) fn check_target_net_rule_full(target: Target, rules: &str) -> Result<(), String> {
    let find = |kind: fn(&GrantRule) -> bool| {
        rules
            .split(';')
            .find(|row| GrantRule::parse(row).is_ok_and(|rule| kind(&rule)))
    };
    match target.os() {
        Os::Ios => match find(|rule| matches!(rule, GrantRule::Unix(_))) {
            Some(row) => Err(format!(
                "TargetCapabilityUnsupported(ios, Net={row}: Unix socket naming needs `pthread_fchdir_np`, which iOS does not offer)"
            )),
            None => Ok(()),
        },
        // Only an Apple embed resolves in-process; on Linux the launcher is the only resolver.
        Os::Linux => match find(|rule| matches!(rule, GrantRule::Resolve(_))) {
            Some(row) => Err(format!(
                "TargetCapabilityUnsupported(linux, Net={row}: only a Hirsel launcher resolves names on Linux)"
            )),
            None => Ok(()),
        },
        Os::Macos => Ok(()),
    }
}

/// Target-capability check used when the embedded archive declares no `Net`
/// grant and therefore omits `hirsel_core_net::GrantRule::parse`.
fn check_target_net_rule_minimal(target: Target, rules: &str) -> Result<(), String> {
    match target.os() {
        Os::Ios => match rules.split(';').find(|row| {
            matches!(
                row.split_whitespace().next(),
                Some("UnixConnect" | "UnixListen" | "UnixBind" | "UnixSend")
            )
        }) {
            Some(row) => Err(format!(
                "TargetCapabilityUnsupported(ios, Net={row}: Unix socket naming needs `pthread_fchdir_np`, which iOS does not offer)"
            )),
            None => Ok(()),
        },
        Os::Linux => match rules
            .split(';')
            .find(|row| row.split_whitespace().next() == Some("Resolve"))
        {
            Some(row) => Err(format!(
                "TargetCapabilityUnsupported(linux, Net={row}: only a Hirsel launcher resolves names on Linux)"
            )),
            None => Ok(()),
        },
        Os::Macos => Ok(()),
    }
}

fn parse_secret_grant(
    rest: &str,
    valid_policy: Option<fn(&str) -> bool>,
) -> Result<ParsedSecret, String> {
    let Some((param, rhs)) = rest.split_once('=') else {
        return Err("SecretSource(invalid file grant)".to_owned());
    };
    if param.is_empty() {
        return Err("SecretSource(invalid file grant)".to_owned());
    }
    let rhs = rhs.trim();
    let (source, policy) = match rhs.split_once(char::is_whitespace) {
        Some((s, p)) => (s, p.trim()),
        None => return Err("SecretSource(invalid file grant)".to_owned()),
    };
    if policy.is_empty() || valid_policy.is_some_and(|check| !check(policy)) {
        return Err("SecretSource(invalid file grant)".to_owned());
    }
    // EMB-3: only `file:<abs>` is admitted; `env:<VAR>` and relative paths refuse
    // `SecretSource` without touching the environment.
    let Some(path_str) = source.strip_prefix("file:") else {
        return Err("SecretSource(invalid file grant)".to_owned());
    };
    let path = Path::new(path_str);
    if path_str.is_empty() || !path.is_absolute() || path_str.as_bytes().contains(&0) {
        return Err("SecretSource(invalid file grant)".to_owned());
    }
    Ok(ParsedSecret {
        param: param.to_owned(),
        path: path.to_owned(),
        policy: policy.to_owned(),
    })
}

fn directory_spec(text: &str) -> Option<(&str, bool)> {
    text.strip_prefix("Dir=")
        .map(|spec| (spec, false))
        .or_else(|| text.strip_prefix("ReadOnlyDir=").map(|spec| (spec, true)))
}

fn resolve_dir_spec(spec: &str, read_only: bool, bases: &DirBases) -> Result<PathBuf, String> {
    if spec.is_empty() || spec.as_bytes().contains(&0) {
        return Err(format!("DirSource({spec})"));
    }
    if !read_only {
        for (form, (prefix, ..)) in XDG_FORMS.iter().enumerate() {
            if let Some(app) = spec
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_prefix(':'))
            {
                if !valid_app(app) {
                    return Err(format!("DirSource({spec})"));
                }
                let Some(base) = bases.for_form(form) else {
                    return Err(format!("DirBase({prefix})"));
                };
                return Ok(base.join(app));
            }
        }
    }
    let path = Path::new(spec);
    if !path.is_absolute() {
        return Err(format!("DirSource({spec})"));
    }
    Ok(path.to_owned())
}

fn errno_of(err: &io::Error) -> i32 {
    err.raw_os_error().unwrap_or(libc::EIO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::{ffi::OsStrExt, fs::symlink};

    fn test_reason(error: StartError) -> String {
        match error {
            StartError::Refused(text) => text,
            StartError::Status(s) => format!("status {s}"),
        }
    }

    fn resolve_all(
        target_triple: &str,
        store_dir_raw: &[u8],
        dir_bases_raw: &[u8],
        grants_raw: &[u8],
        parameters: &[Requirement],
        parameter_names: &[&str],
    ) -> Result<ResolvedGrants, String> {
        let ops = super::super::EmbedGrantOps::all();
        resolve_embedded_grants(
            target_triple,
            store_dir_raw,
            dir_bases_raw,
            grants_raw,
            parameters,
            parameter_names,
            &ops,
            &mut Inputs::default(),
            u64::MAX,
        )
        .map_err(test_reason)
    }

    #[test]
    fn dir_bases_and_xdg_resolution() {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("store");
        let data_base = tmp.path().join("data_base");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::create_dir_all(&data_base).unwrap();

        let bases = format!("data={}\n", data_base.display());
        let resolved = resolve_all(
            "x86_64-unknown-linux-gnu",
            store.as_os_str().as_bytes(),
            bases.as_bytes(),
            b"Dir=xdg-data:myapp\nClock\nRandom\nTasks\n",
            &[
                Requirement {
                    kind: GrantKind::Dir as u8,
                    index: 0,
                },
                Requirement {
                    kind: GrantKind::Dir as u8,
                    index: 1,
                },
                Requirement {
                    kind: GrantKind::Clock as u8,
                    index: 0,
                },
            ],
            &["store", "data", "clock"],
        )
        .unwrap();
        assert_eq!(resolved.extra_dirs.len(), 1);
        assert_eq!(resolved.extra_dirs[0].path, data_base.join("myapp"));
        assert!(data_base.join("myapp").is_dir());

        // Missing base -> DirBase
        let err = resolve_all(
            "x86_64-unknown-linux-gnu",
            store.as_os_str().as_bytes(),
            b"",
            b"Dir=xdg-data:myapp\n",
            &[
                Requirement {
                    kind: GrantKind::Dir as u8,
                    index: 0,
                },
                Requirement {
                    kind: GrantKind::Dir as u8,
                    index: 1,
                },
            ],
            &["store", "extra"],
        )
        .err()
        .unwrap();
        assert!(err.starts_with("DirBase(xdg-data)"), "got {err}");

        // Relative path -> DirSource
        let err = resolve_all(
            "x86_64-unknown-linux-gnu",
            store.as_os_str().as_bytes(),
            b"",
            b"Dir=relative/dir\n",
            &[
                Requirement {
                    kind: GrantKind::Dir as u8,
                    index: 0,
                },
                Requirement {
                    kind: GrantKind::Dir as u8,
                    index: 1,
                },
            ],
            &["store", "extra"],
        )
        .err()
        .unwrap();
        assert!(err.starts_with("DirSource("), "got {err}");
    }

    #[test]
    fn store_overlaps_dir_covers_nesting_and_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = tmp.path().join("root");
        let store = parent.join("store");
        let nested = store.join("sub");
        let sibling = parent.join("sibling");
        let link_to_store = tmp.path().join("link_store");
        let link_to_parent = tmp.path().join("link_parent");
        let link_to_sibling = tmp.path().join("link_sibling");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();
        symlink(&store, &link_to_store).unwrap();
        symlink(&parent, &link_to_parent).unwrap();
        symlink(&sibling, &link_to_sibling).unwrap();

        let check = |dir: &Path| {
            let grants = format!("Dir={}\n", dir.display());
            resolve_all(
                "x86_64-unknown-linux-gnu",
                store.as_os_str().as_bytes(),
                b"",
                grants.as_bytes(),
                &[
                    Requirement {
                        kind: GrantKind::Dir as u8,
                        index: 0,
                    },
                    Requirement {
                        kind: GrantKind::Dir as u8,
                        index: 1,
                    },
                ],
                &["store", "extra"],
            )
        };

        assert!(
            check(&store)
                .err()
                .unwrap()
                .starts_with("StoreOverlapsDir(")
        );
        assert!(
            check(&nested)
                .err()
                .unwrap()
                .starts_with("StoreOverlapsDir(")
        );
        assert!(
            check(&parent)
                .err()
                .unwrap()
                .starts_with("StoreOverlapsDir(")
        );
        assert!(
            check(&link_to_store)
                .err()
                .unwrap()
                .starts_with("StoreOverlapsDir(")
        );
        assert!(
            check(&link_to_parent)
                .err()
                .unwrap()
                .starts_with("StoreOverlapsDir(")
        );
        assert!(check(&sibling).is_ok());
        assert!(check(&link_to_sibling).is_ok());
    }

    #[test]
    fn secret_source() {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("store");
        let sec = tmp.path().join("token.txt");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(&sec, b"s3cr3t").unwrap();

        let err = resolve_all(
            "x86_64-unknown-linux-gnu",
            store.as_os_str().as_bytes(),
            b"",
            b"Secret:k=env:DO_NOT_READ verify\n",
            &[
                Requirement {
                    kind: GrantKind::Dir as u8,
                    index: 0,
                },
                Requirement {
                    kind: GrantKind::Secret as u8,
                    index: 0,
                },
            ],
            &["store", "k"],
        )
        .err()
        .unwrap();
        assert!(err.starts_with("SecretSource("), "got {err}");

        let ok = resolve_all(
            "x86_64-unknown-linux-gnu",
            store.as_os_str().as_bytes(),
            b"",
            format!("Secret:k=file:{} verify\n", sec.display()).as_bytes(),
            &[
                Requirement {
                    kind: GrantKind::Dir as u8,
                    index: 0,
                },
                Requirement {
                    kind: GrantKind::Secret as u8,
                    index: 0,
                },
            ],
            &["store", "k"],
        );
        assert!(ok.is_ok());
    }

    #[test]
    fn ios_target_grants() {
        let store = tempfile::tempdir().unwrap();
        let resolve = |target, grants: &str, parameters, names| {
            resolve_all(
                target,
                store.path().as_os_str().as_bytes(),
                b"",
                grants.as_bytes(),
                parameters,
                names,
            )
        };
        let exec = "Exec=/profiles.toml child";
        let rules = [
            "UnixConnect work peer.sock",
            "UnixListen work listener.sock",
            "UnixBind work bound.sock",
            "UnixSend work target.sock",
        ];
        let system = "Tls unix.example.com 443-443 System";
        let parameters = [
            Requirement {
                kind: GrantKind::Exec as u8,
                index: 0,
            },
            Requirement {
                kind: GrantKind::Net as u8,
                index: 0,
            },
        ];
        let names = ["child", "net"];
        let desktop_net = format!("Net=UnixRoot work /tmp;{system};{}", rules.join(";"));
        for desktop in ["aarch64-apple-darwin", "x86_64-unknown-linux-gnu"] {
            let grants = format!("{exec}\n{desktop_net}");
            let resolved = resolve(desktop, &grants, &parameters, &names).unwrap();
            assert_eq!(resolved.exec_grants.len(), 1);
            assert_eq!(resolved.exec_grants[0].file, "/profiles.toml");
            assert_eq!(resolved.exec_grants[0].names, ["child"]);
            let net = hirsel_core_net::NetGrant::parse(&resolved.net_rules).unwrap();
            assert_eq!(net.rules.len(), 5);
            assert_eq!(
                resolve(desktop, &desktop_net, &parameters, &names)
                    .err()
                    .unwrap(),
                "GrantMissing(Exec:child)"
            );
            assert_eq!(
                resolve(desktop, exec, &[], &[]).err().unwrap(),
                "GrantOutsideWants(Exec)"
            );
            assert_eq!(
                resolve(desktop, "Exec=profiles.toml child", &parameters, &names)
                    .err()
                    .unwrap(),
                "ExecSource(profiles.toml)"
            );
        }

        for ios in ["aarch64-apple-ios", "aarch64-apple-ios-sim"] {
            assert_eq!(
                resolve(ios, exec, &[], &[]).err().unwrap(),
                "TargetCapabilityUnsupported(ios, Exec=/profiles.toml child: iOS apps cannot create processes)"
            );
            assert_eq!(
                resolve(ios, "", &parameters, &names).err().unwrap(),
                "TargetCapabilityUnsupported(ios, Exec: iOS apps cannot create processes)"
            );
            for rule in rules {
                let grant = format!("Net=UnixRoot work /tmp;{system};{rule}");
                assert_eq!(
                    resolve(ios, &grant, &[], &[]).err().unwrap(),
                    format!(
                        "TargetCapabilityUnsupported(ios, Net={rule}: Unix socket naming needs `pthread_fchdir_np`, which iOS does not offer)"
                    )
                );
            }
            let resolved = resolve(ios, &format!("Net={system}"), &[], &[]).unwrap();
            let net = hirsel_core_net::NetGrant::parse(&resolved.net_rules).unwrap();
            assert!(matches!(
                net.rules.as_slice(),
                [GrantRule::Tls(rule)] if rule.trust() == hirsel_core_net::TlsTrust::System
            ));
        }
    }

    #[test]
    fn grant_gated_null_ops_preserve_target_and_source_refusals() {
        let store = tempfile::tempdir().unwrap();
        let null_ops = super::super::EmbedGrantOps {
            net: std::ptr::null(),
            secret: std::ptr::null(),
            exec: std::ptr::null(),
            compiler: std::ptr::null(),
        };
        let resolve = |target, grants: &str| {
            resolve_embedded_grants(
                target,
                store.path().as_os_str().as_bytes(),
                b"",
                grants.as_bytes(),
                &[],
                &[],
                &null_ops,
                &mut Inputs::default(),
                u64::MAX,
            )
            .map_err(test_reason)
        };
        assert!(
            resolve("aarch64-apple-ios", "Net=UnixConnect work peer.sock")
                .err()
                .unwrap()
                .starts_with("TargetCapabilityUnsupported(ios,")
        );
        assert!(
            resolve("x86_64-unknown-linux-gnu", "Net=Resolve example.com")
                .err()
                .unwrap()
                .starts_with("TargetCapabilityUnsupported(linux,")
        );
        assert_eq!(
            resolve("x86_64-unknown-linux-gnu", "Exec=/profiles.toml child")
                .err()
                .unwrap(),
            "GrantOutsideWants(Exec)"
        );
        assert!(
            resolve("aarch64-apple-ios", "Exec=/profiles.toml child")
                .err()
                .unwrap()
                .starts_with("TargetCapabilityUnsupported(ios,")
        );
        assert!(
            resolve(
                "x86_64-unknown-linux-gnu",
                "Secret:k=env:DO_NOT_READ verify"
            )
            .err()
            .unwrap()
            .starts_with("SecretSource(")
        );
    }
}
