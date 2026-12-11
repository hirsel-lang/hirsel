//! A unit's replay against its own stream (docs/recording.md, "Replay of a
//! run with helpers"): each `UNIT_SPAWN` is checked and starts nothing, and
//! each helper end comes from the unit's own `TAKE` of it, at the take point
//! the recording wrote it.
use super::super::{verdict::IssueEvidence, *};
use super::{Group, point};
use format::{Arrival, HelperOutcome};
use hirsel_rt_kernel::recording::units::{Due, DueCause, Notice, SettlementOutcome};

mod arrive;
mod crossings;
mod pack;
#[cfg(test)]
pub(crate) use crossings::send;
pub(crate) mod shared;
pub(in crate::tape) use arrive::{Receiver, set_across, unpack_posted_shared, word as arrived};
pub(in crate::tape) use pack::{Unpacked, packed, packed_body};

impl Live {
    pub(in crate::tape) fn replaying(&self) -> bool {
        matches!(self.side, Side::Replay(_)) && self.fault.is_none()
    }

    /// End the replay at `fault`, as a provider issue's replay does.
    pub(in crate::tape) fn stop_replay(&mut self, fault: Fault) {
        self.fault = Some(refuse(fault));
        self.abort_replay(fault, 0);
    }

    /// End the replay at what this build does not replay: `replay: refused:
    /// WHY`, exit 2, as a refusal at open. It ends every unit's replay.
    pub(in super::super) fn refuse_replay(&mut self, why: &str) {
        self.fault = Some(refuse(Fault::Corrupt));
        if let Some(abort) = self.replay_abort {
            let line = format!("replay: refused: {why}\n");
            // SAFETY: `abort.stderr` is the launcher's stderr fd.
            unsafe {
                hirsel_rt_host::os::diagnostic(abort.stderr, line.as_ptr(), line.len());
                libc::_exit(2);
            }
        }
    }
}

pub(super) fn replaying<R>(group: Option<Group>, f: impl FnOnce(&mut Live) -> R) -> Option<R> {
    group?
        .with(|live| live.replaying().then(|| f(live)))
        .flatten()
}

impl Live {
    /// A drop's `CLOSE`, matched by its object wherever it fell among the
    /// stream's frames, as a provider close's is.
    pub(super) fn closed(&mut self, object: u64, args: &Args) {
        let Some(rep) = self.side.replay() else {
            return;
        };
        let closed = crate::tape::close_replay::CloseKey::new(op::CLOSE, object, args)
            .and_then(|key| rep.close(key));
        match closed {
            Ok(_) => {}
            Err(fault) => self.stop_replay(fault),
        }
    }

