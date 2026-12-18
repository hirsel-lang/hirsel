//! Stage intervals, entity membership, Unit states and time, counters and drop gaps of
//! the profiling runtime, and the non-overlapping summaries derived from them.
use std::collections::{BTreeMap, HashMap};

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::path::Path;

use hirsel_observation_format::{
    Counter, Edge, Entity, GapCause, Kind, MarkReason, Stage, UnitCause, UnitState,
};
use rusqlite::Connection;

use crate::profile::{Result, Timestamp, Unsigned};

type EntityKey = (Entity, u64);

pub(crate) enum JoinRecord {
    Mark {
        stage: Stage,
        edge: Edge,
        entity: EntityKey,
        width: u64,
        bytes: u64,
        reason: MarkReason,
    },
    Link {
        member: EntityKey,
        container: EntityKey,
    },
    UnitState {
        unit: u64,
        state: UnitState,
        cause: UnitCause,
        pending: u64,
    },
    UnitTime {
        unit: u64,
        state: UnitState,
        cause: UnitCause,
        ns: u64,
        entries: u64,
    },
    Counter {
        counter: Counter,
        entity: EntityKey,
        value: u64,
    },
    Gap {
        sequence: u64,
        category: &'static str,
        cause: GapCause,
        count: u64,
        first: u64,
        last: u64,
    },
}

fn code<T>(decode: fn(u64) -> Option<T>, value: u64, what: &str) -> Result<T> {
    decode(value).ok_or_else(|| format!("invalid observed {what} {value}").into())
}

fn entity(kind: u64, id: u64) -> Result<EntityKey> {
    Ok((code(Entity::from_wire, kind, "entity")?, id))
}

impl JoinRecord {
    pub(crate) fn decode(kind: Kind, words: &[u64], sequence: u64) -> Result<Option<Self>> {
        Ok(Some(match (kind, words) {
            (Kind::Mark, &[stage, edge, kind, id, width, bytes, reason]) => Self::Mark {
                stage: code(Stage::from_wire, stage, "stage")?,
                edge: code(Edge::from_wire, edge, "stage edge")?,
                entity: entity(kind, id)?,
                width,
                bytes,
                reason: code(MarkReason::from_wire, reason, "stage reason")?,
            },
            (Kind::Link, &[member, id, container, of]) => Self::Link {
                member: entity(member, id)?,
                container: entity(container, of)?,
            },
            (Kind::UnitState, &[unit, state, cause, pending]) => Self::UnitState {
                unit,
                state: code(UnitState::from_wire, state, "unit state")?,
                cause: code(UnitCause::from_wire, cause, "unit cause")?,
                pending,
            },
            (Kind::UnitTime, &[unit, state, cause, ns, entries]) => Self::UnitTime {
                unit,
                state: code(UnitState::from_wire, state, "unit state").and_then(
                    |state| match state {
                        UnitState::Idle => Err("invalid observed unit time state idle".into()),
                        state => Ok(state),
                    },
                )?,
                cause: code(UnitCause::from_wire, cause, "unit cause")?,
                ns,
                entries,
            },
            (Kind::Counter, &[counter, kind, id, value]) => Self::Counter {
                counter: code(Counter::from_wire, counter, "counter")?,
                entity: entity(kind, id)?,
                value,
            },
            (Kind::Gap, &[cause, count, first, last, tag]) => {
                let category = match u16::try_from(tag).ok().and_then(Kind::from_wire) {
                    Some(Kind::Task) => "tasks",
                    Some(Kind::Mark) => "mark",
                    Some(Kind::Link) => "link",
                    Some(Kind::UnitState) => "unit",
                    Some(Kind::Counter) => "counter",
                    Some(Kind::Wake) => "wake",
                    Some(Kind::Alloc) => "memory",
                    Some(Kind::CpuSample) => "cpu",
                    _ => return Err("invalid runtime gap category".into()),
                };
                if count == 0 || first > last {
                    return Err("invalid runtime gap window".into());
                }
                Self::Gap {
                    sequence,
                    category,
                    cause: code(GapCause::from_wire, cause, "gap cause")?,
                    count,
                    first,
                    last,
                }
            }
            (
                Kind::Mark
                | Kind::Link
                | Kind::UnitState
                | Kind::Counter
                | Kind::Gap
                | Kind::UnitTime,
                _,
            ) => {
                return Err(format!(
                    "invalid runtime observation payload for kind {}",
                    kind as u16
                )
                .into());
            }
            _ => return Ok(None),
        }))
    }
}

