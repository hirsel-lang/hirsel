use hirsel_cli_args::{CacheOption, Request};
use hirsel_core_driver::native::Backend;
use hirsel_core_driver::remote::{self, Capabilities};
use hirsel_core_ids::CodegenProfile;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_core_layout::BuildTarget;
use hirsel_distribution::Digest;
use hirsel_pkg::package_workspace::Workspace;
use hirsel_pkg_registry::package_lock::Lock;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

type Error = Box<dyn std::error::Error>;
type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> Result<T, Error> {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.cache-cli.v1",
                include_bytes!(concat!("../cache-cli.", "ir")),
                include_bytes!(concat!("../cache-cli.", "digest")),
            )
            .expect("sealed cache cli"),
        )
    });
    let reply = PROGRAM(encode_fixed(&input)?)?;
    match reply.split_first() {
        Some((0, body)) => Ok(read_fixed(body)?),
        Some((1, msg)) => Err(String::from_utf8_lossy(msg).into_owned().into()),
        _ => Err("malformed cache cli reply".into()),
    }
}

#[derive(Clone, Serialize)]
pub(crate) struct CacheKey<'a> {
    pub format: &'a str,
    pub store_version: u32,
    pub builders: BTreeSet<String>,
    pub checkers: BTreeSet<String>,
    pub testers: BTreeSet<String>,
    pub namespace: Option<String>,
    pub compiler: &'a str,
    pub host: &'a str,
    pub archive: Option<Digest>,
    pub targets: BTreeSet<String>,
    pub settings: Digest,
    pub lock: Digest,
}

impl CacheKey<'_> {
    pub(crate) fn digest(&self) -> Result<Digest, serde_json::Error> {
        Ok(Digest::of(&serde_json::to_vec(self)?))
    }
}

fn info(cap: Capabilities, options: Vec<CacheOption>) -> Result<serde_json::Value, Error> {
    use hirsel_config_schema::launch::{self, Assignments};
    let (mut dir, mut targets, mut assignments) = (None, Vec::new(), Assignments::default());
    let (mut release, mut goal, mut backend) = (false, None, None);
    for option in options {
        match option {
            CacheOption::WorkingDirectory(d) => dir = Some(d),
            CacheOption::Target(target) => {
                let target = BuildTarget::from_cli(&target)
                    .ok_or_else(|| format!("unknown target {target}"))?;
                targets.push(target.triple().to_owned());
            }
            CacheOption::OptGoal(v) => goal = Some(v.parse::<CodegenProfile>()? as u8),
            CacheOption::Release => release = true,
            CacheOption::Backend(v) => {
                backend = Some(match v.parse::<Backend>()? {
                    Backend::Cranelift => 0u8,
                    Backend::Llvm => 1u8,
                });
            }
            CacheOption::Setting(v) => assignments.insert(&v)?,
            CacheOption::Json => {}
            _ => unreachable!("cache info options"),
        }
    }
    type InfoPlan = (String, Vec<(String, u8, u8)>, Vec<String>, bool, String);
    let (directory, raw_profiles, builders, has_trust, prefix): InfoPlan = call((
        0u8,
        cap.host,
        cap.format,
        cap.store_version,
        &cap.compiler,
        &cap.signer,
        cap.trusted_builders.iter().collect::<Vec<_>>(),
        cap.trusted_checkers.iter().collect::<Vec<_>>(),
        cap.trusted_testers.iter().collect::<Vec<_>>(),
        dir,
        targets,
        release,
        backend,
        goal,
    ))?;
    let profiles: BTreeMap<String, (Backend, CodegenProfile)> = raw_profiles
        .into_iter()
        .map(|(t, b, g)| {
            let b = if b == 0 {
                Backend::Cranelift
            } else {
                Backend::Llvm
            };
            let g = match g {
                1 => CodegenProfile::Speed,
                2 => CodegenProfile::Size,
                _ => CodegenProfile::Dev,
            };
            (t, (b, g))
        })
        .collect();
    let overrides = (
        assignments.number(launch::BUILD_ROOT)?,
        assignments.number(launch::STACK_RESERVE)?,
        assignments.number(launch::PLACE_BYTES)?,
        assignments.recording()?,
        launch::native_instance_limit(&mut assignments)?,
    );
    assignments.finish()?;
    let archive = hirsel_cli_package::receipt::resolve_install(false)?
        .receipt
        .map(|(_, receipt)| receipt.archive_sha256);
    let workspace = Workspace::discover_for(&PathBuf::from(directory), false)?;
    let mut key = None;
    if let Some(workspace) = workspace
        && has_trust
        && let Some(lock) = Lock::capture(&workspace)?
    {
        let members: BTreeMap<_, _> = workspace
            .members
            .iter()
            .map(|(id, m)| {
                let s = &m.package.launch;
                (id.to_string(), (s.root_limit, s.n_place, s.recording))
            })
            .collect();
        let settings = Digest::of(&serde_json::to_vec(&(
            "codegen.v1",
            &profiles,
            release && overrides.0.is_none() && members.values().any(|(root, _, _)| root.is_none()),
            overrides,
            members,
        ))?);
        key = Some(
            CacheKey {
                format: cap.format,
                store_version: cap.store_version,
                builders: builders.into_iter().collect(),
                checkers: cap.trusted_checkers.clone(),
                testers: cap.trusted_testers.clone(),
                namespace: cap.namespace.clone(),
                compiler: &cap.compiler,
                host: cap.host,
                archive,
                targets: profiles.keys().cloned().collect(),
                settings,
                lock: Digest::of(&lock.bytes),
            }
            .digest()?,
        );
    }
    let mut result = serde_json::to_value(&cap)?;
    result["codegen"] = serde_json::to_value(profiles)?;
    result["host_archive_sha256"] = serde_json::to_value(archive)?;
    result["export_key"] = serde_json::to_value(key.map(|k| format!("{prefix}{k}")))?;
    result["restore_prefix"] = prefix.into();
    let store = hirsel_config_schema::user_config::compiler_store()?;
    result["store"] = serde_json::to_value(&store)?;
    result["capacity"] = hirsel_store::collect::capacity(&store)?.into();
    result["cache_key"] = serde_json::to_value(key)?;
    Ok(result)
}

