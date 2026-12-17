//! Concurrent replay clients share the expensive check on the one dev compiler.
//! Each request still resolves its own record, leases its own image and checks
//! source, lease and activation again before reporting a result.
use super::CallRecord;
use crate::eval::EvalWireReply;
use crate::request::launch::dev::history::CallLease;
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// Per control session. At most MAX_CONCURRENT_REPLAY readers own work.
/// The index keeps neither completed evaluations nor reader leases alive.
#[derive(Default)]
pub(in super::super) struct Replays(Mutex<Vec<Weak<Pending>>>);

pub(super) struct Pending {
    lease: Arc<CallLease>,
    record: CallRecord,
    project: String,
    edit: String,
    event_meta: Option<String>,
    result: OnceLock<Arc<EvalWireReply>>,
}

impl Replays {
    pub(super) fn join(
        &self,
        lease: &Arc<CallLease>,
        record: &CallRecord,
        project: &str,
        edit: &str,
        event_meta: Option<&str>,
    ) -> Arc<Pending> {
        let mut active = self.0.lock().unwrap();
        active.retain(|entry| entry.strong_count() != 0);
        for work in active.iter().filter_map(Weak::upgrade) {
            if work.project == project
                && work.edit == edit
                && work.lease.same_read(lease)
                && work.record == *record
                && work.event_meta.as_deref() == event_meta
                && work.result.get().is_none()
            {
                return work;
            }
        }
        let work = Arc::new(Pending {
            lease: Arc::clone(lease),
            record: record.clone(),
            project: project.to_owned(),
            edit: edit.to_owned(),
            event_meta: event_meta.map(str::to_owned),
            result: OnceLock::new(),
        });
        active.push(Arc::downgrade(&work));
        work
    }
}

impl Pending {
    pub(super) fn evaluate(self: Arc<Self>, run: impl FnOnce() -> EvalWireReply) -> EvalWireReply {
        let result = Arc::clone(self.result.get_or_init(|| Arc::new(run())));
        drop(self);
        Arc::unwrap_or_clone(result)
    }
}

#[cfg(test)]
#[path = "dev_replay_pending_tests.rs"]
mod tests;
