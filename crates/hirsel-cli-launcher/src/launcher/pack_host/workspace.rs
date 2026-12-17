use super::super::session::{Group, Launch, Role};
use hirsel_rt_host::secret::rights::Workspace;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkspaceSettings {
    pub bytes: u64,
    pub reserve: u64,
    pub(crate) hold_ms: u64,
}

impl WorkspaceSettings {
    pub(crate) const DEFAULT: Self = Self {
        bytes: hirsel_config_schema::host_v1::DEFAULT_PLACE_WORKSPACE_BYTES,
        reserve: hirsel_config_schema::host_v1::DEFAULT_PLACE_WORKSPACE_RESERVE,
        hold_ms: hirsel_config_schema::host_v1::DEFAULT_PLACE_WORKSPACE_HOLD_MS,
    };

    pub fn arguments(self) -> [String; 3] {
        [self.bytes, self.reserve, self.hold_ms].map(|n| n.to_string())
    }

    pub fn parse(args: &[std::ffi::OsString]) -> Option<Self> {
        let [bytes, reserve, hold_ms] = args else {
            return None;
        };
        let number = |arg: &std::ffi::OsString| arg.to_str()?.parse::<u64>().ok();
        let settings = Self {
            bytes: number(bytes)?,
            reserve: number(reserve)?,
            hold_ms: number(hold_ms)?,
        };
        (settings.reserve < settings.bytes && settings.hold_ms > 0).then_some(settings)
    }
}

pub(in crate::launcher) struct WorkspacePool {
    bytes: u64,
    reserve: u64,
    hold: Duration,
    ledger: Mutex<Ledger>,
}

#[derive(Default)]
struct Ledger {
    lent: u64,
    groups: BTreeMap<Group, Budget>,
    watch: Watch,
}

#[derive(Default)]
enum Watch {
    #[default]
    Absent,
    Checking,
    Parked(std::thread::Thread),
}

impl Watch {
    fn wake(&mut self) {
        if let Self::Parked(thread) = self {
            thread.unpark();
            *self = Self::Checking;
        }
    }
}

impl Drop for Ledger {
    fn drop(&mut self) {
        self.watch.wake();
    }
}

struct Budget {
    ceiling: Option<u64>,
    serving: BTreeMap<u64, Debit>,
}

struct Debit {
    root: u64,
    loan: u64,
}

impl Budget {
    fn room(&self) -> u64 {
        self.serving
            .values()
            .fold(self.ceiling.unwrap_or(u64::MAX), |room, debit| {
                room.checked_sub(debit.root)
                    .and_then(|n| n.checked_sub(debit.loan))
                    .expect("admitted commitments")
            })
    }
}

impl WorkspacePool {
    pub(in crate::launcher) fn new(settings: WorkspaceSettings) -> Arc<Self> {
        Arc::new(Self {
            bytes: settings.bytes,
            reserve: settings.reserve,
            hold: Duration::from_millis(settings.hold_ms),
            ledger: Mutex::default(),
        })
    }

    pub(in crate::launcher) fn usable(&self) -> u64 {
        self.bytes.saturating_sub(self.reserve)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(|e| e.into_inner())
    }

    // Start before exposing the first streamed seat. A loan must never
    // need to create a thread or wait for the order reader.
    pub(super) fn watch(
        self: &Arc<Self>,
        check: impl Fn(Duration) + Send + 'static,
    ) -> std::io::Result<()> {
        let mut ledger = self.lock();
        if !matches!(ledger.watch, Watch::Absent) {
            return Ok(());
        }
        let pool = Arc::downgrade(self);
        let hold = self.hold;
        let tick = (hold / 4).clamp(Duration::from_millis(10), Duration::from_secs(1));
        std::thread::Builder::new()
            .name("hirsel-pack-holds".into())
            .spawn(move || {
                while let Some(pool) = pool.upgrade() {
                    let mut ledger = pool.lock();
                    if ledger.lent == 0 {
                        // Register under the lending lock. An unpark before park
                        // leaves a token, including when the last pool owner exits.
                        ledger.watch = Watch::Parked(std::thread::current());
                        drop(ledger);
                        drop(pool);
                        std::thread::park();
                    } else {
                        drop(ledger);
                        drop(pool);
                        check(hold);
                        std::thread::sleep(tick);
                    }
                }
            })?;
        ledger.watch = Watch::Checking;
        Ok(())
    }

