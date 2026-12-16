use super::launch::dev::compiler;
use super::{CheckRequest, Driver, Meter, NativeOptions, Outcome, conclude, output};
use hirsel_compiler_worker::module::{Failure, Program, Serve, serve};
use hirsel_core_driver::checked::Checked;
use hirsel_core_driver::code_store::{CodeStore, ObjectKind};
use hirsel_core_driver::dev_build::Build;
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::request_record::Request as RecordRequest;
use hirsel_core_ids::module_build::{ExportSelection, ModuleBuild};
use hirsel_core_layout::OutputKind;
use hirsel_envelope::Diagnostic;
use hirsel_pkg::package_content::DriverContent;
use std::io::{self, BufRead};
use std::os::unix::net::UnixStream;

/// What a dev build hands a host-only driver's release build: the session it
/// reuses and where its release root is announced.
struct DevDriver<'a, 'session> {
    build: &'a mut Build<'session>,
    channel: &'a UnixStream,
    diagnostic: Option<&'a mut Option<Diagnostic>>,
    key: Option<&'a RecordRequest>,
}

/// What a dev build hands [`build`]: its session, channel, diagnostic slot and
/// request key.
pub(super) type DevParts<'a, 'b, 'session> = (
    &'a mut Option<&'b mut Build<'session>>,
    Option<&'a UnixStream>,
    Option<&'a mut Option<Diagnostic>>,
    Option<&'a RecordRequest>,
);

fn dev<'a, 'session>(
    (build, channel, diagnostic, key): DevParts<'a, '_, 'session>,
) -> Option<DevDriver<'a, 'session>> {
    let (build, channel) = build.as_deref_mut().zip(channel)?;
    Some(DevDriver {
        build,
        channel,
        diagnostic,
        key,
    })
}

type Publish<'a, 'session> = (Option<DevDriver<'a, 'session>>, &'a CodeStore);

pub(super) const STORE_RETAIN_WORKER: &str = "--emit-store-retain-objects";
pub(super) const CLOSED_COMPONENT_WORKER: &str = "--emit-closed-component";

fn worker(name: &str) -> bool {
    std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(name))
}

fn store_retain_worker() -> bool {
    worker(STORE_RETAIN_WORKER)
}

fn closed_component_worker() -> bool {
    worker(CLOSED_COMPONENT_WORKER)
}

/// The product kind a target must admit for this request. The Store retain
/// worker takes the module request path but emits objects for a linked host
/// executable rather than a PACK-3 module, so its target admits it as an
/// executable (PACK-5 leaves standalone executables unchanged). The closed
/// component worker emits one archive member that a host product links, so
/// its target admits it as a static library, which every target admits,
/// iOS included.
pub(super) fn admitted_kind(output: OutputKind) -> OutputKind {
    worker_admitted_kind(store_retain_worker(), closed_component_worker(), output)
}

fn worker_admitted_kind(
    store_retain: bool,
    closed_component: bool,
    output: OutputKind,
) -> OutputKind {
    if closed_component {
        OutputKind::StaticLibrary
    } else if store_retain {
        OutputKind::Executable
    } else {
        output
    }
}

pub(super) fn exports(kind: OutputKind) -> io::Result<Vec<ExportSelection>> {
    if kind != OutputKind::Module {
        return Ok(Vec::new());
    }
    if store_retain_worker() {
        return Ok(vec![ExportSelection::plain(
            hirsel_core_ids::DefPath::from_full("platform@1/store_tool/retain").unwrap(),
        )]);
    }
    if closed_component_worker() {
        let row = &hirsel_core_driver::native_entry::component::DATA_DECODE;
        return Ok(vec![ExportSelection::plain(
            hirsel_core_ids::DefPath::from_full(row.root).unwrap(),
        )]);
    }
    if !super::launch::module_worker() {
        return Ok(Vec::new());
    }
    io::stdin()
        .lock()
        .lines()
        .map(|line| serde_json::from_str(&line?).map_err(io::Error::other))
        .collect()
}

