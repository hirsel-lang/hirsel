use super::ready::{READ, Readiness, ReadyEvent, Watch};
use super::session::{Event, Wire};
use crate::operator::{Answer, Ask};
use crate::operator_cli::{
    context, pairing,
    transport::{self, CONNECT_TIMEOUT, tls},
};
use hirsel_core_net::sign_key::Generated;
use std::collections::BTreeMap;
use std::io;
use std::net::SocketAddr;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::{Semaphore, oneshot, watch};

const HANDOFF: &str = "launcher-operator.sock";
const PENDING: usize = 32;
const CONNECTIONS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Session {
    generation: u64,
    pid: libc::pid_t,
}

struct Offer {
    session: Session,
    slot: u64,
    key: [u8; 32],
    pairing: bool,
}

struct Broker {
    offers: mpsc::SyncSender<Offer>,
    wake: UnixDatagram,
    session: watch::Receiver<Option<Session>>,
    next: std::sync::atomic::AtomicU64,
    pending: Mutex<BTreeMap<u64, (Session, oneshot::Sender<UnixStream>)>>,
}

struct Slot<'a>(&'a Broker, u64);
impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.pending.lock().unwrap().remove(&self.1);
    }
}

impl Broker {
    async fn offer(
        &self,
        session: Session,
        key: [u8; 32],
        pairing: bool,
    ) -> io::Result<UnixStream> {
        use std::sync::atomic::Ordering::Relaxed;
        let slot = self
            .next
            .try_update(Relaxed, Relaxed, |n| n.checked_add(1))
            .map_err(|_| io::Error::other("operator handoff slots exhausted"))?;
        let (ready, incoming) = oneshot::channel();
        {
            let mut pending = self.pending.lock().unwrap();
            if pending.len() >= PENDING {
                return Err(io::Error::other("operator handoff is busy"));
            }
            pending.insert(slot, (session, ready));
        }
        let _slot = Slot(self, slot);
        self.offers
            .try_send(Offer {
                session,
                slot,
                key,
                pairing,
            })
            .map_err(io::Error::other)?;
        match self.wake.send(&[1]) {
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
            Err(e) => return Err(e),
        }
        tokio::time::timeout(CONNECT_TIMEOUT, incoming)
            .await
            .map_err(|_| io::ErrorKind::TimedOut)?
            .map_err(io::Error::other)
    }

    async fn enroll(&self, session: Session, enrollment: pairing::Enrollment) -> io::Result<()> {
        let pairing::Enrollment {
            key,
            catalog,
            slot,
            expires,
        } = enrollment;
        let mut handoff = self.offer(session, key, true).await?;
        let mut body = [0; 40];
        body[..16].copy_from_slice(&catalog.to_le_bytes());
        body[16..32].copy_from_slice(&slot);
        body[32..].copy_from_slice(&expires.to_le_bytes());
        handoff.write_u32_le(body.len() as u32).await?;
        handoff.write_all(&body).await?;

        let mut echo = [0; 72];
        if handoff.read_u32_le().await? as usize != echo.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        handoff.read_exact(&mut echo).await?;
        if echo[..32] != key || echo[32..] != body {
            return Err(io::Error::other(
                "Catalog confirmed a different operator invitation",
            ));
        }
        match read_answer(&mut handoff).await? {
            Answer::OperatorKey(confirmed, true) if confirmed == key => Ok(()),
            _ => Err(io::Error::other("Catalog refused operator enrollment")),
        }
    }

    async fn claim(&self, socket: UnixStream) -> io::Result<()> {
        let session = self.session.borrow().ok_or(io::ErrorKind::NotConnected)?;
        let socket = socket.into_std()?;
        if super::bootstrap::peer_pid(&socket) != Some(session.pid) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut socket = UnixStream::from_std(socket)?;
        let slot = tokio::time::timeout(CONNECT_TIMEOUT, async {
            if socket.read_u32_le().await? != 8 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            socket.read_u64_le().await
        })
        .await
        .map_err(|_| io::ErrorKind::TimedOut)??;
        let mut pending = self.pending.lock().unwrap();
        if *self.session.borrow() == Some(session)
            && pending
                .get(&slot)
                .is_some_and(|(owner, _)| *owner == session)
        {
            if let Some((_, ready)) = pending.remove(&slot) {
                let _ = ready.send(socket);
            }
        }
        Ok(())
    }
}

