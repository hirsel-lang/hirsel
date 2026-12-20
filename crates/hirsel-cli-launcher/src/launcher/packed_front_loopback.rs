//! Optional private client crossing on the same packed modules as the cut law.
//! Only the test launcher can reserve these sockets. One fresh session per birth.
use super::*;
use std::collections::{BTreeMap, VecDeque};
use std::process::Stdio;

const DOMAIN: &str = "apps.localhost";

fn codec(state: &Path) -> PathBuf {
    let source = state.join("front_codec");
    fs::create_dir(&source).unwrap();
    fs::write(
        source.join("hirsel.hcfg"),
        include_str!("../testdata/front_codec/hirsel.hcfg"),
    )
    .unwrap();
    fs::write(
        source.join("main.hirsel"),
        include_str!("../testdata/front_codec/main.hirsel"),
    )
    .unwrap();
    let path = state.join("codec");
    let output = Command::new(fixture("HIRSEL_PLACE_TEST_INSTALL").join("hirsel"))
        .arg("build")
        .arg(source)
        .args(["--backend", "cranelift", "-o"])
        .arg(&path)
        .env("HIRSEL_JOBS", "2")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    path
}

struct Codec(std::process::Child);

impl Codec {
    fn send(&mut self, data: &[u8]) {
        let input = self.0.stdin.as_mut().unwrap();
        input
            .write_all(&u32::try_from(data.len()).unwrap().to_le_bytes())
            .unwrap();
        input.write_all(data).unwrap();
    }