/// Build a PACK-3 module of the selected exports, or with a host-only
/// driver's content, the release module that driver's host serves.
pub(super) fn build(
    driver: &mut Driver,
    (options, code, sources): (&NativeOptions, &CodeStore, &hirsel_core_driver::SourceFiles),
    request: CheckRequest,
    (exports, host): (&[ExportSelection], Option<&DriverContent>),
    parts: DevParts<'_, '_, '_>,
    meter: &mut Meter,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    if let Some(content) = host {
        return build_driver(
            driver,
            request,
            (exports, content),
            (dev(parts), code),
            meter,
            options.clone(),
            sources,
        );
    }
    let product = driver.check_pack_exports(request, exports, meter)?;
    let reply = if !product.accepted() {
        output::render_check_diagnostics(&product, sources)?;
        if product.resources.is_empty() && product.incomplete.is_empty() {
            ModuleBuild::Rejected
        } else {
            ModuleBuild::ToolRefusal
        }
    } else {
        let built = if store_retain_worker() {
            product.store_retain_objects(&exports[0].definition, options)
        } else if closed_component_worker() {
            product.closed_component(&exports[0].definition, options)
        } else {
            product
                .build_pack_module(exports, options, meter)
                .and_then(|bytes| Ok(std::fs::write(&options.output, bytes)?))
        };
        match built {
            Ok(()) => ModuleBuild::Built,
            Err(
                hirsel_core_driver::NativeStop::Module(reason)
                | hirsel_core_driver::NativeStop::Entry(reason),
            ) => ModuleBuild::Unsupported(reason),
            Err(hirsel_core_driver::NativeStop::Resource(refusal)) => {
                let resources = product.resources_for([&refusal])?;
                super::launch::render_diagnostics(sources, &[], &[], &resources)?;
                ModuleBuild::ToolRefusal
            }
            Err(stop) => {
                eprintln!("{stop:?}");
                ModuleBuild::ToolRefusal
            }
        }
    };
    println!("{}", serde_json::to_string(&reply)?);
    conclude(Outcome::Exit(i32::from(!matches!(
        reply,
        ModuleBuild::Built
    ))))
}

/// Native source submissions and explicit module requests share the same
/// checked export producer. Only the submission carries a pinned signature.
pub(super) fn compile_source(compiler: hirsel_core_ids::CompilerIdentity) -> i32 {
    serve(
        compiler,
        Program {
            code: include_bytes!(concat!("../../submission.", "ir")),
            digest: include_bytes!(concat!("../../submission.", "digest")),
        },
        Serve::Build(|compiler, product, selection, meter| {
            let options = NativeOptions::module(
                compiler,
                hirsel_core_driver::host::HOST_TARGET.triple().into(),
                hirsel_store::collect::user()?,
            );
            product
                .build_pack_module(std::slice::from_ref(selection), &options, meter)
                .map_err(|err| match err {
                    hirsel_core_driver::NativeStop::Module(reason)
                    | hirsel_core_driver::NativeStop::Entry(reason) => Failure::Unsupported(reason),
                    other => Failure::Service(format!("{other:?}")),
                })
        }),
    )
}

type HostDriver = (hirsel_core_resolve::DriverProgram, DriverContent);

/// DRV-3: a Hosted or ExportsOnly driver has no process entry. A host serves
/// its module; `run` never runs it directly.
pub(super) fn host_driver(
    request: &CheckRequest,
    content: Option<DriverContent>,
    command: &str,
) -> Result<Option<HostDriver>, Box<dyn std::error::Error>> {
    let host = (request.driver())
        .filter(|program| !program.runs_process())
        .cloned()
        .zip(content);
    match &host {
        Some((program, _)) if command == "run" => Err(format!(
            "{}: a Hosted or ExportsOnly driver has no process entry; its host serves the built module, and `run` does not run it directly",
            program.label
        )
        .into()),
        _ => Ok(host),
    }
}

/// A host-only driver's module build with no requested exports selects every
/// function its release may name: its Host and Public exports, client
/// references and producer candidates. The check binds the ones that exist;
/// the link names the ones its program resolved.
pub(super) fn driver_roots(
    host: Option<&HostDriver>,
    builds: bool,
    roots: Vec<ExportSelection>,
) -> (Option<&HostDriver>, Vec<ExportSelection>) {
    match host.filter(|_| builds && roots.is_empty()) {
        Some(host) => {
            let roots = (host.0.candidates().into_iter())
                .map(|path| ExportSelection::plain(path.clone()))
                .collect();
            (Some(host), roots)
        }
        None => (None, roots),
    }
}