    /// A replayed unit operation, checked as a provider issue is: the
    /// stream's next frame is its `OP`, with this task, code, object and
    /// arguments. Its outcome value, or None once the replay has ended.
    #[expect(
        clippy::unreachable,
        reason = "a replaying run holds its replayer and the peeked frame"
    )]
    pub(super) fn checked(
        &mut self,
        task: u64,
        op: u8,
        object: u64,
        args: &Args,
        expected_target: Option<format::SendTarget>,
    ) -> Option<u64> {
        self.unit_commit(task);
        let rep = self.side.replay()?;
        let observed = IssueEvidence {
            task,
            op,
            object,
            args,
        };
        let frame = match rep.next() {
            Ok(frame) => frame,
            Err(fault) => {
                if let Fault::Diverged(_) = fault {
                    rep.note_next(format_args!("{observed}"));
                }
                self.stop_replay(fault);
                return None;
            }
        };
        let mismatch = match &frame {
            Frame::Op {
                task: t,
                op: o,
                object: b,
                args: stored,
                out,
                ..
            } => {
                if *t != task {
                    Some(Mismatch::Schedule)
                } else if *o != op {
                    Some(Mismatch::Op)
                } else if *b != object {
                    Some(Mismatch::Object)
                } else if expected_target.is_some()
                    && out.send.map(|s| format::SendTarget {
                        inbox_stream: s.inbox_stream,
                        conn_ordinal: s.conn_ordinal,
                    }) != expected_target
                {
                    Some(Mismatch::Object)
                } else if stored.operands() != args.operands() {
                    Some(Mismatch::Arg)
                } else {
                    None
                }
            }
            Frame::End { .. } => Some(Mismatch::Missing),
            _ => Some(Mismatch::Schedule),
        };
        if let Some(kind) = mismatch {
            let fault = rep.compared(kind, &frame, format_args!("{observed}"));
            self.stop_replay(fault);
            return None;
        }
        let Frame::Op { out, .. } = frame else {
            unreachable!("a matched unit operation is an OP")
        };
        self.schedule.events += 1;
        Some(out.value)
    }

    /// A replayed `POST_PUBLISH` `OP`, checking `(task, pub_ord, home_stream,
    /// home_reg_ord, new_version, blob_digest)` (`Diverged(Op)` on mismatch).
    pub(super) fn checked_post_publish(
        &mut self,
        task: u64,
        pub_ord: u64,
        new_version: u64,
        expected: format::PostPublishMeta,
    ) -> bool {
        self.unit_commit(task);
        let Some(rep) = self.side.replay() else {
            return false;
        };
        let empty = Args::Literal(Vec::new());
        let observed = IssueEvidence {
            task,
            op: op::POST_PUBLISH,
            object: pub_ord,
            args: &empty,
        };
        let frame = match rep.next() {
            Ok(frame) => frame,
            Err(fault) => {
                if let Fault::Diverged(_) = fault {
                    rep.note_next(format_args!("{observed}"));
                }
                self.stop_replay(fault);
                return false;
            }
        };
        let mismatch = match &frame {
            Frame::Op {
                task: t,
                op: o,
                object: b,
                out,
                ..
            } => {
                if *t != task {
                    Some(Mismatch::Schedule)
                } else if *o != op::POST_PUBLISH
                    || *b != pub_ord
                    || out.value != new_version
                    || out.post_publish != Some(expected)
                {
                    Some(Mismatch::Op)
                } else {
                    None
                }
            }
            Frame::End { .. } => Some(Mismatch::Missing),
            _ => Some(Mismatch::Schedule),
        };
        if let Some(kind) = mismatch {
            let fault = rep.compared(kind, &frame, format_args!("{observed}"));
            self.stop_replay(fault);
            return false;
        }
        self.schedule.events += 1;
        true
    }

    /// A replayed waiting send's `ISSUE`, checked as `checked` checks an `OP`:
    /// consumes 1 event (the issue commit, matching recording) and returns the
    /// `ISSUE`'s 1-based frame position, or None once the replay has ended.
    fn checked_issue(
        &mut self,
        task: u64,
        op: u8,
        object: u64,
        args: &Args,
        expected_target: Option<format::SendTarget>,
    ) -> Option<u64> {
        self.unit_commit(task);
        let rep = self.side.replay()?;
        let observed = IssueEvidence {
            task,
            op,
            object,
            args,
        };
        let frame = match rep.next() {
            Ok(frame) => frame,
            Err(fault) => {
                if let Fault::Diverged(_) = fault {
                    rep.note_next(format_args!("{observed}"));
                }
                self.stop_replay(fault);
                return None;
            }
        };
        let mismatch = match &frame {
            Frame::Issue {
                task: t,
                op: o,
                object: b,
                args: stored,
                send_target,
            } => {
                if *t != task {
                    Some(Mismatch::Schedule)
                } else if *o != op {
                    Some(Mismatch::Op)
                } else if *b != object {
                    Some(Mismatch::Object)
                } else if expected_target.is_some() && *send_target != expected_target {
                    Some(Mismatch::Object)
                } else if stored.operands() != args.operands() {
                    Some(Mismatch::Arg)
                } else {
                    None
                }
            }
            Frame::End { .. } => Some(Mismatch::Missing),
            _ => Some(Mismatch::Schedule),
        };
        if let Some(kind) = mismatch {
            let fault = rep.compared(kind, &frame, format_args!("{observed}"));
            self.stop_replay(fault);
            return None;
        }
        Some(rep.taken)
    }
}

