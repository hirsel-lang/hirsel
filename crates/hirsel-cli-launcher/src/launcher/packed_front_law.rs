// The test acts as Catalog, with pre-provisioned issuer records. The ingress, command
// transport, packed execution, policy transaction and cut receipts are real.
use super::*;
use crate::launcher::{
    ingress,
    objects::AssembledArtifact,
    pack_host::{WorkspaceSettings, front::Publication},
    stores::Stores,
};
use hirsel_code_admission::AssemblyRecord;
use hirsel_code_admission::ObjectKind;
use hirsel_code_admission::code_store::CodeStore;
use hirsel_core_ids::ContentHash;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const ALICE: &str = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BOB: &str = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaab";
const HUB: &str = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaac";
const UPGRADE: &[u8] = b"HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\nSec-WebSocket-Protocol: hirsel.18\r\n\r\n";

fn fixture(key: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os(key).unwrap())
        .canonicalize()
        .unwrap()
}

fn build(state: &Path, stores: &Stores, name: &str) -> Vec<u8> {
    let code = state.join("code");
    let source = state.join(name);
    fs::create_dir(&source).unwrap();
    let (manifest, body) = match name {
        "front_birth" => (
            include_str!("../testdata/front_birth/hirsel.hcfg"),
            include_str!("../testdata/front_birth/main.hirsel"),
        ),
        "front_hub" => (
            include_str!("../testdata/front_hub/hirsel.hcfg"),
            include_str!("../testdata/front_hub/main.hirsel"),
        ),
        _ => unreachable!(),
    };
    fs::write(source.join("hirsel.hcfg"), manifest).unwrap();
    fs::write(source.join("main.hirsel"), body).unwrap();
    let path = state.join(format!("{name}.mod"));
    let built = Command::new(fixture("HIRSEL_PLACE_TEST_INSTALL").join("hirsel"))
        .arg("build")
        .arg(source.canonicalize().unwrap())
        .args([
            "--backend",
            "cranelift",
            "--emit",
            "module",
            "--set",
            "place.n_place=4194304",
            "--code-store",
        ])
        .arg(&code)
        .arg("-o")
        .arg(&path)
        .env("HIRSEL_JOBS", "2")
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let module = fs::read(path).unwrap();
    let hash = hirsel_mod::Module::parse(&module).unwrap().header.coreir;
    let len = CodeStore::new(&code)
        .open(ObjectKind::Recipe, hash)
        .unwrap()
        .len();
    let record = AssemblyRecord::new_packed(
        hirsel_core_ir::release_recipe::ObjectRef { hash, len },
        ContentHash::default(),
        hirsel_code_admission::limits::control_limits().decoded_bytes as u64,
        &module,
    );
    stores
        .records()
        .put_assembly(&record, AssembledArtifact::Packed(&module))
        .unwrap();
    stores.resolve(record.identity.0).unwrap();
    record.identity.0.to_vec()
}

fn routes(domain: &str) -> Vec<u8> {
    let mut w = Writer::default();
    for x in [1, 2, 1] {
        w.u64(x);
    }
    w.u32(1);
    w.bytes(HUB.as_bytes());
    w.u64(1);
    w.u32(1);
    w.bytes(format!("*.{domain}").as_bytes());
    w.u32(2); // Dns01
    w.u32(3); // EdgeFeedBirths
    w.bytes(domain.as_bytes());
    w.u32(1);
    w.bytes(&[0; 5]);
    w.bytes(HUB.as_bytes());
    w.u32(0);
    w.bool(false);
    w.0
}

