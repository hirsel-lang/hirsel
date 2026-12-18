//! Reconstruct runtime observations by monotonic time. Producers drain
//! independently, so the file's chunk order is not a scheduling order.
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use hirsel_observation_format::{HEADER_BYTES, Kind, MAGIC, payload_bytes};
use rusqlite::{Connection, params};

use crate::joins::{JoinRecord, Joins};
use crate::memory::{MemoryEvent, MemoryImport};
use crate::profile::{Result, Timestamp, Unsigned};
use crate::record::parse_mappings;

mod evidence;
pub(super) use evidence::writer_id;
use evidence::{Evidence, Snapshot};
mod runs;
use runs::{DEFAULT_MAX_FANIN, DEFAULT_RUN_BUDGET_BYTES, RunWriter, SortedRuns};

type Task = (u64, u64);

pub(crate) enum RecordKind {
    Task {
        task: Task,
        parent: Task,
    },
    State {
        task: Task,
        state: &'static str,
        reason: Option<&'static str>,
        object: u64,
    },
    /// A worker index beyond the signed range is a thread outside the pool.
    DispatchBegin {
        task: Task,
        worker: Option<i64>,
    },
    DispatchEnd {
        task: Task,
        worker: Option<i64>,
    },
    Wake {
        task: Task,
        source: &'static str,
        from: Task,
        object: u64,
    },
    HostBegin {
        task: Task,
        site: u64,
    },
    HostEnd {
        task: Task,
        site: u64,
    },
    IoBegin {
        token: u64,
        task: Task,
        operation: u8,
        site: u64,
    },
    IoCallback {
        token: u64,
        phase: usize,
        elapsed: u64,
    },
    IoPending {
        token: u64,
        elapsed: u64,
    },
    IoEnd {
        token: u64,
        bytes: u64,
        tag: u8,
        code: u32,
        status: u8,
    },
    Mapping(Vec<u8>),
    CpuSample {
        tid: u32,
        period: u64,
        truncated: bool,
        pcs: Vec<u64>,
    },
    /// The loaded-code frames of the sample before it on the same thread: each
    /// frame's index in the sample's addresses, its offset in its image's text
    /// and the first 16 bytes of the image's module digest (PACK-9).
    CodeFrames {
        tid: u32,
        frames: Vec<(u32, u32, [u8; 16])>,
    },
    Memory {
        event: MemoryEvent,
        stack: Vec<u8>,
    },
    Join(JoinRecord),
    End(Coverage),
    Snapshot(Snapshot),
    Loss {
        evicted: u64,
        attempts: u64,
        retired: bool,
        lost: u64,
        memory_emitted: u64,
    },
}

