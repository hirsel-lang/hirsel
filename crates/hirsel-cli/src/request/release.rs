use super::launch::dev::compiler;
use super::{Meter, NativeOptions, Outcome, Output, Path, PathBuf, ReachableOutput};
use hirsel_code_admission::code_store::CodeStore;
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::reach::ReachCounters;
use hirsel_core_driver::request_record::{self, Answer, Value};
use hirsel_core_driver::{BuildProduct, CheckProduct, GapStop, NativeStop, Reachable};
use hirsel_core_driver::{
    code_admission::limits::local_admission_limits,
    native::recipe_build::{PlacePublication, Publication},
};
use hirsel_core_ids::{
    ContentHash,
    launch::{GRANT_NAMES, xdg_slot},
};
use hirsel_core_ir::release_recipe::{GrantBinding, Recipe};
use hirsel_sdk::{Describe, Reader};
use std::collections::BTreeMap;
use std::time::Duration;

/// The core or std product image a product command reports: an explicit image,
/// the installation's published product, or the bundled one. An explicit target
/// outside an installation also prebuilds the std release.
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_product(
    compiler: hirsel_core_ids::CompilerIdentity,
    image_path: Option<PathBuf>,
    (store, install_root): (&Path, Option<&Path>),
    (std, target, explicit_target): (bool, &str, bool),
    runtime: Option<PathBuf>,
    additional_runtimes: BTreeMap<hirsel_core_driver::installation::Flavour, PathBuf>,
    (link_kit, exec_helper): (Option<&Path>, Option<&Path>),
    (consumer_compiler, consumer_llvm): (Option<&Path>, Option<&Path>),
    meter: &mut Meter,
) -> std::io::Result<(std::sync::Arc<hirsel_core_driver::CoreImage>, bool)> {
    use hirsel_core_driver::PackageProduct;
    let package = if let Some(path) = image_path {
        let image = super::packages::explicit_image(compiler, &path)?;
        PackageProduct {
            image,
            rebuilt: false,
        }
    } else if let Some(root) = install_root {
        publish_product(
            compiler,
            root,
            std,
            target,
            runtime,
            additional_runtimes,
            link_kit,
            exec_helper,
            consumer_compiler,
            consumer_llvm,
            meter,
        )?
    } else if std {
        PackageProduct::bundled_std(compiler, store, meter)?
    } else {
        PackageProduct::bundled(compiler, store, meter)?
    };
    if std && explicit_target && install_root.is_none() {
        hirsel_core_driver::installation::prebuild_release(
            compiler,
            &package.image,
            target,
            consumer_llvm,
            meter,
        )?;
    }
    Ok((package.image, package.rebuilt))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn publish_product(
    compiler: hirsel_core_ids::CompilerIdentity,
    root: &Path,
    std: bool,
    target: &str,
    runtime: Option<PathBuf>,
    mut additional_runtimes: BTreeMap<hirsel_core_driver::installation::Flavour, PathBuf>,
    link_kit: Option<&Path>,
    exec_helper: Option<&Path>,
    consumer_compiler: Option<&Path>,
    consumer_llvm: Option<&Path>,
    meter: &mut Meter,
) -> std::io::Result<hirsel_core_driver::PackageProduct> {
    if let Some(path) = runtime {
        additional_runtimes.insert(hirsel_core_driver::installation::Flavour::PLAIN, path);
    }
    let runtimes = additional_runtimes
        .iter()
        .map(|(flavour, path)| (*flavour, (path.as_path(), target)))
        .collect();
    let consumer = hirsel_core_driver::installation::InstallConsumer {
        compiler: consumer_compiler,
        llvm: consumer_llvm,
    };
    hirsel_core_driver::installation::publish_product(
        compiler,
        root,
        std,
        runtimes,
        link_kit,
        exec_helper,
        consumer,
        meter,
    )
}

/// Whether a dev module request builds the program's executable instead: a
/// program without a Place, or a Place that serves in its own process, which
/// dev announces.
pub(super) fn dev_dedicated(
    product: &CheckProduct,
    place_module: bool,
    entry: Option<&hirsel_core_ids::DefPath>,
    prepared: &Option<Result<NativeOptions, Box<dyn std::error::Error>>>,
) -> bool {
    use hirsel_core_driver::native::recipe_build::ServingExecutor;
    if !place_module {
        return true;
    }
    let (Some(entry), Some(Ok(options))) = (entry, prepared) else {
        return false;
    };
    let Ok((plan, executor)) = product.dev_serving_plan(entry, options) else {
        return false;
    };
    let why = if executor != ServingExecutor::Packed {
        Some("the release serves in a dedicated process")
    } else {
        let services = hirsel_core_driver::native_entry::launch_config::services(&plan);
        crate::launcher::pack_host::dev_pack_service_refusal(&services)
    };
    if let Some(why) = why {
        eprintln!("hirsel dev: the Place serves in its own process: {why}");
    }
    why.is_some()
}

pub(super) enum Published {
    Native(Publication),
    Place(PlacePublication),
}

pub(super) fn assemble_native(
    publication: Publication,
    options: &NativeOptions,
    counters: ReachCounters,
    library: Option<&Path>,
    manifest: Option<&Path>,
    grant_lines: bool,
    place_timeout: Duration,
) -> Result<Result<BuildProduct, NativeStop>, Box<dyn std::error::Error>> {
    let root = publication.root();
    let recipe = (manifest.is_some() || grant_lines).then(|| publication.recipe().clone());
    let built = publication.assemble_with(options, counters, library);
    if let (Ok(built), Some(path), Some(recipe)) = (&built, manifest, &recipe) {
        write_manifest(path, &built.executable, root, recipe, place_timeout)?;
    }
    if let (true, Ok(_), Some(recipe)) = (grant_lines, &built, &recipe) {
        for line in hirsel_core_driver::native::recipe_build::foreign_grant_lines(recipe, root) {
            eprintln!("{line}");
        }
    }
    Ok(built)
}

pub(super) fn open_recipe(
    compiler: hirsel_core_ids::CompilerIdentity,
    path: PathBuf,
    root: ContentHash,
    target: &mut String,
    kind: hirsel_core_layout::OutputKind,
) -> Result<Publication, Box<dyn std::error::Error>> {
    let publication = Publication::open(
        compiler,
        &CodeStore::new(path),
        root,
        &local_admission_limits(),
    )?;
    target.clone_from(&publication.recipe().launch.target);
    super::output::admit_target(target, kind)?;
    Ok(publication)
}

pub(super) struct Report {
    root: String,
    files: usize,
    checked_definitions: usize,
    rechecked: usize,
    source_bytes: usize,
    bodies: usize,
    declarations: usize,
    first_stops: Vec<GapStop>,
    record: Option<(ContentHash, Value)>,
}

impl Report {
    pub(super) fn new(
        product: &CheckProduct,
        reached: &mut Reachable<'_>,
        key: Option<ContentHash>,
        json: bool,
    ) -> Self {
        let record = key.and_then(|key| {
            let value = Value::of(Answer {
                product,
                diagnostics: &[],
                incomplete: &[],
                resources: &[],
                reach: Some(reached),
                native: None,
            })?;
            Some((key, value))
        });
        Self {
            root: if json {
                product.root.to_string()
            } else {
                String::new()
            },
            files: product.files.len(),
            checked_definitions: product.checked_definitions(),
            rechecked: product.rechecked.len(),
            source_bytes: product.bytes,
            bodies: reached.bodies,
            declarations: reached.declarations,
            first_stops: std::mem::take(&mut reached.first_stops),
            record,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn assemble(
        &mut self,
        publication: Published,
        store: &CodeStore,
        dev: Option<(
            &mut hirsel_core_driver::dev_build::Build<'_>,
            &std::os::unix::net::UnixStream,
        )>,
        options: &NativeOptions,
        counters: ReachCounters,
        library: Option<&Path>,
        manifest: Option<&Path>,
        grant_lines: bool,
        place_timeout: Duration,
        meter: &mut Meter,
    ) -> Result<Output<'_>, Box<dyn std::error::Error>> {
        let _assembly = hirsel_meter::law_report::span("assemble");
        let built = match publication {
            Published::Place(publication) => {
                let (retained, channel) = dev
                    .map(|(build, channel)| (build.place_link(), channel))
                    .unzip();
                publication.assemble_place(store, options, counters, retained, |root| {
                    if let Some(channel) = channel {
                        compiler::admitted(channel, root)?;
                    }
                    Ok(())
                })
            }
            Published::Native(publication) => assemble_native(
                publication,
                options,
                counters,
                library,
                manifest,
                grant_lines,
                place_timeout,
            )?,
        };
        let mut module_unsupported = None;
        let (native, undelivered, stopped) = match built {
            Ok(build) => (Some(build), None, None),
            Err(NativeStop::Output { product, error }) => (
                None,
                Some(*product),
                Some(hirsel_core_driver::executable::output_stop(&error)),
            ),
            Err(error @ NativeStop::Input(_))
                if options
                    .remote
                    .as_ref()
                    .is_some_and(|r| r.executor().is_some()) =>
            {
                return Err(error.into());
            }
            Err(error) => {
                let message = super::launch::handle_native_stop(&error, &mut module_unsupported)?;
                (None, None, Some(message))
            }
        };
        let build = native.as_ref().or(undelivered.as_ref());
        if let Some(build) = build {
            meter.finish(
                if build.compiled == 0 && !build.linked && build.reach.std_lowered == 0 {
                    "build store/hit"
                } else {
                    "build store/miss"
                },
            );
            if let Some((key, value)) = self.record.take() {
                request_record::publish(
                    &options.cas,
                    options.remote.as_deref(),
                    key,
                    value.with_native(Some(build)),
                )?;
                meter.finish("request record/publish");
            }
        }
        let mut census = std::collections::BTreeMap::new();
        for stop in &self.first_stops {
            *census.entry(stop.construct.as_str()).or_insert(0) += 1;
        }
        Ok(Output {
            accepted: true,
            root: std::mem::take(&mut self.root),
            files: self.files,
            checked_definitions: self.checked_definitions,
            rechecked: self.rechecked,
            source_bytes: self.source_bytes,
            diagnostics: Vec::new(),
            incomplete: Vec::new(),
            resources: Vec::new(),
            image: None,
            native,
            module_unsupported,
            fix: None,
            stopped,
            sizing: None,
            driver_view: None,
            reachable: Some(ReachableOutput {
                bodies: self.bodies,
                declarations: self.declarations,
                census,
                first_stops: &self.first_stops,
            }),
        })
    }
}

/// Assemble a stored recipe's executable, write its release manifest when
/// asked, and report the build.
pub(super) fn assemble_stored(
    publication: Publication,
    mut options: NativeOptions,
    (backend, release, json): (Option<hirsel_core_driver::native::Backend>, bool, bool),
    library: Option<PathBuf>,
    manifest: Option<(PathBuf, Duration)>,
) -> Result<(), Box<dyn std::error::Error>> {
    use hirsel_core_driver::native::Backend;
    let (root, recipe) = (publication.root(), publication.recipe());
    options.backend = super::output::recipe_backend(recipe.launch.backend, backend)?;
    options.codegen = hirsel_core_ids::CodegenProfile::native_default(
        release || (matches!(options.backend, Backend::Llvm) && backend.is_none()),
    );
    let recipe = manifest.as_ref().map(|_| recipe.clone());
    let product = publication.assemble_with(&options, Default::default(), library.as_deref())?;
    if let (Some((path, timeout)), Some(recipe)) = (manifest, recipe) {
        write_manifest(&path, &product.executable, root, &recipe, timeout)?;
    }
    if json {
        built(&product);
    } else {
        println!("built {}", product.executable.display());
    }
    Ok(())
}

pub(super) fn built(native: &hirsel_core_driver::BuildProduct) {
    use hirsel_cli_output::{ContractMode, Effect, Envelope};
    let mut env = Envelope::read("build");
    env.contract = ContractMode::Execute;
    env.set_result(serde_json::json!({"accepted":true,"native":native}));
    env.set_outcome("Built", Effect::Committed);
    env.render(true);
}

/// Report a core or std product image, and the definition `--name` resolves
/// to in it.
pub(super) fn product_report(
    command: &str,
    (image, rebuilt, product_name): (
        std::sync::Arc<hirsel_core_driver::CoreImage>,
        bool,
        Option<String>,
    ),
    json: bool,
    meter: &mut Meter,
    metrics: Option<PathBuf>,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    let name = product_name
        .map(|written| -> Result<_, Box<dyn std::error::Error>> {
            let name = crate::definition_path::resolve_product(&written, &image)?;
            meter.finish("package name resolution");
            let declaration = image.demand_declaration(&name)?;
            meter.finish("package signature demand");
            Ok(serde_json::json!({"path":name.to_string(),"found":true,"declaration":declaration}))
        })
        .transpose()?;
    let product_doc = serde_json::json!({"image":image.identity.to_string(),"rebuilt":rebuilt,"name":name,"index_pages":image.checked_index_pages(),"index_rows":image.decoded_index_rows()});
    super::output::emit_product(command, product_doc, rebuilt, json);
    drop(image);
    meter.finish("package handle teardown");
    if let Some(path) = metrics {
        meter.write_metrics(path)?;
    }
    Ok(Outcome::Exit(0))
}

pub(super) fn published(
    root: hirsel_core_ids::ContentHash,
    json: bool,
    meter: &Meter,
    metrics: Option<std::path::PathBuf>,
) -> std::io::Result<Outcome> {
    if let Some(path) = metrics {
        meter.write_metrics(path)?;
    }
    if json {
        use hirsel_cli_output::{ContractMode, Effect, Envelope};
        let mut env = Envelope::read("build");
        env.contract = ContractMode::Execute;
        env.set_result(serde_json::json!({"recipe":root.to_string()}));
        env.set_outcome("Published", Effect::Committed);
        env.render(true);
    } else {
        println!("{root}");
    }
    Ok(Outcome::Exit(0))
}

type ManifestError = Box<dyn std::error::Error>;

fn manifest_program(facts: impl serde::Serialize) -> Result<Vec<u8>, ManifestError> {
    let input = hirsel_core_ids::encoding::encode_fixed(&facts)?;
    Ok(run_manifest(input)?)
}

pub(crate) fn run_manifest(input: Vec<u8>) -> Result<Vec<u8>, String> {
    hirsel_core_eval::validate::run_program(
        "hirsel.release-manifest.v1",
        include_bytes!(concat!("../../release-manifest.", "ir")),
        include_bytes!(concat!("../../release-manifest.", "digest")),
        input,
    )
}

pub(super) fn run_lock_inspect(
    request: hirsel_cli_args::Request<hirsel_cli_args::LockInspectOption>,
) -> Result<i32, ManifestError> {
    use hirsel_cli_args::LockInspectOption;
    use hirsel_config_schema::{Config, pkg_v1};
    use std::io::{self, Write};

    let stdin = request.options.contains(&LockInspectOption::LockStdin);
    let json = request.options.contains(&LockInspectOption::Json);
    let (raw, io_error) = if stdin {
        match hirsel_config_schema::read_bounded(io::stdin().lock()) {
            Ok(bytes) => (bytes, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        }
    } else {
        (Vec::new(), None)
    };
    let witness = pkg_v1::Lock::schema()
        .validation_witness()
        .ok_or("missing lock validation witness")?;
    let reply = manifest_program((
        7u8,
        stdin,
        json,
        witness,
        raw.as_slice(),
        io_error.as_deref(),
    ))?;
    let (status, out, err): (u8, String, String) = hirsel_core_ids::encoding::read_fixed(&reply)?;
    if !matches!(status, 0..=3) {
        return Err(format!("unknown lock inspection status {status}").into());
    }
    if !out.is_empty() {
        hirsel_guard::output::stdout().write_all(out.as_bytes())?;
    }
    if !err.is_empty() {
        hirsel_guard::output::stderr().write_all(err.as_bytes())?;
    }
    Ok(i32::from(status))
}

fn manifest_suffix(
    grants: &[GrantBinding],
    limit: u64,
    root: ContentHash,
) -> Result<Vec<u8>, ManifestError> {
    let bindings = grants
        .iter()
        .map(|g| {
            let values = g
                .values
                .iter()
                .map(|v| (v, matches!(xdg_slot(v.as_bytes()), Some(Ok(_)))))
                .collect::<Vec<_>>();
            (GRANT_NAMES[g.kind as usize], values)
        })
        .collect::<Vec<_>>();
    manifest_program((0u8, limit, root.0.as_slice(), bindings))
}

fn hash(value: &[u8]) -> Result<&[u8], ManifestError> {
    if value.len() != 32 {
        return Err("manifest hash must be 32 bytes".into());
    }
    Ok(value)
}

fn revision(value: &[u8]) -> Result<&[u8], ManifestError> {
    if value.is_empty() {
        Ok(value)
    } else {
        hash(value)
    }
}

fn preview_payload(response: &[u8]) -> Result<&[u8], ManifestError> {
    match response {
        [0, payload @ ..] => Ok(payload),
        [1, payload @ ..] => {
            let mut reader = Reader::new(payload);
            let reason = reader.name()?;
            reader.done()?;
            Err(String::from_utf8(manifest_program((3u8, reason))?)?.into())
        }
        _ => Err("invalid release preview tag".into()),
    }
}

pub(super) fn write_manifest(
    path: &Path,
    executable: &Path,
    root: ContentHash,
    recipe: &Recipe,
    timeout: Duration,
) -> Result<(), ManifestError> {
    let response = match crate::describe::preview_child_at(
        executable,
        recipe.launch.n_place,
        timeout,
        &crate::describe::empty_preview_input(),
        None,
        &hirsel_code_admission::exec_launch::arguments(recipe).collect::<Vec<_>>(),
    ) {
        Ok(bytes) => bytes,
        Err(crate::describe::DescribeError::PlaceError(bytes)) => {
            return Err(hirsel_sdk::place_error(&bytes)?.into());
        }
        Err(error) => return Err(error.into()),
    };
    let response = preview_payload(&response)?;
    let mut wire = Reader::new(response);
    Describe::read_from(&mut wire)?;
    hash(&wire.bytes()?)?;
    let release_end = wire.position();
    if wire.count()? != 0 {
        return Err("preview returned answers for an empty old list".into());
    }
    wire.done()?;

    let mut manifest = response[..release_end].to_vec();
    manifest.extend(manifest_suffix(
        &recipe.launch.grants,
        recipe.launch.root_limit,
        root,
    )?);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    hirsel_core_driver::executable::write(path, &manifest, 0o644)?;
    Ok(())
}

pub(super) fn show_manifest(path: &Path) -> Result<(), ManifestError> {
    print!("{}", render_manifest(&std::fs::read(path)?)?);
    Ok(())
}

/// The object format whose magic `bytes` begin with, if any. An executable
/// carries no manifest, and its magic read as a manifest's first length
/// would only say "truncated".
fn executable_format(bytes: &[u8]) -> Option<&'static str> {
    match bytes.get(..4)? {
        b"\x7fELF" => Some("ELF"),
        [0xcf | 0xce, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe] => Some("Mach-O"),
        _ => None,
    }
}

fn render_manifest(bytes: &[u8]) -> Result<String, ManifestError> {
    if let Some(format) = executable_format(bytes) {
        return Err(String::from_utf8(manifest_program((2u8, format))?)?.into());
    }
    let mut wire = Reader::new(bytes);
    let description = Describe::read_from(&mut wire)?;
    let release = wire.bytes()?;
    hash(&release)?;
    let mut grants = Vec::new();
    for _ in 0..wire.count()? {
        grants.push(wire.name()?);
    }
    if !grants.windows(2).all(|p| p[0] <= p[1]) {
        return Err("manifest grants are out of order".into());
    }
    let limit = wire.word()?;
    let recipe = wire.bytes()?;
    hash(&recipe)?;
    wire.done()?;

    let digest = revision(&description.digest)?;
    let mut entries = Vec::new();
    for entry in &description.exported {
        let identity = entry
            .identity
            .strip_prefix(&[hirsel_core_ids::CODE_IDENTITY_VERSION])
            .ok_or("manifest entry identity version")?;
        entries.push((
            entry.kind(),
            std::str::from_utf8(identity)?,
            entry.args_fp(),
            entry.result_fp(),
            revision(&entry.revision)?,
        ));
    }
    let mut hooks = Vec::new();
    for hook in &description.hooks {
        let identity = hook
            .identity
            .strip_prefix(&[hirsel_core_ids::CODE_IDENTITY_VERSION])
            .ok_or("manifest hook identity version")?;
        hooks.push((
            hook.role,
            std::str::from_utf8(identity)?,
            revision(&hook.revision)?,
            hook.byte_limit,
            hook.step_limit,
        ));
    }
    Ok(String::from_utf8(manifest_program((
        1u8,
        recipe,
        release,
        digest,
        description.target,
        description.n_place,
        limit,
        grants,
        entries,
        hooks,
    ))?)?)
}

#[cfg(test)]
mod manifest_tests {
    #[test]
    fn release_preview_requires_a_tag_and_propagates_catalog_refusals() {
        for invalid in [&[][..], &[2], &[1], &[1, 0, 0, 0, 0, 0]] {
            assert!(super::preview_payload(invalid).is_err());
        }
        let refusal = b"\x01\x10\0\0\0catalog mismatch";
        assert_eq!(
            super::preview_payload(refusal).unwrap_err().to_string(),
            "release preview refused: catalog mismatch"
        );
    }

    #[test]
    fn executable_is_named_not_truncated() {
        for (magic, format) in [
            (&b"\x7fELF"[..], "ELF"),
            (&[0xcf, 0xfa, 0xed, 0xfe], "Mach-O"),
            (&[0xca, 0xfe, 0xba, 0xbe], "Mach-O"),
        ] {
            let mut binary = magic.to_vec();
            binary.resize(4096, 0);
            let error = super::render_manifest(&binary).unwrap_err().to_string();
            assert!(
                error.contains(&format!("{format} executable"))
                    && error.contains("build --manifest"),
                "{error}"
            );
        }
    }

    #[test]
    fn manifest_grants_preserve_the_sorted_wire_and_conceal_policies() {
        use hirsel_core_ids::launch::{
            GrantKind::*, SIM_DIR_SLOT, SIM_FS_SLOT, dir_slot, installed_dir_slot,
            read_only_dir_slot,
        };
        let cache = dir_slot("xdg-cache:app").unwrap();
        let data = read_only_dir_slot("data").unwrap();
        let lib = installed_dir_slot("lib").unwrap();
        let grants = [
            (Exec, vec!["run", "a", "b"]),
            (Args, vec!["private"]),
            (Cred, vec!["key", "scope"]),
            (
                Dir,
                vec![&cache, &data, &lib, SIM_DIR_SLOT, SIM_FS_SLOT, "SimFs"],
            ),
            (Secret, vec!["vault", "key"]),
            (Foreign, vec!["a/b"]),
            (Cores, vec!["2"]),
            (Loader, vec!["pool"]),
            (Env, vec!["A", "A"]),
            (Clock, vec!["Clock"]),
            (Net, vec!["local"]),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (kind, values))| super::GrantBinding {
            ordinal: i as u32,
            kind,
            values: values.into_iter().map(str::to_owned).collect(),
            archive: None,
            policy: None,
        })
        .collect::<Vec<_>>();
        let mut expected = 16u32.to_le_bytes().to_vec();
        for row in [
            "Clock",
            "Cores=2",
            "Cred=key",
            "Dir=SimFs",
            "Dir=xdg-cache:app",
            "Env=A",
            "Env=A",
            "Exec=run a,b",
            "Foreign=a/b",
            "InstalledDir=lib",
            "Loader=pool",
            "Net=local",
            "ReadOnlyDir=data",
            "Secret",
            "SimDir",
            "SimFs",
        ] {
            expected.extend((row.len() as u32).to_le_bytes());
            expected.extend(row.as_bytes());
        }
        expected.extend(1024u64.to_le_bytes());
        expected.extend(32u32.to_le_bytes());
        expected.extend([0xfa; 32]);
        assert_eq!(
            super::manifest_suffix(&grants, 1024, super::ContentHash([0xfa; 32])).unwrap(),
            expected
        );
    }
}
