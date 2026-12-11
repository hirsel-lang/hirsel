use hirsel_resolver::{Failure, LawLookup};
use hirsel_test_platform::{fault, resolver::ResolverLaw};
use std::io;
use std::sync::{Arc, OnceLock};

static LOOKUP: OnceLock<Arc<ResolverLaw>> = OnceLock::new();
const FLAG: &str = "--hirsel-fault-resolver";

pub fn arm(args: &mut Vec<String>) -> io::Result<()> {
    if args.first().is_none_or(|flag| flag != FLAG) {
        return Ok(());
    }
    let fd = match args.as_slice() {
        [_, fd, run, ..] if run == "run" => fd.parse().ok(),
        [_, fd, tape, replay, ..] if tape == "tape" && replay == "replay" => fd.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| {
        io::Error::other("expected an inherited resolver-law socket and run or tape replay")
    })?;
    // SAFETY: the controller designates and transfers its inherited descriptor
    // before this CLI starts a broker or launches a child.
    let socket = unsafe { fault::inherit(fd) }?;
    LOOKUP
        .set(Arc::new(ResolverLaw::receive(socket)?))
        .map_err(|_| io::Error::other("resolver law already armed"))?;
    args.drain(..2);
    Ok(())
}

pub(super) fn provider() -> Option<LawLookup> {
    let law = Arc::clone(LOOKUP.get()?);
    Some(Arc::new(move |name, capacity| {
        let ordered = law.lookup(name).map_err(Failure::Resolver)?;
        hirsel_resolver::fixture_answer(ordered, capacity)
    }))
}
