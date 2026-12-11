//! Simulation-mode arrival interception for `Port` (`#[cfg(feature = "sim-world")]`).
use super::{ArrivalRef, Body, DEAD, FORWARD, Port, PortRef};
use std::sync::atomic::Ordering;

impl Port {
    pub(crate) fn publish_for_conn(&self, a: ArrivalRef, conn_id: crate::sim_hooks::SimObjectId) {
        self.publish_arrival_sim(a, false, Some(conn_id));
    }

    pub(super) fn publish_arrival_sim(
        &self,
        a: ArrivalRef,
        owner_takes: bool,
        conn_id: Option<crate::sim_hooks::SimObjectId>,
    ) {
        if !owner_takes && crate::sim_hooks::is_active() {
            // Resolve forwarding chain if this helper port already closed into its parent.
            let mut target = self;
            loop {
                let h = target.head.load(Ordering::Acquire);
                if h == FORWARD {
                    if !a.body.forwarded() {
                        drop(a);
                        return;
                    }
                    // SAFETY: `fwd` is stored before FORWARD and never changes after.
                    target = unsafe { &*target.fwd.load(Ordering::Acquire) };
                    continue;
                }
                if h == DEAD {
                    drop(a);
                    return;
                }
                break;
            }
            if let Some(target_unit) = crate::sim_hooks::unit_id_for_key(target.key()) {
                let sender = crate::sim_hooks::current_unit_id().unwrap_or(target_unit);
                let lane = match &a.body {
                    Body::Item(c, _) | Body::SealAnswer(c) => {
                        // SAFETY: an Item or SealAnswer arrival pins its live ConnCore.
                        let conn = unsafe { (**c).sim_id() };
                        crate::sim_hooks::ArrivalLaneKey::ConnToOwner {
                            conn,
                            owner: target_unit,
                        }
                    }
                    Body::Close(c) => crate::sim_hooks::ArrivalLaneKey::ConnToOwner {
                        conn: c.sim_id(),
                        owner: target_unit,
                    },
                    Body::LastRelease(_, c) => crate::sim_hooks::ArrivalLaneKey::ConnLastRelease {
                        conn: c.sim_id(),
                        owner: target_unit,
                    },
                    Body::Settlement(_, _) => {
                        crate::sim_hooks::ArrivalLaneKey::ConnSettleToSender {
                            conn: conn_id.unwrap_or_default(),
                            sender: target_unit,
                        }
                    }
                    Body::HelperEnd(_) => crate::sim_hooks::ArrivalLaneKey::HelperEnd {
                        child: sender,
                        parent: target_unit,
                    },
                    Body::Cancel => {
                        crate::sim_hooks::ArrivalLaneKey::HelperCancel { child: target_unit }
                    }
                    Body::SharedRelease(_) | Body::Credits(_) => {
                        crate::sim_hooks::ArrivalLaneKey::SharedRefund {
                            from: sender,
                            home: target_unit,
                        }
                    }
                    Body::PostedRelease(root_addr) => {
                        let reg = crate::sim_hooks::object_id(*root_addr).unwrap_or_default();
                        crate::sim_hooks::ArrivalLaneKey::PostedRefund {
                            reg,
                            from: sender,
                            home: target_unit,
                        }
                    }
                };
                let sim_arrival = crate::sim_hooks::SimArrival::new(PortRef::pin(target), a);
                match crate::sim_hooks::enqueue_arrival(lane, sim_arrival) {
                    Ok(()) => return,
                    Err(returned) => {
                        target.publish_arrival_direct(returned.into_arrival(), false);
                        return;
                    }
                }
            }
        }
        self.publish_arrival_direct(a, owner_takes);
    }

    pub(crate) fn publish_direct(&self, a: ArrivalRef) {
        self.publish_arrival_direct(a, false);
    }
}
