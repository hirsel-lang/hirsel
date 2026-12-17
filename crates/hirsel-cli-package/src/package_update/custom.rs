//! A release is a complete directory. Only the consumer controls the observer,
//! the acceptance digest and the destination. A draft can contribute source.
use super::{Failure, MANIFEST, Manifest, Request, UpdateOption, plan::digest};
use crate::package_add::edit;
use hirsel_cli_output::{ContractMode, Effect, Envelope};
use hirsel_core_ids::CompilerIdentity;
use hirsel_pkg::package_manifest::Package;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
mod git;
mod merge;
mod resolve;
mod runner;
mod search;
mod tree;
use tree::Tree;
type Result<T> = std::result::Result<T, Failure>;
const ORIGIN: &str = ".hirsel-origin.json";

pub(super) fn owner(cwd: &Path) -> Option<&Path> {
    cwd.ancestors().find(|p| p.join(ORIGIN).exists())
}

pub(super) fn requested(request: &Request<UpdateOption>) -> bool {
    use UpdateOption::*;
    request.options.iter().any(|o| {
        !matches!(
            o,
            Setting(_)
                | PackagePlan
                | Frozen
                | Json
                | Locked
                | Offline
                | PackageStore(_)
                | Libraries(_)
        )
    }) || (request.options.contains(&PackagePlan)
        && std::env::current_dir().is_ok_and(|p| owner(&p).is_some()))
}

#[derive(Default)]
struct Options {
    review: Option<PathBuf>,
    discard: Option<String>,
    customize: Option<PathBuf>,
    checks: Option<PathBuf>,
    incoming: Option<PathBuf>,
    output: Option<PathBuf>,
    draft: Option<PathBuf>,
    accept: Option<String>,
    git: Option<String>,
    retire: bool,
    repair: bool,
    plan: bool,
    trial: bool,
    budget: Option<String>,
}

impl Options {
    fn parse(req: Request<UpdateOption>) -> Result<Self> {
        use UpdateOption::*;
        let mut opts = Self::default();
        if req.positional.is_some() {
            return Err("Use a complete release directory with --incoming.".into());
        }
        for option in req.options {
            match option {
                ReviewSource(v) => opts.review = Some(v.into()),
                DiscardSource(v) => opts.discard = Some(v),
                Customize(v) => opts.customize = Some(v.into()),
                Checks(v) => opts.checks = Some(v.into()),
                Incoming(v) => opts.incoming = Some(v.into()),
                Output(v) => opts.output = Some(v.into()),
                Draft(v) => opts.draft = Some(v.into()),
                Accept(v) => opts.accept = Some(v),
                ProposalRef(v) => opts.git = Some(v),
                TrialBudget(v) => opts.budget = Some(v),
                Trial => opts.trial = true,
                PackagePlan => opts.plan = true,
                Retire => opts.retire = true,
                Repair => opts.repair = true,
                Json | Offline => (),
                _ => {
                    return Err("Source review requires local inputs with default settings.".into());
                }
            }
        }
        let actions = [
            opts.customize.is_some(),
            opts.plan,
            opts.trial,
            opts.accept.is_some(),
            opts.review.is_some(),
        ];
        if actions.iter().filter(|v| **v).count() != 1
            || opts.checks.is_some() != actions[0]
            || (opts.discard.is_some() && !actions[4])
            || (actions[4] && (opts.output.is_some() || opts.draft.is_some() || opts.git.is_some()))
            || ((actions[4] || actions[0]) && opts.incoming.is_some())
            || (opts.retire && !actions[3])
            || ((actions[0] || opts.plan)
                && (opts.draft.is_some() || opts.repair || opts.git.is_some()))
            || (opts.plan && opts.output.is_some())
            || (opts.repair && !opts.trial)
        {
            return Err(
                "Choose --customize DIR --checks DIR, --plan, --try or --accept DIGEST.".into(),
            );
        }
        Ok(opts)
    }
    fn output(&self) -> Result<&Path> {
        self.output
            .as_deref()
            .ok_or("Choose a new directory with --output DIR.".into())
    }
}

pub(super) fn run(compiler: CompilerIdentity, req: Request<UpdateOption>) -> i32 {
    let machine = req.options.contains(&UpdateOption::Json);
    let mut envelope = Envelope::read("update");
    let plan = req.options.contains(&UpdateOption::PackagePlan);
    let read = req
        .options
        .iter()
        .any(|o| matches!(o, UpdateOption::ReviewSource(_)))
        && !req
            .options
            .iter()
            .any(|o| matches!(o, UpdateOption::DiscardSource(_)));
    envelope.contract = if plan || read {
        ContractMode::Plan
    } else {
        ContractMode::Submit
    };
    match Options::parse(req).and_then(|opts| execute(compiler, &opts)) {
        Err(err) => envelope.fail(hirsel_cli_output::Failure::input("source review", err)),
        Ok(report) => {
            if !machine {
                preview(&report);
            }
            envelope.set_outcome(
                match report["state"].as_str() {
                    Some("accepted") => "Accepted",
                    Some("discarded") => "Discarded",
                    _ if plan => "Planned",
                    _ if read => "Reviewed",
                    _ => "Prepared",
                },
                if plan || read {
                    Effect::None
                } else {
                    Effect::Committed
                },
            );
            envelope.set_result(report);
        }
    }
    envelope.render(machine)
}

