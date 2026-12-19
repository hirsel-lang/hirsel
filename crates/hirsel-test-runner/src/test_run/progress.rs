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
