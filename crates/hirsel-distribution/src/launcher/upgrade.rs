use super::{Authority, activate, catalog, default_release, generations, output, ownership, state};
use crate::{
    Channel, Code, Failure, Result, Status,
    selection::{Invocation, Request, Source, Winner},
};
use hirsel_host_tools::envelope::{ContractMode, Effect, Outcome};
use serde_json::json;
use std::{ffi::OsString, path::Path};

pub(super) fn contract(args: &[OsString]) -> ContractMode {
    if args.iter().any(|w| w == "--check") {
        ContractMode::Read
    } else if args.iter().any(|w| w == "--dry-run") {
        ContractMode::Plan
    } else {
        ContractMode::Submit
    }
}

pub(super) fn run(
    home: &Path,
    executable: &Path,
    invocation: &Invocation,
    authority: &Authority<'_>,
    contract: ContractMode,
) -> Result<i32> {
    let Some(request) = crate::arguments::parse(&invocation.arguments)? else {
        return Ok(0);
    };
    let flags = &request.options;
    let check = flags.contains_key("--check");
    let dry = flags.contains_key("--dry-run");
    let channel = Channel::for_upgrade(flags)?;
    let launcher = ownership::check_owner(home, executable)?;
    let state = state(home)?;
    let default = default_release(state.as_ref())?
        .ok_or_else(|| Failure::new(Code::StaleInstall, "no default toolchain"))?
        .record;
    let winner = Winner {
        source: Source::Default,
        request: Request::Record(default),
    };
    let resolve = |selection, offline| {
        catalog::resolve(home, selection, authority, offline, state.as_ref(), &[])
    };
    let active = resolve(catalog::Selection::Project(&winner), true)?;
    let _active_lease = generations::lease(home, state.as_ref(), &active)?
        .ok_or_else(|| Failure::new(Code::StaleInstall, "default generation is missing"))?;
    let selected = resolve(
        if check || dry {
            catalog::Selection::Inspect(&channel)
        } else {
            catalog::Selection::Bootstrap(&channel)
        },
        invocation.offline,
    )?;
    let asset = selected.asset();
    let retained = generations::lease(home, state.as_ref(), &selected)?;
    let status = selected.status(&channel, &active.tag, active.archive, dry)?;
    let version = selected.tag.version();
    let mut result = json!({
        "status": status,
        "current": active.tag.version(),
        "selected": version,
        "channel": channel.name(),
        "prefix": home.to_str(),
        "asset": asset,
        "sha256": selected.archive,
    });
    let (exit, outcome, effect, message) = match status {
        Status::Available if !check => {
            let change = if selected.tag.cmp_precedence(&active.tag)?.is_lt() {
                "downgraded"
            } else {
                "upgraded"
            };
            let _lease = if let Some(lease) = retained {
                lease
            } else {
                if !invocation.offline && ownership::asset(&selected)?.1 != launcher {
                    ownership::image(authority, &selected, false)?;
                }
                generations::ensure(home, &selected, invocation.offline, authority)?
            };
            activate(home, &selected, Some(default), authority)?;
            result["status"] = change.into();
            result["notes"] = json!([]);
            (
                0,
                "Installed",
                Effect::Committed,
                format!("Hirsel {change} to {version}."),
            )
        }
        Status::Available => (
            1,
            "Observed",
            Effect::None,
            format!(
                "Hirsel {} → {} is available.",
                active.tag.version(),
                version
            ),
        ),
        Status::Planned => (
            0,
            "Planned",
            Effect::None,
            format!(
                "Would install Hirsel {} (was {}).\nasset {}\nsha256 {}\nprefix {}",
                version,
                active.tag.version(),
                asset,
                selected.archive,
                home.display()
            ),
        ),
        Status::Current => (
            0,
            "Observed",
            Effect::None,
            format!("Hirsel {version} is up to date."),
        ),
        Status::Ahead => (
            0,
            "Observed",
            Effect::None,
            format!(
                "Keeping Hirsel {} (selected {}).",
                active.tag.version(),
                version
            ),
        ),
    };
    if flags.contains_key("--json") {
        if exit == 0 {
            output::emit_ok("upgrade", contract, Outcome::new(outcome, effect), result);
        } else {
            output::emit_upgrade_available(contract, result, message);
        }
    } else {
        println!("{message}");
    }
    Ok(exit)
}