impl RecordKind {
    fn decode_parts(
        sequence: u64,
        wire: u16,
        words: &[u64],
        bytes_len: usize,
        bytes: Option<Vec<u8>>,
    ) -> Result<Self> {
        let kind = Kind::from_wire(wire)
            .ok_or_else(|| format!("unassigned runtime observation kind {wire} in HIRSOBS5"))?;
        let bytes_empty = bytes_len == 0;
        if bytes_empty && let Some(join) = JoinRecord::decode(kind, words, sequence)? {
            return Ok(Self::Join(join));
        }
        let record = match (kind, words, bytes_empty) {
            (Kind::Task, &[unit, task, parent_unit, parent_task], true) => Self::Task {
                task: (unit, task),
                parent: (parent_unit, parent_task),
            },
            (Kind::State, &[unit, task, state, reason, object], true) => {
                const STATES: &[&str] = &["ready", "running", "waiting", "provider", "ended"];
                const REASONS: &[Option<&str>] = &[
                    None,
                    Some("channel_recv"),
                    Some("channel_send"),
                    Some("join"),
                    Some("timer"),
                    Some("provider_io"),
                    Some("step_slice"),
                ];
                Self::State {
                    task: (unit, task),
                    state: STATES
                        .get(usize::try_from(state)?)
                        .ok_or("invalid observed task state")?,
                    reason: *REASONS
                        .get(usize::try_from(reason)?)
                        .ok_or("invalid observed wait reason")?,
                    object,
                }
            }
            (Kind::DispatchBegin, &[unit, task, worker], true) => Self::DispatchBegin {
                task: (unit, task),
                worker: i64::try_from(worker).ok(),
            },
            (Kind::DispatchEnd, &[unit, task, worker], true) => Self::DispatchEnd {
                task: (unit, task),
                worker: i64::try_from(worker).ok(),
            },
            (Kind::Wake, &[unit, task, source, source_unit, source_task, object], true) => {
                const SOURCES: &[&str] = &["", "task", "timer", "net", "cancel", "unknown"];
                Self::Wake {
                    task: (unit, task),
                    source: SOURCES
                        .get(usize::try_from(source)?)
                        .filter(|s| !s.is_empty())
                        .ok_or("invalid observed wake source")?,
                    from: (source_unit, source_task),
                    object,
                }
            }
            (Kind::HostBegin, &[unit, task, site], true) => Self::HostBegin {
                task: (unit, task),
                site,
            },
            (Kind::HostEnd, &[unit, task, site], true) => Self::HostEnd {
                task: (unit, task),
                site,
            },
            (Kind::IoBegin, &[token, unit, task, operation, site], true) => Self::IoBegin {
                token,
                task: (unit, task),
                operation: u8::try_from(operation)?,
                site,
            },
            (Kind::IoCallback, &[token, phase @ 1..=5, elapsed], true) => Self::IoCallback {
                token,
                phase: (phase - 1) as usize,
                elapsed,
            },
            (Kind::IoCallback, &[_, _, _], true) => {
                return Err("invalid observed callback phase".into());
            }
            (Kind::IoPending, &[token, elapsed], true) => Self::IoPending { token, elapsed },
            (Kind::IoEnd, &[token, bytes, tag, code, status], true) => Self::IoEnd {
                token,
                bytes,
                tag: u8::try_from(tag)?,
                code: u32::try_from(code)?,
                status: u8::try_from(status)?,
            },
            (Kind::Mapping, [], _) => Self::Mapping(bytes.unwrap_or_default()),
            (Kind::CpuSample, &[tid, period, flags @ 0..=1, ref pcs @ ..], true)
                if !pcs.is_empty() =>
            {
                Self::CpuSample {
                    tid: u32::try_from(tid)?,
                    period,
                    truncated: flags == 1,
                    pcs: pcs.to_vec(),
                }
            }
            (Kind::CodeFrames, &[tid, ref frames @ ..], true)
                if !frames.is_empty() && frames.len().is_multiple_of(4) =>
            {
                Self::CodeFrames {
                    tid: u32::try_from(tid)?,
                    frames: frames
                        .chunks_exact(4)
                        .map(|frame| {
                            let mut digest = [0; 16];
                            digest[..8].copy_from_slice(&frame[2].to_le_bytes());
                            digest[8..].copy_from_slice(&frame[3].to_le_bytes());
                            Ok((u32::try_from(frame[0])?, u32::try_from(frame[1])?, digest))
                        })
                        .collect::<Result<_>>()?,
                }
            }
            (
                Kind::Alloc
                | Kind::Peak
                | Kind::BudgetScope
                | Kind::ScopeStack
                | Kind::MemoryMeta
                | Kind::SlackMember,
                _,
                _,
            )
            | (Kind::ResidentSnapshot | Kind::ResidentMember, _, true) => Self::Memory {
                event: MemoryEvent::decode(kind, words)?,
                stack: bytes.unwrap_or_default(),
            },
            (Kind::End, &[expected, tasks @ 0..=1, memory @ 0..=1], true) => Self::End(Coverage {
                expected,
                tasks: tasks == 1,
                memory: memory == 1,
            }),
            (Kind::Loss, &[lost, memory_emitted, evicted, attempts, retired @ 0..=1], true) => {
                Self::Loss {
                    lost,
                    memory_emitted,
                    evicted,
                    attempts,
                    retired: retired == 1,
                }
            }
            (Kind::Snapshot, _, true) => Self::Snapshot(Snapshot::decode(words)?),
            (Kind::End | Kind::Loss | Kind::Snapshot, _, _) => {
                return Err("invalid runtime observation footer".into());
            }
            (
                Kind::Task
                | Kind::State
                | Kind::DispatchBegin
                | Kind::DispatchEnd
                | Kind::Wake
                | Kind::HostBegin
                | Kind::HostEnd
                | Kind::IoBegin
                | Kind::IoCallback
                | Kind::IoPending
                | Kind::IoEnd
                | Kind::Mapping
                | Kind::CpuSample
                | Kind::CodeFrames
                | Kind::ResidentSnapshot
                | Kind::ResidentMember
                | Kind::Mark
                | Kind::Link
                | Kind::UnitState
                | Kind::Counter
                | Kind::Gap
                | Kind::UnitTime,
                _,
                _,
            ) => {
                return Err(format!("invalid runtime observation payload for kind {wire}").into());
            }
        };
        Ok(record)
    }
}