fn start(dir: tempfile::TempDir, stores: Stores, domain: &str) -> (Rig<Stores>, SocketAddr) {
    let state = dir.path().join("state");
    let mut launcher = Launcher::new(&state, Leader, || Ok(stores)).unwrap();
    launcher.supervise_pack_host(
        fixture("HIRSEL_PLACE_TEST_INSTALL").join("libexec/hirsel/pack_host"),
        WorkspaceSettings::DEFAULT,
        3,
        state.clone(),
    );
    let http = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = http.local_addr().unwrap();
    launcher
        .supervise_ingress(
            fixture("HIRSEL_PLACE_TEST_HOST").join("platform_main"),
            state,
            Some(ingress::Edge {
                http,
                https: None,
                quic: None,
            }),
            vec![],
            ingress::WAKE_WAITERS,
        )
        .unwrap();
    launcher.handle(Request::EdgeRoutes(routes(domain)));
    (Rig { dir, launcher }, addr)
}

#[derive(Clone)]
struct Holder {
    child: Child,
    selection: Selection,
    ready: PlaceReady,
    route: Publication,
    generation: u64,
}

fn prepare(
    rig: &mut Rig<Stores>,
    birth: &str,
    generation: u64,
    activation: u64,
    assembly: &[u8],
) -> (Publication, Launch) {
    let route = Publication {
        birth: birth.into(),
        incarnation: 1,
        publication: 7,
    };
    let group = route.group();
    assert!(matches!(
        rig.ask(Request::Bind(group.clone(), String::new(), String::new()))
            .as_slice(),
        [Event::Bound(..)]
    ));
    let mut cfg = serve(activation, None);
    cfg.room = ServingRoom::Required(ResolvedRoom::Pool(PoolId::Static("shared".into())));
    cfg.idle = 60_000;
    let Request::Start(mut order) = launch(0, Mode::Serving(generation, cfg)) else {
        unreachable!()
    };
    order.group = group;
    order.assembly = assembly.to_vec();
    order.args.clear();
    (route, order)
}
fn boot(
    rig: &mut Rig<Stores>,
    birth: &str,
    generation: u64,
    activation: u64,
    assembly: &[u8],
) -> Holder {
    let (route, order) = prepare(rig, birth, generation, activation, assembly);
    finish(rig, route, order, generation, None)
}
fn finish(
    rig: &mut Rig<Stores>,
    route: Publication,
    order: Launch,
    generation: u64,
    wake: Option<(u64, u64)>,
) -> Holder {
    let child = order.child();
    let Mode::Serving(_, serving) = &order.mode else {
        unreachable!()
    };
    let selection = Selection {
        generation: order.generation,
        activation: serving.activation,
        assembly: order.assembly.clone(),
    };
    rig.launcher.handle(match wake {
        Some((id, instance)) => Request::WakeFront(id, instance, order),
        None => Request::Start(order),
    });
    let events = rig.until(|es| {
        es.iter().any(
            |e| matches!(e,Event::Placed(c,HostReply::Opened(_))|Event::Refused(c,_)|Event::Ended(c,_) if c==&child),
        )
    });
    let ready = events
        .iter()
        .find_map(|e| match e {
            Event::Placed(c, HostReply::Opened(r)) if c == &child => Some(r.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("child did not open: {events:?}"));
    assert!(ready.version > 0);
    rig.ask(Request::SelectServing(child.clone(), generation));
    rig.ask(Request::Command(child.clone(), HostCommand::StoreAccepted));
    Holder {
        child,
        selection,
        ready,
        route,
        generation,
    }
}

fn masked(body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x82];
    if body.len() < 126 {
        bytes.push(128 + body.len() as u8);
    } else {
        bytes.push(254);
        bytes.extend(u16::try_from(body.len()).unwrap().to_be_bytes());
    }
    let mask = [1, 2, 3, 4];
    bytes.extend(mask);
    bytes.extend(body.iter().enumerate().map(|(i, b)| *b ^ mask[i % 4]));
    bytes
}

fn frame(bytes: &mut Vec<u8>, body: &[u8]) {
    bytes.push(0x82);
    if body.len() < 126 {
        bytes.push(body.len() as u8);
    } else {
        bytes.push(126);
        bytes.extend(u16::try_from(body.len()).unwrap().to_be_bytes());
    }
    bytes.extend(body);
}

fn read_exact(rig: &mut Rig<Stores>, socket: &mut TcpStream, expected: &[u8]) {
    let end = Instant::now() + Duration::from_secs(5);
    let mut received = vec![0; expected.len()];
    let mut at = 0;
    while at < expected.len() {
        rig.launcher.turn(Duration::from_millis(5)).unwrap();
        match socket.read(&mut received[at..]) {
            Ok(0) => panic!("early EOF at {at}"),
            Ok(n) => at += n,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("{e}"),
        }
        assert!(Instant::now() < end, "writer stopped at {at} bytes");
    }
    assert_eq!(received, expected);
}

fn read_eof(rig: &mut Rig<Stores>, socket: &mut TcpStream) {
    // The writer's stop receipt can precede the peer observing the TCP FIN.
    let end = Instant::now() + Duration::from_secs(5);
    let mut byte = [0];
    while Instant::now() < end {
        match socket.read(&mut byte) {
            Ok(0) => return,
            Ok(_) => panic!("unexpected byte after FrontWriterStopped: {}", byte[0]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                rig.launcher.turn(Duration::from_millis(5)).unwrap();
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => panic!("reading after FrontWriterStopped: {e}"),
        }
    }
    panic!("missing EOF after FrontWriterStopped");
}

fn ticket(sequence: u64) -> HubTicket {
    HubTicket {
        session: [17; 16],
        sequence,
    }
}
fn until() -> u64 {
    hirsel_rt_kernel::host::clock::monotonic_ns().unwrap() + 5_000_000_000
}

const PROBE: &[u8] = b"Bearer fixture-initial";

fn wall() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

struct Contract {
    warm: Vec<u8>,
    initial: Vec<u8>,
    renew: Vec<u8>,
    suffix: Vec<u8>,
}

impl Contract {
    // The test issuer has a fixed deployment and no user-selected exports.
    // These records are installed before the client connects.
    fn install(
        rig: &Rig<Stores>,
        holder: &Holder,
        id: u64,
        owner: u64,
        caller: &[u8],
        instance: u64,
        authority: &str,
        exports: &[Vec<u8>],
    ) -> Self {
        let birth = &holder.route.birth;
        let deadline = wall() + 60_000;
        let challenge = |generation, end| {
            let mut w = Writer::default();
            w.bytes(birth.as_bytes());
            w.bytes(authority.as_bytes());
            w.bytes(b"members");
            w.bytes(b"/hirsel");
            w.bytes(b"https://example.test");
            w.u32(0);
            w.u64(id);
            w.bytes(
                &crate::launcher::place_description::Describe::read(&holder.ready.describe)
                    .unwrap()
                    .digest,
            );
            for n in [7, owner, generation, end] {
                w.u64(n);
            }
            w.0
        };
        let mut suffix = Writer::default();
        suffix.u64(instance);
        suffix.0.push(2);
        suffix.bytes(caller);
        suffix.u32(1); // Calls(false)
        suffix.bool(false);
        suffix.u64(deadline);
        suffix.u32(exports.len() as u32);
        for export in exports {
            suffix.0.extend(export);
        }
        let warm = challenge(holder.generation, deadline);
        let initial = challenge(if birth == ALICE { 0 } else { holder.generation }, deadline);
        let renew = challenge(holder.generation, deadline + 1000);
        let record = rig
            .dir
            .path()
            .join("state/groups")
            .join(HUB)
            .join(format!("{birth}.{owner}"));
        fs::write(record, [warm.as_slice(), &suffix.0].concat()).unwrap();
        Self {
            warm,
            initial,
            renew,
            suffix: suffix.0,
        }
    }
}

fn consult(
    rig: &mut Rig<Stores>,
    hub: &Holder,
    birth: &str,
    seq: u64,
    ask: &[u8],
    credential: Option<&[u8]>,
    expected: Option<&[u8]>,
) {
    consult_issuer(
        rig,
        hub,
        birth,
        seq,
        ask,
        credential,
        expected,
        &mut Default::default(),
    );
}

fn consult_issuer(
    rig: &mut Rig<Stores>,
    hub: &Holder,
    birth: &str,
    seq: u64,
    ask: &[u8],
    credential: Option<&[u8]>,
    expected: Option<&[u8]>,
    pending: &mut std::collections::VecDeque<FrontEvent>,
) -> Vec<u8> {
    let mut payload = Writer(ask.to_vec());
    payload.u32(u32::from(credential.is_some()));
    if let Some(bytes) = credential {
        payload.bytes(bytes);
    }
    let id = ticket(seq);
    rig.launcher.handle(Request::Command(
        hub.child.clone(),
        HostCommand::FrontCall(FrontCall {
            ticket: id,
            slot: "issuer".into(),
            birth: birth.into(),
            limit: 1048576,
            end_ns: until(),
            arg: payload.0,
        }),
    ));
    let events = rig.until(|es| {
        es.iter().any(
            |e| matches!(e, Event::Placed(c,HostReply::CallAnswer(t,_)) if c==&hub.child && *t==id),
        )
    });
    save_front_events(&events, pending);
    let reply = events
        .into_iter()
        .find_map(|e| match e {
            Event::Placed(c, HostReply::CallAnswer(t, body)) if c == hub.child && t == id => {
                Some(body)
            }
            _ => None,
        })
        .unwrap();
    if let Some(suffix) = expected {
        assert_eq!(
            reply,
            [&[0][..], ask, suffix].concat(),
            "issuer decision {seq}"
        );
    } else {
        assert_eq!(reply, [23], "issuer refusal {seq}");
    }
    reply
}

// Copy both schemas from the live Describe, including the query's result
// descriptor. The issuer, never the incoming Wants, chooses the export set.
fn authorized(holder: &Holder) -> Vec<Vec<u8>> {
    let description =
        crate::launcher::place_description::Describe::read(&holder.ready.describe).unwrap();
    let mut r = Reader::new(&holder.ready.describe);
    let _ = r.fixed::<8>().unwrap();
    assert_eq!(r.bytes().unwrap(), description.digest);
    let _ = r.string().unwrap();
    let _ = r.u64().unwrap();
    let _ = r.bytes().unwrap();
    let n = if holder.route.birth == HUB { 1 } else { 2 };
    assert_eq!(r.u32().unwrap(), n);
    assert_eq!(description.exported.len(), n as usize);
    let mut exports = Vec::new();
    for (i, entry) in description.exported.iter().enumerate() {
        let kind = r.u32().unwrap();
        assert_eq!(kind, if i == 0 { 1 } else { 2 });
        assert_eq!(r.bytes().unwrap(), entry.identity);
        let mut export = Writer::default();
        export.bytes(&entry.identity);
        export.u32(kind);
        export.bytes(r.slice().unwrap());
        export.bytes(r.slice().unwrap());
        let recovery = r.u32().unwrap();
        assert_eq!(recovery, u32::from(i == 0));
        if recovery == 1 {
            assert!(matches!(
                entry.recovery,
                Some(crate::launcher::place_description::Recovery::Unrecovered)
            ));
            assert_eq!(r.u32().unwrap(), 1);
        }
        let _ = r.u64().unwrap();
        let reads = r.u32().unwrap();
        assert_eq!(reads, u32::from(i == 1));
        if reads == 1 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u64().unwrap(), entry.args_fp);
        assert_eq!(r.u64().unwrap(), entry.result_fp);
        assert_eq!(r.bytes().unwrap(), entry.revision);
        export.u64(entry.args_fp);
        export.u64(entry.result_fp);
        export.bytes(&entry.revision);
        export.u32(recovery);
        if recovery == 1 {
            export.u32(1);
        }
        exports.push(export.0);
    }
    exports
}

struct Link<'a> {
    contract: Contract,
    holder: &'a Holder,
    socket: TcpStream,
    id: u64,
    caller: &'a [u8],
    export: Vec<u8>,
    activation: u64,
}

