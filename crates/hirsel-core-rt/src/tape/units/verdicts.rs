//! The verdicts of a replay's units (docs/recording.md, "Replay of a run with
//! helpers"). Each stream ends with its own verdict, and a verdict other than
//! `Sealed` ends only that unit. When every started stream has ended, the
//! replay writes one line per stream whose verdict is not `Sealed`, ordered by
//! spawn-index path compared numerically, and exits 1 if it wrote any.
use hirsel_rt_kernel::units::Reply;
use std::sync::{Condvar, Mutex};

struct Waiter(*const Reply);
// SAFETY: the root keeps its reply live until the last helper completes it.
unsafe impl Send for Waiter {}

struct Board {
    waiting: Option<Waiter>,
    /// Started helper streams whose verdict is still to come.
    running: usize,
    /// Recorded helper streams that ended `Sealed`.
    sealed: usize,
    /// Each verdict line other than `Sealed`, with its unit's name.
    lines: Vec<(String, String)>,
    /// Opaque unit names skipped on full replay, sorted in verdict order.
    opaque: Vec<String>,
    /// Pruned unit names skipped on full replay, sorted in verdict order.
    pruned: Vec<String>,
}

static BOARD: Mutex<Board> = Mutex::new(Board {
    waiting: None,
    running: 0,
    sealed: 0,
    lines: Vec::new(),
    opaque: Vec::new(),
    pruned: Vec::new(),
});
static ENDED: Condvar = Condvar::new();

/// Root unit's conclusion passed to [`conclude`].
pub(crate) enum RootVerdict {
    /// Root ran and sealed cleanly.
    Sealed,
    /// Root ran and ended with a non-`Sealed` verdict line.
    Failed(String),
    /// `--unit` replayed a single helper alone without running root.
    Alone,
}

/// Register opaque and pruned unit names skipped on a full replay so
/// [`conclude`] reports the partial verdict summary (`sealed: n of m units`).
pub(crate) fn register_skipped(mut opaque: Vec<String>, mut pruned: Vec<String>) {
    opaque.sort_by_cached_key(|u| order(u));
    pruned.sort_by_cached_key(|u| order(u));
    let mut board = BOARD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    board.opaque = opaque;
    board.pruned = pruned;
}

/// A helper stream started replaying: the replay's end waits for its verdict.
pub(crate) fn started() {
    BOARD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .running += 1;
}

/// A started helper stream's verdict: its line, or None for `Sealed`.
pub(crate) fn ended(unit: &str, line: Option<String>) {
    let mut board = BOARD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    board.running = board.running.saturating_sub(1);
    match line {
        Some(line) => board.lines.push((unit.to_owned(), line)),
        None => board.sealed += 1,
    }
    if board.running == 0 {
        let waiter = board.waiting.take();
        drop(board);
        if let Some(Waiter(reply)) = waiter {
            // SAFETY: this is the sole completion of the root's pinned reply.
            unsafe { Reply::complete(reply) };
        }
        ENDED.notify_all();
    }
}

/// The verdict of a unit no stream replays: a missing stream's.
pub(crate) fn unstarted(unit: &str, line: String) {
    BOARD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .lines
        .push((unit.to_owned(), line));
}

/// A helper's replay ended at its verdict. The pool can run another unit
/// while this one stays parked until the process exits.
#[expect(
    clippy::unreachable,
    reason = "a reply without a producer cannot complete"
)]
pub(crate) fn park() -> ! {
    if hirsel_rt_kernel::units::in_unit() {
        Reply::new().wait();
        unreachable!("a reply without a producer cannot complete");
    }
    loop {
        std::thread::park();
    }
}

/// Format the partial-run summary line when any unit was opaque or pruned.
pub(crate) fn summary_line(
    sealed: usize,
    failed: usize,
    opaque: usize,
    pruned: usize,
) -> Option<String> {
    if opaque == 0 && pruned == 0 {
        return None;
    }
    let total = sealed + failed + opaque + pruned;
    Some(if pruned == 0 {
        format!("replay: sealed: {sealed} of {total} units; opaque: {opaque}")
    } else {
        format!("replay: sealed: {sealed} of {total} units; opaque: {opaque}; pruned: {pruned}")
    })
}

/// Wait for each started stream, then print verdicts other than Sealed
/// in unit-name order, followed by the partial-run summary when any unit
/// was opaque or pruned. True when the replay must exit 1.
pub(crate) fn conclude(stderr: i32, root: RootVerdict) -> bool {
    if hirsel_rt_kernel::units::in_unit() {
        let reply = Reply::new();
        let needs_wait = {
            let mut board = BOARD
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let running = board.running != 0;
            if running {
                assert!(board.waiting.replace(Waiter(&reply)).is_none());
            }
            running
        };
        if needs_wait {
            reply.wait();
        }
    } else {
        drop(
            ENDED
                .wait_while(
                    BOARD
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                    |board| board.running != 0,
                )
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    }
    let mut board = BOARD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut lines = std::mem::take(&mut board.lines);
    let mut sealed = std::mem::take(&mut board.sealed);
    let opaque = std::mem::take(&mut board.opaque);
    let pruned = std::mem::take(&mut board.pruned);
    match root {
        RootVerdict::Sealed => sealed += 1,
        RootVerdict::Failed(line) => lines.push(("root".to_owned(), line)),
        RootVerdict::Alone => {}
    }
    lines.sort_by_cached_key(|(unit, _)| order(unit));
    for (_, line) in &lines {
        let line = format!("{line}\n");
        // SAFETY: `stderr` is the launcher's stderr fd.
        unsafe { hirsel_rt_host::os::diagnostic(stderr, line.as_ptr(), line.len()) };
    }
    if let Some(summary) = summary_line(sealed, lines.len(), opaque.len(), pruned.len()) {
        let line = format!("{summary}\n");
        // SAFETY: `stderr` is the launcher's stderr fd.
        unsafe { hirsel_rt_host::os::diagnostic(stderr, line.as_ptr(), line.len()) };
    }
    !lines.is_empty()
}

/// A unit name's place in verdict order: its spawn-index path, compared
/// numerically, with a stream whose parent is absent (`?.N`) last.
fn order(unit: &str) -> (bool, Vec<u64>) {
    let mut parts = unit.split('.');
    let orphan = parts.next() == Some("?");
    (
        orphan,
        parts.map(|p| p.parse().unwrap_or(u64::MAX)).collect(),
    )
}

#[cfg(test)]
mod tests {
    /// Verdict order compares spawn indices as numbers and puts orphans
    /// last (recording.md: `root.2` before `root.10`).
    #[test]
    fn unit_names_order_numerically() {
        let mut names = ["?.3", "root.10", "root.2.0", "root", "root.2"];
        names.sort_by_cached_key(|n| super::order(n));
        assert_eq!(names, ["root", "root.2", "root.2.0", "root.10", "?.3"]);
    }

    #[test]
    fn partial_summary_formats_opaque_and_pruned() {
        assert_eq!(super::summary_line(2, 0, 0, 0), None);
        assert_eq!(
            super::summary_line(2, 0, 1, 0).as_deref(),
            Some("replay: sealed: 2 of 3 units; opaque: 1")
        );
        assert_eq!(
            super::summary_line(1, 1, 2, 0).as_deref(),
            Some("replay: sealed: 1 of 4 units; opaque: 2")
        );
        assert_eq!(
            super::summary_line(3, 0, 1, 14).as_deref(),
            Some("replay: sealed: 3 of 18 units; opaque: 1; pruned: 14")
        );
    }
}