/// A replayed `UNIT_CANCEL` on helper `key`, checked as an issue. The
/// helper's own stream holds its cancel take, so the request reaches nothing.
#[unsafe(export_name = "hirsel_rt_replay_cancel")]
pub(crate) fn cancel(group: Option<Group>, key: usize) {
    replaying(group, |live| {
        let Some(&ordinal) = live.takes.helpers.get(&key) else {
            return;
        };
        let task = group.map_or(0, |g| g.task);
        let args = Args::Literal(Vec::new());
        live.checked(task, op::UNIT_CANCEL, ordinal, &args, None);
    });
}

fn due_causes(causes: &[format::Cause<'_>]) -> Vec<DueCause> {
    causes
        .iter()
        .map(|c| {
            let mut cause = DueCause {
                kind: c.kind,
                site: c.site,
                message: Vec::new(),
                capacity: 0,
                bytes: (0, 0),
            };
            match c.detail {
                format::CauseDetail::Fail { message, capacity } => {
                    cause.message = message.to_vec();
                    cause.capacity = capacity;
                }
                format::CauseDetail::Capacity {
                    requested,
                    available,
                } => cause.bytes = (requested, available),
                format::CauseDetail::None => {}
            }
            cause
        })
        .collect()
}

/// Validate the next TAKE's integrity and position before interpreting its arrival.
pub(super) fn take_at(live: &mut Live, pump: bool) -> bool {
    live.fresh_takes();
    let (events, last, count) = (live.schedule.events, live.schedule.last, live.takes.count);
    let Some(rep) = live.side.replay() else {
        return false;
    };
    let (gap, recorded_point, recorded_count) = match rep.peek() {
        Ok(Frame::Take {
            gap, point, count, ..
        }) => (*gap, *point, *count),
        Ok(_) => return false,
        Err(fault) => {
            live.stop_replay(fault);
            return false;
        }
    };
    let Some(position) = last.checked_add(gap) else {
        live.stop_replay(Fault::Corrupt);
        return false;
    };
    match (position, recorded_count).cmp(&(events, count)) {
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => recorded_point == point(pump),
        std::cmp::Ordering::Less => {
            rep.note_next(format_args!(
                "TAKE event={events} count={count} kind={}",
                u8::from(pump)
            ));
            let fault = rep.diverged_next(Mismatch::Schedule);
            live.stop_replay(fault);
            false
        }
    }
}

/// The `TAKE` due at this take point (`pump`: a scheduler pump, kind 1), if
/// the stream's next frame is one: what it delivers. `layout` gives a helper
/// handle's result layout by its key. A take this point passed, one naming
/// no helper of the unit, or a result of another layout are checked before
/// delivery. A capability that arrives is granted in the registry of `files`,
/// and the routes of the sockets that arrive are installed there.
/// # Safety
/// `files` is null or the unit's live host files, reached only from the
/// unit's thread.
#[unsafe(export_name = "hirsel_rt_replay_due")]
pub(crate) unsafe fn due_installed(
    group: Group,
    pump: bool,
    layout: &dyn Fn(usize) -> Option<(u64, Vec<[u64; 4]>)>,
    files: *mut hirsel_rt_reactor::Sockets,
) -> Option<Due> {
    let files = hirsel_rt_host::host_file::Files::from_handle(files);
    // SAFETY: by the contract.
    let due = due(
        Some(group),
        pump,
        layout,
        unsafe { files.as_ref() }.map(|f| &f.registry),
    );
    if due.is_some() {
        // SAFETY: by the contract.
        unsafe { install_arrived_sockets(Some(group), files) };
    }
    due
}

/// Install the routes of the sockets that arrived at `group`'s entry or
/// takes into `files.tcp_routes`.
/// # Safety
/// `files` is null or points to the unit's live host files.
pub(in crate::tape) unsafe fn install_arrived_sockets(
    group: Option<Group>,
    files: *mut hirsel_rt_host::host_file::Files,
) {
    // SAFETY: host files live with the unit.
    let Some(files) = (unsafe { files.as_mut() }) else {
        return;
    };
    if let Some(net_tape) = files.net_tape {
        for (key, origin) in take_arrived_sockets(group) {
            files.tcp_routes.insert(
                key,
                hirsel_rt_host::net::TcpRoute {
                    provider: net_tape.provider,
                    origin,
                    ceiling: None,
                },
            );
        }
    }
}

#[expect(
    clippy::unreachable,
    clippy::unwrap_used,
    reason = "a replaying run holds its replayer and the peeked frame"
)]
pub(in crate::tape) fn due(
    group: Option<Group>,
    pump: bool,
    layout: impl Fn(usize) -> Option<(u64, Vec<[u64; 4]>)>,
    registry: Option<&hirsel_rt_host::host_file::Registry>,
) -> Option<Due> {
    let group = group.filter(|group| group.due_before_turn())?;
    replaying(Some(group), |live| {
        let blobs = std::sync::Arc::clone(&live.side.replay_ref()?.blobs);
        let ctx = hirsel_rt_kernel::tasks::current_context();
        // SAFETY: `current_context()` is null or points to the unit's live task context.
        let run_config = if ctx.is_null() {
            ptr::null()
        } else {
            unsafe { (*ctx).run }
        };
        let into = Receiver {
            registry,
            stream: super::stream(live),
            provider: group.cell().provider,
            generation: group.generation,
            blobs: &blobs,
            run_config,
        };
        if !take_at(live, pump) {
            return None;
        }
        let events = live.schedule.events;
        let own = super::stream(live);
        let is_refund = matches!(
            live.side.replay()?.peek(),
            Ok(Frame::Take { body, .. }) if body.arrival().own_site()
        );
        // Refund takes are consumed at mailbox drains (`refund_due`) and a
        // shared receive's at its own sites (`shared`), not unit pumps.
        if is_refund {
            return None;
        }
        // A drop's `CLOSE` recorded before the take comes first.
        if live.side.replay_ref()?.closes.has_unmatched() {
            let mut objects: Vec<u64> = super::conns(|c| {
                c.values()
                    .filter(|e| e.stream == own && !e.stand_in)
                    .map(|e| e.ordinal)
                    .collect()
            });
            objects.extend(live.takes.clients.values().copied());
            objects.extend(live.takes.posted_publishers.values().copied());
            objects.extend(
                live.takes
                    .posted_readers
                    .values()
                    .flat_map(|v| v.iter().copied()),
            );
            let created = live.objects.len() as u64;
            let rep = live.side.replay_ref()?;
            if rep
                .closes
                .unmatched_before(rep.taken + 1, created, &objects)
            {
                return None;
            }
        }
        let rep = live.side.replay()?;
        let Ok(frame) = rep.next() else {
            unreachable!("the peeked TAKE")
        };
        let Frame::Take { body, .. } = &frame else {
            unreachable!("the peeked TAKE")
        };
        live.schedule.last = events;
        let (ordinal, value, residual, run_grants, survivors) = match body.arrival() {
            Arrival::HelperEnd(ordinal, outcome, residual, run_grants, survivors) => {
                let value = match outcome {
                    HelperOutcome::Returned(value) => Ok(value.bytes().to_vec()),
                    HelperOutcome::Failed(c) | HelperOutcome::Cancelled(c) => Err(due_causes(&c)),
                    HelperOutcome::Deadlock(_) => unreachable!("decoding rejects it"),
                };
                (ordinal, value, residual, run_grants, survivors)
            }
            Arrival::Cancel => return Some(Due::Cancel),
            Arrival::Item(ordinal, _, _, value) => {
                let value = value.bytes().to_vec();
                return own_conn(live, &frame, ordinal, |live, conn| {
                    let (bytes, owners) = super::layout(conn).unwrap_or_default();
                    let bytes = bytes as usize;
                    let flat = {
                        let held =
                            &mut |kind, c: &mut format::Cursor<'_>| arrived(live, into, kind, c);
                        packed(&value, vec![0; bytes], (0, bytes), &owners, held)
                    };
                    match flat {
                        Ok(flat) => Some(Due::Item { conn, flat }),
                        Err(Unpacked::Unsupported(why)) => {
                            live.refuse_replay(why);
                            None
                        }
                        Err(Unpacked::Fault(fault)) => {
                            live.stop_replay(fault);
                            None
                        }
                        Err(error @ (Unpacked::Layout | Unpacked::MissingCode)) => {
                            let rep = live.side.replay()?;
                            let observed = error.observed("an item of another layout");
                            let fault =
                                rep.compared(Mismatch::Take, &frame, format_args!("{observed}"));
                            live.stop_replay(fault);
                            None
                        }
                    }
                });
            }
            Arrival::Close(ordinal) | Arrival::SealAnswer(ordinal) => {
                let notice = if matches!(body.arrival(), Arrival::Close(_)) {
                    Notice::Close
                } else {
                    Notice::SealAnswer
                };
                return own_conn(live, &frame, ordinal, |_, conn| {
                    Some(Due::Notice { conn, notice })
                });
            }
            Arrival::LastRelease(stream, ordinal, header, unused) => {
                if stream == super::stream(live) {
                    let notice = Notice::LastRelease { header, unused };
                    return own_conn(live, &frame, ordinal, |_, conn| {
                        Some(Due::Notice { conn, notice })
                    });
                }
                let name = format::SurvivorName {
                    kind: format::SurvivorKind::Connection,
                    stream,
                    ordinal,
                };
                if let Some((payer, bytes)) = live.takes.survivors.remove(&name)
                    && header.checked_add(unused).is_some_and(|r| r <= bytes)
                {
                    return Some(Due::ReleaseSurvivor {
                        payer,
                        bytes,
                        shared_stand_ins: Vec::new(),
                    });
                }
                let rep = live.side.replay()?;
                let fault = rep.compared(
                    Mismatch::Take,
                    &frame,
                    format_args!("no surviving connection ({stream}, {ordinal})"),
                );
                live.stop_replay(fault);
                return None;
            }
            Arrival::SharedRelease(stream, ordinal) => {
                if stream == super::stream(live) {
                    let node = live
                        .takes
                        .homed_nodes
                        .iter()
                        .find(|(_, e)| e.stream == own && e.ordinal == ordinal)
                        .map(|(&k, _)| k);
                    if let Some(node) = node {
                        live.takes.homed_nodes.remove(&node);
                        live.takes.nodes.remove(&node);
                        return Some(Due::SharedRelease(node));
                    }
                    let rep = live.side.replay()?;
                    let fault = rep.compared(
                        Mismatch::Take,
                        &frame,
                        format_args!("no Shared node with ordinal {ordinal}"),
                    );
                    live.stop_replay(fault);
                    return None;
                }
                let name = format::SurvivorName {
                    kind: format::SurvivorKind::Shared,
                    stream,
                    ordinal,
                };
                if let Some((payer, bytes)) = live.takes.survivors.remove(&name) {
                    let shared_stand_ins: Vec<usize> = live
                        .takes
                        .stand_in_nodes
                        .iter()
                        .filter(|(_, e)| e.home_stream == stream && e.home_ordinal == ordinal)
                        .map(|(&k, _)| k)
                        .collect();
                    for k in &shared_stand_ins {
                        live.takes.stand_in_nodes.remove(k);
                        live.takes.nodes.remove(k);
                    }
                    return Some(Due::ReleaseSurvivor {
                        payer,
                        bytes,
                        shared_stand_ins,
                    });
                }
                let rep = live.side.replay()?;
                let fault = rep.compared(
                    Mismatch::Take,
                    &frame,
                    format_args!("no surviving Shared node ({stream}, {ordinal})"),
                );
                live.stop_replay(fault);
                return None;
            }
            Arrival::PostedRelease(stream, ordinal) => {
                if stream == super::stream(live) {
                    let root = live
                        .takes
                        .replay_posted_roots
                        .iter()
                        .find(|(_, e)| e.homed && e.home_stream == own && e.home_reg_ord == ordinal)
                        .map(|(&k, _)| k);
                    if let Some(root) = root {
                        live.takes.replay_posted_roots.remove(&root);
                        return Some(Due::PostedRelease(root));
                    }
                    let rep = live.side.replay()?;
                    let fault = rep.compared(
                        Mismatch::Take,
                        &frame,
                        format_args!("no Posted register with ordinal {ordinal}"),
                    );
                    live.stop_replay(fault);
                    return None;
                }
                let name = format::SurvivorName {
                    kind: format::SurvivorKind::Posted,
                    stream,
                    ordinal,
                };
                if let Some((payer, bytes)) = live.takes.survivors.remove(&name) {
                    return Some(Due::ReleaseSurvivor {
                        payer,
                        bytes,
                        shared_stand_ins: Vec::new(),
                    });
                }
                let rep = live.side.replay()?;
                let fault = rep.compared(
                    Mismatch::Take,
                    &frame,
                    format_args!("no surviving Posted register ({stream}, {ordinal})"),
                );
                live.stop_replay(fault);
                return None;
            }
            Arrival::Settlement(position, settlement) => {
                let Some((id, sent_canonical)) = live.takes.replay_sends.remove(&position) else {
                    let rep = live.side.replay()?;
                    let fault = rep.compared(
                        Mismatch::Take,
                        &frame,
                        format_args!("no waiting send at position {position}"),
                    );
                    live.stop_replay(fault);
                    return None;
                };
                let outcome = match settlement {
                    format::Settlement::Accepted(_) => SettlementOutcome::Accepted,
                    format::Settlement::Closed(returned) => {
                        if returned.canonical() != sent_canonical {
                            let rep = live.side.replay()?;
                            let fault = rep.compared(
                                Mismatch::Take,
                                &frame,
                                format_args!("closed settlement item differs from sent item"),
                            );
                            live.stop_replay(fault);
                            return None;
                        }
                        SettlementOutcome::Closed
                    }
                    format::Settlement::Withdrawn => SettlementOutcome::Withdrawn,
                };
                return Some(Due::Settlement { id, outcome });
            }
            Arrival::Refund(_)
            | Arrival::SharedReady(_)
            | Arrival::SharedTaken(..)
            | Arrival::SharedSent(..)
            | Arrival::PostedRead(_) => {
                unreachable!("handled at their own sites")
            }
        };
        let mut seen = std::collections::BTreeSet::new();
        for s in &survivors {
            use format::SurvivorKind::{Connection, GroupQueue, Posted, Shared, UdpPool};
            if matches!(
                s.name.kind,
                Connection | Shared | UdpPool | GroupQueue | Posted
            ) && (live.takes.survivors.contains_key(&s.name) || !seen.insert(s.name))
            {
                let rep = live.side.replay()?;
                let fault = rep.compared(
                    Mismatch::Take,
                    &frame,
                    format_args!("duplicate survivor {:?}", s.name),
                );
                live.stop_replay(fault);
                return None;
            }
        }
        let key = live
            .takes
            .helpers
            .iter()
            .find_map(|(&key, &o)| (o == ordinal).then_some(key));
        let outcome = match value {
            Ok(value) => key
                .and_then(&layout)
                .ok_or(Unpacked::Layout)
                .and_then(|(bytes, owners)| {
                    let held = &mut |kind, c: &mut format::Cursor<'_>| arrived(live, into, kind, c);
                    let bytes = bytes as usize;
                    packed(&value, vec![0; bytes], (0, bytes), &owners, held)
                })
                .map(Ok),
            Err(causes) => key.map(|_| Err(causes)).ok_or(Unpacked::Layout),
        };
        match (key, outcome) {
            (Some(key), Ok(outcome)) => {
                live.takes.helpers.remove(&key);
                Some(Due::End {
                    key,
                    outcome,
                    residual,
                    run_grants,
                    survivors,
                })
            }
            (_, Err(Unpacked::Unsupported(why))) => {
                live.refuse_replay(why);
                None
            }
            (_, Err(Unpacked::Fault(fault))) => {
                live.stop_replay(fault);
                None
            }
            (key, outcome) => {
                let rep = live.side.replay()?;
                let fault = match key {
                    None => rep.compared(
                        Mismatch::Take,
                        &frame,
                        format_args!("no helper with ordinal {ordinal}"),
                    ),
                    Some(_) => {
                        let observed = outcome
                            .err()
                            .unwrap()
                            .observed("a result of another layout");
                        rep.compared(Mismatch::Take, &frame, format_args!("{observed}"))
                    }
                };
                live.stop_replay(fault);
                None
            }
        }
    })
    .flatten()
}