struct Interval {
    id: i64,
    stage: String,
    start: u64,
    end: u64,
}

pub(crate) struct Joins<'a> {
    db: &'a Connection,
    closed: BufWriter<File>,
    stages: HashMap<&'static str, Stage>,
    begin: rusqlite::Statement<'a>,
    reopen: rusqlite::Statement<'a>,
    end: rusqlite::Statement<'a>,
    link: rusqlite::Statement<'a>,
    unit_end: rusqlite::Statement<'a>,
    unit_start: rusqlite::Statement<'a>,
    counter: rusqlite::Statement<'a>,
    gap: rusqlite::Statement<'a>,
    open: HashMap<(Stage, EntityKey), (i64, u64)>,
    units: HashMap<u64, (i64, u64)>,
    /// The latest cumulative total per unit, state and cause: ts, tid, ns
    /// and entries.
    unit_times: BTreeMap<(u64, UnitState, UnitCause), (u64, u32, u64, u64)>,
}

fn reason(reason: MarkReason) -> Option<&'static str> {
    (reason != MarkReason::None).then(|| reason.name())
}

impl<'a> Joins<'a> {
    pub(crate) fn new(db: &'a Connection) -> Result<Self> {
        let directory = db
            .path()
            .and_then(|path| Path::new(path).parent())
            .unwrap_or(Path::new("."));
        Ok(Self {
            db,
            open: HashMap::new(),
            units: HashMap::new(),
            unit_times: BTreeMap::new(),
            // The interval ID orders begins. Span IDs must follow closing edges, including ties.
            closed: BufWriter::new(tempfile::tempfile_in(directory)?),
            stages: HashMap::new(),
            begin: db.prepare(
                "INSERT INTO stage_interval(stage,entity_kind,entity_id,begin_tid,end_tid,
                 start_ns,end_ns,duration_ns,width,bytes,reason,boundary)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            )?,
            reopen: db.prepare("UPDATE stage_interval SET boundary='reopened' WHERE id=?1")?,
            end: db.prepare(
                "UPDATE stage_interval SET end_tid=?2,end_ns=?3,duration_ns=?4,width=?5,
                 bytes=?6,reason=?7,boundary=NULL WHERE id=?1",
            )?,
            link: db.prepare(
                "INSERT INTO entity_link(member_kind,member_id,container_kind,container_id,ts_ns)
                 VALUES (?1,?2,?3,?4,?5) ON CONFLICT DO NOTHING",
            )?,
            unit_end: db
                .prepare("UPDATE unit_state_slice SET end_ns=?2,duration_ns=?3 WHERE id=?1")?,
            unit_start: db.prepare(
                "INSERT INTO unit_state_slice(unit_id,tid,state,cause,pending,start_ns)
                 VALUES (?1,?2,?3,?4,?5,?6)",
            )?,
            counter: db.prepare(
                "INSERT INTO runtime_counter(tid,ts_ns,counter,entity_kind,entity_id,value)
                 VALUES (?1,?2,?3,?4,?5,?6)",
            )?,
            gap: db.prepare(
                "INSERT INTO runtime_gap(tid,cause,count,first_ns,last_ns,sequence,category)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)",
            )?,
        })
    }

    pub(crate) fn record(&mut self, ts: u64, tid: u32, record: &JoinRecord) -> Result<()> {
        let time = Timestamp(ts);
        match *record {
            JoinRecord::Mark {
                stage,
                edge,
                entity: key @ (kind, id),
                width,
                bytes,
                reason: why,
            } => {
                self.stages.insert(stage.name(), stage);
                let mut insert = |begin: Option<u32>,
                                  end: Option<u32>,
                                  start: Option<Timestamp>,
                                  stop: Option<Timestamp>,
                                  boundary: Option<&str>| {
                    self.begin
                        .execute(rusqlite::params![
                            stage.name(),
                            kind.name(),
                            Unsigned(id),
                            begin,
                            end,
                            start,
                            stop,
                            (start.is_some() && stop.is_some()).then_some(Unsigned(0)),
                            Unsigned(width),
                            Unsigned(bytes),
                            reason(why),
                            boundary
                        ])
                        .map(|_| self.db.last_insert_rowid())
                };
                match edge {
                    Edge::Point => {
                        let id = insert(Some(tid), Some(tid), Some(time), Some(time), None)?;
                        if stage == Stage::Request && kind == Entity::Request {
                            self.closed.write_all(&id.to_le_bytes())?;
                        }
                    }
                    Edge::Begin => {
                        if let Some((previous, _)) = self.open.remove(&(stage, key)) {
                            self.reopen.execute([previous])?;
                        }
                        let id = insert(Some(tid), None, Some(time), None, Some("open"))?;
                        self.open.insert((stage, key), (id, ts));
                    }
                    Edge::End => match self.open.remove(&(stage, key)) {
                        Some((id, start)) => {
                            self.end.execute(rusqlite::params![
                                id,
                                tid,
                                time,
                                Unsigned(ts - start),
                                Unsigned(width),
                                Unsigned(bytes),
                                reason(why)
                            ])?;
                            if stage == Stage::Request && kind == Entity::Request {
                                self.closed.write_all(&id.to_le_bytes())?;
                            }
                        }
                        None => {
                            insert(None, Some(tid), None, Some(time), Some("missing_begin"))?;
                        }
                    },
                }
            }
            JoinRecord::Link { member, container } => {
                self.link.execute((
                    member.0.name(),
                    Unsigned(member.1),
                    container.0.name(),
                    Unsigned(container.1),
                    time,
                ))?;
            }
            JoinRecord::UnitState {
                unit,
                state,
                cause,
                pending,
            } => {
                if let Some((previous, start)) = self.units.remove(&unit) {
                    self.unit_end
                        .execute((previous, time, Unsigned(ts - start)))?;
                }
                if state != UnitState::Ended {
                    self.unit_start.execute((
                        Unsigned(unit),
                        tid,
                        state.name(),
                        (cause != UnitCause::None).then(|| cause.name()),
                        Unsigned(pending),
                        time,
                    ))?;
                    self.units.insert(unit, (self.db.last_insert_rowid(), ts));
                }
            }
            JoinRecord::UnitTime {
                unit,
                state,
                cause,
                ns,
                entries,
            } => {
                self.unit_times
                    .insert((unit, state, cause), (ts, tid, ns, entries));
            }
            JoinRecord::Counter {
                counter,
                entity: (kind, id),
                value,
            } => {
                self.counter.execute((
                    tid,
                    time,
                    counter.name(),
                    kind.name(),
                    Unsigned(id),
                    Unsigned(value),
                ))?;
            }
            JoinRecord::Gap {
                sequence,
                category,
                cause,
                count,
                first,
                last,
            } => {
                self.gap.execute((
                    tid,
                    cause.name(),
                    Unsigned(count),
                    Timestamp(first),
                    Timestamp(last),
                    super::observation::writer_id(sequence)?,
                    category,
                ))?;
            }
        }
        Ok(())
    }

    /// Busy time per stage as the union of its closed intervals, and each
    /// request's lifetime split among the intervals of the entities it joins.
    pub(crate) fn finish(self) -> Result<()> {
        let db = self.db;
        for (&(unit, state, cause), &(ts, tid, ns, entries)) in &self.unit_times {
            db.execute(
                "INSERT INTO unit_time(unit_id,state,cause,ns,entries,tid,ts_ns)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)",
                rusqlite::params![
                    Unsigned(unit),
                    state.name(),
                    (cause != UnitCause::None).then(|| cause.name()),
                    Unsigned(ns),
                    Unsigned(entries),
                    tid,
                    Timestamp(ts)
                ],
            )?;
        }
        let Self {
            closed,
            stages,
            open,
            units,
            unit_times,
            ..
        } = self;
        drop((open, units, unit_times));
        stage_totals(db, &stages)?;
        db.execute_batch(
            "UPDATE unit_state_slice SET end_ns=NULL,duration_ns=NULL
            WHERE EXISTS(SELECT 1 FROM runtime_gap g WHERE g.category='unit'
            AND g.first_ns<=unit_state_slice.end_ns AND g.last_ns>=unit_state_slice.start_ns)",
        )?;
        request_spans(db, closed.into_inner().map_err(|e| e.into_error())?)
    }
}

