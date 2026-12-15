//! A synthetic `app.hirsel` workspace for operator laws: one member package per Place.
use std::{fs, path::Path};

pub(super) fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// One member package: its Place key (also its directory and `local/` name), its Program
/// grants and its `main` signature's parameters.
pub(super) struct Member<'a> {
    pub key: &'a str,
    pub grants: &'a str,
    pub params: &'a str,
}

impl<'a> Member<'a> {
    pub fn plain(key: &'a str) -> Self {
        Self {
            key,
            grants: "Clock",
            params: "",
        }
    }
}

/// Write the members and an `app.hirsel` whose release `release` holds `decls`. Each member's
/// key is in scope in `decls` as its `PlaceRef`.
pub(super) fn workspace(root: &Path, members: &[Member<'_>], decls: &[String]) {
    let names = members
        .iter()
        .map(|m| format!("{:?}", m.key))
        .collect::<Vec<_>>()
        .join(", ");
    write(
        root,
        "hirsel.hcfg",
        &format!("pkg_v1.Workspace(members: [{names}])"),
    );
    let mut places = String::new();
    for m in members {
        write(
            root,
            &format!("{}/hirsel.hcfg", m.key),
            &format!(
                r#"pkg_v1.Package(name: "local/{}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([{}]))))"#,
                m.key, m.grants
            ),
        );
        write(
            root,
            &format!("{}/main.hirsel", m.key),
            &format!("pub fn main({}) -> Result[(), ()] {{ Ok(()) }}", m.params),
        );
        places.push_str(&format!(
            "    let {0} = app.place(\"{0}\", \"{0}\")\n",
            m.key
        ));
    }
    write(
        root,
        "app.hirsel",
        &format!(
            "pub fn compose() -> app.App {{\n{places}    app.new(\"release\", [{}])\n}}\n",
            decls.join(", ")
        ),
    );
}

/// Parse a `deploy` command line that binds each `(key, hash)` slot with a repeated
/// `--recipe KEY=HASH`.
pub(super) fn deploy(
    args: &[&str],
    bound: &[(String, String)],
) -> hirsel_cli_args::Request<hirsel_cli_args::DeployOption> {
    use hirsel_cli_args::{Action, Invocation, parse};
    let args = std::iter::once("deploy".to_owned())
        .chain(args.iter().map(|arg| (*arg).to_owned()))
        .chain(
            bound
                .iter()
                .flat_map(|(key, hash)| ["--recipe".to_owned(), format!("{key}={hash}")]),
        );
    let Action::Invoke(Invocation::Deploy(req)) = parse(args).unwrap() else {
        panic!("expected deploy");
    };
    req
}
