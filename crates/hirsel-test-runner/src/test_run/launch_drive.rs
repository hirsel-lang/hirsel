use super::{LaunchSpec, Ran};
use serde::{Deserialize, Serialize};
use std::io;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Plan {
    pub jobs: usize,
    pub exclusive: Vec<bool>,
    pub memory: Vec<u64>,
    pub ordered: bool,
}

pub(super) fn process_memory_cap() -> Option<u64> {
    hirsel_guard::limit()
}

pub(super) fn admitted_sweep_jobs(jobs: usize, budget: u64) -> usize {
    admitted_sweep_jobs_for(jobs, budget, process_memory_cap())
}

fn admitted_sweep_jobs_for(jobs: usize, budget: u64, cap: Option<u64>) -> usize {
    let jobs = jobs.max(1);
    let Some(cap) = cap else {
        return jobs;
    };
    if budget == 0 {
        return jobs;
    }
    let by_memory = usize::try_from(cap / budget).unwrap_or(usize::MAX).max(1);
    jobs.min(by_memory)
}

pub const UNIT_STACK: usize = 16 << 20;

pub trait Steps: Sync {
    fn law_task(&self, _unit: usize) -> Option<usize> {
        None
    }

    fn step(&self, unit: usize, ran: Option<Result<Ran, String>>)
    -> io::Result<Option<LaunchSpec>>;
}

impl Steps for crate::test_run::session::Units {
    fn law_task(&self, unit: usize) -> Option<usize> {
        self.first_task.map(|first| first + unit)
    }

    fn step(
        &self,
        unit: usize,
        ran: Option<Result<Ran, String>>,
    ) -> io::Result<Option<LaunchSpec>> {
        Ok(Self::step(self, unit, ran))
    }
}

pub fn drive(
    plan: &Plan,
    steps: &impl Steps,
    execute: impl Fn(LaunchSpec) -> io::Result<Ran> + Sync,
) -> io::Result<()> {
    drive_with_cap(plan, process_memory_cap(), steps, execute)
}

fn drive_with_cap(
    plan: &Plan,
    cap: Option<u64>,
    steps: &impl Steps,
    execute: impl Fn(LaunchSpec) -> io::Result<Ran> + Sync,
) -> io::Result<()> {
    // A panic is a stop of this run, not of the session.
    let run = |spec: LaunchSpec| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| execute(spec)))
            .unwrap_or_else(|_| Err(io::Error::other("the test runner panicked")))
            .map_err(|error| error.to_string())
    };
    let work = |unit: usize| -> io::Result<()> {
        let _task = steps.law_task(unit).map(hirsel_meter::law_report::task);
        let mut ran = None;
        while let Some(spec) = steps.step(unit, ran.take())? {
            ran = Some(run(spec));
        }
        Ok(())
    };
    let cap = cap.map(u128::from);
    std::thread::scope(|scope| {
        let (done, ended) =
            std::sync::mpsc::channel::<(usize, u64, std::thread::Result<io::Result<()>>)>();
        let mut first = Ok(());
        let mut running = 0usize;
        let mut running_memory = 0u128;
        let mut retired = 0;
        let mut completed = std::collections::BTreeSet::new();
        let settle = |first: &mut io::Result<()>,
                      running: &mut usize,
                      running_memory: &mut u128,
                      retired: &mut usize,
                      completed: &mut std::collections::BTreeSet<usize>| {
            let (unit, freed, outcome) = ended.recv().expect("a running unit reports");
            *running -= 1;
            *running_memory -= u128::from(freed);
            if plan.ordered {
                completed.insert(unit);
                while completed.remove(retired) {
                    *retired += 1;
                }
            }
            match outcome {
                Err(panic) => std::panic::resume_unwind(panic),
                Ok(Err(error)) if first.is_ok() => *first = Err(error),
                Ok(_) => (),
            }
        };
        for (unit, &exclusive) in plan.exclusive.iter().enumerate() {
            let budget = plan.memory.get(unit).copied().unwrap_or(0);
            let alone = exclusive || plan.jobs <= 1;
            if alone {
                while running > 0 {
                    settle(
                        &mut first,
                        &mut running,
                        &mut running_memory,
                        &mut retired,
                        &mut completed,
                    );
                }
                if first.is_err() {
                    break;
                }
                first = work(unit);
                retired = unit + 1;
                continue;
            }
            while running > 0
                && (running >= plan.jobs
                    || (plan.ordered && unit - retired >= plan.jobs)
                    || cap.is_some_and(|cap| running_memory + u128::from(budget) > cap))
            {
                settle(
                    &mut first,
                    &mut running,
                    &mut running_memory,
                    &mut retired,
                    &mut completed,
                );
            }
            if first.is_err() {
                break;
            }
            let (done, work) = (done.clone(), &work);
            let timing = hirsel_meter::law_report::active();
            std::thread::Builder::new()
                .stack_size(UNIT_STACK)
                .spawn_scoped(scope, move || {
                    let _timing = hirsel_meter::law_report::enter(timing);
                    let ended =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(unit)));
                    let _ = done.send((unit, budget, ended));
                })?;
            running += 1;
            running_memory += u128::from(budget);
        }
        while running > 0 {
            settle(
                &mut first,
                &mut running,
                &mut running_memory,
                &mut retired,
                &mut completed,
            );
        }
        first
    })
}
