use hirsel_core_ids::law_report::{self, now};
use serde::{Serialize, Serializer};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs::File;
use std::io::{self, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const SLOWEST_LOOKUPS: usize = 32;

#[derive(Default)]
struct Active {
    report: Option<Arc<Report>>,
    phases: Vec<PhaseTiming>,
}

#[derive(Default)]
struct PhaseTiming {
    store: StoreTiming,
    objects: Objects,
}

thread_local! {
    static ACTIVE: RefCell<Active> = const { RefCell::new(Active {
        report: None,
        phases: Vec::new(),
    }) };
}

pub struct Report {
    path: PathBuf,
    output: File,
    failed: AtomicBool,
}

impl Report {
    pub fn from_env() -> io::Result<Option<Arc<Self>>> {
        let Some(path) = std::env::var_os(law_report::OUTPUT_ENV) else {
            return Ok(None);
        };
        Self::open(Path::new(&path)).map(Some)
    }

    pub fn open(path: &Path) -> io::Result<Arc<Self>> {
        let path = std::path::absolute(path)?;
        let output = File::options().append(true).open(&path)?;
        Ok(Arc::new(Self {
            path,
            output,
            failed: AtomicBool::new(false),
        }))
    }

    fn worker(&self, command: &mut Command, start_ns: u64) {
        command
            .env_remove(law_report::OUTPUT_ENV)
            .env(law_report::WORKER_OUTPUT_ENV, &self.path)
            .env(law_report::WORKER_START_ENV, start_ns.to_string());
    }

    fn begin(&self, phase: &'static str, start_ns: u64, subject: Option<&str>) {
        let fields: Vec<_> = subject
            .map(|subject| ("subject", subject))
            .into_iter()
            .collect();
        self.append(|| law_report::begin(&self.output, phase, start_ns, &fields));
    }

    fn phase(
        &self,
        phase: &'static str,
        (start_ns, end_ns): (u64, u64),
        subject: Option<&str>,
        timing: &PhaseTiming,
    ) {
        self.append(|| {
            let store = &timing.store;
            let store = if store.slowest.is_empty() && store.write.count == 0 {
                None
            } else {
                Some(serde_json::to_string(store)?)
            };
            let objects = (timing.objects != Objects::default())
                .then(|| serde_json::to_string(&timing.objects))
                .transpose()?;
            let fields: Vec<_> = [
                ("subject", subject),
                ("store", store.as_deref()),
                ("objects", objects.as_deref()),
            ]
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?)))
            .collect();
            law_report::phase(&self.output, phase, start_ns, end_ns, &fields)
        });
    }

    fn append(&self, append: impl FnOnce() -> io::Result<()>) {
        if self.failed.load(Ordering::Relaxed) {
            return;
        }
        if let Err(error) = append()
            && !self.failed.swap(true, Ordering::Relaxed)
        {
            eprintln!("hirsel: write law report {}: {error}", self.path.display());
        }
    }
}

pub fn enter(report: Option<Arc<Report>>) -> Scope {
    Scope(
        ACTIVE.replace(Active {
            report,
            phases: Vec::new(),
        }),
        PhantomData,
    )
}

pub struct Scope(Active, PhantomData<*const ()>);

impl Drop for Scope {
    fn drop(&mut self) {
        ACTIVE.replace(std::mem::take(&mut self.0));
    }
}

pub fn active() -> Option<Arc<Report>> {
    ACTIVE.with_borrow(|active| active.report.clone())
}

pub fn span(phase: &'static str) -> Option<Span> {
    open(phase, || None)
}

/// A [`span`] of one subject, such as the test a phase builds, named in both
/// of its records.
pub fn span_of(phase: &'static str, subject: &dyn std::fmt::Display) -> Option<Span> {
    open(phase, || serde_json::to_string(&subject.to_string()).ok())
}

fn open(phase: &'static str, subject: impl FnOnce() -> Option<String>) -> Option<Span> {
    ACTIVE.with_borrow_mut(|active| {
        let report = active.report.clone()?;
        active.phases.push(PhaseTiming::default());
        let subject = subject();
        let start_ns = now();
        report.begin(phase, start_ns, subject.as_deref());
        Some(Span {
            report,
            start_ns,
            phase,
            subject,
            thread: PhantomData,
        })
    })
}

pub struct Span {
    report: Arc<Report>,
    start_ns: u64,
    phase: &'static str,
    subject: Option<String>,
    thread: PhantomData<*const ()>,
}