fn preview(report: &Value) {
    println!(
        "Source review   {}",
        report["state"].as_str().unwrap_or("unknown")
    );
    for key in ["supplier", "incoming", "consumer"] {
        let row = &report[key];
        if row.is_object() {
            println!("{key}   {} {}   {}", row["id"], row["version"], row["root"]);
        }
    }
    if let Some(trials) = report["trials"].as_array() {
        for trial in trials {
            let verdict = if trial["passed"] == true {
                "passed"
            } else {
                "failed or incomplete"
            };
            println!("{}   {verdict}   {}", trial["roles"], trial["source"]);
            if trial["passed"] == true {
                println!(
                    "Tests {}   Binding {}",
                    trial["tests"]["result"]["result"]["summary"], trial["graph"]["binding"]
                );
            } else {
                println!("{}", trial);
            }
        }
    }
    for row in report["changes"].as_array().into_iter().flatten() {
        println!(
            "{}   {}   coverage unproven",
            row["path"], row["disposition"]
        );
    }
    if !report["example"].is_null() {
        println!(
            "Compare {}. Only the displayed result was observed.",
            report["example"]
        );
        if report["example"]["policy"] == "choose" {
            println!(
                "Which answer should this version give? Accept the displayed draft or try another with --draft DIR."
            );
        } else {
            println!(
                "Some answers are unavailable. Inspect the failed observations before choosing."
            );
        }
        println!("To keep an answer, add this exact case to a consumer test and try again.");
    }
    if report["search_unfinished"] == true {
        println!("Search unfinished.");
    }
    for key in [
        "compiler",
        "workspace",
        "local",
        "policy",
        "checks_ran",
        "budget",
        "commands",
        "git",
        "revision_files",
        "observations",
        "trial",
        "local_changes",
        "supplier_changes",
        "proposed_diff",
        "unresolved",
        "removals",
        "graphs",
        "graph",
        "missing",
        "location",
        "candidate",
        "digest",
        "commit",
        "output",
        "next",
    ] {
        if !report[key].is_null() {
            println!("{key}   {}", report[key]);
        }
    }
}

fn package(tree: &Tree) -> Result<Package> {
    let manifest = Manifest::parse(tree.bytes(MANIFEST)?, Path::new(MANIFEST))?;
    if manifest.workspace.is_some() {
        return Err("Choose a complete single package.".into());
    }
    manifest.package.ok_or("Missing package.".into())
}

fn release(tree: &Tree, path: &Path) -> Result<Value> {
    let p = package(tree)?;
    let missing: Vec<_> = p
        .sources
        .keys()
        .chain(p.test_sources.keys())
        .chain(&p.assets)
        .filter(|k| !tree.0.contains_key(*k))
        .collect();
    Ok(
        json!({"path":path.canonicalize()?,"root":tree.root(),"id":p.id.to_string(),"version":p.version.to_string(),
        "manifest":std::str::from_utf8(tree.bytes(MANIFEST)?)?,"missing":missing,"supplier_tests":p.test_sources.keys().collect::<Vec<_>>()}),
    )
}

fn workspace(mut state: Tree, source: &Tree, consumer: &Tree) -> Result<Tree> {
    let p = package(source)?;
    let mut observer = consumer.clone();
    observer.put(
        MANIFEST,
        edit::binding(
            consumer.bytes(MANIFEST)?,
            edit::Table::Package,
            "subject",
            &p.id,
            &edit::Form::Member("../source"),
            Some(0),
            false,
        )?,
    );
    state.put(
        MANIFEST,
        "pkg_v1.Workspace(members: [\"consumer\", \"source\"])\n",
    );
    state.replace("source", source);
    state.replace("consumer", &observer);
    Ok(state)
}

fn generated(tree: &Tree) -> Value {
    let files: BTreeMap<_, _> = tree
        .0
        .iter()
        .filter(|(key, _)| {
            matches!(
                key.as_str(),
                MANIFEST | "hirsel.lock" | "hirsel.test.lock" | "stock.hpkg" | "packages"
            ) || key.starts_with("packages/")
        })
        .map(|(key, file)| (key, digest(&file.bytes)))
        .collect();
    json!(files)
}

fn record(output: &mut Tree, base: &Tree, mut origin: Value, graph: &Value) -> Result<()> {
    origin["generated"] = generated(output);
    origin["binding"] = graph["binding"].clone();
    output.replace("base", base);
    output.put(ORIGIN, serde_json::to_vec_pretty(&origin)?);
    Ok(())
}

