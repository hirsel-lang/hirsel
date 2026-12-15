use super::*;
use hirsel_observation_format::GapCause;

pub(crate) struct Snapshot {
    pub(super) at: u64,
    pub(crate) trigger: &'static str,
    request: u64,
    begin: u64,
    delay: u64,
    budget: u64,
    charged: u64,
    pooled: u64,
    active: u64,
    uncertain: u64,
}

impl Snapshot {
    pub(super) fn decode(words: &[u64]) -> Result<Self> {
        let &[
            mode,
            request,
            begin,
            delay,
            budget,
            charged,
            pooled,
            active,
            uncertain,
        ] = words
        else {
            return Err("invalid snapshot header".into());
        };
        let trigger = match mode {
            1 if request == 0 && begin == 0 => "manual",
            2 if delay != 0 => "threshold",
            3 if request == 0 && begin == 0 => "exit",
            _ => return Err("invalid snapshot trigger".into()),
        };
        if active > pooled || charged > budget || charged == 0 || budget < 1 << 20 {
            return Err("invalid snapshot accounting".into());
        }
        Ok(Self {
            at: 0,
            trigger,
            request,
            begin,
            delay,
            budget,
            charged,
            pooled,
            active,
            uncertain,
        })
    }
}

pub(crate) fn writer_id(sequence: u64) -> Result<i64> {
    if sequence == u64::MAX {
        Ok(-1)
    } else {
        Ok(sequence.try_into()?)
    }
}

#[derive(Default)]
struct Activity {
    tid: u32,
    lost: u64,
    evicted: u64,
    retained: u64,
    memory: u64,
    bounds: Option<(u64, u64)>,
    last_gap: u64,
    footer: Option<(u64, u64, u64, bool)>,
}

#[derive(Default)]
pub(super) struct Evidence {
    pub(super) snapshot: Option<Snapshot>,
    writers: HashMap<u64, Activity>,
    pub(super) order: Vec<u64>,
}

impl Evidence {
    fn writer(&mut self, sequence: u64, tid: u32) -> Result<&mut Activity> {
        let w = self.writers.entry(sequence).or_insert_with(|| Activity {
            tid,
            ..Default::default()
        });
        if w.tid != tid || w.footer.is_some() {
            return Err("inconsistent runtime writer identity or duplicate footer".into());
        }
        Ok(w)
    }

    pub(super) fn observe(
        &mut self,
        sequence: u64,
        tid: u32,
        ts: u64,
        record: &RecordKind,
    ) -> Result<()> {
        if sequence == u64::MAX
            && matches!(record, RecordKind::Mapping(_) | RecordKind::Memory { .. })
            && self.snapshot.is_none()
        {
            return Ok(());
        }
        let w = self.writer(sequence, tid)?;
        if let RecordKind::Join(JoinRecord::Gap {
            cause,
            count,
            category,
            last,
            ..
        }) = record
        {
            w.last_gap = w.last_gap.max(*last);
            if *category == "memory" && *cause != GapCause::Evicted {
                w.memory = w
                    .memory
                    .checked_add(*count)
                    .ok_or("runtime memory gap count overflows")?;
            }
            let total = if *cause == GapCause::Evicted {
                &mut w.evicted
            } else {
                &mut w.lost
            };
            *total = total
                .checked_add(*count)
                .ok_or("runtime gap count overflows")?;
        } else {
            if sequence == u64::MAX {
                return Err("payload without a runtime writer".into());
            }
            w.retained += 1;
            if matches!(record, RecordKind::Memory { .. }) {
                w.memory = w
                    .memory
                    .checked_add(1)
                    .ok_or("runtime memory attempts overflow")?;
            }
            w.bounds = Some(
                w.bounds
                    .map_or((ts, ts), |(lo, hi)| (lo.min(ts), hi.max(ts))),
            );
        }
        Ok(())
    }

    pub(super) fn footer(
        &mut self,
        seq: u64,
        tid: u32,
        ts: u64,
        [lost, memory, evicted, attempts]: [u64; 4],
        retired: bool,
    ) -> Result<()> {
        let rolling = self.snapshot.is_some();
        let w = self.writer(seq, tid)?;
        if w.lost != lost
            || w.evicted != evicted
            || (!rolling && memory != w.memory)
            || w.retained
                .checked_add(lost)
                .and_then(|v| v.checked_add(evicted))
                != Some(attempts)
            || (!rolling && (!retired || evicted != 0 || seq == u64::MAX))
            || (rolling
                && (memory != 0 || w.last_gap > ts || w.bounds.is_some_and(|(_, hi)| hi > ts)))
        {
            return Err("inconsistent runtime writer accounting".into());
        }
        w.footer = Some((ts, memory, attempts, retired));
        self.order.push(seq);
        Ok(())
    }

    pub(super) fn validate(&self, meta: Coverage) -> Result<()> {
        if self
            .writers
            .keys()
            .any(|&id| id != u64::MAX && id >= meta.expected)
        {
            return Err("invalid runtime worker sequence".into());
        }
        if let Some(s) = &self.snapshot {
            if self.writers.get(&u64::MAX).is_some_and(|w| {
                w.tid != 0
                    || w.footer
                        .is_none_or(|(_, _, _, retired)| retired != (s.active == 0))
            }) {
                return Err("invalid pooled writer evidence".into());
            }
            if !meta.tasks
                || meta.memory
                || s.pooled > meta.expected
                || (s.pooled != 0) != self.writers.contains_key(&u64::MAX)
                || self.order.len() as u64 != meta.expected - s.pooled + u64::from(s.pooled != 0)
                || self.order.len() != self.writers.len()
                || self.writers.values().any(|w| {
                    w.footer.is_none_or(|(ts, _, _, retired)| {
                        ts < s.at || (s.trigger == "exit" && !retired)
                    })
                })
                || (s.trigger == "threshold"
                    && s.begin
                        .checked_add(s.delay)
                        .is_none_or(|deadline| deadline > s.at))
            {
                return Err("inconsistent rolling snapshot coverage".into());
            }
        }
        Ok(())
    }

