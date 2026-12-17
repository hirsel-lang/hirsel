use super::*;
use hirsel_core_ir::decode::DecodeLimits;

/// Replay a successful check's cumulative charges and scratch high-water
/// mark. If the current envelope is smaller, run the checker so that the
/// first refusal, object and usage are exactly those of a cold verification.
#[derive(Clone, Copy)]
pub(crate) struct Cost {
    pub(crate) bytes: usize,
    peak: usize,
    members: usize,
    slots: usize,
    depth: usize,
}

impl Cost {
    pub(crate) fn remaining(budget: &Debit<'_>) -> DecodeLimits {
        budget.pack_worker_limits(usize::MAX, 1)
    }

    pub(crate) fn measured(before: DecodeLimits, budget: &Debit<'_>) -> Self {
        let after = Self::remaining(budget);
        Self {
            bytes: before.bytes - after.bytes,
            // A previous high-water mark can only make reuse more conservative.
            peak: budget
                .peak_bytes()
                .saturating_sub(budget.limit_bytes() - before.bytes),
            members: before.members - after.members,
            slots: before.slots - after.slots,
            depth: before.depth,
        }
    }

    pub(crate) fn replay(self, budget: &Debit<'_>) -> Result<bool, AdmissionError> {
        budget.check()?;
        let now = Self::remaining(budget);
        if self.depth != now.depth
            || self.peak > now.bytes
            || self.members > now.members
            || self.slots > now.slots
        {
            return Ok(false);
        }
        budget.charge_members(self.members)?;
        budget.charge_slots(self.slots)?;
        budget.charge_bytes(self.peak)?;
        budget.refund(self.peak - self.bytes);
        Ok(true)
    }
}

pub(crate) type Verdict = (ContentHash, Cost);

/// Owned by one verifier for one compiler. A shared listener retains only
/// WF digests and their charges. Private sessions may also retain authenticated pack facts.
#[derive(Default)]
pub struct BodyVerdicts {
    wf: std::sync::Mutex<std::collections::HashMap<ContentHash, Cost>>,
    pub(super) packs: Option<std::sync::Mutex<packed::runtime::Cache>>,
}

impl BodyVerdicts {
    pub fn private_session() -> Self {
        Self {
            packs: Some(Default::default()),
            ..Self::default()
        }
    }

    /// Keep a request's new facts private until the caller has accepted the
    /// entire exchange, including its projection and final deadline check.
    pub fn admit<T>(
        &self,
        check: impl FnOnce(VerifyCore<'_>) -> Result<T, AdmissionError>,
    ) -> Result<T, AdmissionError> {
        let request = Runtime {
            prior: self,
            wf: Default::default(),
            packs: Default::default(),
        };
        let result = check(VerifyCore::Runtime(&request))?;
        let checked = request.wf.into_inner().unwrap();
        if !checked.is_empty() {
            let mut rows = self.wf.lock().unwrap();
            for (key, cost) in checked {
                if rows.len() == GENERATION_ROWS {
                    rows.clear();
                }
                rows.insert(key, cost);
            }
        }
        if let Some(cache) = &self.packs {
            request.packs.into_inner().unwrap().publish(cache);
        }
        Ok(result)
    }
}

pub struct Runtime<'a> {
    pub(super) prior: &'a BodyVerdicts,
    wf: std::sync::Mutex<Vec<Verdict>>,
    pub(super) packs: std::sync::Mutex<packed::runtime::Cache>,
}

impl Runtime<'_> {
    pub(super) fn record(&self, checked: impl IntoIterator<Item = Verdict>) {
        let mut pending = self.wf.lock().unwrap();
        let room = GENERATION_ROWS - pending.len();
        pending.extend(checked.into_iter().take(room));
    }
}

pub enum VerifyCore<'a> {
    Dev {
        frames: &'a mut DevFrames,
        reread: bool,
        /// Hold each pack the request reads until the Place reply (host-local I/O policy).
        hold: bool,
    },
    Admission,
    Runtime(&'a Runtime<'a>),
    Strict,
}

impl VerifyCore<'_> {
    pub(super) fn check(
        &self,
        code: &hirsel_core_ir::release_recipe::BodyRef,
        body: &DecodedBody,
        bound: Option<&[(ContentHash, ContentHash)]>,
        budget: &Debit<'_>,
        deferred: Option<&mut Vec<Verdict>>,
    ) -> Result<(), AdmissionError> {
        if matches!(self, Self::Strict) {
            return Ok(hirsel_core_ir::wf::metering_strict_with_budget(
                &body.module,
                budget,
            )?);
        }
        let verdict = match self {
            Self::Runtime(rows) if body.constant_slots.is_empty() => Some((rows, code.body.hash)),
            Self::Runtime(rows) => bound
                .filter(|values| values.len() == body.constant_slots.len())
                .map(|values| {
                    let key = ContentHash::of_parts(
                        "hirsel.admission.bound-wf.v1",
                        std::iter::once(code.body.hash.0.as_slice())
                            .chain(values.iter().map(|(_, object)| object.0.as_slice())),
                    );
                    (rows, key)
                }),
            _ => None,
        };
        if let Some((rows, key)) = verdict
            && let Some(cost) = rows.prior.wf.lock().unwrap().get(&key).copied()
            && cost.replay(budget)?
        {
            return Ok(());
        }
        let before = Cost::remaining(budget);
        hirsel_meter::trace::count("admission body WF checks", 1);
        hirsel_core_ir::wf::metering_with_budget(&body.module, budget)?;
        if let Some((rows, key)) = verdict {
            let checked = (key, Cost::measured(before, budget));
            if let Some(pending) = deferred {
                pending.push(checked);
            } else {
                rows.record([checked]);
            }
        }
        Ok(())
    }
}