pub(crate) struct Record {
    sequence: u64,
    pub ts: u64,
    pub tid: u32,
    pub kind: RecordKind,
}

#[derive(Clone, Copy)]
pub(crate) struct Coverage {
    expected: u64,
    tasks: bool,
    memory: bool,
}

pub(crate) struct ImportOptions {
    pub seed_mappings: bool,
    pub runtime_samples: bool,
    pub memory: Option<(crate::MemMode, bool, hirsel_core_ids::prof_settings::Memory)>,
    pub tasks: bool,
}

pub(crate) struct Observation {
    runs: SortedRuns,
    evidence: Evidence,
    coverage: Option<Coverage>,
    runtime_events: u64,
    has_mappings: bool,
    pub lost: u64,
    pub memory_emitted: u64,
    pub complete: bool,
}

impl Observation {
    pub(crate) fn read(path: &Path) -> Result<Self> {
        Self::read_with_budget(path, DEFAULT_RUN_BUDGET_BYTES, DEFAULT_MAX_FANIN)
    }

    pub(crate) fn read_with_budget(
        path: &Path,
        budget_bytes: usize,
        max_fanin: usize,
    ) -> Result<Self> {
        let mut file = BufReader::with_capacity(64 * 1024, File::open(path)?);
        let mut magic = [0; 8];
        file.read_exact(&mut magic)?;
        if magic != MAGIC {
            return Err("unsupported runtime observation header, expected HIRSOBS5".into());
        }
        // Keep the external sort with the capture. A process temp directory
        // backed by shared memory would charge every spill to the heap budget.
        let directory = path.parent().filter(|dir| !dir.as_os_str().is_empty());
        let mut writer =
            RunWriter::new(budget_bytes, max_fanin, directory.unwrap_or(Path::new(".")));
        let mut evidence = Evidence::default();
        let mut runtime_events = 0u64;
        let mut has_mappings = false;
        let mut lost = 0u64;
        let mut memory_emitted = 0u64;
        let mut complete = false;
        let mut coverage = None;
        let mut seq = 0u64;
        let mut header = [0u8; HEADER_BYTES];
        let mut payload = Vec::new();
        let mut words_buf = Vec::new();
        loop {
            if !read_record_part(&mut file, &mut header)? {
                break;
            }
            let ts = u64::from_le_bytes(header[..8].try_into()?);
            let tid = u32::from_le_bytes(header[8..12].try_into()?);
            let kind = u16::from_le_bytes(header[12..14].try_into()?);
            let words_len = usize::from(u16::from_le_bytes(header[14..16].try_into()?));
            let bytes_len = u32::from_le_bytes(header[16..20].try_into()?) as usize;
            let size = payload_bytes(words_len, bytes_len)
                .ok_or("invalid runtime observation record length")?;
            payload.resize(size, 0);
            if !read_record_part(&mut file, &mut payload)? {
                break;
            }
            decode_words(&payload[..words_len * 8], &mut words_buf);
            let sequence = u64::from_le_bytes(header[20..].try_into()?);
            match RecordKind::decode_parts(sequence, kind, &words_buf, bytes_len, None)? {
                RecordKind::End(meta) => {
                    if sequence != u64::MAX || tid != 0 {
                        return Err("invalid runtime end identity".into());
                    }
                    coverage = Some(meta);
                    evidence.validate(meta)?;
                    if file.read(&mut [0])? != 0 {
                        return Err("data after runtime observation end".into());
                    }
                    complete = true;
                    break;
                }
                RecordKind::Snapshot(mut snapshot) => {
                    if seq != 0
                        || evidence.snapshot.is_some()
                        || !evidence.order.is_empty()
                        || sequence != u64::MAX
                        || tid != 0
                    {
                        return Err("misplaced rolling snapshot header".into());
                    }
                    snapshot.at = ts;
                    evidence.snapshot = Some(snapshot);
                }
                RecordKind::Loss {
                    evicted,
                    attempts,
                    retired,
                    lost: worker_lost,
                    memory_emitted: worker_mem,
                } => {
                    lost = lost
                        .checked_add(worker_lost)
                        .ok_or("runtime loss count overflows")?;
                    memory_emitted = memory_emitted
                        .checked_add(worker_mem)
                        .ok_or("runtime memory record count overflows")?;
                    evidence.footer(
                        sequence,
                        tid,
                        ts,
                        [worker_lost, worker_mem, evicted, attempts],
                        retired,
                    )?;
                }
                decoded => {
                    evidence.observe(sequence, tid, ts, &decoded)?;
                    has_mappings |= matches!(decoded, RecordKind::Mapping(_));
                    if !matches!(
                        decoded,
                        RecordKind::Mapping(_)
                            | RecordKind::CpuSample { .. }
                            | RecordKind::CodeFrames { .. }
                            | RecordKind::Join(JoinRecord::Gap { .. })
                    ) {
                        runtime_events += 1;
                    }
                    writer.push(ts, seq, &header, &payload)?;
                    seq += 1;
                }
            }
        }
        if evidence.snapshot.is_some() && !complete {
            return Err("interrupted rolling snapshot".into());
        }
        Ok(Self {
            runs: writer.finish()?,
            coverage,
            evidence,
            runtime_events,
            has_mappings,
            lost,
            memory_emitted,
            complete,
        })
    }