pub(crate) fn run(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: Request<CacheOption>,
) -> Result<i32, Error> {
    use hirsel_config_schema::user_config::CacheDir;
    use hirsel_store::collect;
    if matches!(
        request.command.name,
        "cache verdict get" | "cache verdict put"
    ) {
        return crate::verdict_cli::run(request);
    }
    let opts: Vec<(u8, String)> = request
        .options
        .iter()
        .map(|o| match o {
            CacheOption::GcTestReports => (0u8, String::new()),
            CacheOption::TestCache(v) => (1u8, v.clone()),
            CacheOption::MaxBytes(v) | CacheOption::GcMaxBytes(v) => (2u8, v.clone()),
            CacheOption::GcCapacity(v) => (3u8, v.clone()),
            CacheOption::OlderThan(v) => (4u8, v.clone()),
            CacheOption::Json => (5u8, String::new()),
            _ => (6u8, String::new()),
        })
        .collect();
    type RunPlan = (
        bool,
        Option<String>,
        bool,
        Option<u64>,
        Option<u64>,
        Option<String>,
        Option<(bool, u64)>,
    );
    let (gc_reports, test_cache, json, max, resize, dest, age): RunPlan =
        call((1u8, request.command.name, &request.positional, opts))?;
    if gc_reports {
        let root = match test_cache {
            Some(path) => PathBuf::from(path),
            None => collect::user()?,
        };
        let r = collect::gc_test_reports(&root)?;
        let text: String = call((
            2u8,
            r.removed.entries as u64,
            r.removed.bytes,
            r.active.entries as u64,
            r.active.bytes,
        ))?;
        print!("{text}");
        return Ok(0);
    }
    let root = collect::user()?;
    if let Some(capacity) = resize {
        hirsel_store::Store::cas(&root)?.set_capacity(capacity)?;
    }
    match request.command.name {
        "cache stats" => {
            let mut stats = serde_json::Map::new();
            for class in CacheDir::ALL {
                let value = match class {
                    CacheDir::Store => serde_json::to_value(collect::stats(&root)?)?,
                    CacheDir::Packages | CacheDir::GuestArchives => {
                        serde_json::to_value(collect::usage(&class.path()?)?)?
                    }
                };
                stats.insert(class.name().into(), value);
            }
            if json {
                let mut env = hirsel_cli_output::Envelope::read("cache stats");
                env.set_result(serde_json::Value::Object(stats));
                env.render(true);
            } else {
                println!("{}", serde_json::to_string_pretty(&stats)?);
            }
        }
        "cache gc" => {
            let images = max.unwrap_or(collect::image_capacity()?);
            let store = collect::gc(&root, max.unwrap_or(collect::capacity(&root)?), images)?;
            let freed =
                store.freed + collect::gc_archives(&CacheDir::GuestArchives.path()?, images)?;
            let text: String = call((
                3u8,
                store.dead.entries as u64,
                store.dead.bytes,
                store.passes.locks as u64,
                store.passes.expired as u64,
                store.passes.disputes as u64,
                store.protected_reports,
                store.over_capacity,
                freed,
            ))?;
            print!("{text}");
        }
        "cache clean" => collect::clean_cache()?,
        "cache export" => {
            let dest = dest.expect("validated export destination");
            let age = age.map(|(secs, val)| {
                if secs {
                    Duration::from_secs(val)
                } else {
                    Duration::from_millis(val)
                }
            });
            let config = hirsel_config_schema::user_config::load()?
                .and_then(|c| c.cache)
                .ok_or("cache export requires a file depot")?;
            remote::export(
                compiler,
                config,
                Path::new(&dest),
                max.unwrap_or(u64::MAX),
                age,
            )?;
        }
        "cache info" => {
            let config = hirsel_config_schema::user_config::load()?.and_then(|c| c.cache);
            let value = info(remote::info(compiler, config)?, request.options)?;
            if json {
                let mut env = hirsel_cli_output::Envelope::read("cache info");
                env.set_result(value);
                env.render(true);
            } else {
                println!("{value:#}");
            }
        }
        _ => unreachable!("cache command"),
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_cli_run_refuses_invalid_flag_combinations_through_sealed_worker() {
        use hirsel_cli_args::{Action, Invocation};
        let parse_err = |args: &[&str]| {
            let Action::Invoke(Invocation::Cache(req)) =
                hirsel_cli_args::parse(args.iter().map(|s| (*s).to_owned())).unwrap()
            else {
                panic!()
            };
            run(hirsel_compiler_id::IDENTITY, req)
                .err()
                .unwrap()
                .to_string()
        };
        assert_eq!(
            parse_err(&["cache", "gc", "--test-reports", "--max-bytes", "10"]),
            "--test-reports cannot be combined with --max-bytes or --capacity"
        );
        assert_eq!(
            parse_err(&["cache", "gc", "--test-cache", "/tmp/c"]),
            "cache gc --test-cache requires --test-reports"
        );
        assert_eq!(
            parse_err(&["cache", "gc", "--capacity", "10", "--max-bytes", "20"]),
            "--capacity cannot be combined with --max-bytes"
        );
        assert_eq!(parse_err(&["cache", "export"]), "cache export requires DIR");
        assert_eq!(
            parse_err(&["cache", "export", "/tmp/out", "--older-than", "bad"]),
            "invalid --older-than duration"
        );
    }

    #[test]
    fn cache_cli_gc_report_formatting_through_sealed_worker() {
        let rep: String = call((2u8, 4u64, 512u64, 2u64, 128u64)).unwrap();
        assert_eq!(
            rep,
            "4 test reports removed (512 bytes); 2 active reports skipped (128 bytes)\n"
        );
        let sum: String = call((3u8, 1u64, 8u64, 0u64, 0u64, 0u64, 0u64, 0u64, 8u64)).unwrap();
        assert_eq!(
            sum,
            "1 dead store root entries removed (8 bytes)\n8 bytes freed\n"
        );
    }
}