fn execute(compiler: CompilerIdentity, opts: &Options) -> Result<Value> {
    let mut budget = runner::Budget::new(opts)?;
    let limit = budget.bytes;
    if let Some(dir) = &opts.review {
        return search::review(dir, opts, limit);
    }
    if let Some(path) = &opts.customize {
        let checks = opts.checks.as_deref().ok_or("Supply --checks DIR.")?;
        let source = Tree::read(path, limit)?;
        let consumer = Tree::read(checks, limit)?;
        let origin = release(&source, path)?;
        if package(&consumer)?.dependencies.get("subject").is_some_and(|dep| {
            !matches!(dep,hirsel_pkg::package_manifest::Dependency::Member(id,path,0) if id.to_string()==origin["id"] && path=="../source")
        }) {
            return Err("Reserve the alias subject for this supplier with empty authority.".into());
        }
        let state = workspace(Tree::default(), &source, &consumer)?;
        let scratch = tempfile::tempdir()?;
        let (mut state, graph) = resolve::prepare(&state, &source, false, scratch.path())?;
        record(&mut state, &source, origin.clone(), &graph)?;
        if Tree::read(path, limit)? != source || Tree::read(checks, limit)? != consumer {
            return Err("The release or consumer changed during capture.".into());
        }
        state.publish(opts.output()?, &[path, checks])?;
        return Ok(
            json!({"schema":"source-review-v1","graph":graph,"state":"editable","supplier":origin,"consumer":consumer.root(),"output":opts.output,"checks_ran":false}),
        );
    }
    let cwd = std::env::current_dir()?;
    let root=owner(&cwd).ok_or("Supplier comparison incomplete. No recorded supplier. Select the exact base with --customize DIR --checks DIR and copy your edits into source/.")?;
    let state = Tree::read(root, limit)?;
    let base = state.sub("base");
    let origin: Value = serde_json::from_slice(state.bytes(ORIGIN)?)?;
    if origin["root"] != base.root() && !git::matches_base(root, &origin, &base) {
        return Err("Supplier comparison incomplete. Restore the exact recorded base before retiring edits.".into());
    }
    if origin["generated"] != generated(&state) {
        return Err("Generated bindings, lock or package files changed. Restore the reviewed files before updating.".into());
    }
    let local = state.sub("source");
    let consumer = state.sub("consumer");
    use hirsel_pkg::package_manifest::{Dependency, SourceLocation};
    let owner_package = package(&consumer)?;
    let subject = package(&base)?.id;
    let bound = match owner_package.dependencies.get("subject") {
        Some(Dependency::Member(id, path, 0)) => {
            id == &subject && path == "../source" && origin["binding"]["kind"] == "member"
        }
        Some(Dependency::Published(id, pin, Some(SourceLocation::Archive(path)), 0)) => {
            id == &subject
                && path == "../stock.hpkg"
                && origin["binding"]["root"] == pin.to_string()
        }
        _ => false,
    };
    if !bound {
        return Err(
            "The consumer's subject binding changed. Review the supplier and authority separately."
                .into(),
        );
    }
    let git = git::expected(root, opts.git.as_deref())?;
    let mut cases: Vec<String> = consumer
        .0
        .get("cases.json")
        .map(|f| serde_json::from_slice(&f.bytes))
        .transpose()?
        .unwrap_or_default();
    cases.sort_by_key(|s| s.len());
    if cases
        .iter()
        .any(|s| s.starts_with('-') || s.ends_with(".hirsel") || s.trim().is_empty())
    {
        return Err("Use pure nonempty expressions in cases.json.".into());
    }
    let mut report = json!({"schema":"source-review-v1","cases":cases,"git":git,"policy":"preserve_local","budget":budget.limits,"state":"plan","checks_ran":false,"compiler":compiler.0.to_string(),
        "workspace":state.root(),"supplier":origin,"local":local.root(),"local_changes":base.diff(&local),
        "consumer":release(&consumer,&root.join("consumer"))?,"next":"Choose --incoming DIR --try --output DIR."});
    if opts.git.is_some() {
        report["revision_files"] = json!(state.0.keys().collect::<Vec<_>>());
    }
    if let Some(path) = &opts.incoming {
        let incoming = Tree::read(path, limit)?;
        report["incoming"] = release(&incoming, path)?;
        report["supplier_changes"] = json!(base.diff(&incoming));
        if package(&incoming)?.id != package(&base)?.id {
            return Err("The incoming identity or major changed. Select a new supplier explicitly with --customize.".into());
        }
        if opts.plan {
            for (name, tree, stock) in [
                (
                    "local",
                    &local,
                    state.0.contains_key("stock.hpkg") && local == base,
                ),
                ("incoming", &incoming, true),
            ] {
                let scratch = tempfile::tempdir()?;
                report["graphs"][name] = resolve::prepare(&state, tree, stock, scratch.path())?.1;
            }
        } else {
            let inputs = search::Inputs {
                owner: root,
                path,
                state: &state,
                base: &base,
                local: &local,
                incoming: &incoming,
                cases,
                git,
            };
            if opts.trial {
                return search::propose(&inputs, opts, report, &mut budget);
            }
            return search::accept(&inputs, opts, report, &mut budget);
        }
    } else {
        report["missing"] = json!(["complete incoming release"]);
    }
    if opts.plan {
        return Ok(report);
    }
    Err("Trials require a complete incoming release.".into())
}