    #[cfg(test)]
    pub(crate) fn spill_stats(&self) -> (usize, usize) {
        self.runs.spill_stats()
    }

    #[cfg(test)]
    pub(crate) fn collect_records(&self) -> Result<Vec<Record>> {
        let mut records = Vec::new();
        self.for_each_record(|record| {
            records.push(record);
            Ok(())
        })?;
        Ok(records)
    }

    pub(crate) fn for_each_record(
        &self,
        mut visit: impl FnMut(Record) -> Result<()>,
    ) -> Result<()> {
        let mut words_buf = Vec::new();
        self.runs.for_each_raw(|header, payload| {
            let ts = u64::from_le_bytes(header[..8].try_into()?);
            let tid = u32::from_le_bytes(header[8..12].try_into()?);
            let kind = u16::from_le_bytes(header[12..14].try_into()?);
            let words_len = usize::from(u16::from_le_bytes(header[14..16].try_into()?));
            let bytes_len = u32::from_le_bytes(header[16..20].try_into()?) as usize;
            let word_bytes = words_len * 8;
            decode_words(&payload[..word_bytes], &mut words_buf);
            let bytes = (bytes_len != 0).then(|| payload[word_bytes..].to_vec());
            let sequence = u64::from_le_bytes(header[20..].try_into()?);
            let kind = RecordKind::decode_parts(sequence, kind, &words_buf, bytes_len, bytes)?;
            visit(Record {
                sequence,
                ts,
                tid,
                kind,
            })
        })
    }

    fn seed_mappings(&self, import: &mut crate::import::Import<'_>) -> Result<()> {
        if !self.has_mappings {
            return Ok(());
        }
        let mut first_ts = None;
        let mut bytes = Vec::new();
        self.runs.for_each_raw(|header, payload| {
            let kind = u16::from_le_bytes(header[12..14].try_into()?);
            if kind == Kind::Mapping as u16 {
                let ts = u64::from_le_bytes(header[..8].try_into()?);
                first_ts.get_or_insert(ts);
                bytes.extend_from_slice(payload);
                bytes.push(b'\n');
            }
            Ok(())
        })?;
        if let Some(time) = first_ts {
            import.initialize(Vec::new(), parse_mappings(&bytes)?, time)?;
        }
        Ok(())
    }

