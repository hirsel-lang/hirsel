use hirsel_compiler::admission::Grant;
use std::sync::OnceLock;

struct Seats {
    grant: Grant,
    workers: usize,
}

/// Each cold compile may use the ordinary compiler allowance. Fund whole
/// requests from the process data limit, letting a lone request use whatever
/// fits when less than one allowance is available, and divide the process's
/// jobs across those seats so each compiling worker uses the cores it holds.
/// The prepared product is shared and already charged. Executing a built test
/// holds no compiler seat.
fn process_seats() -> &'static Seats {
    static SEATS: OnceLock<Seats> = OnceLock::new();
    SEATS.get_or_init(|| {
        let process_jobs = hirsel_guard::process_jobs();
        let workers = hirsel_guard::limit().map_or(process_jobs, |limit| {
            let left = limit.saturating_sub(hirsel_guard::data_used().unwrap_or(0));
            usize::try_from(left / hirsel_guard::DEFAULT_LIMIT)
                .unwrap_or(usize::MAX)
                .max(1)
        });
        let workers = workers.min(process_jobs);
        Seats {
            grant: Grant::new(workers, usize::MAX, 0),
            workers,
        }
    })
}

// Reserve one GiB per linker for bundle and debug buffers, up to four linkers.
pub(super) fn link_width(jobs: usize) -> usize {
    hirsel_guard::limit().map_or(jobs, |limit| {
        jobs.min(((limit / (1 << 30)) as usize).clamp(1, 4))
    })
}

// A resident can service unit steps on fresh threads after preparation returns.
pub(super) struct Budget {
    jobs: usize,
    grant: Grant,
}

impl Budget {
    pub(super) fn new() -> Self {
        let jobs = hirsel_guard::jobs();
        Self {
            jobs,
            grant: Grant::new(link_width(jobs), usize::MAX, 0),
        }
    }

    pub(super) fn compile<T>(&self, compile: impl FnOnce() -> T) -> T {
        let _unit = self.grant.take(0).expect("unit builds queue");
        let seats = process_seats();
        let _seat = seats
            .grant
            .take(0)
            .expect("in-process requests queue with shared input");
        let share = (self.jobs / seats.workers).max(1);
        hirsel_guard::with_job_share(share, compile)
    }
}