#[derive(Default)]
struct Busy {
    through: u64,
    duration: u64,
    intervals: i64,
    items: u64,
    bytes: u64,
}

fn stage_totals(db: &Connection, codes: &HashMap<&str, Stage>) -> Result<()> {
    // IDs follow the sorted begin (or point) edge. A gap can be reported
    // after either edge, and its endpoints count as possible lost marks.
    let mut gaps = db.prepare(
        "SELECT first_ns,last_ns FROM runtime_gap WHERE category='mark' ORDER BY first_ns",
    )?;
    let mut gaps = gaps.query_map([], |r| {
        Ok((r.get::<_, Timestamp>(0)?.0, r.get::<_, Timestamp>(1)?.0))
    })?;
    let mut gap = gaps.next().transpose()?;
    let mut invalidate =
        db.prepare("UPDATE stage_interval SET duration_ns=NULL,boundary='gap' WHERE id=?1")?;
    let mut stages = BTreeMap::<Stage, Busy>::new();
    let mut first = u64::MAX;
    let mut last = 0;
    let mut scan = db.prepare(
        "SELECT id,stage,start_ns,end_ns,width,bytes FROM stage_interval
         WHERE boundary IS NULL ORDER BY id",
    )?;
    let mut rows = scan.query([])?;
    while let Some(row) = rows.next()? {
        let start = row.get::<_, Timestamp>(2)?.0;
        let end = row.get::<_, Timestamp>(3)?.0;
        while gap.is_some_and(|(_, hi)| hi < start) {
            gap = gaps.next().transpose()?;
        }
        if start < end && gap.is_some_and(|(lo, _)| lo <= end) {
            invalidate.execute([row.get::<_, i64>(0)?])?;
            continue;
        }
        first = first.min(start);
        last = last.max(end);
        let name = row.get_ref(1)?.as_str()?;
        let stage = stages.entry(codes[name]).or_default();
        stage.duration += end.saturating_sub(stage.through.max(start));
        stage.through = stage.through.max(end);
        stage.intervals += 1;
        stage.items += row.get::<_, Unsigned>(4)?.0;
        stage.bytes += row.get::<_, Unsigned>(5)?.0;
    }
    for (code, stage) in stages {
        db.execute(
            "INSERT INTO stage_busy(stage,busy_ns,intervals,items,bytes) VALUES (?1,?2,?3,?4,?5)",
            (
                code.name(),
                Unsigned(stage.duration),
                stage.intervals,
                Unsigned(stage.items),
                Unsigned(stage.bytes),
            ),
        )?;
    }
    db.execute(
        "INSERT INTO run_meta VALUES ('join_window_ns', ?1)",
        [Unsigned(last.saturating_sub(first))],
    )?;
    Ok(())
}

