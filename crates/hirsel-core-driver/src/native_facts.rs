//! Program-wide role facts are a pure derived product of identified inputs.
use crate::{Store, decode, native};
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::{
    Module,
    roles::{BodyFacts, FACTS_SCHEMA, Facts},
};
use std::io;

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct ProgramFacts {
    pub facts: Vec<Facts>,
    pub consumed: Vec<Vec<BodyFacts>>,
}

pub(crate) fn key(
    compiler: ContentHash,
    entry: &DefPath,
    modules: &[ContentHash],
    instances: &[hirsel_core_ir::Identity],
    recorded: &[ContentHash],
    closed_image: bool,
) -> io::Result<ContentHash> {
    hirsel_core_ids::encoding::key(
        "hirsel.native-program-facts.v2",
        &(
            FACTS_SCHEMA,
            compiler,
            entry,
            modules,
            instances,
            recorded,
            closed_image,
        ),
    )
}

pub(crate) fn get(
    store: &Store,
    key: ContentHash,
    modules: &[&Module],
    recorded: &[BodyFacts],
) -> io::Result<ProgramFacts> {
    let selection = format!("facts-{}", native::selection(key));
    if let Some(identity) = store.selection(&selection)?
        && let Some(bytes) = store.get(identity)?
        && let Some((stored_key, consumed)) = decode::<(ContentHash, Vec<Vec<BodyFacts>>)>(&bytes)
        && stored_key == key
        && consumed.len() == modules.len()
        && let Some(facts) = modules
            .iter()
            .zip(&consumed)
            .map(|(module, rows)| Facts::restore(module, rows))
            .collect::<Option<Vec<_>>>()
    {
        return Ok(ProgramFacts { facts, consumed });
    }
    let facts = Facts::program(modules, recorded);
    let consumed = modules
        .iter()
        .zip(&facts)
        .map(|(module, facts)| facts.consumed(module))
        .collect();
    let result = ProgramFacts { facts, consumed };
    let (identity, framed) = Store::frame_owned(crate::encode(&(key, &result.consumed))?);
    store.write_framed(identity, framed)?;
    store.select(&selection, identity)?;
    Ok(result)
}
