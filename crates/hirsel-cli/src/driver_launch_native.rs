// DRV-3 and DRV-4 at the command line: a client that selects a driver has no
// `main` of its own. A Process driver runs its own entry against the client
// it is bound to; a Hosted driver's module is linked for its host and never
// run directly, and its check refuses a launch shape DRV-4 rejects.

/// A workspace of a shared config library `shape`, which also provides the
/// drivers' protocol, the driver `driver` and the clients `alpha` and `beta`,
/// whose `code()` answers 11 and 22.
fn driver_workspace(
    law: &PackageLaw,
    (grants, authority): (&str, &str),
    driver_hcfg: &str,
    driver_source: &str,
    client: &str,
) {
    law.write(
        "hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["shape", "driver", "alpha", "beta"])"#,
    );
    law.library(
        "shape",
        "local/shape",
        "1.0.0",
        "pub type Config { tag: u8 }

pub fn make(tag: u8) -> Config { Config(tag: tag) }

pub type Stamped { clock: Clock, bump: own fn(u8) -> u8 }

pub fn stamp(clock: Clock, by: u8) -> Stamped { Stamped(clock: clock, bump: fn(x: u8) -> u8 { x + by }) }
",
        r#"dependencies: [],
        provider: Some(Provider(version: 1, phases: ["describe", "prepare", "serve"], resources: [])),"#,
    );
    let shape =
        r#"("shape", Path(package: "local/shape", major: 1, path: "../shape", authority: []))"#;
    law.manifest(
        "driver",
        "local/driver",
        "1.0.0",
        &format!(
            r#"sources: [("main.hirsel", "main")], dependencies: [{shape}, ("client", Open)], {driver_hcfg}"#
        ),
    );
    law.write("driver/main.hirsel", driver_source);
    for (name, code) in [("alpha", 11), ("beta", 22)] {
        law.manifest(
            name,
            &format!("local/{name}"),
            "1.0.0",
            &format!(
                r#"sources: [("main.hirsel", "main")], dependencies: [{shape}],
                program: Some(Program(grants: Some([{grants}]), driver: Some(Path(
                    package: "local/driver", major: 1, path: "../driver", authority: [{authority}])))),"#
            ),
        );
        law.write(
            &format!("{name}/main.hirsel"),
            format!("pub fn code() -> u8 {{ {code}u8 }}\n\n{client}"),
        );
    }
}

/// A Hosted driver whose primary `serve` takes a Clock and the produced
/// config, with the Host export `prepare` given as `prepare`.
fn hosted_workspace(law: &PackageLaw, prepare: &str, producer_inputs: &str) {
    driver_workspace(
        law,
        ("Clock, Random", "Clock, Random"),
        r#"program: Some(Program(
            entry: Some(Hosted(key: "serve", produce: Some("client.main.configure"))),
            protocol: Some(Protocol(provider: "shape", version: 1,
                references: [("code", "client.main.code")])),
            exports: Some([
                ("serve", Export(role: Host, function: "serve")),
                ("prepare", Export(role: Host, function: "prepare")),
                ("describe", Export(role: Host, function: "describe")),
            ]),
        )),"#,
        &format!(
            "pub fn serve(clock: Clock, take config: shape.Config) -> Result[(), Exit] {{
    let _ = host.wall_ms(clock)
    if config.tag == client.main.code() {{ Ok(()) }} else {{ Error(Exit(status: 1u8)) }}
}}

pub fn describe() -> u8 {{ client.main.code() }}

{prepare}"
        ),
        &format!(
            "pub fn configure({producer_inputs}) -> Result[shape.Config, Exit] {{
    Ok(shape.make(code()))
}}
"
        ),
    );
}

const PREPARE_CLEAN: &str = "pub fn prepare(clock: Clock) -> Result[(), Exit] {
    let _ = host.wall_ms(clock)
    let _ = client.main.code()
    Ok(())
}
";