    pub(super) fn store(&self, db: &Connection) -> Result<()> {
        let mut insert = db.prepare(
            "INSERT INTO runtime_loss_footer VALUES (0,?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        )?;
        for (ordinal, &id) in self.order.iter().enumerate() {
            let w = &self.writers[&id];
            let (ts, memory, attempts, retired) = w.footer.ok_or("missing writer footer")?;
            insert.execute(params![
                i64::try_from(ordinal)?,
                w.tid,
                Unsigned(w.lost),
                Unsigned(memory),
                writer_id(id)?,
                i64::try_from(attempts)?,
                i64::try_from(w.retained)?,
                i64::try_from(w.evicted)?,
                retired,
                Timestamp(ts),
                w.bounds.map(|b| Timestamp(b.0)),
                w.bounds.map(|b| Timestamp(b.1))
            ])?;
        }
        Ok(())
    }

    pub(super) fn store_meta(&self, db: &Connection) -> Result<()> {
        let mut insert = db.prepare("INSERT INTO run_meta VALUES (?1,?2)")?;
        let mut retired = 0;
        let mut active = 0;
        for (&id, w) in &self.writers {
            if id != u64::MAX
                && let Some((_, _, _, done)) = w.footer
            {
                if done {
                    retired += 1;
                } else {
                    active += 1;
                }
            }
        }
        if let Some(s) = &self.snapshot {
            retired += s.pooled - s.active;
            active += s.active;
            insert.execute(("snapshot_trigger", s.trigger))?;
            insert.execute(("unit_time_basis", "cumulative_since_start"))?;
            insert.execute(("gap_bounds", "conservative"))?;
            for (k, v) in [
                ("snapshot_ns", s.at),
                ("snapshot_after_ns", s.delay),
                ("recorder_bytes", s.budget),
                ("recorder_charged_bytes", s.charged),
                ("runtime_workers_pooled", s.pooled),
                ("trigger_tracking_gaps", s.uncertain),
            ] {
                insert.execute((k, Unsigned(v)))?;
            }
            if s.trigger == "threshold" {
                insert.execute(("trigger_request", Unsigned(s.request)))?;
                insert.execute(("trigger_begin_ns", Timestamp(s.begin)))?;
            }
        }
        for (k, v) in [
            ("runtime_workers_observed", active + retired),
            ("runtime_workers_active", active),
            ("runtime_workers_retired", retired),
        ] {
            insert.execute((k, Unsigned(v)))?;
        }
        db.execute_batch("INSERT INTO run_meta SELECT 'runtime_events_dropped',coalesce(sum(count),0) FROM runtime_gap WHERE cause='lost';
        INSERT INTO run_meta SELECT 'runtime_events_omitted',coalesce(sum(count),0) FROM runtime_gap WHERE cause='omitted';
        INSERT INTO run_meta SELECT 'runtime_events_evicted',coalesce(sum(evicted),0) FROM runtime_loss_footer;
        INSERT INTO run_meta SELECT 'runtime_events_attempted',coalesce(sum(attempted),0) FROM runtime_loss_footer
          HAVING (SELECT value FROM run_meta WHERE key='runtime_workers_expected') =
                 (SELECT value FROM run_meta WHERE key='runtime_workers_observed');")?;
        let retained: u64 = self.writers.values().map(|w| w.retained).sum();
        insert.execute(("runtime_events_retained", Unsigned(retained)))?;
        let mut bounds = self.writers.values().filter_map(|w| w.bounds);
        if let Some((lo, hi)) = bounds.next() {
            let (lo, hi) = bounds.fold((lo, hi), |(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
            insert.execute(("retained_first_ns", Timestamp(lo)))?;
            insert.execute(("retained_last_ns", Timestamp(hi)))?;
        }
        Ok(())
    }
}

impl Observation {
    pub(crate) fn snapshot_end(&self) -> Result<u64> {
        let header = self
            .evidence
            .snapshot
            .as_ref()
            .ok_or("missing rolling snapshot metadata")?;
        Ok(self
            .evidence
            .writers
            .values()
            .filter_map(|w| w.footer.map(|f| f.0))
            .max()
            .unwrap_or(header.at))
    }

    pub(crate) fn snapshot_trigger(&self) -> Result<&'static str> {
        if !self.complete {
            return Err("interrupted rolling snapshot".into());
        }
        Ok(self
            .evidence
            .snapshot
            .as_ref()
            .ok_or("missing rolling snapshot metadata")?
            .trigger)
    }
}

/// Keep the observed endpoints but withhold durations and dependent sample
/// attribution when another transition could have occurred between them.
pub(super) fn qualify_timings(db: &Connection) -> Result<()> {
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM runtime_gap WHERE category='tasks')",
        [],
        |row| row.get::<_, bool>(0),
    )? {
        for table in ["task_slice", "host_stack_interval", "io_op"] {
            db.execute(
                &format!(
                    "UPDATE {table} AS t SET boundary=(
                SELECT CASE max(cause='evicted') WHEN 1 THEN 'evicted' WHEN 0 THEN 'event_loss' END
                FROM runtime_gap g WHERE g.category='tasks'
                AND g.last_ns>=t.start_ns AND g.first_ns<=t.end_ns
            ) WHERE end_ns IS NOT NULL"
                ),
                [],
            )?;
        }
    }
    Ok(())
}
