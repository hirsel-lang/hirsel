use hirsel_cli_package::apps;
use hirsel_compiler::{
    Limit, Refusal,
    grant::{
        Reply,
        app::{SOURCES, Sources},
    },
};
use hirsel_compiler_worker::workspace::{Bounds, serve_bounded};
use hirsel_core_driver::app::{Evaluator, Selection};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_pkg::{
    package_content::{ARCHIVE_LIMIT, Root},
    package_store::Transport,
};
use hirsel_pkg_registry::package_sources::PackageSources;

pub(super) fn serve(compiler: CompilerIdentity) -> i32 {
    serve_bounded(
        |caps| caps.total.min(ARCHIVE_LIMIT as u64),
        |store, caps, input| {
            let mut evaluator = Evaluator::new(compiler, store)
                .map_err(|error| Refusal::Internal(error.to_string()))?;
            match input.strip_prefix(SOURCES) {
                Some(frame) => prepare(&mut evaluator, caps, frame),
                None => check(&mut evaluator, caps, input),
            }
        },
    )
}

fn prepare(evaluator: &mut Evaluator, caps: &Bounds, frame: &[u8]) -> Result<Vec<u8>, Refusal> {
    let sources = Sources::parse(frame, caps.raw, caps.packages)?;
    let internal = |error: std::io::Error| Refusal::Internal(error.to_string());
    let scratch = tempfile::tempdir().map_err(internal)?;
    let directory = scratch.path().join("app");
    for (path, bytes) in sources.files {
        apps::stage(&directory, path, bytes).map_err(Refusal::Rejected)?;
    }
    let store =
        PackageSources::with_transport(Some(scratch.path().join("packages")), Transport::offline())
            .map_err(|error| Refusal::Internal(error.into()))?;
    for (root, bytes) in sources.libraries {
        if Root::of(bytes).0 != root.0 {
            return Err(Refusal::Rejected(format!(
                "library content does not match {root}"
            )));
        }
        store
            .cache
            .install_entry(Root(root.0), bytes)
            .map_err(internal)?;
    }
    let content = apps::capture(evaluator, &directory, store)
        .map_err(|error| Refusal::Rejected(error.to_string()))?;
    if sources
        .review
        .is_some_and(|root| root.0 != content.root().0)
    {
        return Err(Refusal::Rejected("App differs from its review".into()));
    }
    let archive = content.archive(None).map_err(Refusal::Rejected)?;
    drop(scratch);
    let mut reply = Reply {
        bytes: check(evaluator, caps, &archive)?,
        limit: caps.output,
    };
    reply.count(archive.len())?;
    reply.write(&archive)?;
    Ok(reply.bytes)
}

fn check(evaluator: &mut Evaluator, caps: &Bounds, archive: &[u8]) -> Result<Vec<u8>, Refusal> {
    let reopened = evaluator
        .reopen(archive, None, &Selection::default(), |_, _, _| {
            Err("embedded App signatures require wire proof verification".into())
        })
        .map_err(Refusal::Rejected)?;
    let content = &reopened.content;
    let mut remaining = caps.total;
    let mut libraries = Vec::new();
    for (root, bytes) in content.libraries() {
        let n = bytes.len() as u64;
        if libraries.len() as u64 >= caps.packages || n > caps.raw {
            return Err(Refusal::Limit(Limit::Input));
        }
        remaining = remaining
            .checked_sub(n)
            .ok_or(Refusal::Limit(Limit::Input))?;
        libraries.push(ContentHash(root.0).to_string());
    }
    let mut reply = Reply {
        bytes: Vec::new(),
        limit: caps.output,
    };
    reply.text(&ContentHash(content.root().0).to_string())?;
    reply.text(&ContentHash(content.declarations().0).to_string())?;
    let requirements = content.requirements().encode();
    reply.count(requirements.len())?;
    reply.write(&requirements)?;
    reply.strings(libraries.into_iter())?;
    Ok(reply.bytes)
}

#[cfg(test)]
mod tests;