fn refused_with(reply: (Option<i32>, String, String), parts: &[&str]) {
    let (status, stdout, stderr) = reply;
    let output = format!("{stdout}\n{stderr}");
    assert_ne!(status, Some(0), "{output}");
    for part in parts {
        assert!(output.contains(part), "missing {part:?}: {output}");
    }
}

#[test]
fn process_driver_clients_run_the_driver_entry_into_separate_images() {
    let law = PackageLaw::new();
    driver_workspace(
        &law,
        ("", ""),
        "program: Some(Program(entry: Some(Process))),",
        "pub fn main() -> Result[(), Exit] { Error(Exit(status: client.main.code())) }\n",
        "",
    );
    // The driver's entry runs bound to each client; neither client has a main.
    for (name, code) in [("alpha", 11), ("beta", 22)] {
        let (status, stdout, stderr) = law.run(&["run", name]);
        assert_eq!(status, Some(code), "{stdout}\n{stderr}");
    }
    let images: Vec<_> = ["alpha", "beta"]
        .into_iter()
        .map(|name| {
            let image = law.path(&format!("{name}.image"));
            PackageLaw::pass(law.run(&["build", name, "--output", image.to_str().unwrap()]));
            image
        })
        .collect();
    let codes: Vec<_> = (images.iter())
        .map(|image| Command::new(image).status().unwrap().code())
        .collect();
    assert_eq!(codes, [Some(11), Some(22)]);
}

#[test]
fn hosted_driver_builds_its_module_and_refuses_a_direct_run() {
    let law = PackageLaw::new();
    hosted_workspace(&law, PREPARE_CLEAN, "random: Random");
    PackageLaw::pass(law.run(&["check", "alpha"]));
    // Each client's module links the driver bound to that client's code.
    let modules: Vec<_> = ["alpha", "beta"]
        .into_iter()
        .map(|name| {
            let module = law.path(&format!("{name}.module"));
            PackageLaw::pass(law.run(&["build", name, "--output", module.to_str().unwrap()]));
            std::fs::read(module).unwrap()
        })
        .collect();
    assert_ne!(modules[0], modules[1]);
    use hirsel_code_admission::code_store::{CodeStore, ObjectKind};
    use hirsel_core_driver::driver_inventory::{
        DriverReleaseRecipe, ResultLayout, RootAbi, SlotAbi,
    };
    let store = CodeStore::new(law.path("code-store"));
    let mut revisions = Vec::new();
    for module in &modules {
        let root = hirsel_mod::Module::parse(module).unwrap().header.coreir;
        let mut recipe = Vec::new();
        std::io::Read::read_to_end(
            &mut store.open(ObjectKind::Recipe, root).unwrap(),
            &mut recipe,
        )
        .unwrap();
        assert_eq!(ObjectKind::Recipe.hash(&recipe), root);
        let inventory = DriverReleaseRecipe::decode(&recipe).unwrap().inventory;
        let launch = inventory.launch.unwrap();
        let result = ResultLayout {
            size: 2,
            align: 1,
            charge: 16,
            tag: 0,
        };
        let root = |key: &str| launch.roots.iter().find(|root| root.key == key).cloned();
        assert_eq!(
            root("serve"),
            Some(RootAbi {
                key: "serve".into(),
                result,
                slots: vec![
                    SlotAbi::Grant { kind: 2, index: 0 },
                    SlotAbi::Grant { kind: 3, index: 0 },
                ],
            })
        );
        assert_eq!(
            root("prepare"),
            Some(RootAbi {
                key: "prepare".into(),
                result,
                slots: vec![SlotAbi::Grant { kind: 2, index: 0 }],
            })
        );
        let pair = launch.pair.unwrap();
        revisions.push(pair.launch.revision);
        let launch = String::from_utf8(pair.launch.identity).unwrap();
        assert!(launch.contains("/main/serve%24launch("), "{launch}");
    }
    assert_ne!(revisions[0], revisions[1]);
    let (status, stdout, stderr) = law.run(&["run", "alpha"]);
    let output = format!("{stdout}\n{stderr}");
    assert_ne!(status, Some(0), "{output}");
    assert!(output.contains("no process entry"), "{output}");
    assert!(!output.contains("`main`"), "{output}");
}