fn save_front_events(events: &[Event], pending: &mut std::collections::VecDeque<FrontEvent>) {
    for event in events {
        if let Event::Front(front) = event {
            pending.push_back(front.clone());
        }
    }
}

fn deliver(
    holder: &Holder,
    id: u64,
    caller: &[u8],
    rig: &mut Rig<Stores>,
    seq: u64,
    request: &[u8],
    pending: &mut std::collections::VecDeque<FrontEvent>,
) -> Vec<u8> {
    let mut d = Writer::default();
    // The Front names the deployment its Welcome selected: the Describe digest.
    let deployment = crate::launcher::place_description::Describe::read(&holder.ready.describe)
        .unwrap()
        .digest;
    d.u64(holder.generation);
    d.bytes(&deployment);
    d.0.push(2);
    d.bytes(caller);
    d.0.extend(request);
    assert!(!d.0.windows(PROBE.len()).any(|part| part == PROBE));
    let child = &holder.child;
    let t = ticket(seq);
    rig.launcher.handle(Request::Command(
        child.clone(),
        HostCommand::FrontDelivery(id, t, until(), d.0),
    ));
    let events = rig.until(|es| {
        es.iter().any(
            |e| matches!(e,Event::Placed(c,HostReply::CallAnswer(got,_)) if c==child && *got==t),
        )
    });
    save_front_events(&events, pending);
    let payload = events
        .into_iter()
        .find_map(|e| match e {
            Event::Placed(c, HostReply::CallAnswer(got, data)) if &c == child && got == t => {
                Some(data)
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(payload.first(), Some(&0), "delivery {seq}: {payload:?}");
    payload[1..].to_vec()
}

impl<'a> Link<'a> {
    fn deliver(&self, rig: &mut Rig<Stores>, seq: u64, request: &[u8]) -> Vec<u8> {
        deliver(
            self.holder,
            self.id,
            self.caller,
            rig,
            seq,
            request,
            &mut Default::default(),
        )
    }

    fn output(&mut self, rig: &mut Rig<Stores>, data: Vec<u8>) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        rig.launcher
            .handle(Request::OutputFront(self.id, now + 30_000, data.clone()));
        read_exact(rig, &mut self.socket, &data);
    }

    fn open(
        rig: &mut Rig<Stores>,
        addr: SocketAddr,
        h: &'a Holder,
        hub: &Holder,
        wake: Option<Launch>,
        connection: u64,
        caller: &'a [u8],
        instance: u64,
        owner: u64,
        seq: u64,
    ) -> Self {
        let description =
            crate::launcher::place_description::Describe::read(&h.ready.describe).unwrap();
        let entry = &description.exported[0];
        let exports = authorized(h);
        let contract = Contract::install(
            rig,
            h,
            connection,
            owner,
            caller,
            instance,
            &format!("{}.apps.test", h.route.birth),
            &exports,
        );
        let mut socket = TcpStream::connect(addr).unwrap();
        socket.set_nonblocking(true).unwrap();
        let name = &h.route.birth;
        let head = format!(
            "GET /hirsel HTTP/1.1\r\nHost: {name}.apps.test\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nOrigin: https://example.test\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: hirsel.18\r\nAuthorization: Bearer fixture-initial\r\n\r\n"
        );
        socket.write_all(head.as_bytes()).unwrap();
        let events = rig.until(|es| {
            es.iter()
                .any(|e| matches!(e, Event::Front(FrontEvent::FrontOpening(..))))
        });
        let (id, credential) = events
            .iter()
            .find_map(|e| match e {
                Event::Front(FrontEvent::FrontOpening(id, key, raw))
                    if key == name && raw == head.as_bytes() =>
                {
                    Some((
                        *id,
                        raw.split(|b| *b == 10)
                            .find_map(|line| {
                                line.strip_prefix(b"Authorization: ")?.strip_suffix(b"\r")
                            })
                            .unwrap()
                            .to_vec(),
                    ))
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(id, connection);
        assert_eq!(credential, PROBE);
        assert!(
            rig.ask(Request::ReserveFront(
                id,
                h.route.group(),
                7,
                owner,
                if wake.is_some() { 0 } else { h.generation }
            ))
            .contains(&Event::Front(FrontEvent::FrontReserved(id)))
        );
        consult(rig, hub, name, seq - 6, &contract.warm, None, None);
        consult(
            rig,
            hub,
            name,
            seq - 5,
            &contract.initial,
            Some(&credential),
            Some(&contract.suffix),
        );
        drop(credential);
        let mut activation = h.ready.version;
        if let Some(order) = wake {
            let opened = finish(
                rig,
                h.route.clone(),
                order,
                h.generation,
                Some((id, instance)),
            );
            assert_eq!(opened.ready.release, h.ready.release);
            assert_eq!(opened.ready.describe, h.ready.describe);
            assert_eq!(opened.selection, h.selection);
            activation = opened.ready.version;
            consult(
                rig,
                hub,
                name,
                seq - 4,
                &contract.warm,
                None,
                Some(&contract.suffix),
            );
        }
        let mut stale = contract.renew.clone();
        let at = stale.len() - 16;
        stale[at] ^= 1;
        consult(rig, hub, name, seq - 3, &stale, None, None);
        consult(
            rig,
            hub,
            name,
            seq - 2,
            &contract.renew,
            None,
            Some(&contract.suffix),
        );
        consult(rig, hub, name, seq - 1, &contract.renew, None, None);
        assert!(
            rig.ask(Request::ClassifyFront(id, instance, h.selection.clone()))
                .contains(&Event::Front(FrontEvent::FrontClassified(id)))
        );
        rig.ask(Request::UpgradeFront(id, UPGRADE.to_vec()));
        read_exact(rig, &mut socket, UPGRADE);
        let mut slots = Writer::default();
        slots.u32(0);
        slots.u32(1);
        slots.bytes(&entry.identity);
        slots.u64(entry.args_fp);
        slots.u64(entry.result_fp);
        slots.u32(1);
        slots.u32(1);
        slots.u32(1);
        slots.u64(65536);
        slots.u32(65536);
        let mut hello = slots.0.clone();
        hello.extend([0; 4]);
        hello.extend(65536u32.to_le_bytes());
        socket.write_all(&masked(&hello)).unwrap();
        rig.until(|es| es.contains(&Event::Front(FrontEvent::FrontHello(id, hello.clone()))));
        assert!(
            rig.ask(Request::AdmitFront(id, h.selection.clone()))
                .contains(&Event::Front(FrontEvent::FrontAdmitted(id)))
        );
        let mut link = Self {
            holder: h,
            contract,
            socket,
            id,
            caller,
            export: exports[0].clone(),
            activation,
        };
        let answer = link.deliver(rig, seq, &slots.0);
        assert_eq!(&answer[..8], &[0, 0, 0, 0, 4, 0, 0, 0]);
        let (welcome, placed) = answer[4..].split_at(answer.len() - 16);
        assert_eq!(placed, [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let mut output = vec![];
        frame(&mut output, &[welcome, &[2, 0]].concat());
        frame(&mut output, &[5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        link.output(rig, output);
        link
    }
    fn call(&mut self, rig: &mut Rig<Stores>, seq: u64, id: u64, arg: u64, expected: u64) -> u64 {
        let mut item = Writer::default();
        item.u64(id);
        item.u32(0);
        item.u32(5000);
        item.bytes(&arg.to_le_bytes());
        item.u32(0);
        let mut wire = Writer::default();
        for n in [1, 1, 1, 8] {
            wire.u32(n);
        }
        wire.0.extend(&item.0);
        wire.u32(0);
        self.socket.write_all(&masked(&wire.0)).unwrap();
        rig.until(|es| {
            es.contains(&Event::Front(FrontEvent::FrontInput(
                self.id,
                wire.0.clone(),
            )))
        });
        let mut request = Writer::default();
        request.u32(1);
        request.0.extend(&self.export);
        request.0.extend(&item.0);
        let answer = self.deliver(rig, seq, &request.0);
        let mut reply = Reader::new(&answer);
        assert_eq!(reply.u32().unwrap(), 1);
        assert_eq!(reply.u32().unwrap(), 6);
        let version = reply.u64().unwrap();
        assert_eq!(reply.u32().unwrap(), 0);
        assert_eq!(reply.u64().unwrap(), 0);
        for n in [0, 0, 1] {
            assert_eq!(reply.u32().unwrap(), n);
        }
        assert_eq!(reply.u64().unwrap(), id);
        assert_eq!(reply.u32().unwrap(), 0, "{answer:?}");
        let mut result = Writer::default();
        result.u32(0);
        result.u64(expected);
        assert_eq!(reply.bytes().unwrap(), result.0);
        assert_eq!(reply.fixed::<12>().unwrap(), [0; 12]);
        assert!(reply.finished());
        let mut output = vec![];
        frame(&mut output, &answer[4..]);
        let mut credit = Writer::default();
        credit.u32(13);
        credit.u64(1);
        credit.u64(1 + id);
        credit.u64(65536 + id * (wire.0.len() as u64 - 12));
        credit.u32(1);
        credit.u64(65536);
        frame(&mut output, &credit.0);
        self.output(rig, output);
        version
    }
}

fn policy(hub: &Holder, seq: u64, cut: &FrontPolicyCut) -> Request {
    Request::Command(
        hub.child.clone(),
        HostCommand::FrontPolicy(ticket(seq), until(), cut.clone()),
    )
}

#[path = "packed_front_loopback.rs"]
mod loopback;

#[test]
fn packed_front_cut_preserves_sibling_and_requires_durable_hub_policy() {
    if !crate::launcher::admit::test_installation::in_installed_harness(
        "launcher::laws::packed_front::packed_front_cut_preserves_sibling_and_requires_durable_hub_policy",
    ) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let state = crate::launcher::private_dir(dir.path().join("state")).unwrap();
    fs::create_dir_all(state.join("catalog")).unwrap();
    let images = || {
        Stores::open(
            crate::fixtures::identity_for_test(),
            &state,
            Duration::from_secs(60),
        )
    };
    let stores = images().unwrap();
    let birth = build(&state, &stores, "front_birth");
    let issuer = build(&state, &stores, "front_hub");
    let stores = if let Some(output) = std::env::var_os("HIRSEL_FRONT_FIXTURE_DIR") {
        loopback::serve(Path::new(&output), &state, stores, &birth, &issuer);
        images().unwrap()
    } else {
        stores
    };
    let (mut rig, addr) = start(dir, stores, "apps.test");
    let (route, order) = prepare(&mut rig, ALICE, 1, 0, &birth);
    let b = boot(&mut rig, BOB, 2, 0, &birth);
    let h = boot(&mut rig, HUB, 3, 0, &issuer);
    let a = Holder {
        route,
        child: order.child(),
        generation: 1,
        ..b.clone()
    };
    for holder in [&a, &b, &h] {
        rig.launcher
            .register_front(holder.route.clone(), 4)
            .unwrap();
    }
    let pid = rig.launcher.pack_host_pid().unwrap();
    let mut alice = Link::open(&mut rig, addr, &a, &h, Some(order), 1, b"alice", 9, 1, 7);
    let mut bob = Link::open(&mut rig, addr, &b, &h, None, 2, b"bob", 9, 1, 14);
    let mut manager = Link::open(&mut rig, addr, &h, &h, None, 3, b"bob", 10, 1, 21);
    alice.call(&mut rig, 24, 1, 1, 1);
    let before = bob.call(&mut rig, 25, 1, 1, 1);
    manager.call(&mut rig, 26, 1, 35, 1);
    let cut = FrontPolicyCut {
        group: a.route.group(),
        publication: 7,
        operation: 35,
        instances: vec![9],
        generation: 3,
    };
    let missing = rig.ask(policy(&h, 27, &cut));
    assert!(missing.contains(&Event::Placed(
        h.child.clone(),
        HostReply::CallAnswer(ticket(27), vec![5])
    )));
    let end = Request::EndFront(a.route.group(), 7, 35, vec![9]);
    rig.ask(end.clone());
    assert!(!rig.launcher.front_policy_ready(&h.child, &cut));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !rig
        .launcher
        .front_status(&a.route, 35)
        .unwrap()
        .pending
        .is_empty()
    {
        assert!(Instant::now() < deadline, "missing physical receipts");
        rig.launcher.turn(Duration::from_millis(5)).unwrap();
        rig.ask(end.clone());
    }
    assert!(
        rig.ask(end.clone())
            .contains(&Event::Front(FrontEvent::FrontWriterStopped(
                a.route.group(),
                7,
                35,
                9,
                1,
                1
            )))
    );
    read_eof(&mut rig, &mut alice.socket);
    assert!(!rig.launcher.dispatch_ingress(alice.id, &a.child, b"late"));
    assert_eq!(bob.call(&mut rig, 28, 2, 2, 2), before + 1);
    let mut stale = cut.clone();
    stale.generation = 2;
    assert!(rig.ask(policy(&h, 29, &stale)).contains(&Event::Placed(
        h.child.clone(),
        HostReply::CallAnswer(ticket(29), vec![5])
    )));
    stale = cut.clone();
    stale.instances = vec![11];
    assert!(rig.ask(policy(&h, 30, &stale)).contains(&Event::Placed(
        h.child.clone(),
        HostReply::CallAnswer(ticket(30), vec![5])
    )));
    assert!(!rig.launcher.front_status(&a.route, 35).unwrap().confirmed());
    rig.launcher.handle(policy(&h, 31, &cut));
    rig.until(|es| {
        es.contains(&Event::Front(FrontEvent::FrontPolicyCommitted(
            a.route.group(),
            7,
            35,
        )))
    });
    assert!(rig.launcher.front_status(&a.route, 35).unwrap().confirmed());
    assert_eq!(bob.call(&mut rig, 32, 3, 3, 3), before + 2);
    assert_eq!(rig.launcher.pack_host_pid(), Some(pid));
    let old = bob.contract;
    let alice_activation = alice.activation;
    drop((manager, alice, bob.socket));
    let lock = rig.launcher._lock.try_clone().unwrap();
    drop(rig.launcher);
    lock.unlock().unwrap();
    let (mut rig, addr) = start(rig.dir, images().unwrap(), "apps.test");
    assert!(rig.launcher.front_status(&a.route, 35).unwrap().confirmed());
    assert!(
        rig.ask(end)
            .contains(&Event::Front(FrontEvent::FrontPolicyCommitted(
                a.route.group(),
                7,
                35
            )))
    );
    // A restart activates nothing new: each Store reopens at its genesis activation.
    let restored_a = boot(&mut rig, ALICE, 4, alice_activation, &birth);
    let restored_b = boot(&mut rig, BOB, 5, b.ready.version, &birth);
    let restored_h = boot(&mut rig, HUB, 6, h.ready.version, &issuer);
    assert_eq!(restored_a.ready.version, alice_activation);
    assert_eq!(restored_b.ready.version, b.ready.version);
    assert_eq!(restored_h.ready.version, h.ready.version);
    consult(
        &mut rig,
        &restored_h,
        BOB,
        1,
        &old.initial,
        Some(PROBE),
        None,
    );
    consult(&mut rig, &restored_h, BOB, 2, &old.renew, None, None);
    let mut check = Link::open(
        &mut rig,
        addr,
        &restored_h,
        &restored_h,
        None,
        1,
        b"bob",
        10,
        2,
        9,
    );
    check.call(&mut rig, 10, 1, 35, 2);
    let mut sibling = Link::open(
        &mut rig,
        addr,
        &restored_b,
        &restored_h,
        None,
        2,
        b"bob",
        9,
        2,
        17,
    );
    sibling.call(&mut rig, 24, 1, 4, 4);
}