pub(super) struct Remote {
    wake: UnixDatagram,
    watch: Watch,
    offers: mpsc::Receiver<Offer>,
    session: watch::Sender<Option<Session>>,
    generation: u64,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    sockets: [PathBuf; 2],
}

impl Remote {
    pub(super) fn start(poll: &Readiness, addr: SocketAddr, state: &Path) -> io::Result<Self> {
        pairing::require_live()?;
        let sockets = [state.join(HANDOFF), state.join(pairing::LOCAL_SOCKET)];
        let handoff = super::cli::bind_control(&sockets[0])?;
        let local = super::cli::bind_control(&sockets[1])?;
        handoff.set_nonblocking(true)?;
        local.set_nonblocking(true)?;
        let host = context::identity(state)?;
        let founder = context::pairing_identity(state)?;
        let (wake, notify) = UnixDatagram::pair()?;
        wake.set_nonblocking(true)?;
        notify.set_nonblocking(true)?;
        let ready_watch = poll.watch(wake.as_raw_fd(), READ)?;
        let (out, offers) = mpsc::sync_channel(PENDING);
        let (session, sessions) = watch::channel(None);
        let (stop, stopped) = oneshot::channel();
        let (ready, started) = mpsc::sync_channel(0);
        let broker = Arc::new(Broker {
            offers: out,
            wake: notify,
            session: sessions,
            next: 1.into(),
            pending: Mutex::default(),
        });
        let state = state.to_owned();
        let thread = std::thread::Builder::new()
            .name("hirsel-operator-listener".into())
            .spawn(move || {
                let run = || -> io::Result<()> {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    runtime.block_on(async {
                        let profile = hirsel_tls::OwnedKex::provisioned()?;
                        let quic = quinn::Endpoint::server(tls::server(&host, profile)?, addr)?;
                        let handoff = tokio::net::UnixListener::from_std(handoff)?;
                        let local = tokio::net::UnixListener::from_std(local)?;
                        if ready.send(Ok(())).is_ok() {
                            Arc::new(Server {
                                quic,
                                profile,
                                local,
                                handoff,
                                host,
                                founder,
                                state,
                                broker,
                            })
                            .run(stopped)
                            .await;
                        }
                        Ok(())
                    })
                };
                if let Err(e) = run() {
                    let _ = ready.send(Err(e));
                }
            })?;
        let remote = Self {
            wake,
            watch: ready_watch,
            offers,
            session,
            generation: 0,
            stop: Some(stop),
            thread: Some(thread),
            sockets,
        };
        started.recv().map_err(io::Error::other)??;
        Ok(remote)
    }

    pub(super) fn session(&mut self, pid: Option<libc::pid_t>) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("operator host generation");
        self.session.send_replace(pid.map(|pid| Session {
            generation: self.generation,
            pid,
        }));
    }

    pub(super) fn offers(&self, events: &[ReadyEvent]) -> Vec<Event> {
        if !self.watch.fired(events) {
            return Vec::new();
        }
        while self.wake.recv(&mut [0]).is_ok() {}
        let current = *self.session.borrow();
        self.offers
            .try_iter()
            .filter(|offer| Some(offer.session) == current)
            .map(|offer| Event::OperatorOffer(offer.slot, offer.key.to_vec(), offer.pairing))
            .collect()
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            #[expect(
                clippy::disallowed_methods,
                reason = "joined in drop: resuming the panic mid-unwind would abort, and the panic hook already reported it"
            )]
            let _ = thread.join();
        }
        for path in &self.sockets {
            let _ = std::fs::remove_file(path);
        }
    }
}

struct Server {
    quic: quinn::Endpoint,
    profile: hirsel_tls::OwnedKex,
    local: tokio::net::UnixListener,
    handoff: tokio::net::UnixListener,
    host: tls::Identity,
    founder: Generated,
    state: PathBuf,
    broker: Arc<Broker>,
}

