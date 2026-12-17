use super::*;
use crate::registry_verify::ScopeHistory;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppEvidence {
    release: Proof,
    status: Proof,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inclusion: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    checkpoint: String,
    objects: BTreeMap<String, String>,
}

impl Proof {
    fn new(head: &Checkpoint) -> Self {
        Self {
            checkpoint: B64.encode(head.note()),
            objects: BTreeMap::new(),
        }
    }
    fn capture(
        &mut self,
        objects: &mut Objects<'_>,
        path: &str,
        left: &mut usize,
    ) -> Result<Vec<u8>, Error> {
        let bytes = objects.read(path)?;
        if !self.objects.contains_key(path) {
            *left = left
                .checked_sub(bytes.len() + path.len())
                .ok_or(Error::MissingEvidence)?;
            self.objects.insert(path.into(), B64.encode(&bytes));
        }
        Ok(bytes)
    }
    fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        B64.decode(self.objects.get(path).ok_or(Error::MissingObject)?)
            .map_err(|_| Error::Entry)
    }
    fn head(&self, log: &LogCache<'_>, time: u64, retain: bool) -> Result<Checkpoint> {
        let note = B64.decode(&self.checkpoint)?;
        if note.len() > NOTE_LIMIT {
            return Err(Error::Entry.into());
        }
        let head = log.trust().authenticate(&note)?;
        let prior = if retain {
            log.saved()?.map(|(h, _)| h)
        } else {
            None
        };
        let verified = head.accept_after(prior.as_ref(), time, |path| self.read(path));
        log.record_conflict(verified)
    }
}

pub struct AppPrefix {
    pub history: ScopeHistory,
    pub transitions: Vec<serde_json::Value>,
    pub status: StatusReplay,
    pub release: Checkpoint,
    pub inclusion: Option<(u64, serde_json::Value)>,
}

impl Client<'_> {
    pub fn app_evidence(&self, head: &Checkpoint, scope: &str, time: u64) -> Result<AppEvidence> {
        self.app_export(head, scope, time, None)
    }

    pub fn app_export(
        &self,
        head: &Checkpoint,
        scope: &str,
        time: u64,
        inclusion: Option<u64>,
    ) -> Result<AppEvidence> {
        let mut left = 5 << 20;
        let mut release = Proof::new(head);
        self.release_log(head)?.prove(|o| {
            let history = head.scope_history(scope, |p| release.capture(o, p, &mut left))?;
            if let Some(index) = inclusion {
                head.release_entry(index, |p| release.capture(o, p, &mut left))?;
            }
            for change in history.changes {
                head.release_entry(change.index, |p| release.capture(o, p, &mut left))?;
            }
            Ok(())
        })?;
        let replay = self.status_replay(time, None)?;
        let checkpoint = replay.checkpoint().ok_or(Error::MissingEvidence)?;
        let mut status = Proof::new(checkpoint);
        self.log(Log::Status).prove(|o| {
            StatusReplay::default().advance::<Release>(
                checkpoint,
                time,
                |p| status.capture(o, p, &mut left),
                self.route.legal_key(),
                |_, _| Err(Error::MissingEvidence),
            )
        })?;
        Ok(AppEvidence {
            release,
            status,
            inclusion: inclusion.map(|n| n.to_string()),
        })
    }

    pub fn app_prefix(&self, evidence: &AppEvidence, scope: &str, time: u64) -> Result<AppPrefix> {
        let retain = self.transport.is_offline();
        let release = evidence
            .release
            .head(&self.log(Log::Release), time, retain)?;
        let history = release.scope_history(scope, |p| evidence.release.read(p))?;
        let mut transitions = Vec::new();
        for change in &history.changes {
            transitions.push(release.release_entry(change.index, |p| evidence.release.read(p))?);
        }
        let checkpoint = evidence.status.head(&self.log(Log::Status), time, retain)?;
        let mut status = StatusReplay::default();
        status.advance::<Release>(
            &checkpoint,
            time,
            |p| evidence.status.read(p),
            self.route.legal_key(),
            |_, _| Err(Error::MissingEvidence),
        )?;
        let inclusion = if let Some(s) = &evidence.inclusion {
            let index = crate::registry_verify::decimal(s).ok_or(Error::Entry)?;
            Some((
                index,
                release.release_entry(index, |p| evidence.release.read(p))?,
            ))
        } else {
            None
        };
        Ok(AppPrefix {
            inclusion,
            history,
            transitions,
            status,
            release,
        })
    }
}
