use super::*;
use crate::fd_message::{read_message, write_message};
use crate::launcher::pack_host::{
    Notice, Order,
    front::{Legs, Origin, Publication, Side},
};
use std::io::{self, Read, Write};
use std::net::Shutdown;

fn worker() {
    let mut orders = UnixStream::from(
        crate::launcher::above_launch_slots(crate::launcher::pack_host::ORDER_FD).unwrap(),
    );
    let mut held = std::collections::BTreeMap::new();
    let mut legs = Legs::default();
    while let Ok((bytes, rights)) = read_message(&mut orders) {
        match Order::decode(&bytes).unwrap() {
            Order::Start(start) => {
                let child = start.launch.child();
                let mut rights = rights.into_iter();
                let mut control = UnixStream::from(rights.next().unwrap());
                write_message(&mut orders, &Notice::Started(child.clone()).encode(), &[]).unwrap();
                let ready = PlaceReady {
                    version: 0,
                    store_hi: 0,
                    store_lo: 0,
                    release: vec![1; 32],
                    ready_ns: 1,
                    ingress_sockets: 2,
                    read: vec![],
                    describe: vec![],
                };
                write_message(&mut control, &HostReply::Opened(ready).encode(), &[]).unwrap();
                held.insert(child, (control, rights));
            }
            Order::Front(owner, action) => {
                let live = held.contains_key(&owner.child());
                legs.apply(owner, action, rights, live);
            }
            _ => panic!("a scoped end sent a Place lifecycle order"),
        }
    }
}

struct WriterLeg(UnixStream);

impl Origin for WriterLeg {
    fn try_release(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.write(data)
    }
    fn abort(&mut self) -> io::Result<()> {
        self.0.shutdown(Shutdown::Both)
    }
}

#[test]
fn two_births_and_three_legs_keep_one_worker() {
    const LAW: &str = "launcher::laws::front_process::two_births_and_three_legs_keep_one_worker";
    if std::env::var_os("HIRSEL_LAW_FRONT_WORKER").is_some() {
        return worker();
    }
    let dir = tempfile::tempdir().unwrap();
    let state = crate::launcher::private_dir(dir.path().join("state")).unwrap();
    let launcher = Launcher::new(&state, Leader, || {
        Ok(Modules(images(dir.path(), &["exit 91"])))
    })
    .unwrap();
    let mut rig = Rig { dir, launcher };
    let work = rig.work();
    let host = work.join("worker");
    fs::write(&host,format!("#!/bin/sh\nexport HIRSEL_LAW_FRONT_WORKER=1\nexec \"{}\" --test-threads=1 --exact {LAW}\n",std::env::current_exe().unwrap().display())).unwrap();
    fs::set_permissions(&host, fs::Permissions::from_mode(0o755)).unwrap();
    rig.launcher.supervise_pack_host(
        host,
        crate::launcher::pack_host::WorkspaceSettings::DEFAULT,
        2,
        work,
    );
    let mut routes = Vec::new();
    for (n, name) in [(1, "isle"), (2, "ridge")] {
        let route = Publication {
            birth: name.into(),
            incarnation: 1,
            publication: 1,
        };
        rig.ask(Request::Bind(route.group(), String::new(), String::new()));
        let Request::Start(mut order) = launch(0, Mode::Serving(n, serve(0, None))) else {
            unreachable!()
        };
        order.group = route.group();
        let child = order.child();
        rig.launcher.handle(Request::Start(order));
        rig.until(|events| {
            events
                .iter()
                .any(|e| matches!(e,Event::Placed(c,HostReply::Opened(_)) if *c==child))
        });
        rig.ask(Request::SelectServing(child.clone(), n));
        rig.ask(Request::Command(child.clone(), HostCommand::StoreAccepted));
        rig.launcher.supervisor.accept_for_law(child, n);
        rig.launcher.register_front(route.clone(), 4).unwrap();
        routes.push(route);
    }
    let launcher = &mut rig.launcher;
    let pid = launcher.pack_host_pid().unwrap();
    let mut exchanges = Vec::new();
    for (index, serial, grant) in [(0, 1, 7), (0, 2, 8), (1, 1, 7)] {
        let (writer, peer) = UnixStream::pair().unwrap();
        writer.set_nonblocking(true).unwrap();
        peer.set_nonblocking(true).unwrap();
        let exchange = launcher
            .reserve_front(
                &routes[index],
                serial,
                index as u64 + 1,
                Box::new(WriterLeg(writer)),
            )
            .unwrap();
        let expected = Selection {
            generation: [0; 32],
            activation: 0,
            assembly: vec![0; 32],
        };
        launcher
            .classify_front(&exchange, grant, &expected)
            .unwrap();
        launcher.admit_front(&exchange, &expected).unwrap();
        exchanges.push((exchange, peer));
    }
    let mut byte = [0];
    for (i, (exchange, peer)) in exchanges.iter_mut().enumerate() {
        launcher.front_output(exchange, &[i as u8]).unwrap();
        peer.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [i as u8]);
    }
    for (i, selection) in [vec![7], vec![]].into_iter().enumerate() {
        let operation = 20 + i as u64;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut sides = BTreeSet::new();
        loop {
            let receipts = launcher
                .end_front(&routes[0], operation, &selection)
                .unwrap();
            for proof in receipts {
                assert_eq!(proof.owner().owner, i as u64 + 1);
                sides.insert(proof.owner().side.clone());
                launcher.reconcile_front(&proof).unwrap();
            }
            if launcher
                .front_status(&routes[0], operation)
                .unwrap()
                .pending
                .is_empty()
            {
                break;
            }
            assert!(Instant::now() < deadline);
            launcher.turn(Duration::from_millis(5)).unwrap();
        }
        assert_eq!(sides, BTreeSet::from([Side::Origin, Side::Holder]));
        assert_eq!(exchanges[i].1.read(&mut byte).unwrap(), 0);
        assert!(
            launcher
                .front_policy_committed(&routes[0], operation)
                .unwrap()
                .confirmed()
        );
        assert_eq!(launcher.pack_host_pid(), Some(pid));
        for (exchange, peer) in &mut exchanges[i + 1..] {
            launcher.front_output(exchange, b"k").unwrap();
            peer.read_exact(&mut byte).unwrap();
            assert_eq!(byte, *b"k");
            launcher.front_input(exchange, b"p").unwrap();
            assert_eq!(launcher.dispatch_front(exchange, &mut byte).unwrap(), 1);
            assert_eq!(byte, *b"p");
        }
    }
    launcher.finish_front(&exchanges[2].0).unwrap();
}
