//! `hirsel inspect --driver` (DRV-6): the driver a program
//! selects, read from the selection, the driver's content and what the check
//! resolved for it. A checked target reports every client reference as
//! checked. A refused target is partial: it lists what is declared, what is
//! unresolved and the refusal, never an empty inventory. Nothing here checks,
//! scans or runs anything beyond reading the check's own products.
use hirsel_core_driver::CheckProduct;
use hirsel_core_driver::checked::RejectedCheck;
use hirsel_core_driver::driver_inventory::{
    CheckedLaunch, FunctionHeader, FunctionIdentity, grant_binding_plan,
};
use hirsel_core_ids::{DefPath, PackageId};
use hirsel_core_resolve::{DriverProgram, DriverProgramEntry};
use hirsel_pkg::package_content::DriverContent;
use hirsel_pkg::package_manifest::DriverEntry;
use serde_json::{Value, json};
use std::io;
use std::ops::ControlFlow;

/// What the request selected, captured before the check consumes it.
pub(crate) struct Selection {
    /// The selecting program's package.
    pub(crate) target: PackageId,
    pub(crate) program: DriverProgram,
    pub(crate) content: DriverContent,
    /// The program's process entry: a Process driver's own entry.
    pub(crate) entry: Option<DefPath>,
}

/// Capture the driver an `inspect --driver` request selects before the check
/// consumes the request, or refuse a program that selects none.
pub(crate) fn select(
    inspection: &Option<super::Inspection>,
    request: &hirsel_core_driver::CheckRequest,
    content: &Option<DriverContent>,
    target: &Option<PackageId>,
) -> Result<(), String> {
    let Some(inspection) = inspection.as_ref().filter(|inspection| inspection.driver()) else {
        return Ok(());
    };
    let (Some(program), Some(content), Some(target)) = (request.driver(), content, target) else {
        let shown = target
            .as_ref()
            .map_or_else(|| "the package".to_owned(), package_text);
        return Err(format!(
            "inspect --driver: {shown} selects no driver (program.driver); inspect --interface lists its declarations"
        ));
    };
    inspection.selection.get_or_init(|| Selection {
        target: target.clone(),
        program: program.clone(),
        content: content.clone(),
        entry: request.entry.clone(),
    });
    Ok(())
}

fn package_text(package: &PackageId) -> String {
    format!("{}@{}", package.name, package.version)
}

/// The function at `path` as the check's index and sources show it: its
/// declared signature and its source site. A path the check never declared
/// has neither.
fn function(product: Option<&CheckProduct>, path: &DefPath) -> io::Result<Value> {
    let mut out = json!({ "definition": path.to_string() });
    let Some(product) = product else {
        return Ok(out);
    };
    let Some(definition) = declared(product, path) else {
        return Ok(out);
    };
    let definition = product.index.get(definition);
    let Some(source) = definition.site.source else {
        return Ok(out);
    };
    let file = match product.files.iter().find(|file| file.file == source) {
        Some(file) => std::sync::Arc::clone(file),
        None => match &product.image {
            Some(image) => image.declaration_file(source)?,
            None => return Ok(out),
        },
    };
    let item = definition.site.item as usize;
    if item < file.syntax.items.len() {
        let item = file.syntax.item(item);
        out["signature"] = hirsel_core_driver::diagnostics::interface::signature(
            item,
            definition.kind,
            definition.opaque,
        )
        .into();
    }
    out["site"] = serde_json::to_value(product.source_site(&definition.site)?)?;
    Ok(out)
}

fn declared(product: &CheckProduct, path: &DefPath) -> Option<hirsel_core_resolve::DefinitionId> {
    let module = product.index.module_at(&path.0.package, &path.0.modules)?;
    let name = product.index.symbols.find(&path.0.name)?;
    product.index.definition(module, name)
}

/// The state of one client function the driver names.
#[derive(Clone, Copy)]
enum Evidence {
    /// The accepted check resolved and checked it.
    Checked,
    /// It exists in a refused check; nothing about its fit was proven.
    Declared,
    /// No candidate exists in the checked program.
    Unresolved,
    /// The check produced no program to look in.
    Unavailable,
}

impl Evidence {
    fn text(self) -> &'static str {
        match self {
            Self::Checked => "checked",
            Self::Declared => "declared",
            Self::Unresolved => "unresolved",
            Self::Unavailable => "unavailable",
        }
    }
}