    pub(crate) fn import_into(
        self,
        import: &mut crate::import::Import<'_>,
        options: ImportOptions,
    ) -> Result<()> {
        if options.seed_mappings {
            self.seed_mappings(import)?;
        }
        let db = import.db();
        self.store_loss_footers(db)?;
        let mut memory_state = if let Some((mode, live, policy)) = options.memory {
            use hirsel_core_ids::prof_settings as fields;
            let mut setting = db.prepare("INSERT INTO run_meta VALUES (?1, ?2)")?;
            setting.execute((fields::MEM_ENTRIES.key, Unsigned(policy.mem_entries)))?;
            if live {
                setting.execute((fields::RSS_MS.key, Unsigned(policy.rss_ms)))?;
            } else {
                setting.execute((fields::NEAR_MISSES.key, Unsigned(policy.near_misses)))?;
                setting.execute((fields::THRESHOLD.key, Unsigned(policy.threshold)))?;
            }
            drop(setting);
            Some((
                mode,
                live,
                MemoryImport::default(),
                import.unknown_callsite()?,
            ))
        } else {
            None
        };
        let mut runtime = Import::new(db)?;
        let mut joins = Joins::new(db)?;
        let replay_memory = memory_state.as_ref().is_some_and(|&(_, live, _, _)| !live);
        let mut pending_maps: Option<(u64, Vec<u8>)> = None;

        self.for_each_record(|record| {
            if let Some((map_ts, _)) = pending_maps.as_ref()
                && !(matches!(record.kind, RecordKind::Mapping(_)) && record.ts == *map_ts)
            {
                let (map_ts, maps) = pending_maps.take().unwrap();
                import.close_mappings(map_ts)?;
                import.initialize(Vec::new(), parse_mappings(&maps)?, map_ts)?;
            }
            match &record.kind {
                RecordKind::Mapping(line) if replay_memory => {
                    let (_, maps) = pending_maps.get_or_insert_with(|| (record.ts, Vec::new()));
                    maps.extend_from_slice(line);
                    maps.push(b'\n');
                }
                RecordKind::CpuSample {
                    tid,
                    period,
                    truncated,
                    pcs,
                } if options.runtime_samples => {
                    import.walked(*tid, record.ts, *period, pcs, *truncated)?;
                }
                RecordKind::Memory { event, stack } => {
                    if let Some((_, _, memory, _)) = memory_state.as_mut() {
                        let site = if stack.is_empty() {
                            None
                        } else {
                            let (site, status) = import.memory_callsite(stack)?;
                            memory.stack(status);
                            Some(site)
                        };
                        memory.record(record.ts, event, site)?;
                    }
                }
                RecordKind::Join(join) => joins.record(record.ts, record.tid, join)?,
                _ => runtime.record(&record)?,
            }
            Ok(())
        })?;

        if let Some((map_ts, maps)) = pending_maps.take() {
            import.close_mappings(map_ts)?;
            import.initialize(Vec::new(), parse_mappings(&maps)?, map_ts)?;
        }
        if let Some((mode, live, memory, unknown)) = memory_state {
            memory.finish(
                db,
                mode.as_str(),
                db.query_row(
                    "SELECT coalesce(sum(count),0) FROM runtime_gap WHERE category='memory'",
                    [],
                    |row| row.get::<_, Unsigned>(0),
                )?
                .0,
                self.coverage
                    .filter(|meta| meta.expected == self.evidence.order.len() as u64)
                    .map(|_| self.memory_emitted),
                unknown,
                live,
            )?;
        }
        let totals = self.fold_evidence(db, Some((options.tasks, options.memory.is_some())))?;
        drop(self);
        runtime.finish(joins, totals)
    }

    pub(crate) fn store(&self, db: &Connection) -> Result<()> {
        self.store_loss_footers(db)?;
        let mut import = Import::new(db)?;
        let mut joins = Joins::new(db)?;
        self.for_each_record(|record| match &record.kind {
            RecordKind::Join(join) => joins.record(record.ts, record.tid, join),
            _ => import.record(&record),
        })?;
        import.finish(joins, self.fold_evidence(db, None)?)
    }

