//! A replaying unit's arrivals (docs/recording.md, "Replay of a run with
//! helpers"): every take comes from the unit's own `TAKE` frames. What is
//! published to it otherwise is parked and never taken unless a `TAKE`
//! names it; a recorded item is delivered to its own connection at its
//! `TAKE`, and a replayed send delivers nothing.
use super::super::{Body, UnitCtx};
use super::{ConnCore, Outgoing, Sent};
use crate::unit::packing::CrossSend;
use crate::unit::room::SEALED;
use std::sync::atomic::Ordering;

impl UnitCtx {
    /// From now on what is published to the unit is parked.
    pub fn park(&mut self) {
        self.hook();
        self.parking = true;
    }

    /// What was just published to the port reaches the unit, intaken.
    fn admit_published(&mut self) {
        for a in self.port.drain() {
            let a = self.intake_one(a);
            self.rare().reached.push_back(a);
        }
    }

    /// The first parked notice `body` matches reaches the unit; false when
    /// none was published to it.
    pub fn admit_parked(&mut self, matches: impl Fn(&Body) -> bool) -> bool {
        self.hold_published();
        let Some(held) = self.held.as_mut() else {
            return false;
        };
        let Some(i) = held.iter().position(|a| matches(&a.body)) else {
            return false;
        };
        let Some(a) = held.remove(i) else {
            return false;
        };
        self.rare().reached.push_back(a);
        true
    }

    /// The end of the helper whose context is `helper` reaches the unit.
    pub fn admit_end(&mut self, helper: usize) -> bool {
        self.admit_parked(|b| matches!(b, Body::HelperEnd(e) if unsafe { &raw const (*e.0.as_ptr()).context }.addr() == helper))
    }

    /// A recorded item of `bytes` reaches the unit on its own connection `c`,
    /// copied from `source`; false when the connection cannot admit it.
    /// # Safety
    /// `source` holds an item laid out as `c`'s items are.
    pub unsafe fn replay_item(&mut self, c: &ConnCore, source: CrossSend, bytes: u64) -> bool {
        self.hold_published();
        let item = Outgoing::Cross(source);
        let sent = match c.room.admit_fast(&c.hot.word, bytes) {
            Ok(w) => {
                Self::publish_item(c, w, item, bytes);
                Sent::Accepted
            }
            Err(w) if w & SEALED != 0 => return self.replay_sealed_item(c, item, bytes),
            Err(_) => self.issue_slow(c, item, bytes, false, &mut 0),
        };
        if !matches!(sent, Sent::Accepted) {
            return false;
        }
        self.admit_published();
        true
    }

    /// An item the recording accepted before the owner sealed the
    /// connection and took after the seal, while its seal answer waited for
    /// it. The replayed seal answers at once, since a replay admits each item
    /// only at its `TAKE`; so the item is admitted to the sealed room here,
    /// within the room's slots and bytes. Once the seal answer is taken no
    /// accepted item is left to arrive, and the take is refused.
    fn replay_sealed_item(&mut self, c: &ConnCore, item: Outgoing, bytes: u64) -> bool {
        if c.side().seal_answered() {
            return false;
        }
        let Ok(before) = c
            .hot
            .word
            .try_update(Ordering::AcqRel, Ordering::Acquire, |w| {
                c.room.admit_item(w, bytes)
            })
        else {
            return false;
        };
        Self::publish_item(c, before, item, bytes);
        self.admit_published();
        true
    }
}
