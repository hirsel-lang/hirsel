use super::Error;
use hirsel_cli_args::{CompilerOption as Opt, PublishOption, Request};
use hirsel_cli_package::apps;
use hirsel_core_driver::app::{Evaluator, Selection, distribution::is_archive};
use hirsel_core_ids::CompilerIdentity;
use hirsel_pkg::{package_manifest::name, package_store::Transport};
use hirsel_pkg_registry::package_sources::PackageSources;
use std::io::Read;
use std::path::Path;

pub(crate) fn applies(request: &Request<Opt>) -> Result<bool, Error> {
    let path = Path::new(request.positional.as_deref().unwrap_or("."));
    match request.command.name {
        "pack" if path.file_name().is_some_and(|s| s == "app.hirsel") && !path.is_dir() => Ok(true),
        "pack"
            if request.options.iter().any(|o| {
                matches!(
                    o,
                    Opt::AppVersion(_)
                        | Opt::AppName(_)
                        | Opt::SignerKey(_)
                        | Opt::SignerAgentKey(_)
                )
            }) =>
        {
            Err("App release arguments require app.hirsel".into())
        }
        "inspect" => archive(path),
        _ => Ok(false),
    }
}
pub(crate) fn archive(path: &Path) -> Result<bool, Error> {
    if path.extension().is_none_or(|x| x != "hpkg") || !path.is_file() {
        return Ok(false);
    }
    let mut prefix = [0; 10];
    let mut f = std::fs::File::open(path)?;
    match f.read_exact(&mut prefix) {
        Ok(()) => Ok(is_archive(&prefix)),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn display(value: serde_json::Value, json: bool, command: &'static str) -> Result<i32, Error> {
    if json {
        let mut env = hirsel_cli_output::Envelope::read(command);
        env.set_result(value);
        return Ok(env.render(true));
    }
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(0)
}

pub(crate) fn publish(
    compiler: CompilerIdentity,
    req: Request<PublishOption>,
) -> Result<i32, Error> {
    let mut cache = None;
    let mut dry = false;
    let mut output = None;
    let mut key = None;
    let mut agent = None;
    let mut json = false;
    for o in req.options {
        match o {
            PublishOption::PackageStore(path) => cache = Some(std::path::PathBuf::from(path)),
            PublishOption::RegistryDryRun => dry = true,
            PublishOption::Output(path) => output = Some(std::path::PathBuf::from(path)),
            PublishOption::SignerKey(k) => key = Some(k),
            PublishOption::SignerAgentKey(k) => agent = Some(k),
            PublishOption::Json => json = true,
            _ => {
                return Err(
                    "App publication uses the signed file and takes no library publication options"
                        .into(),
                );
            }
        }
    }
    let mut evaluator = Evaluator::new(
        compiler,
        &hirsel_config_schema::user_config::compiler_store()?,
    )?;
    let item = apps::resolve(
        &mut evaluator,
        req.positional.as_deref().ok_or("missing App archive")?,
        None,
        &Selection::default(),
        cache.as_deref(),
        false,
    )?;
    if key.is_some() && agent.is_some() {
        return Err("choose one of --key and --agent-key".into());
    }
    let store = PackageSources::with_transport(cache, Transport::online())?;
    let result = hirsel_cli_package::registry_publish::apps::publish(
        &store,
        &item,
        key,
        agent,
        output.as_deref(),
        dry,
    );
    Ok(hirsel_cli_package::registry_publish::contract::render(
        "publish",
        hirsel_cli_args::default_contract("publish"),
        dry,
        json,
        result,
    ))
}

pub(crate) fn run(compiler: CompilerIdentity, req: Request<Opt>) -> Result<i32, Error> {
    let input = req.positional.as_deref().ok_or("missing App input")?;
    let mut cache = None;
    let mut version = None;
    let mut name = None;
    let mut key = None;
    let mut agent = None;
    let mut output = None;
    let mut store = None;
    let mut offline = false;
    let mut member = None;
    let mut locked = false;
    let mut json = false;
    for option in req.options {
        match option {
            Opt::PackageStore(p) => cache = Some(std::path::PathBuf::from(p)),
            Opt::DevMember(key) if req.command.name == "inspect" => member = Some(key),
            Opt::Store(p) => store = Some(std::path::PathBuf::from(p)),
            Opt::Output(p) => output = Some(p),
            Opt::AppName(v) => name = Some(v),
            Opt::AppVersion(v) => version = Some(v),
            Opt::SignerKey(v) => key = Some(v),
            Opt::SignerAgentKey(v) => agent = Some(v),
            Opt::Frozen => {
                offline = true;
                locked = true;
            }
            Opt::Locked => locked = true,
            Opt::Offline => offline = true,
            Opt::Json => json = true,
            _ => return Err("unsupported App archive option".into()),
        }
    }
    let store = match store {
        Some(s) => s,
        None => hirsel_config_schema::user_config::compiler_store()?,
    };
    let mut e = Evaluator::new(compiler, &store)?;
    if req.command.name == "inspect" {
        if locked {
            return Err("archive inspection takes no workspace lock options".into());
        }
        let resolved = apps::resolve(
            &mut e,
            input,
            None,
            &Selection::default(),
            cache.as_deref(),
            true,
        )?;
        let mut report = resolved.report();
        if let Some(key) = member {
            let checked = &resolved.app;
            let mut rows = checked
                .content
                .publications()
                .iter()
                .filter(|row| row.member_key == key);
            let row = rows
                .next()
                .ok_or("no publication for the selected member")?;
            if rows.next().is_some() {
                return Err("ambiguous publication member".into());
            }
            let capture = e.revalidate(&checked.plan).map_err(|why| why.to_string())?;
            let input =
                checked
                    .content
                    .publication_input(&capture, &checked.plan, &row.hub, &row.param)?;
            use hirsel_core_ids::hex;
            let assets = input
                .assets
                .into_iter()
                .map(|(root, files)| {
                    let files = files
                        .into_iter()
                        .map(|(path, bytes)| (path, serde_json::Value::String(hex::encode(bytes))))
                        .collect();
                    (root, serde_json::Value::Object(files))
                })
                .collect::<serde_json::Map<_, _>>();
            report["publication_input"] = serde_json::json!({
                "hub":row.hub,"param":row.param,"member":key,
                "tree":hex::encode(&row.tree),"payload":hex::encode(&input.payload),
                "asset_generation":row.assets.as_ref().map(|g|hex::encode(g)),"assets":assets,
            });
        }
        return display(report, json, "inspect");
    }
    let output = output.ok_or("App pack requires -o FILE")?;
    let path = Path::new(input);
    if path.is_symlink() || !path.is_file() {
        return Err("expected regular app.hirsel".into());
    }
    let root = path.canonicalize()?;
    let dir = root.parent().ok_or("missing App directory")?;
    if locked && !dir.join("hirsel.lock").is_file() {
        return Err("missing frozen App lock".into());
    }
    let store = PackageSources::with_transport(
        cache,
        if offline {
            Transport::offline()
        } else {
            Transport::online()
        },
    )?;
    let content = apps::capture(&mut e, dir, store.clone())?;
    let bytes = if let Some(version) = version {
        let name = match name {
            Some(name) => name,
            None => {
                hirsel_pkg::package_workspace::Workspace::discover_for(dir, false)?
                    .and_then(|w| w.member)
                    .filter(|id| name::scoped(&id.name))
                    .ok_or("App signing requires a scoped --app-name")?
                    .name
            }
        };
        hirsel_cli_package::registry_publish::apps::sign(
            &store, &content, name, version, key, agent,
        )?
    } else {
        if name.is_some() || key.is_some() || agent.is_some() {
            return Err("App signing requires --version".into());
        }
        content.archive(None)?
    };
    let (checked, _) = apps::reopen_file(
        &mut e,
        &bytes,
        &Selection::default(),
        Some(content.root()),
        &store,
    )?;
    let report = serde_json::json!({"root":format!("sha256:{}",hirsel_core_ids::hex::encode(&checked.content.root().0)),"declarations":hirsel_core_ids::hex::encode(&checked.content.declarations().0),"files":checked.content.paths().collect::<Vec<_>>(),"output":output});
    let target = Path::new(&output);
    if target.exists() || target.is_symlink() {
        return Err("App archive output already exists".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(
        target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    std::io::Write::write_all(&mut temp, &bytes)?;
    temp.persist_noclobber(target)?;
    display(report, json, "pack")
}

pub(crate) fn update(
    req: Request<hirsel_cli_args::UpdateOption>,
) -> Result<Request<hirsel_cli_args::DeployOption>, Error> {
    use hirsel_cli_args::{DeployOption as D, UpdateOption as U};
    let translate = |opt| -> Result<D, Error> {
        Ok(match opt {
            U::Instance(s) => D::Instance(s),
            U::MemberRecipe(s) => D::MemberRecipe(s),
            U::CodeStore(s) => D::CodeStore(s),
            U::PlanOut(s) => D::PlanOut(s),
            U::AppRoot(s) => D::AppRoot(s),
            U::Context(s) => D::Context(s),
            U::RequestId(s) => D::RequestId(s),
            U::Setting(s) => D::Setting(s),
            U::PackagePlan => D::Plan,
            U::PackageStore(s) => D::PackageStore(s),
            U::Offline => D::Offline,
            U::Json => D::Json,
            _ => {
                return Err(
                    "installation update cannot be mixed with dependency or project options".into(),
                );
            }
        })
    };
    let options = req
        .options
        .into_iter()
        .map(translate)
        .collect::<Result<Vec<_>, _>>()?;
    let typed = req
        .typed
        .into_iter()
        .map(|(opt, words)| Ok((translate(opt)?, words)))
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(Request {
        command: req.command,
        options,
        positional: req.positional,
        arguments: req.arguments,
        typed,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_cli_args::{Action, Invocation};
    fn parse(argv: &[&str]) -> Invocation {
        let Action::Invoke(i) =
            hirsel_cli_args::parse(argv.iter().copied().map(String::from)).unwrap()
        else {
            panic!("expected request")
        };
        i
    }
    #[test]
    fn distribution_routes_are_disjoint() {
        let Invocation::Compiler(c) = parse(&[
            "pack",
            "app.hirsel",
            "--app-name",
            "acme.dev/notes",
            "--version",
            "1.2.3",
            "--agent-key",
            "x",
            "-o",
            "out.hpkg",
        ]) else {
            panic!()
        };
        assert!(applies(&c).unwrap());
        let Invocation::Compiler(c) = parse(&["pack", ".", "-o", "out.hpkg"]) else {
            panic!()
        };
        assert!(!applies(&c).unwrap());
        let Invocation::Update(u) = parse(&[
            "update",
            "--instance",
            "personal",
            "acme.dev/notes@2",
            "--recipe",
            "api=abc",
            "--code-store",
            "objects",
            "--plan",
            "--plan-out",
            "checked.json",
            "--json",
        ]) else {
            panic!()
        };
        let request = update(u).unwrap();
        assert_eq!(request.positional.as_deref(), Some("acme.dev/notes@2"));
        assert!(
            request
                .options
                .contains(&hirsel_cli_args::DeployOption::PlanOut(
                    "checked.json".into()
                ))
        );
        assert!(
            request
                .options
                .contains(&hirsel_cli_args::DeployOption::Instance("personal".into()))
        );
        let Invocation::Update(u) = parse(&[
            "update",
            "--instance",
            "personal",
            "x.hpkg",
            "--customize",
            "item",
        ]) else {
            panic!()
        };
        assert!(update(u).is_err());
        for flag in ["--approve", "--wait"] {
            let mut args = vec!["update", "--instance", "personal", "x.hpkg", flag];
            if flag == "--approve" {
                args.push("@plan.json");
            }
            assert!(hirsel_cli_args::parse(args.into_iter().map(String::from)).is_err());
        }
        let Invocation::Update(u) = parse(&["update"]) else {
            panic!()
        };
        assert!(u.options.is_empty());
    }
    #[test]
    fn offline_distribution_commands() {
        hirsel_core_eval::validate::install();
        let dir = tempfile::tempdir().unwrap();
        let write = |p: &str, text: &str| {
            let p = dir.path().join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write("hirsel.hcfg", r#"pkg_v1.Workspace(members: ["a", "b"])"#);
        for key in ["a", "b"] {
            write(
                &format!("{key}/hirsel.hcfg"),
                &format!(
                    r#"pkg_v1.Package(name: "local/{key}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([]))))"#
                ),
            );
            write(
                &format!("{key}/main.hirsel"),
                "pub fn main() -> Result[(), ()] { Ok(()) }",
            );
        }
        write(
            "app.hirsel",
            r#"pub fn compose() -> app.App {
    let a = app.place("a", "a")
    app.new("notes", [app.host(a), app.host(app.place("b", "b")), http.publish(http.site(app.origin("web"), a))])
}"#,
        );
        let source = dir.path().join("app.hirsel");
        let archive = dir.path().join("out.hpkg");
        let path = archive.to_str().unwrap();
        let compiler = hirsel_compiler_id::IDENTITY;
        let Invocation::Compiler(pack) =
            parse(&["pack", source.to_str().unwrap(), "--offline", "-o", path])
        else {
            panic!()
        };
        assert_eq!(run(compiler, pack).unwrap(), 0);
        std::fs::remove_file(source).unwrap();
        let Invocation::Compiler(inspect) = parse(&["inspect", path, "--json"]) else {
            panic!()
        };
        assert!(applies(&inspect).unwrap());
        assert_eq!(run(compiler, inspect).unwrap(), 0);
        let bytes = std::fs::read(path).unwrap();
        let pin = format!("sha256:{}", hirsel_core_ids::hex::encode(&bytes[10..42]));
        for alias in ["personal", "work"] {
            let Invocation::Deploy(req) = parse(&[
                "deploy",
                path,
                "--as",
                alias,
                "--root",
                &pin,
                "--plan",
                "--offline",
                "--set",
                "deploy.origin.web=one.example",
                "--json",
            ]) else {
                panic!()
            };
            assert_eq!(hirsel_cli_operator::operator_cli::deploy(compiler, req), 0);
        }
        let Invocation::Update(u) = parse(&[
            "update",
            "--instance",
            "personal",
            path,
            "--root",
            &pin,
            "--plan",
            "--offline",
        ]) else {
            panic!()
        };
        assert_ne!(
            hirsel_cli_operator::operator_cli::deploy(compiler, update(u).unwrap()),
            0
        );
    }
}