    fn fold_evidence(
        &self,
        db: &Connection,
        settings: Option<(bool, bool)>,
    ) -> Result<[(&'static str, u64); 3]> {
        if let Some(meta) = self.coverage {
            db.execute(
                "INSERT INTO run_meta VALUES ('runtime_workers_expected',?1)",
                [i64::try_from(meta.expected)?],
            )?;
        }
        if let Some((tasks, memory)) = self
            .coverage
            .map(|meta| (meta.tasks, meta.memory))
            .or(settings)
        {
            db.execute("INSERT INTO run_meta VALUES ('tasks_enabled',?1), ('joins_enabled',?1), ('memory_enabled',?2)", (tasks, memory))?;
        }
        self.evidence.store_meta(db)?;
        db.execute_batch(
            "INSERT INTO run_meta SELECT 'runtime_tasks_lost',coalesce(sum(count),0) FROM runtime_gap WHERE category IN ('tasks','wake') AND cause!='evicted';
             INSERT INTO run_meta SELECT 'runtime_joins_lost',coalesce(sum(count),0) FROM runtime_gap WHERE category IN ('mark','link','unit','counter') AND cause!='evicted';
             INSERT INTO run_meta SELECT 'runtime_memory_lost',coalesce(sum(count),0) FROM runtime_gap WHERE category='memory' AND cause!='evicted';
             INSERT INTO run_meta SELECT 'runtime_cpu_lost',coalesce(sum(count),0) FROM runtime_gap WHERE category='cpu' AND cause!='evicted';
             INSERT INTO run_meta SELECT 'open_waits',count(*) FROM task_slice
               WHERE state IN ('waiting','provider') AND end_ns IS NULL;"
        )?;
        Ok([
            ("runtime_events", self.runtime_events),
            ("runtime_events_lost", self.lost),
            ("runtime_trace_complete", u64::from(self.complete)),
        ])
    }

    pub(crate) fn store_loss_footers(&self, db: &Connection) -> Result<()> {
        self.evidence.store(db)
    }
}

fn decode_words(bytes: &[u8], out: &mut Vec<u64>) {
    out.clear();
    out.extend(
        bytes
            .chunks_exact(8)
            .map(|word| u64::from_le_bytes(word.try_into().unwrap())),
    );
}

fn read_record_part(input: &mut impl Read, bytes: &mut [u8]) -> std::io::Result<bool> {
    match input.read_exact(bytes) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn attribute_host_samples(db: &Connection) -> Result<()> {
    db.execute_batch(
        "UPDATE cpu_sample AS s SET host_stack_interval_id = (
             SELECT min(h.id) FROM host_stack_interval h JOIN thread t ON t.id = s.thread_id
             WHERE h.boundary IS NULL AND h.tid = t.tid AND s.ts_ns >= h.start_ns AND s.ts_ns < h.end_ns
             AND t.start_ns<=s.ts_ns AND (t.end_ns IS NULL OR t.end_ns>=s.ts_ns) HAVING count(*)=1
         ) WHERE s.stack_root = 'host';
         UPDATE cpu_sample SET task_id = (
             SELECT task_id FROM host_stack_interval WHERE id = cpu_sample.host_stack_interval_id
         ) WHERE host_stack_interval_id IS NOT NULL;
         UPDATE cpu_sample AS s SET task_id = (
             SELECT min(r.task_id) FROM task_slice r JOIN thread t ON t.id = s.thread_id
             WHERE r.boundary IS NULL AND r.state = 'running' AND r.tid = t.tid
               AND s.ts_ns >= r.start_ns AND s.ts_ns < r.end_ns
             AND t.start_ns<=s.ts_ns AND (t.end_ns IS NULL OR t.end_ns>=s.ts_ns) HAVING count(*)=1
         ) WHERE s.task_id IS NULL;",
    )?;
    Ok(())
}

#[derive(Default)]
struct Timing {
    callbacks: [u64; 5],
    pending: u64,
}

struct Import<'a> {
    insert_task: rusqlite::Statement<'a>,
    find_task: rusqlite::Statement<'a>,
    end_slice: rusqlite::Statement<'a>,
    start_task: rusqlite::Statement<'a>,
    end_task: rusqlite::Statement<'a>,
    state: rusqlite::Statement<'a>,
    dispatch: rusqlite::Statement<'a>,
    wake: rusqlite::Statement<'a>,
    host_begin: rusqlite::Statement<'a>,
    host_end: rusqlite::Statement<'a>,
    io_begin: rusqlite::Statement<'a>,
    io_end: rusqlite::Statement<'a>,
    set_timing: rusqlite::Statement<'a>,
    db: &'a Connection,
    // A late reference still resolves through the unique task key.
    last_task: Option<(Task, i64)>,
    // The most recent non-running scheduler state and the active dispatch
    // have different end points. Dispatch is paired on its actual OS thread.
    states: HashMap<Task, i64>,
    dispatches: HashMap<(Task, u64, Option<i64>), i64>,
    host: HashMap<u64, (i64, Task, u64)>,
    io: HashMap<u64, Timing>,
    unpaired: u64,
}

