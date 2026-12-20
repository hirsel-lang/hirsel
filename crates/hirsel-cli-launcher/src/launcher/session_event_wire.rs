use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteCheck {
    Wire,
    Browser(Vec<u8>, u64),
    Withdraw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteStatus {
    Unavailable,
    Wire,
    Served(Vec<u8>, u64, u64, Vec<u8>, String),
}

session_wire!(SiteCheck, "site check", w, r;
    0 => Wire => Self::Wire,
    1 => Browser(issuer, until) {
        w.bytes(issuer);
        w.u64(*until);
    } => Self::Browser(r.bytes()?, r.u64()?),
    2 => Withdraw => Self::Withdraw,
);

session_wire!(SiteStatus, "site status", w, r;
    0 => Unavailable => Self::Unavailable,
    1 => Wire => Self::Wire,
    2 => Served(issuer, expiry, version, chain, name) {
        w.bytes(issuer);
        w.u64(*expiry);
        w.u64(*version);
        w.bytes(chain);
        w.bytes(name.as_bytes());
    } => Self::Served(r.bytes()?, r.u64()?, r.u64()?, r.bytes()?, r.string()?),
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TailOutcome {
    Records {
        cursor: Vec<u8>,
        gap: bool,
        records: Vec<u8>,
    },
    Unavailable,
    Stopped,
}

impl Wire for TailOutcome {
    fn put(&self, w: &mut Writer) {
        match self {
            Self::Records {
                cursor,
                gap,
                records,
            } => {
                w.u32(0);
                w.bytes(cursor);
                w.bool(*gap);
                w.bytes(records);
            }
            Self::Unavailable => w.u32(1),
            Self::Stopped => w.u32(2),
        }
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        match r.u32()? {
            0 => Ok(Self::Records {
                cursor: r.bytes()?,
                gap: r.bool()?,
                records: r.bytes()?,
            }),
            1 => Ok(Self::Unavailable),
            2 => Ok(Self::Stopped),
            _ => Err(malformed("tail outcome tag")),
        }
    }
}

impl Wire for Selection {
    fn put(&self, w: &mut Writer) {
        w.u64(self.activation);
        w.bytes(&self.assembly);
        w.0.extend_from_slice(&self.generation);
    }
    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            activation: r.u64()?,
            assembly: r.bytes()?,
            generation: r.fixed()?,
        })
    }
}