/// Build a host-only driver's release module (DRV-3/DRV-4): check the
/// program with every candidate root, then link the module its host serves.
/// The release recipe is published into the named code store under the
/// module's header root. Under dev the check reuses the dev session and that
/// root is announced before the module is reported built.
fn build_driver(
    driver: &mut Driver,
    request: CheckRequest,
    (selections, content): (&[ExportSelection], &DriverContent),
    (mut dev, code): Publish<'_, '_>,
    meter: &mut Meter,
    mut options: NativeOptions,
    sources: &hirsel_core_driver::SourceFiles,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    let checked = match &mut dev {
        Some(dev) => driver.check_dev_exports(request, meter, dev.build, dev.key, selections),
        None => driver
            .check_pack_exports(request, selections, meter)
            .map(|product| Checked::Product(product, None)),
    };
    let product = match output::check_result(checked, sources, "build", false)? {
        Checked::Product(product, _) => product,
        Checked::DevInputMatch(_) => return conclude(Outcome::Exit(0)),
        Checked::Hit(_) => return Err("a driver build reads no request record".into()),
    };
    if !product.accepted() {
        output::render_check_diagnostics(&product, sources)?;
        if let Some(dev) = dev {
            compiler::product_diagnostic(dev.diagnostic, &product);
        }
        return conclude(Outcome::Exit(1));
    }
    let launch =
        (product.driver_launch.as_ref()).ok_or("an accepted driver check resolves its launch")?;
    options.output_kind = OutputKind::Module;
    options.require_entry_grants = false;
    let linked = product
        .link_driver(&launch.link(content, &[]), &options, meter)
        .map_err(|error| format!("driver link: {error:?}"))?;
    std::fs::write(&options.output, &linked.module)?;
    match (dev, code.is_cache()) {
        (Some(dev), false) => publish_release(code, &linked.recipe, linked.root, |root| {
            compiler::admitted(dev.channel, root)
        })?,
        (Some(_), true) => return Err("a dev driver build names its code store".into()),
        (None, false) => publish_release(code, &linked.recipe, linked.root, |_| Ok(()))?,
        (None, true) => {}
    }
    println!("built {}", options.output.display());
    conclude(Outcome::Exit(0))
}

/// Publish a driver release recipe into `code` and announce its root. The
/// announced root is the stored hash, which must be the module's header root.
fn publish_release(
    code: &CodeStore,
    recipe: &[u8],
    root: hirsel_core_ids::ContentHash,
    announce: impl FnOnce(hirsel_core_ids::ContentHash) -> io::Result<()>,
) -> Result<(), Box<dyn std::error::Error>> {
    let stored = code.put(ObjectKind::Recipe, recipe)?;
    if stored.hash != root {
        return Err("the driver recipe is stored under another root than its module names".into());
    }
    announce(stored.hash)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// The closed component's archive member links into a host product, so
    /// iOS admits it although `--emit module` asks for a module, while an
    /// iOS executable still needs an Xcode-signed app bundle.
    #[test]
    fn ios_admits_the_closed_component_but_refuses_executables() {
        for target in ["aarch64-apple-ios", "aarch64-apple-ios-sim"] {
            let component = worker_admitted_kind(false, true, OutputKind::Module);
            assert_eq!(output::admit_target(target, component), Ok(()));
            for executable in [
                OutputKind::Executable,
                worker_admitted_kind(true, false, OutputKind::Module),
            ] {
                assert_eq!(
                    output::admit_target(target, executable),
                    Err(format!(
                        "{target}: iOS executables require an Xcode-signed app bundle (docs/spec/embed.md)"
                    ))
                );
            }
        }
    }

    /// Dev opens the recipe the moment its root is announced, so the root is
    /// announced only once the store holds the recipe under it, and a root the
    /// store does not name is never announced.
    #[test]
    fn a_driver_release_root_is_announced_only_after_its_recipe_is_stored() {
        let dir = tempfile::tempdir().unwrap();
        let code = CodeStore::new(dir.path());
        let recipe = b"driver release recipe bytes";
        let root = ObjectKind::Recipe.hash(recipe);
        let (supervisor, worker) = UnixStream::pair().unwrap();
        publish_release(&code, recipe, root, |announced| {
            let mut stored = Vec::new();
            (code.open(ObjectKind::Recipe, announced)?).read_to_end(&mut stored)?;
            assert_eq!(stored, recipe);
            compiler::admitted(&worker, announced)
        })
        .unwrap();
        drop(worker);
        let mut line = String::new();
        (&supervisor).read_to_string(&mut line).unwrap();
        let reply: serde_json::Value = serde_json::from_str(line.trim_end()).unwrap();
        assert_eq!(
            reply,
            serde_json::json!({ "Admitted": serde_json::to_value(root).unwrap() })
        );

        let mut announced = false;
        let other = publish_release(&code, b"another recipe", root, |_| {
            announced = true;
            Ok(())
        });
        assert!(other.is_err());
        assert!(!announced);
    }
}