    fn receive(&mut self) -> Option<Vec<u8>> {
        let output = self.0.stdout.as_mut().unwrap();
        let mut size = [0; 4];
        output.read_exact(&mut size).ok()?;
        let n = u32::from_le_bytes(size) as usize;
        assert!(n <= 262144);
        let mut data = vec![0; n];
        output.read_exact(&mut data).unwrap();
        Some(data)
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

struct Exchange<'a> {
    codec: Codec,
    holder: &'a Holder,
    caller: &'static [u8],
    expires: u64,
    admitted: bool,
}

// Preserve events for the other socket while the fixture waits for one ticket.
fn preserve(rig: &mut Rig<Stores>, pending: &mut VecDeque<FrontEvent>, events: Vec<Event>) {
    for event in events.into_iter().chain(rig.launcher.take_events()) {
        if let Event::Front(front) = event {
            pending.push_back(front);
        }
    }
}

pub(super) fn serve(root: &Path, image_root: &Path, stores: Stores, birth: &[u8], issuer: &[u8]) {
    assert!(root.is_absolute());
    let root = crate::launcher::private_dir(root.to_owned()).unwrap();
    assert!(fs::read_dir(&root).unwrap().next().is_none());
    let dir = tempfile::tempdir().unwrap();
    let state = crate::launcher::private_dir(dir.path().join("state")).unwrap();
    fs::create_dir(state.join("catalog")).unwrap();
    for tree in ["objects", "code"] {
        std::os::unix::fs::symlink(image_root.join(tree), state.join(tree)).unwrap();
    }
    let program = codec(&state);
    let (mut rig, addr) = start(dir, stores, DOMAIN);
    let a = boot(&mut rig, ALICE, 1, 0, birth);
    let b = boot(&mut rig, BOB, 2, 0, birth);
    let hub = boot(&mut rig, HUB, 3, 0, issuer);
    for holder in [&a, &b, &hub] {
        rig.launcher
            .register_front(holder.route.clone(), 4)
            .unwrap();
    }
    assert_eq!(a.ready.describe, b.ready.describe);
    let description =
        crate::launcher::place_description::Describe::read(&a.ready.describe).unwrap();
    let sdk = std::env::var_os("HIRSEL_SDK_DIST")
        .map(|path| fs::canonicalize(path).expect("HIRSEL_SDK_DIST"))
        .unwrap_or_else(|| PathBuf::from("hirsel-sdk-dist"));
    let input = root.join("describe.bin");
    fs::write(&input, &a.ready.describe).unwrap();
    let generated = std::process::Command::new(sdk)
        .current_dir(&root)
        .args([
            "sdk",
            "generate",
            "ts",
            "describe.bin",
            &description.n_place.to_string(),
            "birth",
        ])
        .output()
        .expect("run hirsel-sdk-dist for the browser fixture");
    fs::remove_file(input).unwrap();
    assert!(
        generated.status.success(),
        "{}",
        String::from_utf8_lossy(&generated.stderr)
    );
    let port = addr.port();
    // Route the browser's TCP connection to this listener while preserving
    // the canonical birth authority checked by both Edge and Wire.
    let url = |name| format!("ws://{name}.{DOMAIN}/hirsel");
    fs::write(root.join("connect"), format!("127.0.0.1:{port}\n")).unwrap();
    fs::write(
        root.join("opening"),
        format!("{}\n{}\n", url(ALICE), url(BOB)),
    )
    .unwrap();
    fs::rename(root.join("opening"), root.join("ready")).unwrap();

    let mut links = BTreeMap::<u64, Exchange<'_>>::new();
    let mut opened = BTreeSet::new();
    let mut refused = BTreeSet::new();
    let mut seq = 0;
    let mut pending = VecDeque::new();
    let mut cut = false;
    while !root.join("stop").exists() {
        rig.launcher.turn(Duration::from_millis(10)).unwrap();
        preserve(&mut rig, &mut pending, vec![]);
        if !cut && root.join("end-alice").exists() {
            rig.launcher
                .handle(Request::EndFront(a.route.group(), 7, 35, vec![9]));
            cut = true;
        }
        let Some(event) = pending.pop_front() else {
            continue;
        };
        match event {
            FrontEvent::FrontOpening(id, key, head) => {
                let (holder, caller): (_, &[u8]) = match key.as_str() {
                    ALICE if !cut => (&a, b"alice"),
                    BOB => (&b, b"bob"),
                    _ => {
                        rig.launcher.handle(Request::ReleaseFront(id));
                        continue;
                    }
                };
                if opened.contains(&key) {
                    rig.launcher.handle(Request::ReleaseFront(id));
                    continue;
                }
                let owner = if refused.contains(&key) { 2 } else { 1 };
                let authority = format!("{key}.{DOMAIN}");
                let contract = Contract::install(
                    &rig,
                    holder,
                    id,
                    owner,
                    caller,
                    9,
                    &authority,
                    &authorized(holder),
                );
                let mut codec = Codec(
                    Command::new(&program)
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .spawn()
                        .unwrap(),
                );
                codec.send(&contract.warm);
                codec.send(&head);
                let Some(token) = codec.receive() else {
                    rig.launcher.handle(Request::ReleaseFront(id));
                    continue;
                };
                let reserve = rig.ask(Request::ReserveFront(
                    id,
                    holder.route.group(),
                    7,
                    owner,
                    holder.generation,
                ));
                assert!(reserve.contains(&Event::Front(FrontEvent::FrontReserved(id))));
                seq += 1;
                let decision = consult_issuer(
                    &mut rig,
                    &hub,
                    &key,
                    seq,
                    &contract.warm,
                    Some(&token),
                    (token == PROBE).then_some(contract.suffix.as_slice()),
                    &mut pending,
                );
                if decision == [23] {
                    if !refused.insert(key.clone()) {
                        opened.insert(key);
                    }
                    rig.launcher.handle(Request::ReleaseFront(id));
                    continue;
                }
                opened.insert(key.clone());
                let expires = u64::from_le_bytes(
                    contract.warm[contract.warm.len() - 8..].try_into().unwrap(),
                );
                codec.send(&decision[1..]);
                let response = codec.receive().unwrap();
                assert!(!response.windows(PROBE.len()).any(|part| part == PROBE));
                assert!(
                    rig.ask(Request::ClassifyFront(id, 9, holder.selection.clone()))
                        .contains(&Event::Front(FrontEvent::FrontClassified(id)))
                );
                rig.launcher.handle(Request::UpgradeFront(id, response));
                links.insert(
                    id,
                    Exchange {
                        codec,
                        holder,
                        caller,
                        expires,
                        admitted: false,
                    },
                );
            }
            FrontEvent::FrontHello(id, body) | FrontEvent::FrontInput(id, body) => {
                let Some(link) = links.get_mut(&id) else {
                    continue;
                };
                if wall() >= link.expires || (cut && link.holder.route.birth == ALICE) {
                    rig.launcher.handle(Request::ReleaseFront(id));
                    continue;
                }
                link.codec.send(&body);
                loop {
                    let Some(message) = link.codec.receive() else {
                        rig.launcher.handle(Request::ReleaseFront(id));
                        link.admitted = false;
                        break;
                    };
                    if !link.admitted {
                        assert!(
                            rig.ask(Request::AdmitFront(id, link.holder.selection.clone()))
                                .contains(&Event::Front(FrontEvent::FrontAdmitted(id)))
                        );
                        link.admitted = true;
                    }
                    match message.split_first() {
                        Some((0, request)) => {
                            assert!(wall() < link.expires);
                            seq += 1;
                            let response = deliver(
                                link.holder,
                                id,
                                link.caller,
                                &mut rig,
                                seq,
                                request,
                                &mut pending,
                            );
                            link.codec.send(&response);
                        }
                        Some((1, output)) => {
                            rig.launcher.handle(Request::OutputFront(
                                id,
                                link.expires,
                                output.to_vec(),
                            ));
                            break;
                        }
                        _ => panic!("invalid codec response"),
                    }
                }
            }
            FrontEvent::FrontReleased(id) => {
                rig.launcher.handle(Request::ReleaseFront(id));
                if let Some(mut link) = links.remove(&id)
                    && link.admitted
                {
                    link.codec.send(&[]);
                }
            }
            _ => {}
        }
    }
}