#[test]
fn hosted_driver_refuses_a_phase_taking_a_producer_only_grant() {
    let law = PackageLaw::new();
    hosted_workspace(
        &law,
        "pub fn prepare(clock: Clock, random: Random) -> Result[(), Exit] {
    let _ = host.wall_ms(clock)
    Ok(())
}
",
        "random: Random",
    );
    for command in ["check", "build"] {
        refused_with(
            law.run(&[command, "alpha"]),
            &["program.exports", "prepare", "`random`"],
        );
    }
}

#[test]
fn hosted_driver_refuses_an_offline_root_reaching_a_zero_argument_producer() {
    let law = PackageLaw::new();
    hosted_workspace(
        &law,
        "fn offline_tag() -> u8 {
    match client.main.configure() {
        Ok(config) => config.tag,
        Error(_) => 0u8,
    }
}

pub fn prepare(clock: Clock) -> Result[(), Exit] {
    let _ = host.wall_ms(clock)
    let _ = offline_tag()
    Ok(())
}
",
        "",
    );
    for command in ["check", "build"] {
        refused_with(
            law.run(&[command, "alpha"]),
            &["prepare", "offline_tag", "configure"],
        );
    }
    // The same zero-argument producer reached only from the primary checks.
    let law = PackageLaw::new();
    hosted_workspace(&law, PREPARE_CLEAN, "");
    PackageLaw::pass(law.run(&["check", "alpha"]));
}

#[test]
fn hosted_driver_links_a_producer_taking_every_core_grant_kind() {
    // Each CAP-4 core grant is one word at the hosted root, including the
    // block-valued `Secret` and `Cores`, whatever its lowered parameter is.
    let inputs = [
        ("dir", "Dir", r#"Dir(".")"#),
        ("random", "Random", "Random"),
        ("tasks", "Tasks", "Tasks"),
        ("stdin", "Stdin", "Stdin"),
        ("stdout", "Stdout", "Stdout"),
        ("stderr", "Stderr", "Stderr"),
        ("env", "Env", r#"Env(["HOME"])"#),
        ("process", "Process", "Process"),
        (
            "net",
            "Net",
            r#"Net(Listen(cidr: "127.0.0.1/32", first_port: 0, last_port: 65535))"#,
        ),
        (
            "api_secret",
            "Secret",
            r#"Secret(parameter: "api_secret", source: Environment("HOSTED_SECRET"), policy: "mac")"#,
        ),
        ("cores", "Cores", "Cores(2)"),
        ("compiler", "Compiler", "Compiler"),
        ("telemetry", "Telemetry", "Telemetry"),
        ("handover", "Handover", "Handover"),
    ];
    let names =
        |f: fn(&(&str, &str, &str)) -> String| inputs.iter().map(f).collect::<Vec<_>>().join(", ");
    let grants = format!("Clock, {}", names(|i| i.2.to_owned()));
    let authority = format!("Clock, {}", names(|i| i.1.to_owned()));
    let law = PackageLaw::new();
    driver_workspace(
        &law,
        (&grants, &authority),
        r#"program: Some(Program(
            entry: Some(Hosted(key: "serve", produce: Some("client.main.configure"))),
            protocol: Some(Protocol(provider: "shape", version: 1,
                references: [("code", "client.main.code")])),
            exports: Some([("serve", Export(role: Host, function: "serve"))]),
        )),"#,
        "pub fn serve(clock: Clock, take config: shape.Config) -> Result[(), Exit] {
    let _ = host.wall_ms(clock)
    if config.tag == client.main.code() { Ok(()) } else { Error(Exit(status: 1u8)) }
}
",
        &format!(
            "pub fn configure({}) -> Result[shape.Config, Exit] {{
    Ok(shape.make(code()))
}}
",
            names(|i| format!(
                "{}: {}",
                i.0,
                if i.1 == "Secret" {
                    "Secret[Bytes]"
                } else {
                    i.1
                }
            ))
        ),
    );
    let module = law.path("alpha.module");
    PackageLaw::pass(law.run(&["build", "alpha", "--output", module.to_str().unwrap()]));
    use hirsel_code_admission::code_store::{CodeStore, ObjectKind};
    use hirsel_core_driver::driver_inventory::{DriverReleaseRecipe, SlotAbi};
    let root = hirsel_mod::Module::parse(&std::fs::read(module).unwrap())
        .unwrap()
        .header
        .coreir;
    let mut recipe = Vec::new();
    std::io::Read::read_to_end(
        &mut CodeStore::new(law.path("code-store"))
            .open(ObjectKind::Recipe, root)
            .unwrap(),
        &mut recipe,
    )
    .unwrap();
    let launch = DriverReleaseRecipe::decode(&recipe)
        .unwrap()
        .inventory
        .launch
        .unwrap();
    let serve = launch
        .roots
        .iter()
        .find(|root| root.key == "serve")
        .unwrap();
    let kind = |name: &str| {
        let kind = hirsel_core_ids::launch::GRANT_NAMES
            .iter()
            .position(|n| *n == name);
        SlotAbi::Grant {
            kind: kind.unwrap() as u8,
            index: 0,
        }
    };
    let expected: Vec<_> = std::iter::once("Clock")
        .chain(inputs.iter().map(|i| i.1))
        .map(kind)
        .collect();
    assert_eq!(serve.slots, expected);
}