impl Span {
    pub fn worker(&self, command: &mut Command) {
        self.report.worker(command, self.start_ns);
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        let end_ns = now();
        let timing = ACTIVE.with_borrow_mut(|active| active.phases.pop().unwrap());
        self.report.phase(
            self.phase,
            (self.start_ns, end_ns),
            self.subject.as_deref(),
            &timing,
        );
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Hit,
    Miss,
    Error,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct Lookup {
    elapsed_ns: u64,
    start_ns: u64,
    outcome: Outcome,
}

#[derive(Default, Serialize)]
struct Total {
    count: u64,
    elapsed_ns: u64,
}

impl Total {
    fn add(&mut self, elapsed_ns: u64) {
        self.count += 1;
        self.elapsed_ns += elapsed_ns;
    }
}

#[derive(Default, Serialize)]
struct StoreTiming {
    hit: Total,
    miss: Total,
    error: Total,
    write: Total,
    #[serde(serialize_with = "slowest_first")]
    slowest: BinaryHeap<Reverse<Lookup>>,
}

impl StoreTiming {
    fn lookup(&mut self, sample: Lookup) {
        let total = match sample.outcome {
            Outcome::Hit => &mut self.hit,
            Outcome::Miss => &mut self.miss,
            Outcome::Error => &mut self.error,
        };
        total.add(sample.elapsed_ns);
        if self.slowest.len() < SLOWEST_LOOKUPS {
            self.slowest.push(Reverse(sample));
        } else if let Some(mut fastest) = self.slowest.peek_mut()
            && sample > fastest.0
        {
            *fastest = Reverse(sample);
        }
    }
}

fn slowest_first<S: Serializer>(
    heap: &BinaryHeap<Reverse<Lookup>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut samples: Vec<_> = heap.iter().map(|sample| &sample.0).collect();
    samples.sort_unstable_by(|left, right| right.cmp(left));
    samples.serialize(serializer)
}

fn start_store_op() -> Option<u64> {
    ACTIVE.with_borrow(|active| (!active.phases.is_empty()).then(now))
}

pub fn lookup<T>(lookup: impl FnOnce() -> T, found: impl FnOnce(&T) -> Option<bool>) -> T {
    let Some(start_ns) = start_store_op() else {
        return lookup();
    };
    let result = lookup();
    let elapsed_ns = now() - start_ns;
    let outcome = match found(&result) {
        Some(true) => Outcome::Hit,
        Some(false) => Outcome::Miss,
        None => Outcome::Error,
    };
    ACTIVE.with_borrow_mut(|active| {
        active.phases.last_mut().unwrap().store.lookup(Lookup {
            elapsed_ns,
            start_ns,
            outcome,
        });
    });
    result
}

pub fn store_read<T>(read: impl FnOnce() -> io::Result<Option<T>>) -> io::Result<Option<T>> {
    lookup(read, |result| result.as_ref().ok().map(Option::is_some))
}

pub struct WriteTiming(u64);

pub fn store_write() -> Option<WriteTiming> {
    start_store_op().map(WriteTiming)
}

impl Drop for WriteTiming {
    fn drop(&mut self) {
        let elapsed_ns = now() - self.0;
        ACTIVE.with_borrow_mut(|active| {
            active
                .phases
                .last_mut()
                .unwrap()
                .store
                .write
                .add(elapsed_ns);
        });
    }
}

/// Where the objects of a phase's native builds came from: the installed
/// library or the request's Store, and in each whether the object was found
/// or compiled here.
#[derive(Default, PartialEq, Serialize)]
struct Objects {
    library: Sources,
    store: Sources,
}

#[derive(Default, PartialEq, Serialize)]
struct Sources {
    found: u64,
    compiled: u64,
}

/// Count one object a native build obtained in the innermost open phase.
pub fn object(library: bool, compiled: bool) {
    ACTIVE.with_borrow_mut(|active| {
        let Some(timing) = active.phases.last_mut() else {
            return;
        };
        let objects = &mut timing.objects;
        let sources = if library {
            &mut objects.library
        } else {
            &mut objects.store
        };
        if compiled {
            sources.compiled += 1;
        } else {
            sources.found += 1;
        }
    });
}

pub fn finish(report: &serde_json::Value) -> io::Result<()> {
    match active() {
        Some(active) if active.failed.load(Ordering::Relaxed) => {
            Err(io::Error::other("law report phase append failed"))
        }
        Some(active) => writeln!(&active.output, "{report}"),
        None => writeln!(hirsel_guard::output::stdout().lock(), "{report}"),
    }
}
