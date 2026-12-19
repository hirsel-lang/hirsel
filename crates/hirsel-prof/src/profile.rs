use std::path::{Path, PathBuf};

use rusqlite::functions::{Aggregate, Context, FunctionFlags};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef};
use rusqlite::{Connection, OpenFlags, ToSql};
use tempfile::NamedTempFile;

const APPLICATION_ID: i64 = 0x48505246;
const HPROF_VERSION: i64 = 9;

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A counter or other unsigned field. SQLite INTEGER is signed, and converting
/// a larger integer to REAL would lose bits.
#[derive(Clone, Copy, Default)]
pub(crate) struct Unsigned(pub u64);

impl FromSql for Unsigned {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value {
            ValueRef::Integer(number) => u64::try_from(number)
                .map(Self)
                .map_err(|_| FromSqlError::OutOfRange(number)),
            ValueRef::Text(_) => value
                .as_str()?
                .parse()
                .map(Self)
                .map_err(FromSqlError::other),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

impl ToSql for Unsigned {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(match i64::try_from(self.0) {
            Ok(integer) => integer.into(),
            Err(_) => self.0.to_string().into(),
        })
    }
}

/// Nanoseconds in numeric sort order across SQLite's integer and text ranges.
#[derive(Clone, Copy)]
pub(crate) struct Timestamp(pub u64);

impl FromSql for Timestamp {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Unsigned::column_result(value).map(|Unsigned(number)| Self(number))
    }
}

impl ToSql for Timestamp {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(match i64::try_from(self.0) {
            Ok(integer) => integer.into(),
            Err(_) => format!("{:020}", self.0).into(),
        })
    }
}

pub(crate) fn register_elapsed(db: &Connection) -> rusqlite::Result<()> {
    db.create_scalar_function(
        "u64_elapsed",
        2,
        FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_DIRECTONLY,
        |cx| {
            let end = cx.get::<Timestamp>(0)?.0;
            let start = cx.get::<Timestamp>(1)?.0;
            end.checked_sub(start).map(Timestamp).ok_or_else(|| {
                rusqlite::Error::UserFunctionError("profile interval ends before it starts".into())
            })
        },
    )
}

pub(crate) struct UnsignedSum;

impl Aggregate<u64, Unsigned> for UnsignedSum {
    fn init(&self, _: &mut Context<'_>) -> rusqlite::Result<u64> {
        Ok(0)
    }

    fn step(&self, cx: &mut Context<'_>, accumulator: &mut u64) -> rusqlite::Result<()> {
        *accumulator = accumulator
            .checked_add(cx.get::<Unsigned>(0)?.0)
            .ok_or_else(|| {
                rusqlite::Error::UserFunctionError("profile counter exceeds u64".into())
            })?;
        Ok(())
    }

    fn finalize(
        &self,
        _: &mut Context<'_>,
        accumulator: Option<u64>,
    ) -> rusqlite::Result<Unsigned> {
        Ok(Unsigned(accumulator.unwrap_or_default()))
    }
}

pub(crate) fn register_totals(db: &Connection) -> rusqlite::Result<()> {
    db.create_aggregate_function(
        "u64_sum",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        UnsignedSum,
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureMode {
    Run,
    Attach,
    Replay,
    Rolling,
}

impl CaptureMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Attach => "attach",
            Self::Replay => "replay",
            Self::Rolling => "rolling",
        }
    }

    fn read(db: &Connection) -> Result<Self> {
        let mut stmt = db.prepare("SELECT value FROM run_meta WHERE key='capture_mode'")?;
        let mut rows = stmt.query([])?;
        let row = rows.next()?.ok_or("profile is missing capture_mode")?;
        let mode = row
            .get_ref(0)?
            .as_str()
            .map_err(|_| "invalid .hprof capture_mode: expected text")?;
        match mode {
            "run" => Ok(Self::Run),
            "attach" => Ok(Self::Attach),
            "replay" => Ok(Self::Replay),
            "rolling" => Ok(Self::Rolling),
            _ => Err(format!("unsupported .hprof capture_mode {mode:?}").into()),
        }
    }

    pub(crate) fn is_replay(self) -> bool {
        match self {
            Self::Replay => true,
            Self::Run | Self::Attach | Self::Rolling => false,
        }
    }
}

/// Capture provenance. Sample-derived counters are computed during finalization.
pub struct RunMeta<'a> {
    pub capture_mode: CaptureMode,
    pub target: &'a str,
    pub cmdline: &'a str,
    pub build_id: &'a str,
    pub image_digest: &'a str,
    pub symbol_tier: &'a str,
    pub clock: &'a str,
    pub primary_event: &'a str,
    pub primary_unit: &'a str,
    pub freq_hz: u64,
    pub fallback_reason: &'a str,
    pub start_ns: u64,
    pub duration_ns: u64,
    pub samples_lost: u64,
}

/// A private capture database published atomically only after finalization.
pub struct ProfileWriter {
    db: Connection,
    scratch: NamedTempFile,
    path: PathBuf,
}

