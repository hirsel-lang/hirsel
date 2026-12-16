use super::{
    Arc, BTreeMap, CheckedPlan, Error, Kind, Member, Opt, Options, Output, Path, PathBuf,
    PlaceArgument, Request, SdkLanguage, SocketAddr, app_refusal, directory, fs, place_starter,
};
use crate::launcher::dev::DevAssets;

/// Lower one App Place to its dev worker's options: its package, assets, workdir, SDK
/// outputs (checked against every output of the session in `outputs`), the release memory
/// its `app.limits` admits and its fixed listener. The arguments hold only what the local
/// starter adds; the plan's service arguments are the caller's.
pub(super) fn lower_place(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: &Request<Opt>,
    app: &CheckedPlan,
    workspace: &Path,
    m: &crate::app_dev::Member,
    outputs: &mut Vec<PathBuf>,
) -> Result<Member, Error> {
    let refuse = app_refusal;
    if let Some(f) = app
        .own
        .configuration
        .iter()
        .find(|f| matches!(f.kind, Kind::TemplateSdk | Kind::ProtocolSdk))
    {
        return Err(refuse(
            &f.key,
            "dev serves an App's Places with their own SDKs; shared SDKs need the session's Catalog",
        ));
    }
    if !m.env.is_empty() {
        return Err(refuse(
            &m.key,
            "a dev Place takes its inputs as service arguments",
        ));
    }
    if m.exports.len() > 1 {
        return Err(refuse(&m.key, "a dev Place serves one listener"));
    }
    let package = app
        .ship
        .slots
        .iter()
        .find(|f| f.key == m.key && matches!(f.kind, Kind::Host | Kind::Local))
        .map(|f| f.package.as_str())
        .ok_or_else(|| refuse(&m.key, "member is not a selected Place"))?;
    let server = fs::canonicalize(app.workspace.join(package))?;
    let launch = hirsel_pkg::package_workspace::launch_settings(&server)?;
    let mut options = Options::read(
        compiler,
        invocation,
        server,
        m.key.clone(),
        package != ".",
        &launch,
    )?;
    // An App member runs in its package directory unless `app.workdir` names another.
    options.workdir = options.server.clone();
    options.bind_app_limits(app, &launch)?;
    options.assets = place_assets(app, workspace, &m.key, options.store.as_deref())?;
    for f in app.own.configuration.iter().filter(|f| f.key == m.key) {
        match f.kind {
            Kind::Workdir => options.workdir = fs::canonicalize(workspace.join(&f.value))?,
            Kind::Sdk => {
                let language = match f.slot.as_str() {
                    "ts" => SdkLanguage::Ts(f.value.clone()),
                    "swift" => SdkLanguage::Swift(f.value.clone()),
                    _ => return Err(refuse(&m.key, "an SDK language is ts or swift")),
                };
                let output = Output::resolve(workspace, language, options.store.as_deref())?;
                for existing in outputs.iter() {
                    directory::check_overlap(&output.path, existing)?;
                }
                outputs.push(output.path.clone());
                options.sdk.push(output);
            }
            _ => {}
        }
    }
    if let Some(fixed) = m
        .exports
        .first()
        .filter(|e| !e.fixed.is_empty() && options.port == 0)
    {
        let address: SocketAddr = fixed
            .fixed
            .parse()
            .map_err(|_| refuse(&m.key, "a dev listener needs a loopback socket address"))?;
        if !address.ip().is_loopback() {
            return Err(refuse(
                &m.key,
                "a dev listener needs a loopback socket address",
            ));
        }
        options.port = address.port();
    }
    let mut arguments = Vec::new();
    if place_starter::is_local(&options.server) {
        options.sdk.push(Output::resolve(
            &options.server,
            SdkLanguage::Ts(place_starter::SDK_OUTPUT.into()),
            options.store.as_deref(),
        )?);
        arguments.push(PlaceArgument::Literal("--origin".into()));
        arguments.push(PlaceArgument::Origin(m.key.clone()));
    }
    Ok(Member { options, arguments })
}

/// Mirror the hosted slot layout without granting the workspace, its asset parent,
/// or a live source directory to the Place. Keep empty slots, too: an absent slot
/// would make ReadOnlyDir fall back to a same-named workdir directory.
fn place_assets(
    app: &CheckedPlan,
    workspace: &Path,
    key: &str,
    store: Option<&Path>,
) -> Result<Option<Arc<DevAssets>>, Error> {
    let slots: BTreeMap<_, _> = app
        .ship
        .slots
        .iter()
        .filter(|s| s.key == key && s.kind == Kind::PlaceAssets)
        .map(|s| (s.slot.as_str(), s.value.as_str()))
        .collect();
    if slots.is_empty() {
        return Ok(None);
    }
    let store = store
        .map(|p| directory::resolve(&std::path::absolute(p)?))
        .transpose()?;
    let root = fs::File::open(workspace)?;
    let snapshot = DevAssets::stage(|tree| {
        for (slot, source) in &slots {
            if let Some(store) = &store {
                directory::check_overlap(&workspace.join(source), store)?;
            }
            fs::create_dir(tree.join(slot))?;
        }
        for file in app
            .ship
            .files
            .iter()
            .filter(|f| f.owner == key && f.reason == Kind::PlaceAssets)
        {
            let (slot, name) = file
                .destination
                .strip_prefix("assets/")
                .and_then(|path| path.split_once('/'))
                .ok_or_else(|| app_refusal(key, "invalid Place asset destination"))?;
            if !crate::launcher::assets::plain_rel_path(name)
                || name
                    .split('/')
                    .any(|p| matches!(p, ".hirsel" | ".hirsel-dev"))
                || !slots
                    .get(slot)
                    .is_some_and(|source| file.source == format!("{source}/{name}"))
            {
                return Err(app_refusal(key, "invalid or private Place asset path"));
            }
            copy_asset(&root, file, &tree.join(slot).join(name))?;
        }
        Ok(())
    })?;
    Ok(Some(Arc::new(snapshot)))
}

fn copy_asset(
    root: &fs::File,
    file: &hirsel_core_driver::app::File,
    path: &Path,
) -> Result<(), Error> {
    use hirsel_core_ids::ContentHash;
    use std::{
        ffi::CString,
        io::{Read, Write},
        os::fd::AsFd,
    };

    let fd = hirsel_core_net::unix::open_beneath(
        root.as_fd(),
        &CString::new(file.source.as_str())?,
        libc::O_RDONLY | libc::O_NONBLOCK,
    )?;
    let mut input = fs::File::from(fd);
    let meta = input.metadata()?;
    let changed = || {
        app_refusal(
            &file.owner,
            &format!("Place asset {} changed after App checking", file.source),
        )
    };
    if !meta.is_file() || meta.len() != file.len {
        return Err(changed());
    }
    fs::create_dir_all(path.parent().expect("asset beneath slot"))?;
    let mut output = fs::File::create_new(path)?;
    let digest = ContentHash::of_stream("hirsel.text.v1", file.len, |hash| {
        let mut buf = [0; 65536];
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            hash.write_all(&buf[..n])?;
            output.write_all(&buf[..n])?;
        }
    })?;
    if digest.to_string() != file.digest {
        return Err(changed());
    }
    Ok(())
}
