use super::{Opt, Request};
use hirsel_core_driver::{CheckProduct, native::NativeOptions, prelude::*};
use hirsel_core_ids::DefPath;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_core_ids::launch::{installed_dir_path, installed_dir_slot, read_only_dir_path};
use hirsel_test_runner::test_run::{DirRebindings, DirRequests};
use std::sync::LazyLock;

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
pub(super) type Read = (DirRequests, Vec<String>, Option<Vec<String>>);

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.rebind-plan.v1",
                include_bytes!(concat!("../../rebind-plan.", "ir")),
                include_bytes!(concat!("../../rebind-plan.", "digest")),
            )
            .expect("sealed rebind plan"),
        )
    });
    let bytes = encode_fixed(&input).expect("rebind input");
    read_fixed(&PROGRAM(bytes).expect("rebind worker")).expect("sealed rebind reply")
}

fn tags(options: &[Opt]) -> Vec<(&'static str, &str)> {
    options
        .iter()
        .filter_map(|o| {
            Some(match o {
                Opt::RebindDir(v) => ("rebind", v.as_str()),
                Opt::AppImageAsset(v) => ("asset", v.as_str()),
                Opt::AppImageCeiling(v) => ("ceiling", v.as_str()),
                Opt::TestExact(_) => ("exact", ""),
                Opt::TestBackend(v) => ("backend", v.as_str()),
                Opt::Workspace => ("workspace", ""),
                Opt::Remote(_) => ("remote", ""),
                Opt::Replay => ("replay", ""),
                Opt::LinkOnly => ("link-only", ""),
                Opt::Output(_) => ("output", ""),
                Opt::Inputs(_) => ("inputs", ""),
                Opt::ShowSettings => ("show-settings", ""),
                Opt::ListTests => ("list", ""),
                Opt::TestFailed => ("failed", ""),
                Opt::TestSince(_) => ("since", ""),
                Opt::PropertyCorpus(_) => ("property-corpus", ""),
                Opt::Emulator(_) => ("emulator", ""),
                _ => return None,
            })
        })
        .collect()
}

pub(super) fn requested(args: &[String]) -> bool {
    call((0u8, args))
}

pub(super) fn validate(request: &Request<Opt>) -> Result<(), String> {
    call((1u8, request.command.name, tags(&request.options)))
}

pub(super) fn read(options: &[Opt]) -> Result<Read, String> {
    let (rebinds, assets, ceiling): (Vec<String>, Vec<String>, Option<Vec<String>>) =
        call((2u8, tags(options)));
    let mut dirs = DirRequests::default();
    for value in rebinds {
        dirs.add(&value)?;
    }
    Ok((dirs, assets, ceiling))
}

pub(super) fn program_grants(
    command: &str,
    (enabled, ceiling): (bool, Option<&[String]>),
    app: &mut hirsel_pkg::package_dir::PackageDir,
    grants: &mut hirsel_pkg::package_dir::Grants,
) -> Result<Option<DefPath>, String> {
    call::<Result<(), String>>((3u8, command, enabled, app.program.is_some()))?;
    if let Some(ceiling) = ceiling {
        app.narrow_program_grants(|g| ceiling.contains(&hirsel_core_driver::app::grant_text(g)));
    }
    let own = app.program.is_some().then(|| app.entry.clone()).flatten();
    app.program_grants(command, grants)?;
    Ok(own)
}

pub(super) fn run(
    command: &str,
    (requests, assets): (&DirRequests, &[String]),
    product: &CheckProduct,
    (entry, manifest_entry): (Option<&DefPath>, Option<&DefPath>),
    mut options: Option<&mut Result<NativeOptions, Box<dyn std::error::Error>>>,
) -> Result<Option<DirRebindings>, Box<dyn std::error::Error>> {
    if let (Some(e), Some(own), Some(Ok(o))) = (entry, manifest_entry, options.as_deref_mut())
        && e != own
    {
        hirsel_core_driver::native::recipe_grants::keep_entry_grants(
            &product.entry_decl(e)?.parameters,
            o,
        );
    }
    if !assets.is_empty() && (entry.is_none() || matches!(options.as_deref(), Some(Ok(_)))) {
        let (params, dirs) = match (entry, options.as_deref()) {
            (Some(e), Some(Ok(o))) => (
                product
                    .entry_decl(e)?
                    .parameters
                    .iter()
                    .map(|p| (&p.name, &p.ty))
                    .collect(),
                o.directories
                    .iter()
                    .map(|d| (installed_dir_path(d), read_only_dir_path(d)))
                    .collect(),
            ),
            _ => (Vec::new(), Vec::new()),
        };
        let plan: Result<Option<Vec<(usize, String)>>, String> = call((
            4u8,
            crate::app_bundle::ASSETS,
            entry.map(ToString::to_string),
            assets,
            params,
            dirs,
        ));
        if let (Some(updates), Some(Ok(o))) = (plan?, options.as_deref_mut()) {
            for (i, path) in updates {
                o.directories[i] = installed_dir_slot(&path)?;
            }
            o.keep_image = false;
        }
    }
    if command != "run" || requests.is_empty() {
        return Ok(None);
    }
    let entry = entry.ok_or("--rebind-dir requires a checked entry")?;
    let Some(Ok(opts)) = options else {
        return Ok(None);
    };
    let resolved = requests.resolve(entry, product.entry_decl(entry)?, &mut opts.directories)?;
    opts.keep_image = false;
    Ok(Some(resolved))
}

#[cfg(test)]
#[path = "rebind_tests.rs"]
mod tests;