impl ProfileWriter {
    pub fn create(path: &Path) -> Result<Self> {
        let directory = path.parent().filter(|dir| !dir.as_os_str().is_empty());
        let scratch = NamedTempFile::new_in(directory.unwrap_or_else(|| Path::new(".")))?;
        let db = Connection::open_with_flags(scratch.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.execute_batch("PRAGMA foreign_keys = ON; BEGIN IMMEDIATE;")?;
        db.execute_batch(include_str!("schema.sql"))?;
        register_totals(&db)?;
        Ok(Self {
            db,
            scratch,
            path: path.to_owned(),
        })
    }

    pub fn connection(&self) -> &Connection {
        &self.db
    }

    pub fn finish(self, meta: &RunMeta<'_>) -> Result<()> {
        self.db.execute_batch(include_str!("summarize.sql"))?;
        {
            let mut insert = self.db.prepare("INSERT INTO run_meta VALUES (?1, ?2)")?;
            for (key, value) in [
                ("capture_mode", meta.capture_mode.as_str()),
                ("target", meta.target),
                ("cmdline", meta.cmdline),
                ("build_id", meta.build_id),
                ("image_digest", meta.image_digest),
                ("symbol_tier", meta.symbol_tier),
                ("clock", meta.clock),
                ("primary_event", meta.primary_event),
                ("primary_unit", meta.primary_unit),
                ("fallback_reason", meta.fallback_reason),
            ] {
                insert.execute((&key, &value))?;
            }
            for (key, value) in [
                ("hprof_version", HPROF_VERSION as u64),
                ("freq_hz", meta.freq_hz),
                ("samples_lost", meta.samples_lost),
            ] {
                insert.execute((key, Unsigned(value)))?;
            }
            insert.execute((
                "cpu_enabled",
                meta.primary_event != crate::record::RUNTIME.name,
            ))?;
            insert.execute(("start_ns", Timestamp(meta.start_ns)))?;
            insert.execute(("duration_ns", Timestamp(meta.duration_ns)))?;
        }
        self.db.execute_batch(
            "INSERT OR IGNORE INTO run_meta SELECT key,0 FROM
                 (SELECT 'tasks_enabled' AS key UNION ALL SELECT 'joins_enabled' UNION ALL SELECT 'memory_enabled')
                 WHERE NOT EXISTS (SELECT 1 FROM run_meta WHERE key='runtime_events');
             INSERT INTO run_meta SELECT 'samples_total', count(*) FROM cpu_sample;
             INSERT INTO run_meta SELECT 'stacks_truncated', count(*) FROM cpu_sample WHERE stack_root = 'truncated';
             INSERT INTO run_meta SELECT 'unknown_mapping', count(*) FROM cpu_sample WHERE unwind_status = 'unknown_mapping';
             INSERT INTO run_meta SELECT 'unwind_failed', count(*) FROM cpu_sample WHERE stack_root = 'failed';
             INSERT INTO run_meta SELECT 'host_root_samples', count(*) FROM cpu_sample WHERE stack_root = 'host';
             INSERT INTO run_meta SELECT 'fiber_root_samples', count(*) FROM cpu_sample WHERE stack_root = 'fiber';
             INSERT INTO run_meta SELECT 'kernel_samples', count(*) FROM cpu_sample WHERE stack_root = 'kernel';
             INSERT INTO run_meta SELECT 'unresolved_samples', count(*)
                 FROM cpu_sample s JOIN callsite c ON c.id = s.callsite_id
                 JOIN frame f ON f.id = c.frame_id
                 LEFT JOIN function fn ON fn.id = f.function_id
                 WHERE coalesce(fn.name, '') = '';
             COMMIT;",
        )?;
        self.db.close().map_err(|(_, error)| error)?;
        hirsel_durable_publish::durable_publish_new(&self.scratch.into_temp_path(), &self.path)?;
        Ok(())
    }
}

/// A read-only profile with the current format markers.
pub struct Profile {
    db: Connection,
    capture_mode: CaptureMode,
}

impl Profile {
    pub fn open(path: &Path) -> Result<Self> {
        Self::read(path, false)
    }

    pub(crate) fn read(path: &Path, timed: bool) -> Result<Self> {
        let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        if timed {
            let start = std::time::Instant::now();
            db.busy_timeout(std::time::Duration::from_secs(1))?;
            db.progress_handler(
                1000,
                Some(move || start.elapsed() >= std::time::Duration::from_secs(5)),
            )?;
        }
        db.execute_batch("PRAGMA trusted_schema = OFF; PRAGMA query_only = ON; BEGIN DEFERRED;")?;
        let application: i64 = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
        if application != APPLICATION_ID {
            return Err(format!(
                "unsupported .hprof application_id: {application:#x}, expected {APPLICATION_ID:#x}"
            )
            .into());
        }
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version != HPROF_VERSION {
            return Err(
                format!("unsupported .hprof version {version}, expected {HPROF_VERSION}").into(),
            );
        }
        register_elapsed(&db)?;
        register_totals(&db)?;
        let capture_mode = CaptureMode::read(&db)?;
        Ok(Self { db, capture_mode })
    }

    pub fn capture_mode(&self) -> CaptureMode {
        self.capture_mode
    }

    pub fn connection(&self) -> &Connection {
        &self.db
    }

    /// Capture identity and sample quality stored in this profile.
    pub fn quality(&self) -> Result<serde_json::Value> {
        crate::query::quality(&self.db)
    }
}