/// One client function the driver names by `selector`, resolved among
/// `candidates`: the check's own resolution when it has one, otherwise the
/// first candidate the refused check declares.
fn client_use(
    product: Option<&CheckProduct>,
    selector: String,
    candidates: &[DefPath],
    checked: Option<&DefPath>,
) -> io::Result<Value> {
    let (resolved, evidence) = match (checked, product) {
        (Some(path), _) => (Some(path), Evidence::Checked),
        (None, Some(product)) => {
            let found = candidates
                .iter()
                .find(|path| declared(product, path).is_some());
            let evidence = match found {
                Some(_) => Evidence::Declared,
                None => Evidence::Unresolved,
            };
            (found, evidence)
        }
        (None, None) => (None, Evidence::Unavailable),
    };
    Ok(json!({
        "selector": selector,
        "candidates": candidates.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "resolved": resolved.map(|path| function(product, path)).transpose()?,
        "evidence": evidence.text(),
    }))
}

fn selector(alias: &str, parts: &[String]) -> String {
    std::iter::once(alias)
        .chain(parts.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(".")
}

/// The launch slots and phase projections of a checked Hosted entry.
fn grants(program: &DriverProgram, key: &str, launch: &CheckedLaunch) -> Value {
    let header = |path: &DefPath| {
        launch.headers.get(path).map(|checked| FunctionHeader {
            function: FunctionIdentity {
                identity: path.to_string().into_bytes(),
                revision: [0; 32],
            },
            params: checked.params.clone(),
            ok: checked.ok.clone(),
            error: checked.error.clone(),
        })
    };
    let Some(primary) = program.host.get(key).and_then(header) else {
        return Value::Null;
    };
    let producer = launch.producer.as_ref().and_then(header);
    let phases: Vec<_> = (launch.phases.iter())
        .filter_map(|phase| Some((phase.as_str(), header(&program.host[phase])?)))
        .collect();
    let phase_refs: Vec<_> = phases.iter().map(|(key, h)| (*key, h)).collect();
    // The check already accepted this plan; it is recomputed only to show it.
    let Ok(plan) = grant_binding_plan(&primary, producer.as_ref(), &phase_refs) else {
        return Value::Null;
    };
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let slots: Vec<_> = (plan.slots.iter())
        .map(|slot| {
            json!({
                "function": text(&slot.function.identity),
                "ordinal": slot.ordinal,
                "parameter": slot.name,
                "type": text(&slot.ty.0),
                "execution_local": producer.is_some() && slot.function == primary.function
                    && hirsel_core_driver::driver_inventory::ExecutionInput::of(&slot.ty).is_some(),
            })
        })
        .collect();
    let projections: Vec<_> = (plan.projections.iter())
        .map(|projection| {
            let receives: Vec<_> = (projection.primary_ordinals.iter())
                .filter_map(|&ordinal| plan.slots.get(ordinal as usize))
                .map(|slot| slot.name.clone())
                .collect();
            json!({ "key": projection.key, "receives": receives })
        })
        .collect();
    json!({ "slots": slots, "projections": projections })
}

/// The inspection of `selection` over the check's `product`, if it has one.
/// `failure` is the refusal of a check that produced no accepted program.
pub(crate) fn view(
    selection: &Selection,
    product: Option<&CheckProduct>,
    failure: Option<String>,
) -> io::Result<Value> {
    let Selection {
        target,
        program,
        content,
        entry,
    } = selection;
    let launch = product
        .filter(|product| product.accepted() && failure.is_none())
        .and_then(|product| product.driver_launch.as_ref());
    let alias = &content.open_alias;
    let driver_package = (entry.iter())
        .filter(|_| program.runs_process())
        .chain(program.host.values())
        .chain(program.public.values())
        .map(|path| package_text(&path.0.package))
        .next();
    let (entry_view, primary) = match &program.entry {
        DriverProgramEntry::Process => (
            json!({
                "kind": "process",
                "function": entry.as_ref().map(|path| function(product, path)).transpose()?,
            }),
            None,
        ),
        DriverProgramEntry::Hosted { key, .. } => (
            json!({
                "kind": "hosted",
                "key": key,
                "function": program.host.get(key).map(|path| function(product, path)).transpose()?,
            }),
            Some(key.as_str()),
        ),
        DriverProgramEntry::ExportsOnly => (json!({ "kind": "exports_only" }), None),
    };
    let mut exports = Vec::new();
    for (key, callable) in &content.callables {
        let host = program.host.contains_key(key);
        let phase = match (host, launch) {
            (false, _) => None,
            _ if primary == Some(key.as_str()) => Some("primary"),
            (true, Some(launch)) if launch.phases.contains(key) => Some("launch"),
            (true, Some(_)) => Some("offline"),
            (true, None) => None,
        };
        exports.push(json!({
            "key": key,
            "call": if host { "host" } else { "public" },
            "phase": phase,
            "function": function(product, &callable.path)?,
        }));
    }
    let producer = match (&program.entry, &content.entry) {
        (
            DriverProgramEntry::Hosted {
                produce: Some(candidates),
                ..
            },
            DriverEntry::Hosted {
                produce: Some(parts),
                ..
            },
        ) => Some(client_use(
            product,
            selector(alias, parts),
            candidates,
            launch.and_then(|launch| launch.producer.as_ref()),
        )?),
        _ => None,
    };
    let mut uses = Vec::new();
    let selectors = content.protocol.iter().flat_map(|p| &p.references);
    for (key, parts) in selectors {
        let candidates = program.references.get(key).map_or(&[][..], Vec::as_slice);
        let checked = launch.and_then(|launch| launch.references.get(key));
        let mut row = client_use(product, selector(alias, parts), candidates, checked)?;
        row["key"] = key.clone().into();
        uses.push(row);
    }
    let grants = match (primary, launch) {
        (Some(key), Some(launch)) => grants(program, key, launch),
        _ => Value::Null,
    };
    let protocol = content.protocol.as_ref().map(|protocol| {
        json!({
            "provider": protocol.provider,
            "version": protocol.version,
            // Registration a host performs at run time is known only after
            // its bounded Describe; the check never infers it.
            "registration": "awaiting_host_describe",
        })
    });
    Ok(json!({
        "version": 1,
        "status": if launch.is_some() { "checked" } else { "partial" },
        "target": package_text(target),
        "driver": {
            "package": driver_package,
            "manifest": program.label,
            "client_alias": alias,
        },
        "entry": entry_view,
        "exports": exports,
        "producer": producer,
        "uses": uses,
        "protocol": protocol,
        "grants": grants,
        "failure": failure,
    }))
}

fn site_text(function: &Value) -> String {
    let site = &function["site"];
    match (site["module"].as_str(), site["line"].as_u64()) {
        (Some(module), Some(line)) => {
            format!("{module}:{line}:{}", site["column"].as_u64().unwrap_or(1))
        }
        (Some(module), None) => module.to_owned(),
        _ => String::new(),
    }
}

fn function_text(function: &Value) -> String {
    let mut parts = vec![function["definition"].as_str().unwrap_or("").to_owned()];
    parts.extend(function["signature"].as_str().map(str::to_owned));
    let site = site_text(function);
    if !site.is_empty() {
        parts.push(site);
    }
    parts.join("  ")
}

fn row(label: &str, first: &mut bool, text: String) {
    println!("{:<13}{text}", if *first { label } else { "" });
    *first = false;
}

/// Print the view for a terminal.
pub(crate) fn print(view: Option<&Value>) {
    let Some(view) = view else {
        return;
    };
    let text = |value: &Value| value.as_str().unwrap_or("").to_owned();
    println!("{:<13}{}", "Target", text(&view["target"]));
    let driver = &view["driver"];
    println!(
        "{:<13}{} ({})",
        "Driver",
        text(&driver["package"]),
        text(&driver["manifest"])
    );
    println!(
        "{:<13}{} → {}",
        "Input",
        text(&driver["client_alias"]),
        text(&view["target"])
    );
    println!("{:<13}{}", "Status", text(&view["status"]));
    let entry = &view["entry"];
    let mut line = text(&entry["kind"]);
    if let Some(key) = entry["key"].as_str() {
        line = format!("{line} {key}");
    }
    if !entry["function"].is_null() {
        line = format!("{line}  {}", function_text(&entry["function"]));
    }
    println!("{:<13}{line}", "Entry");
    let mut first = true;
    for export in view["exports"].as_array().into_iter().flatten() {
        let phase = export["phase"].as_str().unwrap_or("-");
        row(
            "Exports",
            &mut first,
            format!(
                "{} {} {phase}  {}",
                text(&export["call"]),
                text(&export["key"]),
                function_text(&export["function"])
            ),
        );
    }
    let client_use = |label: &str, value: &Value, first: &mut bool| {
        let resolved = match &value["resolved"] {
            Value::Null => "-".to_owned(),
            function => function_text(function),
        };
        let key = value["key"]
            .as_str()
            .map_or(String::new(), |k| format!("{k} "));
        row(
            label,
            first,
            format!(
                "{key}{} → {resolved}  {}",
                text(&value["selector"]),
                text(&value["evidence"])
            ),
        );
    };
    if !view["producer"].is_null() {
        client_use("Produce", &view["producer"], &mut true);
    }
    let mut first = true;
    for value in view["uses"].as_array().into_iter().flatten() {
        client_use("Uses", value, &mut first);
    }
    if let Some(protocol) = view["protocol"].as_object() {
        println!(
            "{:<13}{} v{}; registration awaits the host's Describe",
            "Provider",
            protocol["provider"].as_str().unwrap_or(""),
            protocol["version"]
        );
    }
    let mut first = true;
    let grants = &view["grants"];
    for slot in grants["slots"].as_array().into_iter().flatten() {
        row(
            "Grants",
            &mut first,
            format!(
                "{} {}: {} (slot {}){}",
                text(&slot["function"]),
                text(&slot["parameter"]),
                text(&slot["type"]),
                slot["ordinal"],
                if slot["execution_local"] == true {
                    " [execution-local]"
                } else {
                    ""
                }
            ),
        );
    }
    for projection in grants["projections"].as_array().into_iter().flatten() {
        let receives: Vec<_> = (projection["receives"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .collect();
        row(
            "Grants",
            &mut first,
            format!(
                "{} receives {}",
                text(&projection["key"]),
                receives.join(", ")
            ),
        );
    }
    if first {
        let none = if view["status"] == "checked" && view["entry"]["kind"] != "process" {
            "none"
        } else if view["entry"]["kind"] == "process" {
            "the entry's own parameters (CAP-4)"
        } else {
            "unknown until the check accepts the target"
        };
        println!("{:<13}{none}", "Grants");
    }
}

/// A refused check of a `--driver` inspection: a partial inventory beside
/// the refusal and its diagnostics, never a successful empty one. JSON
/// answers here with the refusal's envelope; the terminal prints the view and
/// leaves the refusal to the ordinary error path.
pub(crate) fn refused<T>(
    inspection: Option<&super::Inspection>,
    checked: io::Result<T>,
    json: bool,
) -> io::Result<ControlFlow<i32, io::Result<T>>> {
    let selection = inspection.and_then(|inspection| inspection.selection.get());
    let (Some(selection), Err(error)) = (selection, &checked) else {
        return Ok(ControlFlow::Continue(checked));
    };
    let rejected = (error.get_ref()).and_then(|cause| cause.downcast_ref::<RejectedCheck>());
    let view = view(
        selection,
        rejected.map(|rejected| &*rejected.product),
        Some(error.to_string()),
    )?;
    if !json {
        print(Some(&view));
        return Ok(ControlFlow::Continue(checked));
    }
    let error = Box::new(checked.err().expect("a refused check"));
    let mut env =
        crate::request::dispatch::envelope::error_to_envelope("inspect".into(), &[], error);
    env.set_result(view);
    Ok(ControlFlow::Break(env.render(true)))
}

/// The view a refused product's diagnostics are answered beside.
pub(crate) fn partial(
    inspection: Option<&super::Inspection>,
    product: &CheckProduct,
) -> io::Result<Option<Value>> {
    let selection = inspection.and_then(|inspection| inspection.selection.get());
    selection
        .map(|selection| view(selection, Some(product), None))
        .transpose()
}

/// Answer an accepted target's inspection.
pub(crate) fn answer(selection: &Selection, product: &CheckProduct, json: bool) -> io::Result<()> {
    let view = view(selection, Some(product), None)?;
    if json {
        let mut env = hirsel_cli_output::Envelope::read("inspect");
        env.set_result(view);
        env.render(true);
    } else {
        print(Some(&view));
    }
    Ok(())
}