impl Server {
    async fn run(self: Arc<Self>, mut stopped: oneshot::Receiver<()>) {
        let handshakes = Arc::new(Semaphore::new(CONNECTIONS));
        let quic = Arc::new(Semaphore::new(CONNECTIONS));
        let pairing = Arc::new(Semaphore::new(CONNECTIONS));
        let handoff = Arc::new(Semaphore::new(PENDING));
        let invitations = Arc::new(Mutex::new(pairing::Invitations::default()));
        let issued = Arc::new(tokio::sync::Notify::new());
        loop {
            let deadline = invitations.lock().unwrap().next_deadline();
            tokio::select! {
                _ = async {
                    match deadline {
                        Some(at) => tokio::time::sleep_until(at.into()).await,
                        None => std::future::pending::<()>().await,
                    }
                } => invitations.lock().unwrap().expire(),
                _ = issued.notified() => (),
                _ = &mut stopped => break,
                Some(incoming) = self.quic.accept() => {
                    let Ok(permit) = handshakes.clone().try_acquire_owned() else { incoming.refuse(); continue; };
                    let server = self.clone();
                    let invitations = invitations.clone();
                    let operator = quic.clone();
                    let pairing = pairing.clone();
                    tokio::spawn(async move {
                        let Ok(Ok(conn)) = tokio::time::timeout(CONNECT_TIMEOUT, incoming.into_future()).await else { return };
                        drop(permit);
                        let Ok(evidence) = tls::peer(&conn, server.profile) else { return };
                        let hirsel_tls::PeerAuth::PresentedEd25519(key) = evidence.auth else { return };
                        match evidence.alpn.as_deref() {
                            Some(tls::PAIR) => {
                                let Ok(_permit) = pairing.try_acquire_owned() else { return };
                                let _ = server.pair(&conn, key, &invitations).await;
                            }
                            Some(tls::ALPN) => {
                                let Ok(_permit) = operator.try_acquire_owned() else { return };
                                let _ = exchange(&conn, &server.broker, key).await;
                            }
                            _ => (),
                        }
                    });
                }
                Ok((socket, _)) = self.handoff.accept() => {
                    let Ok(permit) = handoff.clone().try_acquire_owned() else { continue; };
                    let broker = self.broker.clone();
                    tokio::spawn(async move { let _permit = permit; let _ = broker.claim(socket).await; });
                }
                Ok((mut socket, _)) = self.local.accept() => {
                    if socket.peer_cred().is_ok_and(|cred| cred.uid() == crate::operator::operator_uid())
                        && self.broker.session.borrow().is_some()
                        && let Ok(permit) = handoff.clone().try_acquire_owned()
                    {
                        let issued = issued.clone();
                        let server = self.clone();
                        let invitations = invitations.clone();
                        tokio::spawn(async move {
                            let _permit = permit;
                            let _ = tokio::time::timeout(CONNECT_TIMEOUT, async {
                                let store = catalog(&server.state).await?;
                                let invitation = invitations.lock().unwrap().issue(
                                    &server.founder.public, server.host.public_key, store)?;
                                issued.notify_one();
                                socket.write_all(&invitation.encode()).await
                            }).await;
                        });
                    }
                }
            }
        }
    }

    async fn pair(
        &self,
        conn: &quinn::Connection,
        key: [u8; 32],
        invitations: &Mutex<pairing::Invitations>,
    ) -> io::Result<()> {
        let mut sessions = self.broker.session.clone();
        let session = sessions
            .borrow_and_update()
            .ok_or(io::ErrorKind::NotConnected)?;
        tokio::select! {
            _ = sessions.changed() => Err(io::ErrorKind::ConnectionAborted.into()),
            result = pairing::serve(
                conn,
                key,
                invitations,
                &self.founder,
                &self.host,
                async || catalog(&self.state).await,
                async |enrollment| self.broker.enroll(session, enrollment).await,
            ) => result,
        }
    }
}

