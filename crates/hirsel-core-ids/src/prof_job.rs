//! Paths stay host `OsString` bytes so non-UTF-8 paths survive the JSON handoff.
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::prof_settings::{MemMode, Memory};

#[derive(Serialize, Deserialize)]
pub enum Job {
    Capture {
        launch: Launch,
        mode: Mode,
        sampling: Sampling,
        outcome: OsString,
    },
    /// Save the recent history of the rolling capture whose final profile is `out`.
    Snapshot {
        out: OsString,
    },
    Attach {
        pid: u32,
        duration: Option<Duration>,
        sampling: Sampling,
        debug: Option<OsString>,
        sources: Sources,
    },
    Query {
        profile: OsString,
        query: Query,
        limit: usize,
        json: bool,
    },
    Timeline {
        profile: OsString,
        selection: Selection,
        html: Option<OsString>,
    },
    ExportPprof {
        input: OsString,
        out: OsString,
    },
    Symbolize {
        trace: OsString,
        executable: OsString,
    },
}

/// How a launched program is observed.
#[derive(Serialize, Deserialize)]
pub enum Mode {
    /// Capture from exec until exit into the sampling output.
    Run,
    /// Keep a rolling history of runtime tasks and joins within one memory cap.
    Rolling(Rolling),
    /// Serial tape replay writes its profile to this path.
    Replay(OsString),
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Rolling {
    pub recorder_bytes: u64,
    pub snapshot_after_ns: Option<u64>,
}

#[derive(Serialize, Deserialize)]
pub struct Launch {
    pub executable: OsString,
    pub arguments: Vec<String>,
    pub record: Option<OsString>,
    pub observation: Option<Observation>,
    pub sources: Sources,
}

#[derive(Serialize, Deserialize)]
pub struct Observation {
    pub path: OsString,
    pub tasks: bool,
    pub mem: Option<MemMode>,
    pub memory: Memory,
}

#[derive(Serialize, Deserialize)]
pub struct Sampling {
    pub out: OsString,
    pub freq: u64,
    pub pmu: Option<String>,
    pub kernel: bool,
    pub stack_bytes: Option<u32>,
}

#[derive(Serialize, Deserialize)]
pub struct Sources {
    pub explicit: Option<OsString>,
    pub workspace: BTreeMap<String, OsString>,
    pub foreign: Option<OsString>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum By {
    SelfCost,
    Inclusive,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum Group {
    DefPath,
    Instance,
}

#[derive(Serialize, Deserialize)]
pub enum Query {
    Summary,
    Tail,
    Schema,
    PeakMem,
    Stages,
    Units,
    Losses,
    Top {
        by: By,
        event: Option<String>,
        group: Group,
        filter: Option<String>,
    },
    Annotate {
        target: String,
    },
    Callers {
        target: String,
        depth: u32,
    },
    Callees {
        target: String,
        depth: u32,
    },
    Diff {
        head: OsString,
        by: By,
        group: Group,
        min_delta_pct: f64,
    },
    Sql {
        statement: String,
        timeout: Duration,
    },
}

#[derive(Serialize, Deserialize)]
pub enum Outcome {
    Exited(i32),
    Failed(String),
}

/// Records accepted by the private, local profiler control socket. Only the
/// producer handshake introduces an identity. No producer supplies text labels.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum EventRequest {
    Hello {
        version: u32,
    },
    Begin {
        session: String,
        pid: u32,
        source: u64,
        window: u64,
        sequence: u64,
        kind: String,
        start_ns: u64,
        tid: u64,
        thread_start_ns: u64,
        expected_ns: Option<u64>,
        threshold_ns: Option<u64>,
        correlation: Option<u64>,
        unit_id: Option<u64>,
        runtime_id: Option<u64>,
        #[serde(default)]
        clipped: bool,
    },
    End {
        session: String,
        pid: u32,
        source: u64,
        window: u64,
        sequence: u64,
        end_ns: u64,
        submitted_ns: Option<u64>,
    },
    Present {
        session: String,
        pid: u32,
        source: u64,
        window: u64,
        sequence: u64,
        presentation: String,
        presented_ns: Option<u64>,
        callback_ns: u64,
    },
}

#[derive(Serialize, Deserialize)]
pub struct Selection {
    pub start_ns: Option<u64>,
    pub end_ns: Option<u64>,
    pub incident: Option<String>,
    pub limit: usize,
}