/// The unit's own connection with `ordinal`, as `then` delivers it; a take
/// naming no connection of the unit ends the replay `Diverged(Take)`.
fn own_conn(
    live: &mut Live,
    frame: &Frame,
    ordinal: u64,
    then: impl FnOnce(&mut Live, usize) -> Option<Due>,
) -> Option<Due> {
    let own = super::stream(live);
    let conn = super::conns(|c| {
        c.iter()
            .find(|(_, e)| e.stream == own && e.ordinal == ordinal && !e.stand_in)
            .map(|(&k, _)| k)
    });
    match conn {
        Some(conn) => then(live, conn),
        None => {
            let rep = live.side.replay()?;
            let fault = rep.compared(
                Mismatch::Take,
                frame,
                format_args!("no connection with ordinal {ordinal}"),
            );
            live.stop_replay(fault);
            None
        }
    }
}

/// End the replay at what this build does not replay of a take.
#[unsafe(export_name = "hirsel_rt_replay_refuse_take")]
pub(crate) fn refuse_take(group: Option<Group>, why: &'static str) {
    replaying(group, |live| live.refuse_replay(why));
}

/// End the replay `Diverged(Take)` at the take frame just consumed.
#[unsafe(export_name = "hirsel_rt_replay_diverged_take")]
pub(crate) fn diverged_take(group: Option<Group>, why: &'static str) {
    replaying(group, |live| {
        let Some(rep) = live.side.replay() else {
            return;
        };
        let at = rep.taken;
        rep.note_next(format_args!("{why}"));
        live.stop_replay(Fault::Diverged(Divergence {
            at,
            kind: Mismatch::Take,
        }));
    });
}

