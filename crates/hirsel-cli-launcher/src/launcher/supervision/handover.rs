//! Run each cut under the supervisor's exclusive process custody. In particular,
//! the ordinary exit watch cannot report OLD between OfferEnd and the decision.
use super::*;
use crate::launcher::handover::{Endpoint, Refused};

fn participant(kept: Option<&mut Kept>) -> Result<(&mut Endpoint, &mut RunningChild), Refused> {
    let p = kept
        .and_then(|k| k.process.as_mut())
        .ok_or(Refused::Failed)?;
    let endpoint = p.handover.as_mut().ok_or(Refused::Failed)?;
    let running = p
        .child
        .as_mut()
        .filter(|r| r.status.is_none())
        .ok_or(Refused::Failed)?;
    // A native predecessor may have forked a duplicate outside our socket
    // table. Linux needs custody of descendants before requesting the offer.
    if !crate::host::KILL_INCLUDES_GROUP && endpoint.foreign && running.group.is_none() {
        return Err(Refused::Fence);
    }
    Ok((endpoint, running))
}

impl ChildSupervisor {
    pub(in crate::launcher) fn claim_escrow(&mut self, new: Child, id: u64) -> Event {
        let result = participant(self.children.get_mut(&new))
            .and_then(|(endpoint, process)| self.broker.claim(&new.group, id, endpoint, process));
        match result {
            Ok(count) => Event::HandoverClaimed(new, id, count),
            Err(e) => Event::HandoverRefused(new, id, format!("{e:?}")),
        }
    }

    pub(in crate::launcher) fn handover(
        &mut self,
        poll: &Readiness,
        old: Child,
        new: Option<Child>,
        id: u64,
        target: Option<(u16, u16)>,
        notices: &mut Vec<ChildNotice>,
    ) {
        let result = (|| {
            if let Some(new) = &new {
                if old == *new || old.group != new.group {
                    return Err(Refused::Failed);
                }
                let [a, b] = self.children.get_disjoint_mut([&old, new]);
                let (old_endpoint, old_process) = participant(a)?;
                let (new_endpoint, new_process) = participant(b)?;
                self.broker
                    .warm(id, old_endpoint, old_process, new_endpoint, new_process)
            } else {
                let (endpoint, process) = participant(self.children.get_mut(&old))?;
                self.broker.export(
                    old.group.clone(),
                    id,
                    target.ok_or(Refused::VersionMismatch)?,
                    endpoint,
                    process,
                )
            }
        })();
        let outcome = match result {
            Ok(count) => Some(count),
            Err(Refused::ActivationLost) => None,
            Err(e) => {
                notices.push(ChildNotice::Event(Event::HandoverRefused(
                    old,
                    id,
                    format!("{e:?}"),
                )));
                return;
            }
        };
        let start = notices.len();
        if self.complete_child_exit(poll, &old, notices).is_ok()
            && Self::combine_exit(&mut notices[start..], &old, id, new.is_none(), outcome)
        {
            return;
        }
        notices.push(ChildNotice::Event(Event::HandoverRefused(
            old,
            id,
            "failed to collect fenced process".into(),
        )));
    }

    pub(in crate::launcher) fn combine_exit(
        notices: &mut [ChildNotice],
        old: &Child,
        id: u64,
        held: bool,
        outcome: Option<u32>,
    ) -> bool {
        for notice in notices {
            if let ChildNotice::Event(Event::Ended(child, end)) = notice
                && child == old
            {
                *notice = ChildNotice::Event(Event::HandoverEnded(
                    old.clone(),
                    end.clone(),
                    id,
                    held,
                    outcome,
                ));
                return true;
            }
        }
        false
    }
}
