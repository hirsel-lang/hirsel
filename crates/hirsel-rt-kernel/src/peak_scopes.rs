use super::{BTreeMap, Write, with_active};

#[derive(Default)]
pub(super) struct Scopes {
    active: BTreeMap<usize, usize>,
    rows: Vec<Scope>,
    lost: u64,
}

struct Scope {
    task: u64,
    parent: Option<usize>,
    limit: u64,
    peak: u64,
    outcome: &'static str,
}

impl Scopes {
    #[expect(clippy::unwrap_used, reason = "writing a String never fails")]
    pub(super) fn json(&self, out: &mut String) {
        write!(
            out,
            ",\"budget_scopes_lost\":{},\"budget_scopes\":[",
            self.lost
        )
        .unwrap();
        for (index, scope) in self.rows.iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            write!(
                out,
                "{{\"scope_id\":{},\"task_id\":{},\"parent_scope_id\":",
                index + 1,
                scope.task
            )
            .unwrap();
            match scope.parent {
                Some(parent) => write!(out, "{}", parent + 1).unwrap(),
                None => out.push_str("null"),
            }
            write!(
                out,
                ",\"limit_bytes\":{},\"peak_charged_bytes\":{},\"outcome\":\"{}\"}}",
                scope.limit, scope.peak, scope.outcome
            )
            .unwrap();
        }
        out.push(']');
    }

    fn sample(&mut self, slot: usize, available: u64) {
        if let Some(&index) = self.active.get(&slot) {
            let scope = &mut self.rows[index];
            scope.peak = scope.peak.max(scope.limit - available);
        }
    }
}

fn update(f: impl FnOnce(&mut Scopes)) {
    with_active(|stack| {
        if let Some(run) = stack.borrow_mut().last_mut() {
            f(&mut run.scopes);
        }
    });
}

pub(crate) fn enter(parent: usize, slot: Option<usize>, task: u64, limit: u64) {
    update(|scopes| {
        let index = scopes.rows.len();
        if index == hirsel_core_ids::prof_settings::MEM_ENTRIES.default as usize {
            scopes.lost += 1;
            return;
        }
        scopes.rows.push(Scope {
            task,
            parent: scopes.active.get(&parent).copied(),
            limit,
            peak: 0,
            outcome: if slot.is_some() { "open" } else { "refused" },
        });
        if let Some(slot) = slot {
            scopes.active.insert(slot, index);
        }
    });
}

// A generated debit may only be visible at the next credit or scope exit.
pub(crate) fn sample(slot: usize, available: u64) {
    update(|scopes| scopes.sample(slot, available));
}

pub(crate) fn forward(old: usize, new: usize) {
    update(|scopes| {
        if let Some(index) = scopes.active.remove(&old) {
            scopes.active.insert(new, index);
        }
    });
}

pub(crate) fn exit(slot: usize, available: u64, unwind: bool) {
    update(|scopes| {
        scopes.sample(slot, available);
        if let Some(index) = scopes.active.remove(&slot) {
            scopes.rows[index].outcome = if unwind { "unwound" } else { "closed" };
        }
    });
}