/// A Hosted driver whose primary takes a produced value carrying a grant and
/// a callable and hands it, `mut`, to the client's protocol reference
/// `restamp`. `public` is the source of a Public export `inspect`, if any.
fn stamped_workspace(law: &PackageLaw, public: Option<&str>) {
    let export = match public {
        Some(_) => r#"("inspect", Export(role: Public, function: "inspect")),"#,
        None => "",
    };
    driver_workspace(
        law,
        ("Clock", "Clock, Random"),
        &format!(
            r#"program: Some(Program(
            entry: Some(Hosted(key: "serve", produce: Some("client.main.configure"))),
            protocol: Some(Protocol(provider: "shape", version: 1,
                references: [("code", "client.main.code"), ("restamp", "client.main.restamp")])),
            exports: Some([("serve", Export(role: Host, function: "serve")), {export}]),
        )),"#
        ),
        &format!(
            "pub fn serve(take stamped: shape.Stamped) -> Result[(), Exit] {{
    let _ = host.wall_ms(stamped.clock)
    if client.main.restamp(mut stamped) == client.main.code() {{ Ok(()) }} else {{ Error(Exit(status: 1u8)) }}
}}

{}",
            public.unwrap_or("")
        ),
        "pub fn configure(clock: Clock) -> Result[shape.Stamped, Exit] {
    Ok(shape.stamp(clock, code()))
}

pub fn restamp(mut stamped: shape.Stamped) -> u8 {
    stamped.bump = fn(x: u8) -> u8 { x }
    (stamped.bump)(code())
}
",
    );
}

#[test]
fn hosted_driver_links_its_in_process_client_roots_and_keeps_public_exports_closed() {
    // The producer's result moves into the primary, and the primary lends the
    // grant- and callable-bearing value `mut` to the protocol reference, all
    // inside the host process: both are module roots, never host outputs.
    let law = PackageLaw::new();
    stamped_workspace(&law, None);
    let module = law.path("alpha.module");
    let output = module.to_str().unwrap();
    PackageLaw::pass(law.run(&["build", "alpha", "--output", output]));
    PackageLaw::pass(law.run(&["build", "alpha", "--emit", "module", "--output", output]));
    // A Public export of either shape is a host output and stays refused.
    for public in [
        "pub fn inspect(clock: Clock) -> shape.Stamped { shape.stamp(clock, 1u8) }\n",
        "pub fn inspect(mut stamped: shape.Stamped) -> u8 { client.main.restamp(mut stamped) }\n",
    ] {
        let law = PackageLaw::new();
        stamped_workspace(&law, Some(public));
        let module = law.path("alpha.module");
        refused_with(
            law.run(&["build", "alpha", "--output", module.to_str().unwrap()]),
            &["no closed PACK-14 export", "inspect"],
        );
    }
}

