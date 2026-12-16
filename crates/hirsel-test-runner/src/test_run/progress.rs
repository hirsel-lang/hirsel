use hirsel_core_ids::DefPath;
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// Only report live progress to a terminal. Captured requests and pipes
/// reserve stderr for diagnostics, including during a clean installation.
pub fn interactive_progress() -> bool {
    use std::io::IsTerminal as _;
    !hirsel_guard::output::capturing() && std::io::stderr().is_terminal()
}

pub(super) struct Progress {
    current: Mutex<Option<Phase>>,
}

struct Phase {
    test: DefPath,
    index: usize,
    cached: usize,
    name: &'static str,
    since: Instant,
}

impl Progress {
    pub(super) fn subject(&self, test: &DefPath, index: usize, cached: usize) {
        *self.current.lock().unwrap() = Some(Phase {
            test: test.clone(),
            index,
            cached,
            name: "checking pass cache",
            since: Instant::now(),
        });
    }

    pub(super) fn phase(&self, name: &'static str) {
        if let Some(phase) = self.current.lock().unwrap().as_mut() {
            phase.name = name;
            phase.since = Instant::now();
        }
    }

    fn status(&self, total: usize) -> Option<String> {
        let current = self.current.lock().unwrap();
        let phase = current.as_ref()?;
        Some(format!(
            "hirsel test: {} {}/{} {} ({:.1}s, {} cached)",
            phase.name,
            phase.index,
            total,
            phase.test,
            phase.since.elapsed().as_secs_f64(),
            phase.cached
        ))
    }
}

pub(super) fn watch<T>(total: usize, stage: impl FnOnce(&Progress) -> T) -> T {
    let progress = Progress {
        current: Mutex::new(None),
    };
    std::thread::scope(|scope| {
        let (stop, done) = mpsc::channel::<()>();
        if interactive_progress() {
            let progress = &progress;
            let _ = std::thread::Builder::new()
                .name("test-progress".into())
                .spawn_scoped(scope, move || {
                    while let Err(mpsc::RecvTimeoutError::Timeout) =
                        done.recv_timeout(Duration::from_secs(15))
                    {
                        if let Some(status) = progress.status(total) {
                            eprintln!("{status}");
                        }
                    }
                });
        }
        let result = stage(&progress);
        drop(stop);
        result
    })
}

#[test]
fn slow_phase_identifies_current_test_and_cache_count() {
    let progress = Progress {
        current: Mutex::new(None),
    };
    assert!(progress.status(4).is_none());
    progress.subject(&DefPath::from_full("app@1/main/first").unwrap(), 1, 0);
    progress.phase("checking dependencies (compile_check)");
    assert!(progress.status(4).unwrap().contains("compile_check"));
    progress.subject(&DefPath::from_full("app@1/main/last").unwrap(), 4, 2);
    progress.phase("staging native code (test_staging)");
    let message = progress.status(4).unwrap();
    assert!(
        message.contains("test_staging) 4/4 app@1/main/last"),
        "{message}"
    );
    assert!(message.ends_with("s, 2 cached)"), "{message}");
}