impl<'a> Import<'a> {
    fn new(db: &'a Connection) -> Result<Self> {
        Ok(Self {
            insert_task: db.prepare(
                "INSERT INTO task(unit_id,runtime_id) VALUES (?1,?2) ON CONFLICT DO NOTHING",
            )?,
            find_task: db.prepare("SELECT id FROM task WHERE unit_id=?1 AND runtime_id=?2")?,
            end_slice: db.prepare("UPDATE task_slice SET end_ns=?2 WHERE id=?1")?,
            start_task: db.prepare("UPDATE task SET start_ns=?2,parent_id=?3 WHERE id=?1")?,
            end_task: db.prepare("UPDATE task SET end_ns=?2 WHERE id=?1")?,
            state: db.prepare(
                "INSERT INTO task_slice(task_id,tid,state,wait_reason,object_id,start_ns,writer_sequence)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)",
            )?,
            dispatch: db.prepare(
                "INSERT INTO task_slice(task_id,tid,worker_id,state,start_ns,writer_sequence)
                 VALUES (?1,?2,?3,'running',?4,?5)",
            )?,
            wake: db.prepare(
                "INSERT INTO causal_edge(src_kind,src_id,dst_task_id,object_id,ts_ns)
                 VALUES (?1,?2,?3,?4,?5)",
            )?,
            host_begin: db.prepare(
                "INSERT INTO host_stack_interval(tid,task_id,site,start_ns) VALUES (?1,?2,?3,?4)",
            )?,
            host_end: db.prepare("UPDATE host_stack_interval SET end_ns=?2 WHERE id=?1")?,
            io_begin: db.prepare(
                "INSERT INTO io_op(token,task_id,operation,site,start_ns) VALUES (?1,?2,?3,?4,?5)",
            )?,
            io_end: db.prepare(
                "UPDATE io_op SET end_ns=?2,bytes=?3,error_tag=?4,error_code=?5,status=?6 WHERE token=?1",
            )?,
            set_timing: db.prepare(
                "UPDATE io_op SET wait_callback_ns=?2,issue_callback_ns=?3,resume_callback_ns=?4,
                 deliver_callback_ns=?5,abort_callback_ns=?6,callback_ns=?7,pending_ns=?8 WHERE token=?1",
            )?,
            db,
            last_task: None,
            states: HashMap::new(),
            dispatches: HashMap::new(),
            host: HashMap::new(),
            io: HashMap::new(),
            unpaired: 0,
        })
    }

    fn finish(mut self, joins: Joins<'_>, totals: [(&str, u64); 3]) -> Result<()> {
        let db = self.db;
        joins.finish()?;
        for (token, timing) in std::mem::take(&mut self.io) {
            self.io_timing(token, timing)?;
        }
        for (key, value) in totals
            .into_iter()
            .chain([("runtime_unpaired_events", self.unpaired)])
        {
            db.execute(
                "INSERT INTO run_meta VALUES (?1,?2)",
                (key, Unsigned(value)),
            )?;
        }
        evidence::qualify_timings(db)?;
        attribute_host_samples(db)?;
        Ok(())
    }

    fn task(&mut self, key: Task) -> Result<Option<i64>> {
        if key.0 == 0 {
            return Ok(None);
        }
        if let Some((task, id)) = self.last_task
            && task == key
        {
            return Ok(Some(id));
        }
        let args = (Unsigned(key.0), Unsigned(key.1));
        let inserted = self.insert_task.execute(args)?;
        let id = if inserted != 0 {
            self.db.last_insert_rowid()
        } else {
            self.find_task.query_row(args, |r| r.get(0))?
        };
        self.last_task = Some((key, id));
        Ok(Some(id))
    }

    fn close_slice(&mut self, id: i64, end: Timestamp) -> Result<()> {
        self.end_slice.execute((id, end))?;
        Ok(())
    }