/// Keep a helper end's named survivor charges in the owner's replay state.
#[unsafe(export_name = "hirsel_rt_replay_keep_survivors")]
pub(crate) fn keep_survivors(
    group: Option<Group>,
    survivors: Vec<(format::SurvivorName, hirsel_rt_kernel::funding::Payer, u64)>,
) {
    replaying(group, |live| {
        for (name, payer, bytes) in survivors {
            live.takes.survivors.insert(name, (payer, bytes));
        }
    });
}

/// Drain arrived socket `(key, origin)` pairs recorded during entry/take
/// unpacking so the unit can register their routes in `files.tcp_routes`.
fn take_arrived_sockets(group: Option<Group>) -> Vec<(u64, hirsel_rt_host::net::TcpOrigin)> {
    replaying(group, |live| {
        std::mem::take(&mut live.takes.arrived_sockets)
    })
    .unwrap_or_default()
}

/// Refund any kept survivor charges, and any counted charges, still held
/// when a replaying unit ends.
#[unsafe(export_name = "hirsel_rt_replay_drain_survivors")]
pub(crate) fn drain_survivors(group: Option<Group>) {
    let (remaining, counted): (Vec<_>, _) = replaying(group, |live| {
        (
            std::mem::take(&mut live.takes.survivors)
                .into_values()
                .collect(),
            std::mem::take(&mut live.takes.counted),
        )
    })
    .unwrap_or_default();
    for (payer, bytes) in remaining {
        payer.settle_at_unit(bytes);
    }
    for cell in counted {
        drop(cell.take());
    }
}

