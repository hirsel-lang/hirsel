use super::*;

pub(crate) struct EntryIdentity {
    bytes: Vec<u8>,
    _charge: Charge,
}

pub(crate) struct CallJoin {
    pub(crate) session: u64,
    pub(crate) open: u64,
    pub(crate) connection: u64,
    pub(crate) ordinal: u64,
    pub(crate) kind: Option<u8>,
    pub(crate) position: Option<u64>,
    pub(crate) entry: Arc<EntryIdentity>,
}

impl DevHistory {
    pub(crate) fn identity(&self, bytes: Vec<u8>) -> Option<Arc<EntryIdentity>> {
        let size = ARC_HEADER + size_of::<EntryIdentity>() + bytes.capacity();
        let charge = self.lock().budget.as_ref()?.reserve(size as u64)?;
        Some(Arc::new(EntryIdentity {
            bytes,
            _charge: charge,
        }))
    }

    pub(crate) fn correlate(&self, seq: u64, join: CallJoin) {
        let mut state = self.lock();
        let Some(budget) = state.budget.clone() else {
            return;
        };
        state
            .joins
            .items
            .retain(|(n, _)| *n != seq && n.saturating_add(MAX_ENTRIES as u64) > seq);
        if seq != u64::MAX && state.joins.room(&budget, 1) {
            state.joins.items.push_back((seq, join));
        }
    }
}

impl State {
    pub(super) fn join(&self, seq: u64, session: u64) -> Option<&CallJoin> {
        self.joins
            .items
            .iter()
            .find(|(n, join)| *n == seq && join.session == session)
            .map(|(_, join)| join)
    }
}

pub(super) fn verify(
    receipt: &Receipt<'_>,
    join: &CallJoin,
    record: &CallRecord,
) -> Result<(), Refused> {
    let mismatch = |what: &str| {
        Err(Refused::new(format!(
            "the captured receipt does not match call #{} ({what})",
            record.seq
        )))
    };
    if receipt.connection != join.connection || receipt.ordinal != join.ordinal {
        return mismatch("connection");
    }
    if join.kind.is_some_and(|k| k != receipt.kind)
        || join.position.is_some_and(|p| p != receipt.position)
    {
        return mismatch("position");
    }
    if join.entry.bytes != receipt.entry {
        return mismatch("entry");
    }
    if hex::decode(&record.args_hex).as_deref() != Some(receipt.args) {
        return mismatch("arguments");
    }
    if receipt.issuer != record.caller_issuer
        || hex::decode(&record.caller_subject_hex).as_deref() != Some(receipt.subject)
    {
        return mismatch("caller");
    }
    if record.outcome_tag != "Returned" {
        return Err(Refused::new(format!(
            "call #{} did not return a value, and only returned calls are captured",
            record.seq
        )));
    }
    let returned = record.outcome_hex.as_deref().and_then(hex::decode);
    if returned.as_deref() != Some(receipt.outcome) {
        return mismatch("outcome");
    }
    Ok(())
}
