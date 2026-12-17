//! Runtime pack summaries stay with one private verifier. The caller has
//! authenticated the current compressed bytes before looking up a pack.
//! Bindings, constant values, approvals and launch decisions are never stored.
use super::*;
use crate::verify_core::Cost;
use hirsel_core_ir::decode::DecodeLimits;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

const CAP: usize = 64 << 20;
type Key = (ContentHash, ContentHash);
type Entry = (usize, DecodedBody, Arc<Annex>);

struct Member {
    body: ObjectRef,
    annex: ObjectRef,
    requirements: [u8; engine::ROW],
    summary: BodySummary,
}

struct Pack {
    len: u64,
    rows: Box<[Member]>,
    entry: Option<Entry>,
    cost: Cost,
}

impl Pack {
    fn weight(&self) -> usize {
        self.cost
            .bytes
            .saturating_add(size_of_val(&*self.rows))
            .saturating_add(size_of::<Self>() + 2 * size_of::<Key>() + 64)
    }
}

#[derive(Default)]
pub(crate) struct Cache {
    packs: HashMap<Key, Arc<Pack>>,
    order: VecDeque<Key>,
    bytes: usize,
}

impl Cache {
    pub(crate) fn publish(mut self, cache: &Mutex<Self>) {
        if self.order.is_empty() {
            return;
        }
        let mut cache = cache.lock().unwrap();
        for key in self.order {
            cache.insert(key, self.packs.remove(&key).unwrap());
        }
    }

    fn insert(&mut self, key: Key, pack: Arc<Pack>) {
        let weight = pack.weight();
        if weight > CAP || self.packs.contains_key(&key) {
            return;
        }
        while self.bytes > CAP - weight {
            let oldest = self.order.pop_front().unwrap();
            self.bytes -= self.packs.remove(&oldest).unwrap().weight();
        }
        self.bytes += weight;
        self.order.push_back(key);
        self.packs.insert(key, pack);
    }
}

pub(crate) struct Request<'a> {
    cache: &'a Mutex<Cache>,
    scope: ContentHash,
    pending: &'a Mutex<Cache>,
}

impl<'a> Request<'a> {
    pub(crate) fn new(
        verifier: &VerifyCore<'a>,
        recipe: &Recipe,
        prepared: Option<PreparedEvidence<'_>>,
    ) -> Result<Option<Self>, AdmissionError> {
        let VerifyCore::Runtime(rows) = verifier else {
            return Ok(None);
        };
        let Some(cache) = &rows.prior.packs else {
            return Ok(None);
        };
        // The installed digest authenticates the library's supplier table.
        // Match the actual resolved evidence as well as the requested list.
        let installed = prepared.map(|p| p.0.iter().map(|i| i.digest).collect::<Vec<_>>());
        let scope = hirsel_core_ids::encoding::key(
            "hirsel.private-admission.pack.v1",
            &(
                recipe.launch.backend,
                &recipe.launch.target,
                &recipe.prepared,
                installed,
                &recipe.toolchain,
            ),
        )?;
        Ok(Some(Self {
            cache,
            scope,
            pending: &rows.packs,
        }))
    }

    pub(super) fn requirements(&self, len: usize) -> Option<Vec<[u8; engine::ROW]>> {
        (len <= CAP / size_of::<Member>()).then(|| Vec::with_capacity(len))
    }

    /// Replay only if every cold debit fits. Otherwise decode normally so a
    /// tighter envelope reports the original failing object and usage.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn replay(
        &self,
        object: &ObjectRef,
        recipe: &Recipe,
        members: &[usize],
        budget: &Debit<'_>,
        supports_tag: &mut impl FnMut(normal::EngineTag) -> bool,
        seen: &mut [u8; engine::ROW],
        engine_error: &mut Option<AdmissionError>,
        entry: &mut Option<Entry>,
        mut emit: impl FnMut(usize, BodySummary),
    ) -> Result<bool, AdmissionError> {
        let hit = self
            .cache
            .lock()
            .unwrap()
            .packs
            .get(&(self.scope, object.hash))
            .cloned();
        let Some(pack) = hit else { return Ok(false) };
        if pack.len != object.len
            || pack.rows.len() != members.len()
            || !members.iter().zip(&pack.rows).all(|(&idx, row)| {
                let pair = recipe.bodies[idx];
                pair.body == row.body && pair.annex == row.annex
            })
        {
            return Ok(false);
        }
        if !pack.cost.replay(budget)? {
            return Ok(false);
        }
        for (&idx, row) in members.iter().zip(&pack.rows) {
            budget.check()?;
            engine::visit_installed(&row.requirements, |req| {
                dev_frames::check_requirement(
                    req,
                    &row.summary.identity,
                    recipe,
                    budget,
                    supports_tag,
                    seen,
                    engine_error,
                )
            })?;
            emit(idx, row.summary.clone());
        }
        if entry.is_none()
            && let Some((at, body, annex)) = &pack.entry
        {
            *entry = Some((members[*at], body.clone(), Arc::clone(annex)));
        }
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn remember<'b>(
        &self,
        object: &ObjectRef,
        recipe: &Recipe,
        budget: &Debit<'_>,
        before: DecodeLimits,
        requirements: Vec<[u8; engine::ROW]>,
        summaries: impl ExactSizeIterator<Item = (usize, &'b BodySummary)>,
        entry: Option<&Entry>,
    ) {
        let cost = Cost::measured(before, budget);
        if cost
            .bytes
            .saturating_add(summaries.len().saturating_mul(size_of::<Member>()))
            > CAP
            || requirements.len() != summaries.len()
        {
            return;
        }
        let mut retained_entry = None;
        let mut rows = Vec::with_capacity(summaries.len());
        for (at, ((idx, summary), requirements)) in summaries.zip(requirements).enumerate() {
            if summary.has_entry_params {
                let Some((_, body, annex)) = entry.filter(|(index, ..)| *index == idx) else {
                    return;
                };
                retained_entry = Some((at, body.clone(), Arc::clone(annex)));
            }
            let pair = recipe.bodies[idx];
            rows.push(Member {
                body: pair.body,
                annex: pair.annex,
                requirements,
                summary: summary.clone(),
            });
        }
        let pack = Pack {
            len: object.len,
            rows: rows.into_boxed_slice(),
            entry: retained_entry,
            cost,
        };
        self.pending
            .lock()
            .unwrap()
            .insert((self.scope, object.hash), Arc::new(pack));
    }
}