fn request_spans(db: &Connection, mut closed: File) -> Result<()> {
    let first_loss: Option<Timestamp> = db.query_row(
        "SELECT min(first_ns) FROM runtime_gap WHERE category='link'",
        [],
        |r| r.get(0),
    )?;
    let size = closed.stream_position()?;
    closed.rewind()?;
    let mut closed = BufReader::new(closed);
    let mut requests = db.prepare(
        "SELECT entity_id,start_ns,end_ns FROM stage_interval WHERE id=?1 AND boundary IS NULL",
    )?;
    // Only the root's direct members join from below. Follow containers
    // transitively, using UNION for cycles and the profile's two link indexes.
    let mut related = db.prepare(
        "WITH RECURSIVE related(kind,entity) AS (
           VALUES ('request',?1)
           UNION SELECT member_kind,member_id FROM entity_link
                 WHERE container_kind='request' AND container_id=?1
           UNION SELECT l.container_kind,l.container_id FROM related r
                 CROSS JOIN entity_link l ON l.member_kind=r.kind AND l.member_id=r.entity
         )
         SELECT i.id,i.stage,i.start_ns,i.end_ns FROM related r
         CROSS JOIN stage_interval i ON i.entity_kind=r.kind AND i.entity_id=r.entity
         WHERE i.boundary IS NULL AND i.id<>?2 AND i.start_ns<?3 AND i.end_ns>?4",
    )?;
    let mut insert = db.prepare(
        "INSERT INTO request_stage_span(request_id,stage,interval_id,start_ns,end_ns,duration_ns)
         VALUES (?1,?2,?3,?4,?5,?6)",
    )?;

    let mut covering = Vec::new();
    let mut points = Vec::new();
    for _ in (0..size).step_by(size_of::<i64>()) {
        let mut bytes = [0; size_of::<i64>()];
        closed.read_exact(&mut bytes)?;
        let id = i64::from_le_bytes(bytes);
        let mut request = requests.query([id])?;
        let Some(row) = request.next()? else { continue };
        let root = row.get::<_, Unsigned>(0)?;
        let Timestamp(lo) = row.get(1)?;
        let Timestamp(hi) = row.get(2)?;
        if lo == hi || first_loss.is_some_and(|ts| ts.0 <= hi) {
            continue;
        }
        covering.clear();
        points.clear();
        points.extend([lo, hi]);
        let mut intervals = related.query((root, id, Timestamp(hi), Timestamp(lo)))?;
        while let Some(r) = intervals.next()? {
            let start = r.get::<_, Timestamp>(2)?.0;
            let end = r.get::<_, Timestamp>(3)?.0;
            points.extend([start.max(lo), end.min(hi)]);
            covering.push(Interval {
                id: r.get(0)?,
                stage: r.get(1)?,
                start,
                end,
            });
        }
        points.sort_unstable();
        points.dedup();
        let mut spans: Vec<(Option<&Interval>, u64, u64)> = Vec::new();
        for pair in points.windows(2) {
            let (start, end) = (pair[0], pair[1]);
            let owner = covering
                .iter()
                .filter(|i| i.start <= start && end <= i.end)
                .max_by_key(|i| (i.start, std::cmp::Reverse(i.end), i.id));
            match spans.last_mut() {
                Some((last, _, stop)) if last.map(|i| i.id) == owner.map(|i| i.id) => *stop = end,
                _ => spans.push((owner, start, end)),
            }
        }
        for (owner, start, end) in spans {
            insert.execute(rusqlite::params![
                root,
                owner.map_or("unattributed", |i| i.stage.as_str()),
                owner.map(|i| i.id),
                Timestamp(start),
                Timestamp(end),
                Unsigned(end - start)
            ])?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "joins_tests.rs"]
mod tests;