    fn record(&mut self, record: &Record) -> Result<()> {
        let time = Timestamp(record.ts);
        let tid = record.tid;
        match record.kind {
            RecordKind::Task { task, parent } => {
                let id = self.task(task)?;
                let parent = self.task(parent)?;
                self.start_task.execute((id, time, parent))?;
            }
            RecordKind::State {
                task: key,
                state,
                reason,
                object,
            } => {
                if let Some(previous) = self.states.remove(&key) {
                    self.close_slice(previous, time)?;
                }
                let id = self.task(key)?;
                if state == "ended" {
                    self.end_task.execute((id, time))?;
                } else if state != "running" {
                    let object = (object != 0).then_some(Unsigned(object));
                    self.state.execute((
                        id,
                        tid,
                        state,
                        reason,
                        object,
                        time,
                        writer_id(record.sequence)?,
                    ))?;
                    self.states.insert(key, self.db.last_insert_rowid());
                }
            }
            RecordKind::DispatchBegin { task: key, worker } => {
                if let Some(previous) = self.states.remove(&key) {
                    self.close_slice(previous, time)?;
                }
                let id = self.task(key)?;
                self.dispatch
                    .execute((id, tid, worker, time, writer_id(record.sequence)?))?;
                if self
                    .dispatches
                    .insert((key, record.sequence, worker), self.db.last_insert_rowid())
                    .is_some()
                {
                    self.unpaired += 1;
                }
            }
            RecordKind::DispatchEnd { task, worker } => {
                match self.dispatches.remove(&(task, record.sequence, worker)) {
                    Some(id) => self.close_slice(id, time)?,
                    None => self.unpaired += 1,
                }
            }
            RecordKind::Wake {
                task,
                source,
                from,
                object,
            } => {
                let from = self.task(from)?;
                let to = self.task(task)?;
                let object = (object != 0).then_some(Unsigned(object));
                self.wake.execute((source, from, to, object, time))?;
            }
            RecordKind::HostBegin { task: key, site } => {
                let id = self.task(key)?;
                self.host_begin.execute((tid, id, Unsigned(site), time))?;
                if self
                    .host
                    .insert(record.sequence, (self.db.last_insert_rowid(), key, site))
                    .is_some()
                {
                    self.unpaired += 1;
                }
            }
            RecordKind::HostEnd { task, site } => match self.host.remove(&record.sequence) {
                Some((id, key, at)) if key == task && at == site => {
                    self.host_end.execute((id, time))?;
                }
                _ => self.unpaired += 1,
            },
            RecordKind::IoBegin {
                token,
                task,
                operation,
                site,
            } => {
                let id = self.task(task)?;
                self.io_begin
                    .execute((Unsigned(token), id, operation, Unsigned(site), time))?;
                self.io.insert(token, Timing::default());
            }
            RecordKind::IoCallback {
                token,
                phase,
                elapsed,
            } => {
                if let Some(timing) = self.io.get_mut(&token) {
                    let phase = &mut timing.callbacks[phase];
                    *phase = phase
                        .checked_add(elapsed)
                        .ok_or("callback time overflows")?;
                } else {
                    self.unpaired += 1;
                }
            }
            RecordKind::IoPending { token, elapsed } => {
                if let Some(timing) = self.io.get_mut(&token) {
                    timing.pending = timing
                        .pending
                        .checked_add(elapsed)
                        .ok_or("pending time overflows")?;
                } else {
                    self.unpaired += 1;
                }
            }
            RecordKind::IoEnd {
                token,
                bytes,
                tag,
                code,
                status,
            } => {
                if let Some(timing) = self.io.remove(&token) {
                    self.io_timing(token, timing)?;
                    self.io_end.execute((
                        Unsigned(token),
                        time,
                        Unsigned(bytes),
                        tag,
                        code,
                        status,
                    ))?;
                } else {
                    self.unpaired += 1;
                }
            }
            RecordKind::Mapping(_)
            | RecordKind::CpuSample { .. }
            | RecordKind::CodeFrames { .. }
            | RecordKind::Memory { .. }
            | RecordKind::Join(_)
            | RecordKind::Snapshot(_)
            | RecordKind::End(_)
            | RecordKind::Loss { .. } => {}
        }
        Ok(())
    }

    fn io_timing(&mut self, token: u64, timing: Timing) -> Result<()> {
        let total = timing.callbacks.iter().try_fold(0u64, |total, &part| {
            total.checked_add(part).ok_or("callback time overflows")
        })?;
        let [wait, issue, resume, deliver, abort] = timing.callbacks.map(Unsigned);
        self.set_timing.execute(params![
            Unsigned(token),
            wait,
            issue,
            resume,
            deliver,
            abort,
            Unsigned(total),
            Unsigned(timing.pending)
        ])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod coverage_tests;