// `inspect --driver` (DRV-6): the selected driver's entry, exports and
// resolved client references, read from the check of the selecting client.

fn inspect_driver(law: &PackageLaw, client: &str) -> (Option<i32>, serde_json::Value, String) {
    let (status, stdout, stderr) = law.run(&["inspect", client, "--driver", "--json"]);
    let envelope = serde_json::from_str(&stdout).unwrap_or_else(|_| panic!("{stdout}\n{stderr}"));
    (status, envelope, stderr)
}

#[test]
fn inspect_driver_shows_each_clients_own_checked_references_phases_and_grants() {
    let law = PackageLaw::new();
    hosted_workspace(&law, PREPARE_CLEAN, "random: Random");
    for client in ["alpha", "beta"] {
        let (status, envelope, stderr) = inspect_driver(&law, client);
        assert_eq!(status, Some(0), "{envelope}\n{stderr}");
        let view = &envelope["result"];
        assert_eq!(view["status"], "checked", "{view}");
        assert_eq!(view["target"], format!("local/{client}@1"));
        assert_eq!(view["driver"]["package"], "local/driver@1");
        assert_eq!(view["driver"]["client_alias"], "client");
        assert_eq!(view["entry"]["kind"], "hosted");
        assert_eq!(view["entry"]["key"], "serve");
        assert_eq!(
            view["entry"]["function"]["definition"],
            "local/driver@1/main/serve"
        );
        // Each client's own `code`, at its declaration on line 1.
        let uses = view["uses"].as_array().unwrap();
        assert_eq!(uses.len(), 1, "{view}");
        let code_use = &uses[0];
        assert_eq!(code_use["key"], "code");
        assert_eq!(code_use["selector"], "client.main.code");
        assert_eq!(code_use["evidence"], "checked");
        let resolved = &code_use["resolved"];
        assert_eq!(
            resolved["definition"],
            format!("local/{client}@1/main/code")
        );
        assert_eq!(resolved["signature"], "pub fn code() -> u8");
        assert_eq!(resolved["site"]["line"], 1, "{resolved}");
        let producer = &view["producer"];
        assert_eq!(producer["selector"], "client.main.configure");
        assert_eq!(producer["evidence"], "checked");
        assert_eq!(
            producer["resolved"]["signature"],
            "pub fn configure(random: Random) -> Result[shape.Config, Exit]"
        );
        assert_eq!(producer["resolved"]["site"]["line"], 3);
        // `prepare` takes the primary's Clock; `describe` takes no grant.
        let phases: Vec<_> = (view["exports"].as_array().unwrap().iter())
            .map(|export| {
                (
                    export["key"].as_str().unwrap(),
                    export["call"].as_str().unwrap(),
                    export["phase"].as_str(),
                )
            })
            .collect();
        assert_eq!(
            phases,
            [
                ("describe", "host", Some("offline")),
                ("prepare", "host", Some("launch")),
                ("serve", "host", Some("primary")),
            ]
        );
        let slots: Vec<_> = (view["grants"]["slots"].as_array().unwrap().iter())
            .map(|slot| {
                (
                    slot["function"].as_str().unwrap(),
                    slot["parameter"].as_str().unwrap(),
                    slot["ordinal"].as_u64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            slots,
            [
                ("local/driver@1/main/serve", "clock", 0),
                (&*format!("local/{client}@1/main/configure"), "random", 0),
            ]
        );
        assert_eq!(
            view["grants"]["projections"],
            serde_json::json!([{ "key": "prepare", "receives": ["clock"] }])
        );
        assert_eq!(view["protocol"]["provider"], "shape");
        assert_eq!(view["protocol"]["registration"], "awaiting_host_describe");
    }
    let text = PackageLaw::pass(law.run(&["inspect", "alpha", "--driver"]));
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for fact in [
        "checked",
        "local/alpha@1/main/code",
        "pub fn code() -> u8",
        "receives clock",
    ] {
        assert!(words.contains(fact), "missing {fact:?}:\n{text}");
    }
}

#[test]
fn inspect_driver_on_a_refused_client_is_partial_beside_its_diagnostic() {
    let law = PackageLaw::new();
    hosted_workspace(&law, PREPARE_CLEAN, "random: Random");
    let source = std::fs::read_to_string(law.path("alpha/main.hirsel")).unwrap();
    law.write(
        "alpha/main.hirsel",
        source.replace("pub fn code()", "pub fn cdoe()"),
    );
    let (status, envelope, stderr) = inspect_driver(&law, "alpha");
    assert_eq!(status, Some(1), "{envelope}\n{stderr}");
    let view = &envelope["result"];
    assert_eq!(view["status"], "partial", "{view}");
    assert_eq!(view["uses"][0]["evidence"], "unresolved");
    assert!(view["uses"][0]["resolved"].is_null(), "{view}");
    // The producer still exists; nothing about its fit was proven.
    assert_eq!(view["producer"]["evidence"], "declared");
    assert_eq!(
        view["producer"]["resolved"]["definition"],
        "local/alpha@1/main/configure"
    );
    let diagnostics = envelope["diagnostics"].as_array().unwrap();
    assert!(
        diagnostics.iter().any(|d| d["rule"] == "LANG-7"),
        "{envelope}"
    );
    let (status, stdout, stderr) = law.run(&["inspect", "alpha", "--driver"]);
    assert_eq!(status, Some(1), "{stdout}\n{stderr}");
    for fact in ["partial", "unresolved"] {
        assert!(stdout.contains(fact), "missing {fact:?}:\n{stdout}");
    }
    assert!(
        format!("{stdout}{stderr}").contains("LANG-7"),
        "{stdout}\n{stderr}"
    );
    // A launch shape DRV-4 refuses leaves no checked product: the inventory
    // is what the selection declares, with nothing resolved.
    let law = PackageLaw::new();
    hosted_workspace(
        &law,
        "pub fn prepare(clock: Clock, random: Random) -> Result[(), Exit] {
    let _ = host.wall_ms(clock)
    Ok(())
}
",
        "random: Random",
    );
    let (status, envelope, stderr) = inspect_driver(&law, "alpha");
    assert_eq!(status, Some(2), "{envelope}\n{stderr}");
    let view = &envelope["result"];
    assert_eq!(view["status"], "partial", "{view}");
    assert_eq!(
        view["entry"]["function"]["definition"],
        "local/driver@1/main/serve"
    );
    assert_eq!(view["uses"][0]["evidence"], "unavailable");
    assert!(view["grants"].is_null(), "{view}");
    let failure = view["failure"].as_str().unwrap();
    assert!(
        failure.contains("program.exports") && failure.contains("`random`"),
        "{failure}"
    );
}

#[test]
fn inspect_driver_reports_a_process_driver_entry_and_refuses_a_package_without_one() {
    let law = PackageLaw::new();
    driver_workspace(
        &law,
        ("", ""),
        "program: Some(Program(entry: Some(Process))),",
        "pub fn main() -> Result[(), Exit] { Error(Exit(status: client.main.code())) }\n",
        "",
    );
    let (status, envelope, stderr) = inspect_driver(&law, "alpha");
    assert_eq!(status, Some(0), "{envelope}\n{stderr}");
    let view = &envelope["result"];
    assert_eq!(view["status"], "checked", "{view}");
    assert_eq!(view["entry"]["kind"], "process");
    assert_eq!(
        view["entry"]["function"]["definition"],
        "local/driver@1/main/main"
    );
    assert_eq!(
        view["entry"]["function"]["signature"],
        "pub fn main() -> Result[(), Exit]"
    );
    assert_eq!(view["uses"], serde_json::json!([]));
    assert!(view["protocol"].is_null(), "{view}");
    let (status, stdout, stderr) = law.run(&["inspect", "shape", "--driver"]);
    assert_eq!(status, Some(2), "{stdout}\n{stderr}");
    assert!(
        stderr.contains("inspect --driver: local/shape@1 selects no driver"),
        "{stderr}"
    );
}

#[test]
fn hosted_primary_keeps_execution_resources_out_of_caller_grants() {
    let run = |grants: &str, authority: &str, inputs: &str, startup: &str| {
        let law = PackageLaw::new();
        driver_workspace(
            &law, (grants, authority),
            r#"program: Some(Program(
                entry: Some(Hosted(key: "serve", produce: Some("client.main.configure"))),
                protocol: Some(Protocol(provider: "shape", version: 1, references: [])),
                exports: Some([("serve", Export(role: Host, function: "serve"))]),
            )),"#,
            "pub fn serve(store: Dir, ticks: Clock, rng: Random, workers: Tasks, stop: Process, log: Stderr, take config: shape.Config) -> Result[(), Exit] waits {
    let _ = stderr.write(log, \"ready\")
    host.stopped(stop)
    Ok(())
}
",
            &format!("pub fn configure({inputs}) -> Result[shape.Config, Exit] waits {{
    {startup}
    Ok(shape.make(code()))
}}
"),
        );
        let output = law.path("start.module");
        let reply = law.run(&["build", "alpha", "--output", output.to_str().unwrap()]);
        assert_eq!(output.exists(), reply.0 == Some(0), "{reply:?}");
        reply
    };
    let minimal = r#"Dir("."), Clock, Random, Tasks"#;
    let edge = "Process, Stderr";
    PackageLaw::pass(run(minimal, edge, "", ""));
    PackageLaw::pass(run(
        &format!(r#"{minimal}, Env(["MODE"]), Stdout"#),
        edge,
        "settings: Env, out: Stdout",
        "let _ = env.len(settings)\n    let _ = stdout.write(out, \"start\")",
    ));
    refused_with(
        run(minimal, "Process", "", ""),
        &["program.driver", "Stderr"],
    );
    refused_with(
        run(minimal, edge, "more: Dir", ""),
        &["not granted: `more`"],
    );
    refused_with(
        run(minimal, edge, "out: Stdout", ""),
        &["not granted: `out`"],
    );
    refused_with(
        run(&format!("{minimal}, Telemetry"), edge, "", ""),
        &["--grant Telemetry has no matching parameter"],
    );
}

#[test]
fn runner_driver_http_binds_diagnostics_only_in_the_primary() {
    let law = PackageLaw::new();
    let example = law
        .libraries
        .join("programs/runner_driver/fixtures/example_client");
    let source = std::fs::read_to_string(example.join("main.hirsel")).unwrap();
    law.write("site/main.hirsel", &source);
    law.write(
        "site/hirsel.hcfg",
        std::fs::read(example.join("hirsel.hcfg")).unwrap(),
    );
    let store = law.libraries.join("vendor");
    let check = || law.with_store(&["check", "site", "--offline"], store.to_str().unwrap());
    PackageLaw::pass(check());
    for (kind, private) in [("Stderr", "host_errors"), ("Process", "host_stop")] {
        law.write(
            "site/main.hirsel",
            source.replace("web: Dir", &format!("web: Dir, extra: {kind}")),
        );
        refused_with(
            check(),
            &[&format!(
                "execution input `{private}` must be plain and exclusive to the primary"
            )],
        );
    }
}
