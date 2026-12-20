//! Package dev wire and member Place laws. The vectors are shared with
//! `core/programs/platform/launcher_wire.hirsel` `session_vectors`, so the Catalog's codec
//! checks the same bytes.
use super::*;
use crate::launcher::session::{
    EndpointBinding, EndpointProtocol, EndpointValue, FrontEvent, Mode, Role, ServiceArg, Wire,
};

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn web_child() -> Child {
    Child {
        group: Group {
            name: "g".into(),
            incarnation: 3,
        },
        role: Role::Serving(7),
    }
}

#[test]
fn dev_requests_match_the_catalog_codec() {
    let events = [
        (
            Event::DevRegister(7, "web".into(), "127.0.0.1:9".into()),
            "2a0000000700000000000000030000007765620b0000003132372e302e302e313a39",
        ),
        (
            Event::DevLaunch(
                9,
                "web".into(),
                vec![0xab, 0xcd],
                vec![
                    ServiceArg::Text("--api".into()),
                    ServiceArg::Endpoint(EndpointValue {
                        consumer: "web".into(),
                        slot: "api".into(),
                        provider: "db".into(),
                        export: "sql".into(),
                        address: String::new(),
                        protocol: EndpointProtocol::Stream,
                        required: true,
                        source: EndpointBinding::Session,
                    }),
                ],
                Mode::Reader(11, 4),
            ),
            "2b00000009000000000000000300000077656202000000abcd0200000000000000050000002d2d6170690100000003000000776562030000006170690200000064620300000073716c00000000010000000102000000060000000b000000000000000400000000000000",
        ),
        (
            Event::Front(FrontEvent::FrontReleased(9)),
            "43000000070000000900000000000000",
        ),
        (
            Event::DevPrepare(6, "h".into(), Some("a".into()), vec![], vec![]),
            "42000000060000000000000001000000680100000001000000610000000000000000",
        ),
        (
            Event::DevClasses(
                5,
                "h".into(),
                vec![0xab, 0xcd],
                vec![(2, published("a", 3))],
                vec![published("a", 3)],
            ),
            "3e0000000500000000000000010000006802000000abcd0100000002000000010000006101000000000000000200000000000000000000000000000003000000000000000000000000000000000000000000000000000000000000000000000000000000000000000100000001000000610100000000000000020000000000000000000000000000000300000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        ),
    ];
    for (event, bytes) in events {
        assert_eq!(hex::encode(&event.encode()), bytes, "{event:?}");
        assert_eq!(Event::decode(&hex(bytes)).unwrap(), event);
    }
    let requests = [
        (
            Request::DevResult(7, Some(web_child()), String::new(), Some(3)),
            "260000000700000000000000010000000100000067030000000000000001000000070000000000000000000000010000000300000000000000",
        ),
        (
            Request::DevResult(8, None, "busy".into(), None),
            "26000000080000000000000000000000040000006275737900000000",
        ),
    ];
    for (request, bytes) in requests {
        assert_eq!(hex::encode(&request.encode()), bytes, "{request:?}");
        assert_eq!(Request::decode(&hex(bytes)).unwrap(), request);
    }
    // An answer without the Place field is the old shape, and is refused.
    let old = hex(
        &"260000000700000000000000010000000100000067030000000000000001000000070000000000000000000000010000000300000000000000"
            [..114 - 24],
    );
    assert!(Request::decode(&old).is_err());
    // An unknown endpoint protocol or binding is refused, not read as another.
    for (at, tag) in [(77, "05000000"), (82, "04000000")] {
        let mut bad = "2b00000009000000000000000300000077656202000000abcd0200000000000000050000002d2d6170690100000003000000776562030000006170690200000064620300000073716c00000000010000000102000000060000000b000000000000000400000000000000".to_owned();
        bad.replace_range(at * 2..at * 2 + 8, tag);
        assert!(Event::decode(&hex(&bad)).is_err(), "{at}");
    }
}

/// A Published class line with `children`, every other field empty, as the Catalog's
/// codec writes it.
fn published(param: &str, children: u64) -> crate::operator::ClassLine {
    use crate::operator::{ClassCeiling, ClassLine, Code, Disposal};
    ClassLine {
        delegation: None,
        param: param.into(),
        code: Code::Published(Vec::new(), 2),
        ceiling: ClassCeiling {
            front: None,
            other: Vec::new(),
            cores: None,
        },
        children,
        memory: None,
        retire: Disposal::Keep,
        room: None,
        fork: None,
        origin: None,
        asset_bytes: 0,
        net_allowances: None,
    }
}

fn link() -> CatalogLink {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut link = CatalogLink::default();
    for member in ["web", "worker"] {
        link.members.insert(
            member.into(),
            Member {
                listener: listener.try_clone().unwrap(),
                route: crate::launcher::place_key(member).map(str::to_owned),
                place: None,
            },
        );
    }
    link
}

fn reply(place: Option<u64>, error: &str) -> DevReply {
    DevReply {
        child: None,
        error: error.into(),
        place,
    }
}

/// A member's Place is the one its Catalog persisted, whatever order this session registers
/// its members in; the Catalog never moves it, and an accepted answer always names it.
#[test]
fn a_member_keeps_the_place_its_catalog_reports() {
    // A restarted session registers `worker` first; the Catalog still answers with the
    // Places it gave `web` (1) and `worker` (2) in the session before.
    let mut link = link();
    link.settle("worker", &reply(Some(2), "busy")).unwrap();
    link.settle("web", &reply(Some(1), "")).unwrap();
    assert_eq!(
        (link.place("web"), link.place("worker")),
        (Some(1), Some(2))
    );
    // A refusal for an unknown member names no Place and changes none.
    link.settle("web", &reply(None, "the group is not a package dev member"))
        .unwrap();
    assert_eq!(link.place("web"), Some(1));
    // An answer that moves a member, or accepts one without its Place, is refused.
    assert!(link.settle("web", &reply(Some(2), "")).is_err());
    assert!(link.settle("worker", &reply(None, "")).is_err());
    assert_eq!(
        (link.place("web"), link.place("worker")),
        (Some(1), Some(2))
    );
}

#[test]
fn dev_observes_started_and_ended_children_in_order_across_incarnations() {
    use session::{End, Phase};

    let mut rig = crate::launcher::laws::rig(&[]);
    let launcher = &mut rig.launcher;
    launcher.dev = Some(link());
    let first = web_child();
    let mut member = first.clone();
    member.group.name = "web".into();
    let mut next = first.clone();
    next.group.incarnation += 1;
    let end = End {
        status: Status::Code(7),
        report: None,
        readable: false,
        oom_kills: None,
        ordered_stop: false,
    };
    let started = Event::Launched(first.clone(), Phase::Started);
    let ended = Event::Ended(first.clone(), end.clone());
    let restarted = Event::Launched(next.clone(), Phase::Started);
    launcher.apply_notices(vec![
        ChildNotice::Event(Event::Launched(member, Phase::Started)),
        ChildNotice::Event(Event::Launched(first.clone(), Phase::Pending)),
        ChildNotice::Event(started.clone()),
    ]);
    assert_eq!(
        launcher.dev.as_mut().unwrap().take_events(),
        [started.clone()]
    );
    launcher.emit(started);
    launcher.apply_notices(vec![
        ChildNotice::Event(ended.clone()),
        ChildNotice::Event(Event::Launched(first, Phase::Exited(end))),
        ChildNotice::Event(restarted.clone()),
    ]);
    let catalog = launcher.dev.as_mut().unwrap();
    assert_eq!(catalog.take_events(), [ended, restarted]);
    assert!(catalog.take_events().is_empty());
    let wake = Event::Launched(web_child(), Phase::Started);
    launcher.emit(wake.clone());
    assert_eq!(launcher.dev.as_mut().unwrap().take_events(), [wake]);
}