/// Keep a counted charge's cell in the replaying unit's state.
pub(crate) fn count(
    group: Group,
    cell: std::sync::Arc<hirsel_rt_kernel::funding::charge::ChargeCell>,
) {
    replaying(Some(group), |live| live.takes.counted.push(cell));
}

/// The charge a counted cell of the replaying unit holds that `credit`
/// names, taken with its cell out of the unit's state.
pub(crate) fn take_counted(
    group: Group,
    credit: &format::Credit,
) -> Option<hirsel_rt_kernel::funding::charge::Charge> {
    replaying(Some(group), |live| {
        let counted = &mut live.takes.counted;
        let (index, charge) = counted
            .iter()
            .enumerate()
            .find_map(|(index, cell)| Some((index, cell.take_credit(credit)?)))?;
        counted.swap_remove(index);
        Some(charge)
    })
    .flatten()
}

/// Whether a replaying waiting send `id` settled `Withdrawn` at the next frame,
/// so the cancelled sender observes cancellation before taking the settlement.
#[unsafe(export_name = "hirsel_rt_replay_withdraw_wins")]
pub(crate) fn withdraw_wins(group: Option<Group>, id: u32) -> bool {
    replaying(group, |live| {
        let Some((&pos, _)) = live
            .takes
            .replay_sends
            .iter()
            .find(|(_, (sid, _))| *sid == id)
        else {
            return false;
        };
        let Some(rep) = live.side.replay() else {
            return false;
        };
        matches!(
            rep.peek(),
            Ok(Frame::Take { body, .. })
                if matches!(body.arrival(), Arrival::Settlement(p, format::Settlement::Withdrawn) if p == pos)
        )
    })
    .unwrap_or(false)
}

