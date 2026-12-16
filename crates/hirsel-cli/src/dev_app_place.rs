use super::{
    CheckedPlan, Error, Kind, Member, Opt, Options, Output, Path, PathBuf, PlaceArgument, Request,
    SdkLanguage, SocketAddr, app_refusal, directory, fs, place_starter,
};

/// Lower one App Place to its dev worker's options: its package, `app.workdir`, `app.sdk`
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
    options.bind_app_limits(app, &launch)?;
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