impl Wire for ChildState {
    fn put(&self, w: &mut Writer) {
        self.child.put(w);
        self.phase.put(w);
        w.option(&self.selection, |w, v| v.put(w));
        w.option(&self.answer, |w, v| v.put(w));
        w.bool(self.store_accepted);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            child: Child::get(r)?,
            phase: Phase::get(r)?,
            selection: r.option(Selection::get)?,
            answer: r.option(HostReply::get)?,
            store_accepted: r.bool()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandoverDecision {
    Activated(u32),
    Held(u32),
    ActivationLost,
}

session_wire!(HandoverDecision, "handover decision tag", w, r;
    0 => Activated(n) { w.u32(*n); } => Self::Activated(r.u32()?),
    1 => Held(n) { w.u32(*n); } => Self::Held(r.u32()?),
    2 => ActivationLost => Self::ActivationLost,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupFailure {
    Reap,
    ExitCollection,
    MissingExit,
}

session_wire!(CleanupFailure, "handover cleanup failure tag", w, r;
    0 => Reap => Self::Reap,
    1 => ExitCollection => Self::ExitCollection,
    2 => MissingExit => Self::MissingExit,
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandoverRefusal {
    Failed,
    Rejected(String),
    VersionMismatch,
    HeadroomExhausted,
    Fence,
}

session_wire!(HandoverRefusal, "handover refusal tag", w, r;
    0 => Failed => Self::Failed,
    1 => Rejected(reason) { w.bytes(reason.as_bytes()); } => Self::Rejected(r.string()?),
    2 => VersionMismatch => Self::VersionMismatch,
    3 => HeadroomExhausted => Self::HeadroomExhausted,
    4 => Fence => Self::Fence,
);

session_wire!(FrontEvent, "front event tag", w, r;
    0 => FrontWriterStopped(group, publication, operation, grant, generation, owner) {
        group.put(w);
        w.u64(*publication);
        w.u64(*operation);
        w.u64(*grant);
        w.u64(*generation);
        w.u64(*owner);
    } => Self::FrontWriterStopped(Group::get(r)?, r.u64()?, r.u64()?, r.u64()?, r.u64()?, r.u64()?),
    1 => FrontPolicyCommitted(group, publication, operation) {
        group.put(w);
        w.u64(*publication);
        w.u64(*operation);
    } => Self::FrontPolicyCommitted(Group::get(r)?, r.u64()?, r.u64()?),
    2 => FrontOpening(id, birth, head) {
        w.u64(*id);
        w.bytes(birth.as_bytes());
        w.bytes(head);
    } => Self::FrontOpening(r.u64()?, r.string()?, r.bytes()?),
    3 => FrontReserved(id) {
        w.u64(*id);
    } => Self::FrontReserved(r.u64()?),
    4 => FrontClassified(id) {
        w.u64(*id);
    } => Self::FrontClassified(r.u64()?),
    5 => FrontHello(id, frame) {
        w.u64(*id);
        w.bytes(frame);
    } => Self::FrontHello(r.u64()?, r.bytes()?),
    6 => FrontAdmitted(id) {
        w.u64(*id);
    } => Self::FrontAdmitted(r.u64()?),
    10 => FrontAsset(id, body) {
        w.u64(*id);
        w.bytes(body);
    } => Self::FrontAsset(r.u64()?, r.bytes()?),
    9 => SiteChecked(ticket, live) {
        w.u64(*ticket);
        live.put(w);
    } => Self::SiteChecked(r.u64()?, SiteStatus::get(r)?),
    8 => FrontInput(id, frame) {
        w.u64(*id);
        w.bytes(frame);
    } => Self::FrontInput(r.u64()?, r.bytes()?),
    7 => FrontReleased(id) {
        w.u64(*id);
    } => Self::FrontReleased(r.u64()?),
);

session_wire!(Event, "event tag", w, r;
    65 => ExecutionCustodyLost => Self::ExecutionCustodyLost,
    63 => ExecutionCustody(child, domain, nonce, custody, previous) {
        child.put(w);
        w.u64(domain.0);
        w.u64(domain.1);
        w.bytes(nonce);
        w.bytes(custody);
        w.u64(*previous);
    } => {
        let child = Child::get(r)?;
        let domain = (r.u64()?, r.u64()?);
        let nonce = execution::digest(r)?;
        let custody = execution::digest(r)?;
        let previous = r.u64()?;
        if domain == (0, 0) || child.group.incarnation == 0 || child.group.name.is_empty()
            || child.group.name.len() > 127
            || !matches!(child.role, Role::Serving(generation) if generation > previous)
            || nonce == [0; 32] || custody == [0; 32] {
            return Err(malformed("execution custody"));
        }
        Self::ExecutionCustody(child, domain, nonce, custody, previous)
    },
    64 => CustodyChecked(id, result) {
        w.u64(*id);
        w.option(result, |w, gap| w.option(gap, |w, &(first, last)| {
            w.u64(first);
            w.u64(last);
        }));
    } => Self::CustodyChecked(r.u64()?, r.option(|r| r.option(|r| {
        let interval = (r.u64()?, r.u64()?);
        if interval.0 == 0 || interval.0 > interval.1 {
            return Err(malformed("vacant generations"));
        }
        Ok(interval)
    }))?),
    0 => Inventory(children, readable, cutovers) {
        w.len(children.len());
        for state in children {
            state.put(w);
        }
        w.len(readable.len());
        for g in readable {
            g.put(w);
        }
        w.len(cutovers.len());
        for (c, a) in cutovers {
            c.put(w);
            a.put(w);
        }
    } => {
        let n = r.count(4)?;
        let children = (0..n)
            .map(|_| ChildState::get(r))
            .collect::<io::Result<_>>()?;
        let n = r.count(4)?;
        let readable = (0..n).map(|_| Group::get(r)).collect::<io::Result<_>>()?;
        let n = r.count(4)?;
        let cutovers = (0..n)
            .map(|_| Ok((Child::get(r)?, Attempt::get(r)?)))
            .collect::<io::Result<_>>()?;
        Self::Inventory(children, readable, cutovers)
    },
    1 => Launched(c, phase) {
        c.put(w);
        phase.put(w);
    } => Self::Launched(Child::get(r)?, Phase::get(r)?),
    2 => Refused(c, why) {
        c.put(w);
        why.put(w);
    } => Self::Refused(Child::get(r)?, Refusal::get(r)?),
    56 => HandoverEnded(c, end, id, decision) {
        c.put(w);
        end.put(w);
        w.u64(*id);
        decision.put(w);
    } => Self::HandoverEnded(Child::get(r)?, End::get(r)?, r.u64()?, HandoverDecision::get(r)?),
    57 => HandoverClaimed(c, id, count) { c.put(w); w.u64(*id); w.u32(*count); }
        => Self::HandoverClaimed(Child::get(r)?, r.u64()?, r.u32()?),
    58 => HandoverRefused(c, id, reason) { c.put(w); w.u64(*id); reason.put(w); }
        => Self::HandoverRefused(Child::get(r)?, r.u64()?, HandoverRefusal::get(r)?),
    59 => HandoverCleanupFailed(c, id, decision, failure) {
        c.put(w);
        w.u64(*id);
        decision.put(w);
        failure.put(w);
    } => Self::HandoverCleanupFailed(
        Child::get(r)?, r.u64()?, HandoverDecision::get(r)?, CleanupFailure::get(r)?,
    ),
    60 => HandoverClaimRetained(c, id, reason) { c.put(w); w.u64(*id); reason.put(w); }
        => Self::HandoverClaimRetained(Child::get(r)?, r.u64()?, HandoverRefusal::get(r)?),
    61 => HandoverClaimLost(c, id) { c.put(w); w.u64(*id); }
        => Self::HandoverClaimLost(Child::get(r)?, r.u64()?),
    67 => Front(event) { event.put(w); } => Self::Front(FrontEvent::get(r)?),
    68 => PlaceLink(child, key, name, slot) {
        child.put(w);
        w.bytes(key.as_bytes());
        w.bytes(name.as_bytes());
        w.u64(*slot);
    }
        => Self::PlaceLink(Child::get(r)?, r.string()?, r.string()?, r.u64()?),
    3 => Ended(c, end) {
        c.put(w);
        end.put(w);
    } => Self::Ended(Child::get(r)?, End::get(r)?),
    4 => Arrived(g) { g.put(w); } => Self::Arrived(Group::get(r)?),
    5 => Bound(g, address, stream) { g.put(w); w.bytes(address.as_bytes()); w.bytes(stream.as_bytes()); } => Self::Bound(Group::get(r)?, r.string()?, r.string()?),
    6 => BindFailed(g, why) {
        g.put(w);
        w.bytes(why.as_bytes());
    } => Self::BindFailed(Group::get(r)?, r.string()?),
    7 => Closed(g) { g.put(w); } => Self::Closed(Group::get(r)?),
    8 => Retired(g) { g.put(w); } => Self::Retired(Group::get(r)?),
    9 => Placed(c, reply) {
        c.put(w);
        reply.put(w);
    } => Self::Placed(Child::get(r)?, HostReply::get(r)?),
    10 => Fenced => Self::Fenced,
    11 => Collected(n) { w.u64(*n); } => Self::Collected(r.u64()?),
    12 => Answered(c, answer) {
        c.put(w);
        w.bytes(answer);
    } => Self::Answered(Child::get(r)?, r.bytes()?),
    17 => CutoverResult(c, a, reply) {
        c.put(w);
        a.put(w);
        reply.put(w);
    } => Self::CutoverResult(Child::get(r)?, Attempt::get(r)?, HostReply::get(r)?),
    20 => PlacesAsked(child, n, param, frame) {
        child.put(w);
        w.u64(*n);
        w.bytes(param.as_bytes());
        w.bytes(frame);
    } => Self::PlacesAsked(Child::get(r)?, r.u64()?, r.string()?, r.bytes()?),
    21 => PlaceSought(key) { w.bytes(key.as_bytes()); } => Self::PlaceSought(r.string()?),
    22 => LinkEnded(incarnation, end) {
        w.u64(*incarnation);
        end.put(w);
    } => Self::LinkEnded(r.u64()?, End::get(r)?),
    23 => JournalConnected(session) { w.u64(*session); } => Self::JournalConnected(r.u64()?),
    24 => JournalOffered(transfer, child) {
        w.u64(*transfer);
        child.put(w);
    } => Self::JournalOffered(r.u64()?, Child::get(r)?),
    25 => JournalEnded(incarnation, end) {
        w.u64(*incarnation);
        end.put(w);
    } => Self::JournalEnded(r.u64()?, End::get(r)?),
    28 => TelemetryRefusedSettings => Self::TelemetryRefusedSettings,
    29 => OperatorOffer(slot, key, pairing) { w.u64(*slot); w.bytes(key); w.bool(*pairing); } => Self::OperatorOffer(r.u64()?, r.bytes()?, r.bool()?),
    31 => SeatStoreDeleted(place, generation, claim) { w.u64(*place); w.u64(*generation); w.bytes(claim); } => Self::SeatStoreDeleted(r.u64()?, r.u64()?, r.bytes()?),
    32 => AssetsNeed(a, digests, last) {
        a.put(w);
        w.len(digests.len());
        for d in digests {
            w.bytes(d);
        }
        w.bool(*last);
    } => {
        let a = Attempt::get(r)?;
        let n = r.count(4)?;
        let digests = (0..n).map(|_| r.bytes()).collect::<io::Result<_>>()?;
        Self::AssetsNeed(a, digests, r.bool()?)
    },
    33 => AssetsStaged(a, digest) { a.put(w); w.bytes(digest); }
        => Self::AssetsStaged(Attempt::get(r)?, r.bytes()?),
    37 => WorkloadsSampled(conn, samples) {
        w.u64(*conn);
        w.len(samples.len());
        for sample in samples {
            sample.child.put(w);
            for value in [&sample.rss, &sample.mailbox_depth] {
                w.option(value, |w, (at, count)| {
                    w.u64(*at);
                    w.u64(*count);
                });
            }
        }
    } => {
        let conn = r.u64()?;
        let n = r.count(32)?;
        let sample_value = |r: &mut Reader<'_>| Ok((r.u64()?, r.u64()?));
        let samples = (0..n).map(|_| Ok(WorkloadSample {
            child: Child::get(r)?,
            rss: r.option(sample_value)?,
            mailbox_depth: r.option(sample_value)?,
        })).collect::<io::Result<_>>()?;
        Self::WorkloadsSampled(conn, samples)
    },
    34 => AssetsFailed(a, why) { a.put(w); w.bytes(why.as_bytes()); } => Self::AssetsFailed(Attempt::get(r)?, r.string()?),
    38 => EdgeRowsRefused(rows) {
        w.len(rows.len());
        for row in rows {
            w.bytes(row.name.as_bytes());
            w.u64(row.version);
            w.bytes(row.reason.as_bytes());
        }
    } => {
        let n = r.count(16)?;
        let rows = (0..n)
            .map(|_| Ok(EdgeRefused { name: r.string()?, version: r.u64()?, reason: r.string()? }))
            .collect::<io::Result<_>>()?;
        Self::EdgeRowsRefused(rows)
    },
    39 => CollectFailed => Self::CollectFailed,
    50 => PlacesCancelled(child, n) { child.put(w); w.u64(*n); }
        => Self::PlacesCancelled(Child::get(r)?, r.u64()?),
    53 => AssetsAccepted(a) { a.put(w); } => Self::AssetsAccepted(Attempt::get(r)?),
    55 => PackagesStaged(a) { a.put(w); } => Self::PackagesStaged(Attempt::get(r)?),
    51 => TelemetryTailed(conn, outcome) { w.u64(*conn); outcome.put(w); }
        => Self::TelemetryTailed(r.u64()?, TailOutcome::get(r)?),
    47 => InstalledHubBindings(child, table) { child.put(w); w.bytes(table); }
        => Self::InstalledHubBindings(Child::get(r)?, super::mode::binding_bytes(r)?),
);