    pub(in crate::launcher) fn reserve(
        self: &Arc<Self>,
        launch: &Launch,
        root: u64,
    ) -> Result<Arc<Reservation>, u64> {
        let Role::Serving(generation) = launch.mode.role() else {
            return Err(0);
        };
        let mut ledger = self.lock();
        let ceiling = launch.memory;
        let room = match ledger.groups.get(&launch.group) {
            Some(group) if group.ceiling != ceiling || group.serving.contains_key(&generation) => {
                return Err(0);
            }
            Some(group) => group.room(),
            None => ceiling.unwrap_or(u64::MAX),
        };
        if root > room {
            return Err(room);
        }
        let group = ledger
            .groups
            .entry(launch.group.clone())
            .or_insert_with(|| Budget {
                ceiling,
                serving: BTreeMap::new(),
            });
        group.serving.insert(generation, Debit { root, loan: 0 });
        Ok(Arc::new(Reservation {
            pool: self.clone(),
            group: launch.group.clone(),
            generation,
        }))
    }
}

pub(in crate::launcher) struct Reservation {
    pool: Arc<WorkspacePool>,
    group: Group,
    generation: u64,
}

impl Reservation {
    pub(in crate::launcher) fn until_retired<T, R>(
        self: Arc<Self>,
        ended: impl FnOnce(T) -> R,
    ) -> impl FnOnce(T) -> R {
        move |result| {
            drop(self);
            ended(result)
        }
    }

    fn lend(&self, bytes: u64, state: &mut HoldState) -> Result<u64, u64> {
        let mut ledger = self.pool.lock();
        let usable = self.pool.usable();
        let limit = if state.stopping.is_some() {
            self.pool.bytes
        } else {
            usable
        };
        let pool_room = usable.min(limit.saturating_sub(ledger.lent));
        let group = &ledger.groups[&self.group];
        let available = group.room().min(pool_room);
        if bytes > available {
            return Err(available);
        }
        let lent = ledger.lent.checked_add(bytes).ok_or(available)?;
        let group = ledger.groups.get_mut(&self.group).unwrap();
        let debit = group.serving.get_mut(&self.generation).unwrap();
        debit.loan = debit.loan.checked_add(bytes).ok_or(available)?;
        let ceiling = group.ceiling.unwrap_or(u64::MAX);
        ledger.lent = lent;
        if bytes != 0 && state.since.is_none() {
            state.since = Some(Instant::now());
            ledger.watch.wake();
        }
        Ok(ceiling)
    }

    fn repay(&self, amount: Option<u64>, state: &mut HoldState) {
        let mut ledger = self.pool.lock();
        let group = ledger.groups.get_mut(&self.group).unwrap();
        let debit = group.serving.get_mut(&self.generation).unwrap();
        let bytes = amount.unwrap_or(debit.loan);
        let Some(remaining) = debit.loan.checked_sub(bytes) else {
            return;
        };
        debit.loan = remaining;
        if debit.loan == 0 {
            state.since = None;
        }
        ledger.lent = ledger.lent.checked_sub(bytes).expect("pool loan return");
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut ledger = self.pool.lock();
        let group = ledger.groups.get_mut(&self.group).unwrap();
        let debit = group.serving.remove(&self.generation).unwrap();
        debug_assert_eq!(debit.loan, 0);
        if group.serving.is_empty() {
            ledger.groups.remove(&self.group);
        }
    }
}

pub(in crate::launcher) struct Hold {
    state: Mutex<HoldState>,
}

#[derive(Default)]
struct HoldState {
    since: Option<Instant>,
    stopping: Option<Instant>,
    killed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::launcher) enum Overdue {
    Stop,
    Kill,
}

impl Hold {
    pub(in crate::launcher) fn close(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.stopping.get_or_insert_with(Instant::now);
    }

    pub(in crate::launcher) fn overdue(&self, now: Instant, hold: Duration) -> Option<Overdue> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let late = |at: Instant| now.saturating_duration_since(at) > hold;
        let since = state.since?;
        match state.stopping {
            None if late(since) => {
                state.stopping = Some(now);
                Some(Overdue::Stop)
            }
            Some(stopping) if late(stopping) && late(since) && !state.killed => {
                state.killed = true;
                Some(Overdue::Kill)
            }
            _ => None,
        }
    }
}

pub(in crate::launcher) struct SeatWorkspace {
    root: Arc<Reservation>,
    hold: Arc<Hold>,
}

impl SeatWorkspace {
    pub(in crate::launcher) fn admit(
        pool: &Arc<WorkspacePool>,
        launch: &Launch,
        root_limit: u64,
        journal: bool,
    ) -> Result<(Arc<Reservation>, Option<Self>), u64> {
        let reservation = pool.reserve(launch, root_limit)?;
        let workspace = journal.then(|| Self {
            root: reservation.clone(),
            hold: Arc::new(Hold {
                state: Mutex::default(),
            }),
        });
        Ok((reservation, workspace))
    }