async fn exchange(conn: &quinn::Connection, broker: &Broker, key: [u8; 32]) -> io::Result<()> {
    let (send, recv) = tokio::time::timeout(CONNECT_TIMEOUT, conn.accept_bi())
        .await
        .map_err(|_| io::ErrorKind::TimedOut)?
        .map_err(io::Error::other)?;
    let mut sessions = broker.session.clone();
    let session = sessions
        .borrow_and_update()
        .ok_or(io::ErrorKind::NotConnected)?;
    tokio::select! {
        _ = sessions.changed() => (),
        result = async {
            let socket = broker.offer(session, key, false).await?;
            transport::relay(socket, send, recv).await;
            Ok::<_, io::Error>(())
        } => result?,
    }
    Ok(())
}

async fn read_answer(socket: &mut UnixStream) -> io::Result<Answer> {
    let size = socket.read_u32_le().await? as usize;
    if size > 4096 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut frame = vec![0; size];
    socket.read_exact(&mut frame).await?;
    Answer::decode(&frame)
}

async fn catalog(state: &Path) -> io::Result<u128> {
    let mut socket = UnixStream::connect(state.join(hirsel_pkg::bundled::OPERATOR_SOCKET)).await?;
    let ask = Ask::Identify.encode();
    socket.write_u32_le(ask.len() as u32).await?;
    socket.write_all(&ask).await?;
    match read_answer(&mut socket).await? {
        Answer::Catalog(hi, lo) => Ok(u128::from(hi) << 64 | u128::from(lo)),
        _ => Err(io::Error::other("Catalog identity unavailable")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operator_cli::test_root::operator_test_root;

    #[test]
    fn pairing_never_opens_tcp() {
        let state = operator_test_root();
        let poll = Readiness::new().unwrap();
        let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = tcp.local_addr().unwrap();
        let _remote = Remote::start(&poll, addr, state.path()).unwrap();
        drop(tcp);
        assert_eq!(
            std::net::TcpStream::connect(addr).unwrap_err().kind(),
            io::ErrorKind::ConnectionRefused
        );
    }

    #[test]
    fn pairing_recording_refuses_before_creating_keys_or_sockets() {
        if std::env::var_os("PAIRING_RECORD_TEST").is_some() {
            use hirsel_cli_args::{Action, Invocation, parse};
            let Action::Invoke(Invocation::Login(login)) =
                parse(["login", "127.0.0.1:1", "--invitation", "missing"].map(String::from))
                    .unwrap()
            else {
                panic!()
            };
            let Action::Invoke(Invocation::HostPair(pair)) =
                parse(["host", "pair", "invite"].map(String::from)).unwrap()
            else {
                panic!()
            };
            let refusal = "operator pairing is unavailable during recording or replay";
            assert_eq!(context::login(login).unwrap_err().to_string(), refusal);
            assert_eq!(context::pair(pair).unwrap_err().to_string(), refusal);
            let state = operator_test_root();
            let Action::Invoke(Invocation::Launcher(request)) = parse(
                [
                    "dev",
                    "launcher",
                    "--state",
                    "unused",
                    "--control",
                    "unused",
                    "--set",
                    "host.operator_listen=127.0.0.1:0",
                ]
                .map(String::from),
            )
            .unwrap() else {
                panic!()
            };
            let compiler =
                hirsel_core_ids::CompilerIdentity::new(hirsel_core_ids::ContentHash([0; 32]));
            assert_eq!(
                super::super::cli::run(compiler, request)
                    .unwrap_err()
                    .to_string(),
                refusal
            );
            let poll = Readiness::new().unwrap();
            let result = Remote::start(&poll, "127.0.0.1:0".parse().unwrap(), state.path());
            assert!(state.path().read_dir().unwrap().next().is_none());
            assert_eq!(result.err().unwrap().kind(), io::ErrorKind::Unsupported);
            return;
        }
        for flag in ["HIRSEL_RECORD", "HIRSEL_RECORD_ID", "HIRSEL_REPLAY"] {
            let mut child = hirsel_test_platform::process::command();
            let dir = operator_test_root();
            child
                .env("PAIRING_RECORD_TEST", "1")
                .env("LISTEN_FDS", "invalid")
                .env(flag, "synthetic")
                .env("XDG_CONFIG_HOME", dir.path());
            hirsel_test_platform::process::run_exactly(
                child,
                "launcher::operator_remote::tests::pairing_recording_refuses_before_creating_keys_or_sockets",
            );
            assert!(dir.path().read_dir().unwrap().next().is_none());
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum Reply {
        WrongCatalog,
        WrongInvitation,
        AnswerOnly,
        AlterEcho(usize),
        WrongLength,
        WrongKey,
        Disabled,
        Interrupted,
        LostAnswer,
        Confirm,
    }

    #[tokio::test]
    async fn pairing_only_acknowledges_the_confirmed_catalog_key() {
        handoffs(&[
            Reply::AnswerOnly,
            Reply::WrongKey,
            Reply::Disabled,
            Reply::Confirm,
        ])
        .await;
    }

    #[tokio::test]
    async fn pairing_refuses_wrong_invitation_or_catalog_before_offering() {
        handoffs(&[Reply::WrongInvitation, Reply::WrongCatalog, Reply::Confirm]).await;
    }

    #[tokio::test]
    async fn pairing_checks_the_echo_of_key_catalog_slot_and_expiry() {
        handoffs(&[
            Reply::AlterEcho(0),
            Reply::AlterEcho(32),
            Reply::AlterEcho(40),
            Reply::AlterEcho(48),
            Reply::AlterEcho(64),
            Reply::WrongLength,
            Reply::Confirm,
        ])
        .await;
    }

    #[tokio::test]
    async fn pairing_interrupted_before_commit_consumes_the_invitation() {
        handoffs(&[Reply::Interrupted, Reply::Confirm]).await;
    }

    #[tokio::test]
    async fn pairing_recovers_a_lost_answer_only_with_a_fresh_invitation() {
        handoffs(&[Reply::LostAnswer, Reply::Confirm]).await;
    }

    async fn respond(handoff: &mut UnixStream, reply: Reply, key: &[u8; 32], slot_expiry: &[u8]) {
        let answer_key = if matches!(reply, Reply::WrongKey) {
            &[7; 32]
        } else {
            key
        };
        let enabled = u8::from(!matches!(reply, Reply::Disabled));
        let answer = [
            &41u32.to_le_bytes()[..],
            &24u32.to_le_bytes(),
            &32u32.to_le_bytes(),
            answer_key,
            &[enabled],
        ]
        .concat();
        if matches!(reply, Reply::AnswerOnly) {
            handoff.write_all(&answer).await.unwrap();
            return;
        }

        let mut request = [0; 44];
        let expected = [
            &40u32.to_le_bytes()[..],
            &2u64.to_le_bytes(),
            &1u64.to_le_bytes(),
            slot_expiry,
        ]
        .concat();
        let size = if matches!(reply, Reply::Interrupted) {
            43
        } else {
            44
        };
        tokio::time::timeout(CONNECT_TIMEOUT, handoff.read_exact(&mut request[..size]))
            .await
            .unwrap()
            .expect("missing framed invitation");
        assert_eq!(request[..size], expected[..size], "{reply:?}");
        if matches!(reply, Reply::Interrupted) {
            return;
        }

        let mut echo = [&key[..], &expected[4..]].concat();
        if let Reply::AlterEcho(at) = reply {
            echo[at] ^= 1;
        }
        let size = if matches!(reply, Reply::WrongLength) {
            71u32
        } else {
            72
        };
        let mut response = [&size.to_le_bytes()[..], &echo].concat();
        if !matches!(reply, Reply::LostAnswer) {
            response.extend_from_slice(&answer);
        }
        handoff.write_all(&response).await.unwrap();
    }

    async fn handoffs(replies: &[Reply]) {
        let state = operator_test_root();
        let poll = Readiness::new().unwrap();
        let start = || {
            let addr = std::net::UdpSocket::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap();
            let mut remote = Remote::start(&poll, addr, state.path()).unwrap();
            remote.session(Some(std::process::id() as libc::pid_t));
            (addr, remote)
        };
        let (addr, remote) = start();
        let local =
            tokio::net::UnixListener::bind(state.path().join(hirsel_pkg::bundled::OPERATOR_SOCKET))
                .unwrap();
        let identify = async |lo| {
            let (mut socket, _) = local.accept().await.unwrap();
            let ask = Ask::Identify.encode();
            assert_eq!(socket.read_u32_le().await.unwrap() as usize, ask.len());
            let mut observed = vec![0; ask.len()];
            socket.read_exact(&mut observed).await.unwrap();
            assert_eq!(observed, ask);
            let reply = Answer::Catalog(1, lo).encode();
            socket.write_u32_le(reply.len() as u32).await.unwrap();
            socket.write_all(&reply).await.unwrap();
        };
        let workstation = operator_test_root();
        let key = context::identity(workstation.path()).unwrap().public_key;
        let redeem = |addr: SocketAddr, invite| {
            let dir = workstation.path().to_owned();
            tokio::task::spawn_blocking(move || {
                pairing::connect(
                    &addr.to_string(),
                    invite,
                    &context::pairing_identity(&dir).unwrap(),
                    &context::identity(&dir).unwrap(),
                )
            })
        };
        let mut slots = std::collections::BTreeSet::new();
        let mut committed = None;
        for &reply in replies {
            let path = state.path().join(pairing::LOCAL_SOCKET);
            let issuing = tokio::task::spawn_blocking(move || {
                let socket = std::os::unix::net::UnixStream::connect(path).unwrap();
                socket.set_read_timeout(Some(CONNECT_TIMEOUT)).unwrap();
                pairing::Invitation::read(socket).unwrap()
            });
            tokio::time::timeout(CONNECT_TIMEOUT, identify(2))
                .await
                .unwrap();
            let invite = issuing.await.unwrap();
            let bytes = invite.encode();
            assert_eq!(&bytes[..8], b"HOPAIR03");
            assert!(slots.insert(bytes[8..24].to_vec()));
            let invite = if matches!(reply, Reply::WrongInvitation) {
                let mut altered = invite.encode();
                *altered.last_mut().unwrap() ^= 1;
                pairing::Invitation::read(&altered[..]).unwrap()
            } else {
                invite
            };
            let client = redeem(addr, invite);
            let lo = if matches!(reply, Reply::WrongCatalog) {
                3
            } else {
                2
            };
            tokio::time::timeout(CONNECT_TIMEOUT, identify(lo))
                .await
                .unwrap();
            if matches!(reply, Reply::WrongCatalog | Reply::WrongInvitation) {
                assert_eq!(
                    client.await.unwrap().err().unwrap().kind(),
                    io::ErrorKind::PermissionDenied
                );
                assert!(remote.offers.try_recv().is_err());
                continue;
            }
            let offer = remote.offers.recv_timeout(CONNECT_TIMEOUT).unwrap();
            assert!(offer.pairing);
            assert_eq!(offer.key, key);
            let mut handoff = UnixStream::connect(state.path().join(HANDOFF))
                .await
                .unwrap();
            handoff.write_u32_le(8).await.unwrap();
            handoff.write_u64_le(offer.slot).await.unwrap();
            respond(&mut handoff, reply, &key, &bytes[8..32]).await;
            handoff.shutdown().await.unwrap();
            let pair = client.await.unwrap();
            if matches!(reply, Reply::Confirm | Reply::LostAnswer) {
                assert_eq!(handoff.read(&mut [0]).await.unwrap(), 0);
            }
            if matches!(reply, Reply::Confirm) {
                committed = Some(pairing::Invitation::read(&bytes[..]).unwrap());
                let paired = pair.unwrap();
                assert_eq!(paired.catalog, (1 << 64) | 2);
                assert_eq!(
                    paired.host_key,
                    context::identity(state.path()).unwrap().public_key
                );
            } else {
                assert_eq!(
                    pair.err().expect("unexpected signed acknowledgment").kind(),
                    io::ErrorKind::PermissionDenied,
                    "{reply:?}"
                );
            }
            let replay = redeem(addr, pairing::Invitation::read(&bytes[..]).unwrap())
                .await
                .unwrap();
            assert_eq!(
                replay.err().unwrap().kind(),
                io::ErrorKind::PermissionDenied
            );
            assert!(remote.offers.try_recv().is_err());
        }
        drop(remote);
        let (addr, restarted) = start();
        let replay = redeem(addr, committed.unwrap()).await.unwrap();
        assert_eq!(
            replay.err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(restarted.offers.try_recv().is_err());
    }
}
