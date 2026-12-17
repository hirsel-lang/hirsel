use hirsel_compiler::{Limit, Refusal, grant::Reply};
use hirsel_compiler_worker::workspace::{Bounds, serve_bounded};
use hirsel_core_driver::app::{Evaluator, Selection};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_pkg::package_content::ARCHIVE_LIMIT;

pub(super) fn serve(compiler: CompilerIdentity) -> i32 {
    serve_bounded(
        |caps| caps.total.min(ARCHIVE_LIMIT as u64),
        |store, caps, archive| {
            let mut evaluator = Evaluator::new(compiler, store)
                .map_err(|error| Refusal::Internal(error.to_string()))?;
            check(&mut evaluator, caps, archive)
        },
    )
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
