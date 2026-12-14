use super::*;

fn read_head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    String::from_utf8(head).unwrap()
}

#[test]
fn proxied_calls_join_exactly_their_own_receipts_or_refuse() {
    use super::super::calls::CallRing;
    use super::super::history::{DevHistory, Frame as Outbox, Ledger, Source};
    use super::super::history_tests::{Executed, outbox, receipt_of, single_of};
    use hirsel_client::protocol::{CallItem, CallStart, Done, Server, StreamId};
    use std::{sync::Mutex, time::Instant};

    let store = (1, 2);
    let entry = entry_id("pkg/main/put_row(v1)");
    let (ledger, history) = DevHistory::start(1 << 20, "app").unwrap();
    let scope = ledger.scope("app", store).unwrap();
    let mut records: Vec<(u64, u8, Vec<u8>)> = (1..=4)
        .map(|serial| {
            (
                serial,
                0,
                single_of(store, serial + 2, serial, vec![(b"k", vec![serial as u8])]),
            )
        })
        .collect();
    for (image, connection, ordinal, position, outcome) in [
        (1, 10, 1, 0, 0x0a),
        (2, 10, 2, 1, 0x0b),
        (3, 11, 1, 0, 0x0c),
        (4, 12, 1, 0, 0x0e),
    ] {
        let serial = records.len() as u64 + 1;
        records.push((
            serial,
            1,
            receipt_of(&Executed {
                image,
                store,
                head: image + 2,
                connection,
                ordinal,
                position,
                entry: &entry,
                args: &[0xaa],
                subject: b"local",
                outcome: &[outcome],
            }),
        ));
    }
    let data = outbox(&records);
    ledger.frame(
        Source {
            scope,
            store,
            open: 1,
        },
        Outbox {
            first: 1,
            last: records.len() as u64,
            total: data.len() as u64,
            offset: 0,
            data: &data,
        },
        history.budget(),
    );

    let v1 = describe_with(vec![exported(
        EntryKind::Transact,
        "pkg/main/put_row(v1)",
        50,
        60,
        Some(hirsel_sdk::Recovery::Unrecovered),
    )]);
    let ring = Arc::new(Mutex::new(CallRing::in_memory()));
    let current = Releases::for_member("app");
    {
        let mut rel = current.lock().unwrap();
        rel.set_calls(Arc::clone(&ring));
        rel.set_history(Arc::clone(&ledger));
        rel.publish(Some(Release::Place(Arc::clone(&v1))));
    }
    let codec = Arc::new(Schema::read(hirsel_bundled::FRAME_SCHEMA).unwrap());

    let connect = |join: &str, outcomes: &[u8]| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (relay, _) = listener.accept().unwrap();
        let backend = TcpListener::bind("127.0.0.1:0").unwrap();
        let backend_addr = backend.local_addr().unwrap();
        let serving = thread::spawn({
            let current = Arc::clone(&current);
            let codec = Arc::clone(&codec);
            move || {
                session::serve(relay, backend_addr, current, None, codec).map_err(|e| e.to_string())
            }
        });
        let (request, switching) = upgrade_heads();
        let spoofed = request.replacen("\r\n\r\n", "\r\nx-HIRSEL-dev-history: 1:10\r\n\r\n", 1);
        client.write_all(spoofed.as_bytes()).unwrap();
        let (mut place, _) = backend.accept().unwrap();
        for s in [&client, &place] {
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        }
        let forwarded = read_head(&mut place);
        assert!(
            !forwarded
                .to_ascii_lowercase()
                .contains("x-hirsel-dev-history"),
            "{forwarded}"
        );
        let answered = switching.replacen(
            "\r\n\r\n",
            &format!("\r\nX-Hirsel-Dev-History: {join}\r\n\r\n"),
            1,
        );
        place.write_all(answered.as_bytes()).unwrap();
        let relayed = read_head(&mut client);
        assert!(
            !relayed
                .to_ascii_lowercase()
                .contains("x-hirsel-dev-history"),
            "{relayed}"
        );

        let hello = Frame::Hello(
            vec![Want {
                identity: entry_id("pkg/main/put_row(v1)"),
                args_fp: 50,
                result_fp: 60,
                recovery: Some(Recovery::Unrecovered),
            }],
            WindowWant {
                calls: 4,
                byte_count: 1024,
                head_bytes: 256,
            },
            None,
            262_144,
        );
        write_ws_frame(&mut client, true, 2, &encode(&hello).unwrap());
        let _ = read_ws_frame(&mut place);
        write_ws_frame(&mut place, false, 2, &encode(&welcome_frame()).unwrap());
        write_ws_frame(
            &mut place,
            false,
            2,
            &encode(&Frame::Placed(Entry::Ready(0))).unwrap(),
        );
        for _ in 0..2 {
            let _ = read_ws_frame(&mut client);
        }

        let stream = |p: u64| StreamId { t: 1, n: 2 + p };
        let starts = (0..outcomes.len() as u64)
            .map(|p| {
                CallStart::StreamStart(
                    2,
                    CallItem {
                        stream: stream(p),
                        p,
                        slot: 0,
                        deadline_ms: 1000,
                        arg: vec![0xaa],
                        trace: None,
                    },
                )
            })
            .collect();
        write_ws_frame(
            &mut client,
            true,
            2,
            &encode(&Frame::Call(starts, vec![])).unwrap(),
        );
        let _ = read_ws_frame(&mut place);
        let done = (0..outcomes.len() as u64)
            .map(|p| Done {
                stream: stream(p),
                p,
                outcome: Outcome::Returned(vec![outcomes[p as usize]]),
            })
            .collect();
        let batch = Frame::Batch(
            5,
            Server::Holder,
            0,
            vec![],
            done,
            vec![],
            vec![],
            None,
            None,
        );
        write_ws_frame(&mut place, false, 2, &encode(&batch).unwrap());
        let _ = read_ws_frame(&mut client);
        write_ws_frame(&mut client, true, 8, &1000u16.to_be_bytes());
        serving.join().unwrap().unwrap();
    };
    connect("1:10", &[0x0a, 0x0b]);
    connect("1:11", &[0x0c]);
    connect("1:10", &[0x0d]);
    connect("1:12", &[0x0e]);

    let recorded = ring.lock().unwrap().list();
    let leased = |outcome: &str| {
        let record = recorded
            .iter()
            .find(|r| r.outcome_hex.as_deref() == Some(outcome))
            .unwrap_or_else(|| panic!("no record returned {outcome}: {recorded:?}"));
        ledger
            .lease_call(record, Instant::now())
            .map(|lease| lease.image().head())
            .map_err(|why| why.0)
    };
    assert_eq!(leased("0a"), Ok(3));
    assert_eq!(leased("0b"), Ok(4));
    assert_eq!(leased("0c"), Ok(5));
    assert_eq!(
        leased("0d"),
        Err("this call has no proved history join".into())
    );
    assert_eq!(leased("0e"), Ok(6));
}
