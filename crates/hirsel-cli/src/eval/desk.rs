use hirsel_core_ids::encoding;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub(crate) fn run(input: Vec<u8>) -> Result<Vec<u8>, String> {
    type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
    static PROGRAM: LazyLock<Result<Box<Program>, String>> = LazyLock::new(|| {
        hirsel_core_eval::validate::prepare_program(
            "hirsel.dev-history-desk.v1",
            include_bytes!(concat!("../../dev-history-desk.", "ir")),
            include_bytes!(concat!("../../dev-history-desk.", "digest")),
        )
        .map(|program| Box::new(program) as Box<Program>)
    });
    let program = PROGRAM.as_ref().map_err(Clone::clone)?;
    program(input)
}

pub(crate) trait Frame: Serialize + serde::de::DeserializeOwned {
    const KIND: u8;
}

impl Frame for DeskRequest {
    const KIND: u8 = 0;
}
impl Frame for DeskReply {
    const KIND: u8 = 1;
}
impl Frame for DeskWriteOp {
    const KIND: u8 = 2;
}
impl Frame for Refusal {
    const KIND: u8 = 3;
}

fn convert(input: Vec<u8>) -> Result<Vec<u8>, String> {
    let reply = run(input)?;
    match reply.first() {
        Some(0) => Ok(reply),
        Some(1) => Err(String::from_utf8_lossy(&reply[1..]).into_owned()),
        _ => Err("malformed desk codec reply".into()),
    }
}

pub(crate) fn encode<T: Frame>(value: &T) -> Result<Vec<u8>, String> {
    let mut input = vec![2, T::KIND];
    encoding::write_fixed_vec(&mut input, value).map_err(|e| e.to_string())?;
    Ok(convert(input)?.split_off(1))
}

pub(crate) fn decode<T: Frame>(bytes: &[u8]) -> Result<T, String> {
    let mut input = vec![3, T::KIND];
    input.extend_from_slice(bytes);
    encoding::read_fixed(&convert(input)?[1..]).map_err(|e| e.to_string())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum KeyBound {
    Unbounded,
    Included(Vec<u8>),
    Excluded(Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PageLimits {
    pub(crate) rows: u64,
    pub(crate) byte_limit: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DeskRequest {
    Catalog,
    Get {
        source: String,
        keys: Vec<Vec<u8>>,
    },
    Page {
        source: String,
        lo: KeyBound,
        hi: KeyBound,
        limits: PageLimits,
        resume: Option<Vec<u8>>,
    },
    Count {
        source: String,
        lo: KeyBound,
        hi: KeyBound,
    },
    ChangesPage {
        source: String,
        lo: KeyBound,
        hi: KeyBound,
        limits: PageLimits,
    },
    Stats,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Form {
    Table,
    SeqTable,
    ManyIndex,
    UniqueIndex,
    Aggregate,
    Cell,
    Log,
    Blobs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum State {
    Public,
    Backfilling,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ValueSchema {
    pub(crate) number: u16,
    pub(crate) fingerprint: u64,
    pub(crate) schema: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Collection {
    pub(crate) name: String,
    pub(crate) table: String,
    pub(crate) form: Form,
    pub(crate) state: State,
    pub(crate) revision: Vec<u8>,
    pub(crate) key: Vec<u8>,
    pub(crate) values: Vec<ValueSchema>,
    pub(crate) rows: u64,
    pub(crate) charge: u64,
    pub(crate) tiered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Identity {
    pub(crate) store_hi: u64,
    pub(crate) store_lo: u64,
    pub(crate) head: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Row {
    pub(crate) key: Vec<u8>,
    pub(crate) value: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Change {
    Upserted(Vec<u8>, Vec<u8>),
    Deleted(Vec<u8>),
    Trimmed(Vec<u8>, Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CollectionStats {
    pub(crate) name: String,
    pub(crate) form: Form,
    pub(crate) state: State,
    pub(crate) revision: Vec<u8>,
    pub(crate) rows: u64,
    pub(crate) charge: u64,
    pub(crate) tiered: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Refusal {
    Unknown(String),
    Limits,
    Malformed,
    Store(String),
    Reserved(String),
    Denied,
    Busy,
    SnapshotExpired,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DeskReply {
    Cataloged(Identity, Vec<Collection>),
    Got(Vec<Option<Vec<u8>>>),
    Paged {
        rows: Vec<Row>,
        next: Option<Vec<u8>>,
    },
    Counted(u64),
    Changed {
        changes: Vec<Change>,
        next: Option<Vec<u8>>,
    },
    Sized(Identity, Vec<CollectionStats>, Vec<String>),
    Refused(Refusal),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DeskWriteOp {
    Put {
        source: String,
        key: Vec<u8>,
        value: Vec<u8>,
    },
    Delete {
        source: String,
        key: Vec<u8>,
    },
}