    pub(in crate::launcher) fn hold(&self) -> Arc<Hold> {
        self.hold.clone()
    }
}

impl Workspace for SeatWorkspace {
    fn lend(&self, bytes: u64) -> Result<u64, u64> {
        let mut state = self.hold.state.lock().unwrap_or_else(|e| e.into_inner());
        self.root.lend(bytes, &mut state)
    }

    fn repay(&self, bytes: u64) {
        let mut state = self.hold.state.lock().unwrap_or_else(|e| e.into_inner());
        self.root.repay(Some(bytes), &mut state);
    }
}

impl Drop for SeatWorkspace {
    fn drop(&mut self) {
        let mut state = self.hold.state.lock().unwrap_or_else(|e| e.into_inner());
        self.root.repay(None, &mut state);
    }
}

#[cfg(test)]
fn launch(generation: u64) -> Launch {
    use crate::launcher::session::{Mode, tests::serve_fixture};
    Launch {
        group: Group {
            name: "child".into(),
            incarnation: 3,
        },
        mode: Mode::Serving(generation, serve_fixture(0, None)),
        assembly: vec![0; 32],
        args: Vec::new(),
        recording: None,
        generation: [0; 32],
        place: None,
        seat: None,
        memory: Some(200),
        core_allowances: None,
        net_allowances: None,
    }
}

#[test]
fn the_hold_watch_parks_between_loans_and_expires_during_a_partial_order() {
    use std::io::Write;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::{RecvTimeoutError, channel};
    let pool = WorkspacePool::new(WorkspaceSettings {
        bytes: 100,
        reserve: 10,
        hold_ms: 40,
    });
    let seat = SeatWorkspace::admit(&pool, &launch(1), 60, true)
        .unwrap()
        .1
        .unwrap();
    let hold = seat.hold();
    let (tx, rx) = channel();
    pool.watch(move |limit| {
        let now = Instant::now();
        if let Some(action) = hold.overdue(now, limit) {
            tx.send((action, now)).unwrap();
        }
    })
    .unwrap();
    pool.watch(|_| panic!("duplicate watch")).unwrap();
    let quiet = || {
        assert_eq!(
            rx.recv_timeout(Duration::from_millis(100)),
            Err(RecvTimeoutError::Timeout)
        );
        assert!(matches!(pool.lock().watch, Watch::Parked(_)));
    };
    seat.lend(0).unwrap();
    assert_eq!(seat.lend(91), Err(90));
    quiet();
    seat.lend(5).unwrap();
    seat.repay(5);
    quiet();

    let (mut client, orders) = UnixStream::pair().unwrap();
    client.write_all(&[1]).unwrap();
    let blocked = std::thread::spawn(move || crate::fd_message::read_message(&orders));
    let before = Instant::now();
    seat.lend(5).unwrap();
    seat.repay(4);
    let (action, stop) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(action, Overdue::Stop);
    assert!(stop.duration_since(before) > pool.hold);
    let (action, kill) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(action, Overdue::Kill);
    assert!(kill.duration_since(stop) > pool.hold);
    assert!(!blocked.is_finished());
    client.write_all(b"\0\0\0x").unwrap();
    assert_eq!(blocked.join().unwrap().unwrap().0, b"x");
    drop(seat);
    quiet();
    drop(pool);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)),
        Err(RecvTimeoutError::Disconnected)
    );
}

#[test]
fn seat_destruction_clears_only_the_residual_loan_before_root_retirement() {
    let pool = WorkspacePool::new(WorkspaceSettings {
        bytes: 100,
        reserve: 10,
        hold_ms: 1000,
    });
    let (root, a) = SeatWorkspace::admit(&pool, &launch(1), 60, true).unwrap();
    let a = a.unwrap();
    let b = SeatWorkspace::admit(&pool, &launch(2), 60, true)
        .unwrap()
        .1
        .unwrap();
    let balances = || {
        let ledger = pool.lock();
        (ledger.lent, ledger.groups[&launch(1).group].room())
    };
    assert_eq!(a.lend(50), Ok(200));
    assert_eq!(b.lend(31), Err(30));
    assert_eq!(b.lend(30), Ok(200));
    assert_eq!(balances(), (80, 0));
    a.repay(20);
    assert_eq!(balances(), (60, 20));
    drop(a);
    assert_eq!(balances(), (30, 50));
    drop(root);
    assert_eq!(balances(), (30, 110));
    assert_eq!(b.lend(61), Err(60));
    assert_eq!(b.lend(60), Ok(200));
    drop(b);
    let ledger = pool.lock();
    assert_eq!(ledger.lent, 0);
    assert!(ledger.groups.is_empty());
}