/// The next refund `TAKE` due at this mailbox drain, if any, with its frame.
#[expect(
    clippy::unreachable,
    reason = "a replaying run holds its replayer and the peeked frame"
)]
pub(crate) fn refund_due(group: Group) -> Option<(format::Credit, Frame)> {
    if !group.due_before_turn() {
        return None;
    }
    let pump = hirsel_rt_kernel::recording::group::binding();
    replaying(Some(group), |live| {
        if !take_at(live, pump) {
            return None;
        }
        let events = live.schedule.events;
        let credit = match live.side.replay()?.peek() {
            Ok(Frame::Take { body, .. }) => match body.arrival() {
                Arrival::Refund(credit) => credit,
                _ => return None,
            },
            _ => unreachable!("take_at checked the frame"),
        };
        if live.side.replay_ref()?.closes.has_unmatched() {
            let own = super::stream(live);
            let mut objects: Vec<u64> = super::conns(|c| {
                c.values()
                    .filter(|e| e.stream == own && !e.stand_in)
                    .map(|e| e.ordinal)
                    .collect()
            });
            objects.extend(live.takes.clients.values().copied());
            objects.extend(live.takes.posted_publishers.values().copied());
            objects.extend(
                live.takes
                    .posted_readers
                    .values()
                    .flat_map(|v| v.iter().copied()),
            );
            let created = live.objects.len() as u64;
            let rep = live.side.replay_ref()?;
            if rep
                .closes
                .unmatched_before(rep.taken + 1, created, &objects)
            {
                return None;
            }
        }
        let rep = live.side.replay()?;
        let Ok(frame) = rep.next() else {
            unreachable!("the peeked TAKE")
        };
        live.schedule.last = events;
        Some((credit, frame))
    })
    .flatten()
}

/// End the replay `Diverged(Take)` for a refund `TAKE` that could not apply.
pub(crate) fn refund_mismatch(group: Group, frame: &Frame, why: &'static str) {
    replaying(Some(group), |live| {
        let Some(rep) = live.side.replay() else {
            return;
        };
        let fault = rep.compared(Mismatch::Take, frame, format_args!("{why}"));
        live.stop_replay(fault);
    });
}
