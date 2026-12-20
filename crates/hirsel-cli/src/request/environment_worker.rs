use super::{Opt, Request};
use hirsel_config_schema::{install_layout, user_config::CacheDir};
use hirsel_core_driver::installation::{
    CachePaths, DOCS_URL, Environment, Flavour, Installed, Observation, version,
};
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_host_tools::compiler_executable;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.environment-plan.v1",
                include_bytes!(concat!("../../environment-plan.", "ir")),
                include_bytes!(concat!("../../environment-plan.", "digest")),
            )
            .expect("sealed environment plan"),
        )
    });
    let bytes = encode_fixed(&input).expect("environment plan input");
    read_fixed(&PROGRAM(bytes).expect("environment plan worker")).expect("sealed environment reply")
}

pub(super) fn libraries(explicit: Option<&Path>, checkout_sources: bool) -> Option<&Path> {
    explicit.or_else(|| {
        call::<bool>((0u8, checkout_sources, Path::new("core/std").is_dir()))
            .then_some(Path::new("core"))
    })
}

fn store_path(explicit: Option<PathBuf>, install: Option<&Path>) -> io::Result<PathBuf> {
    match (explicit, install) {
        (Some(path), _) => std::path::absolute(path),
        (_, Some(install)) => Ok(install.join(install_layout::PACKAGES)),
        _ => hirsel_config_schema::user_config::compiler_store(),
    }
}

pub(super) fn store(
    command: &str,
    explicit: Option<PathBuf>,
    install: Option<&Path>,
) -> io::Result<(PathBuf, hirsel_core_driver::Store)> {
    use hirsel_core_driver::Store;
    let (mode, sub): (u8, Option<String>) =
        call((1u8, command, explicit.is_some(), install.is_some()));
    let path = store_path(explicit, install)?;
    match mode {
        2 => {
            let cas = Store::cas(&path)?;
            let path = path.join(sub.expect("product store subpath"));
            Ok((path.clone(), cas.product_within(&path)?))
        }
        1 => Ok((path.clone(), Store::cas_artifact(&path)?)),
        _ => Ok((path.clone(), Store::cas(&path)?)),
    }
}

pub(super) fn configure_source(
    invocation: &mut Request<Opt>,
    command: &str,
    config: &hirsel_config_schema::user_v1::Config,
) {
    use crate::launch_settings::{SCHEMA_DEPTH, SCHEMA_NODES};
    if let Some(d) = config.host.as_ref().and_then(|h| h.data.as_ref()) {
        let out: Vec<String> = call((
            2u8,
            command,
            SCHEMA_NODES.key,
            d.schema_nodes,
            SCHEMA_DEPTH.key,
            d.schema_depth,
        ));
        invocation.options.extend(out.into_iter().map(Opt::Setting));
    }
}

pub(super) fn print_version(compiler: hirsel_core_ids::CompilerIdentity) -> io::Result<()> {
    let installed = Installed::discover(&compiler_executable()?)?;
    let runtimes = installed
        .iter()
        .flat_map(Installed::runtimes)
        .map(|(f, target, archive)| {
            let id = archive
                .parent()
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
                .ok_or_else(|| io::Error::other("installed runtime path has no identity"))?;
            let obs = match f.observation {
                Observation::None => 0u8,
                Observation::Prof => 1,
                Observation::Observed => 2,
            };
            Ok((f.embedded, obs, f.record, target, id.to_owned()))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let text: String = call((3u8, version()?, compiler.0.to_string(), DOCS_URL, runtimes));
    print!("{text}");
    Ok(())
}

pub(super) fn apply_installed(
    installed: Option<&Installed>,
    (source_tree, combined_runtime, target, flavour): (bool, bool, &str, Flavour),
    (core_product, runtime): (&mut Option<PathBuf>, &mut Option<PathBuf>),
) {
    let args = (
        4u8,
        installed.is_some(),
        source_tree,
        combined_runtime,
        core_product.is_some(),
        runtime.is_some(),
    );
    let (fill_core, fill_runtime): (bool, bool) = call(args);
    if let Some(i) = installed {
        if fill_core {
            *core_product = Some(i.cache());
        }
        if fill_runtime {
            *runtime = i.runtime(target, flavour);
        }
    }
}

pub(super) fn package_store_path(
    command: &str,
    package_store: Option<
        &Result<hirsel_pkg_registry::package_sources::PackageSources, &'static str>,
    >,
) -> Option<Result<PathBuf, &'static str>> {
    call::<bool>((5u8, command))
        .then_some(package_store)
        .flatten()
        .map(|r| {
            r.as_ref()
                .map(|s| s.cache.path().to_path_buf())
                .map_err(|e| *e)
        })
}

pub(super) fn format_environment(r: &Environment) -> String {
    let v = serde_json::to_value(r).expect("environment json");
    let keys = [
        "version",
        "docs",
        "target",
        "executable",
        "store",
        "test_cache",
        "core_product",
        "packages",
        "guest_archives",
        "package_cache",
        "installed_root",
        "runtime",
        "recording_runtime",
        "prof_runtime",
        "prof_recording_runtime",
        "observed_runtime",
        "observed_recording_runtime",
    ];
    let vals: Vec<Option<&str>> = keys.iter().map(|k| v[*k].as_str()).collect();
    call((6u8, vals))
}

#[allow(clippy::type_complexity)]
pub(super) fn report(
    tool: (hirsel_core_ids::CompilerIdentity, &Path, Option<&Installed>),
    caches: (
        Option<PathBuf>,
        Option<&Path>,
        Option<PathBuf>,
        Option<PathBuf>,
        Option<Result<PathBuf, &'static str>>,
    ),
    out: (&str, Option<&Path>, bool),
) -> io::Result<()> {
    let ((compiler, executable, installed), (target, runtime, json)) = (tool, out);
    let (store, install_root, test_cache, core_product, package_store) = caches;
    let store = store_path(store, install_root)?;
    let (test_cache, core_product) = (
        test_cache.unwrap_or_else(|| store.clone()),
        core_product.unwrap_or_else(|| store.join("products")),
    );
    let packages = package_store
        .transpose()
        .map_err(io::Error::other)?
        .map_or_else(|| CacheDir::Packages.path(), Ok)?;
    let guest_archives = CacheDir::GuestArchives.path()?;
    let resolved = CachePaths {
        store: &store,
        test_cache: &test_cache,
        core_product: &core_product,
        packages: &packages,
        guest_archives: &guest_archives,
    };
    let rec = installed.and_then(|i| i.runtime(target, Flavour::RECORDING));
    let report = hirsel_core_driver::installation::environment(
        compiler,
        executable,
        installed,
        &resolved,
        target,
        runtime,
        rec.as_deref(),
    )?;
    if json {
        let mut env = hirsel_cli_output::Envelope::read("env");
        env.set_result(serde_json::to_value(&report)?);
        env.render(true);
    } else {
        print!("{}", format_environment(&report));
    }
    Ok(())
}

#[cfg(test)]
#[path = "environment_tests.rs"]
mod tests;
