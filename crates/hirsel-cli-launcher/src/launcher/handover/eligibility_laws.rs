use super::*;

#[test]
fn activated_claimant_non_exporter_refuses_escrow_export_in_zero_ms() {
    for relay in [false, true] {
        let mut broker = HandoverBroker::default();
        let (mut a_end, mut a, mut peer) = serving("normal");
        assert_eq!(
            broker.export(group(), ID, VERSION, &mut a_end, &mut a),
            Outcome::Decided(HandoverDecision::Held(2), Cleanup::Pending)
        );
        assert!(a.child.wait().unwrap().success());

        let (mut b_end, mut b) = spawn(if relay { "relay" } else { "quiet" });
        assert_eq!(
            broker.claim(&group(), ID, &mut b_end, &mut b),
            Claim::Consumed(Activation::Delivered(2))
        );
        // Activation clears claimant and hello on the broker endpoint.
        assert!(!b_end.claimant);
        assert!(!b_end.hello);

        if relay {
            b_end
                .compatible(Instant::now() + Duration::from_secs(8))
                .unwrap();
        }
        let started = Instant::now();
        let outcome = broker.export(group(), ID, VERSION, &mut b_end, &mut b);
        let elapsed = started.elapsed();
        let queue = queued(&mut peer, true);

        if relay {
            assert_eq!(
                outcome,
                Outcome::Decided(HandoverDecision::Held(2), Cleanup::Pending)
            );
            assert!(b.child.wait().unwrap().success());
            let (mut c_end, mut c) = spawn("new");
            assert_eq!(
                broker.claim(&group(), ID, &mut c_end, &mut c),
                Claim::Consumed(Activation::Delivered(2))
            );
            verify(queue, b"new", &mut c);
        } else {
            // Non-exporter is refused immediately without blocking OFFER_MS and keeps its sockets.
            assert_eq!(outcome, Outcome::BeforeCommit(Refused::Failed));
            assert!(
                elapsed < Duration::from_millis(250),
                "non-exporter refusal must be non-blocking (0 ms): {elapsed:?}"
            );
            assert!(broker.next_expiry().is_none());
            assert!(b.child.try_wait().unwrap().is_none());
            b.control.write_all(&[1]).unwrap();
            verify(queue, b"new", &mut b);
        }
    }
}

#[test]
fn launcher_enforces_socket_and_total_state_limits_on_offer() {
    struct NoopCustody;
    impl Custody for NoopCustody {
        fn reap(&mut self, _: Duration, _: bool) -> io::Result<()> {
            Ok(())
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let _client = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let (server, _) = listener.accept().unwrap();
    let meta = HandoverSocketMeta {
        origin: Origin::Accepted(port),
        options: TcpOptions::defaults(),
        abandoned: false,
    };

    // 1. OfferBegin with total_state_bytes > MAX_TOTAL_STATE is refused before OfferGo.
    {
        let (broker_s, exporter_s) = UnixStream::pair().unwrap();
        let mut exporter = Channel::new(exporter_s).unwrap();
        exporter
            .send(
                &ChildHello {
                    wire_version: HANDOVER_WIRE_V1,
                    tcp_option_layout_version: TCP_OPTION_LAYOUT_V1,
                    fd_headroom: 64,
                },
                None,
                limit(),
            )
            .unwrap();
        let mut old = Endpoint {
            wire: Channel::new(broker_s).unwrap(),
            foreign: false,
            claimant: false,
            hello: false,
        };
        let t = std::thread::spawn(move || {
            assert!(matches!(
                exporter.receive(limit()).unwrap().0,
                HandoverRequest { id: ID, .. }
            ));
            exporter
                .send(
                    &OfferBegin {
                        id: ID,
                        count: 1,
                        total_state_bytes: MAX_TOTAL_STATE + 1,
                    },
                    None,
                    limit(),
                )
                .unwrap();
            assert!(matches!(
                exporter.receive(limit()).unwrap().0,
                HandoverAbort { id: ID, .. }
            ));
        });
        let mut broker = HandoverBroker::default();
        assert_eq!(
            broker.export(group(), ID, VERSION, &mut old, &mut NoopCustody),
            Outcome::BeforeCommit(Refused::Failed)
        );
        t.join().unwrap();
    }

    // 2. OfferItem with state.len() == MAX_SOCKET_STATE + 1 is refused with HandoverAbort.
    {
        let (broker_s, exporter_s) = UnixStream::pair().unwrap();
        let mut exporter = Channel::new(exporter_s).unwrap();
        let fd = server.try_clone().unwrap();
        exporter
            .send(
                &ChildHello {
                    wire_version: HANDOVER_WIRE_V1,
                    tcp_option_layout_version: TCP_OPTION_LAYOUT_V1,
                    fd_headroom: 64,
                },
                None,
                limit(),
            )
            .unwrap();
        let mut old = Endpoint {
            wire: Channel::new(broker_s).unwrap(),
            foreign: false,
            claimant: false,
            hello: false,
        };
        let t = std::thread::spawn(move || {
            assert!(matches!(
                exporter.receive(limit()).unwrap().0,
                HandoverRequest { id: ID, .. }
            ));
            exporter
                .send(
                    &OfferBegin {
                        id: ID,
                        count: 1,
                        total_state_bytes: u64::from(MAX_SOCKET_STATE) + 1,
                    },
                    None,
                    limit(),
                )
                .unwrap();
            assert_eq!(exporter.receive(limit()).unwrap().0, OfferGo { id: ID });
            exporter
                .send(
                    &OfferItem {
                        id: ID,
                        seq: 0,
                        meta,
                        state: vec![0xCC; MAX_SOCKET_STATE as usize + 1],
                    },
                    Some(fd.as_fd()),
                    limit(),
                )
                .unwrap();
            assert!(matches!(
                exporter.receive(limit()).unwrap().0,
                HandoverAbort { id: ID, .. }
            ));
        });
        let mut broker = HandoverBroker::default();
        assert_eq!(
            broker.export(group(), ID, VERSION, &mut old, &mut NoopCustody),
            Outcome::BeforeCommit(Refused::Failed)
        );
        t.join().unwrap();
    }

    // 3. OfferItem with exact MAX_SOCKET_STATE (64 KiB) is accepted into escrow.
    {
        let (broker_s, exporter_s) = UnixStream::pair().unwrap();
        let mut exporter = Channel::new(exporter_s).unwrap();
        let fd = server.try_clone().unwrap();
        exporter
            .send(
                &ChildHello {
                    wire_version: HANDOVER_WIRE_V1,
                    tcp_option_layout_version: TCP_OPTION_LAYOUT_V1,
                    fd_headroom: 64,
                },
                None,
                limit(),
            )
            .unwrap();
        let mut old = Endpoint {
            wire: Channel::new(broker_s).unwrap(),
            foreign: false,
            claimant: false,
            hello: false,
        };
        let t = std::thread::spawn(move || {
            assert!(matches!(
                exporter.receive(limit()).unwrap().0,
                HandoverRequest { id: ID, .. }
            ));
            exporter
                .send(
                    &OfferBegin {
                        id: ID,
                        count: 1,
                        total_state_bytes: u64::from(MAX_SOCKET_STATE),
                    },
                    None,
                    limit(),
                )
                .unwrap();
            assert_eq!(exporter.receive(limit()).unwrap().0, OfferGo { id: ID });
            exporter
                .send(
                    &OfferItem {
                        id: ID,
                        seq: 0,
                        meta,
                        state: vec![0x33; MAX_SOCKET_STATE as usize],
                    },
                    Some(fd.as_fd()),
                    limit(),
                )
                .unwrap();
            exporter.send(&OfferEnd { id: ID }, None, limit()).unwrap();
            assert_eq!(
                exporter.receive(limit()).unwrap().0,
                HandoverCommit { id: ID }
            );
        });
        let mut broker = HandoverBroker::default();
        assert_eq!(
            broker.export(group(), ID, VERSION, &mut old, &mut NoopCustody),
            Outcome::Decided(HandoverDecision::Held(1), Cleanup::Pending)
        );
        t.join().unwrap();
    }
}

fn loopback_tcp_pair() -> (TcpListener, TcpStream, TcpStream, u16) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let client = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let (server, _) = listener.accept().unwrap();
    server.set_nonblocking(true).unwrap();
    server.set_nodelay(true).unwrap();
    (listener, server, client, port)
}

fn claim_single_item(
    fd: &TcpStream,
    meta: HandoverSocketMeta,
    state: Vec<u8>,
    grants: &[GrantRule],
    clock: bool,
    claim_id: u64,
) -> std::result::Result<(u64, Vec<hirsel_rt_host::host::handover::Pending>), Error> {
    let (broker_s, child_s) = UnixStream::pair().unwrap();
    let mut broker = Channel::new(broker_s).unwrap();
    let mut claimant = Client::connect(child_s, true).unwrap();
    let fd_dup = fd.try_clone().unwrap();
    let total_state_bytes = state.len() as u64;
    let t = std::thread::spawn(move || {
        assert!(matches!(
            broker.receive(limit()).unwrap().0,
            ChildHello { .. }
        ));
        assert!(matches!(
            broker.receive(limit()).unwrap().0,
            ClaimStart { .. }
        ));
        broker
            .send(
                &DeliverBegin {
                    id: claim_id,
                    count: 1,
                    total_state_bytes,
                },
                None,
                limit(),
            )
            .unwrap();
        broker
            .send(
                &DeliverItem {
                    id: claim_id,
                    seq: 0,
                    meta,
                    state,
                },
                Some(fd_dup.as_fd()),
                limit(),
            )
            .unwrap();
        let _ = broker.send(&DeliverEnd { id: claim_id }, None, limit());
    });
    let res = claimant.claim(grants, None, clock, limit());
    t.join().unwrap();
    res.map(|opt| opt.expect("expected non-empty claim"))
}

#[test]
fn verify_rx_only_timestamp_with_clock_and_tx_timestamp_refusal_law() {
    let (_listener, server, _client, port) = loopback_tcp_pair();
    let grants = [GrantRule::parse("Listen 127.0.0.1/32 0-65535").unwrap()];
    let plain_meta = HandoverSocketMeta {
        origin: Origin::Accepted(port),
        options: TcpOptions::defaults(),
        abandoned: false,
    };

    // Baseline plain TCP succeeds without Clock.
    let (claimed_id, items) =
        claim_single_item(&server, plain_meta, b"plain".to_vec(), &grants, false, 30).unwrap();
    assert_eq!(claimed_id, 30);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].tcp.options.stamps, None);
    assert!(!items[0].tcp.tx_opt_id_armed);

    // Any TX timestamp mask in metadata is refused with UnsupportedSocket even with Clock.
    for (idx, (domain, mask)) in [
        (
            TimestampDomain::Software,
            TimestampMask {
                tx_sched: true,
                ..Default::default()
            },
        ),
        (
            TimestampDomain::Software,
            TimestampMask {
                tx_sw: true,
                ..Default::default()
            },
        ),
        (
            TimestampDomain::Hardware,
            TimestampMask {
                tx_hw: true,
                ..Default::default()
            },
        ),
        (
            TimestampDomain::Software,
            TimestampMask {
                rx: true,
                tx_ack: true,
                ..Default::default()
            },
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut tx_meta = plain_meta;
        tx_meta.options.stamps = Some(TimestampConfig { domain, mask });
        assert_eq!(
            claim_single_item(&server, tx_meta, Vec::new(), &grants, true, 31 + idx as u64).err(),
            Some(Error::UnsupportedSocket)
        );
    }

    if crate::host::TCP_RX_STAMPS {
        let rx_only = TimestampConfig {
            domain: TimestampDomain::Software,
            mask: TimestampMask {
                rx: true,
                ..Default::default()
            },
        };
        let mut rx_meta = plain_meta;
        rx_meta.options.stamps = Some(rx_only);

        // Forged RX metadata on an unstamped socket is refused.
        assert_eq!(
            claim_single_item(&server, rx_meta, Vec::new(), &grants, true, 40).err(),
            Some(Error::Denied)
        );

        // Enable Linux software RX-only timestamps on the live socket.
        crate::host::enable_software_rx_stamps(&server);

        // RX-only handover requires Clock: refused without Clock, accepted with Clock.
        assert_eq!(
            claim_single_item(&server, rx_meta, b"rx".to_vec(), &grants, false, 41).err(),
            Some(Error::Denied)
        );
        let (_, rx_items) =
            claim_single_item(&server, rx_meta, b"rx".to_vec(), &grants, true, 42).unwrap();
        assert_eq!(rx_items[0].tcp.options.stamps, Some(rx_only));
        assert!(!rx_items[0].tcp.tx_opt_id_armed);

        // Forged plain metadata on an RX-stamped socket is refused.
        assert_eq!(
            claim_single_item(&server, plain_meta, Vec::new(), &grants, true, 43).err(),
            Some(Error::Denied)
        );

        // Kernel TX timestamping armed with OPT_ID | OPT_TSONLY is refused at identity()
        // even when metadata is forged to plain or RX-only.
        let tx_opt_id_flags: u32 = (1 << 4) | (1 << 7) | (1 << 11);
        crate::host::set_software_timestamping_flags(&server, tx_opt_id_flags);
        assert_eq!(
            claim_single_item(&server, plain_meta, Vec::new(), &grants, true, 44).err(),
            Some(Error::UnsupportedSocket)
        );
        assert_eq!(
            claim_single_item(&server, rx_meta, Vec::new(), &grants, true, 45).err(),
            Some(Error::UnsupportedSocket)
        );

        // Connected TX-stamped socket with OPT_TSONLY (before OPT_ID arming) is also refused.
        let (_l2, s2, _c2, port2) = loopback_tcp_pair();
        let tx_tsonly_flags: u32 = (1 << 4) | (1 << 11);
        crate::host::set_software_timestamping_flags(&s2, tx_tsonly_flags);
        let plain_meta2 = HandoverSocketMeta {
            origin: Origin::Accepted(port2),
            options: TcpOptions::defaults(),
            abandoned: false,
        };
        assert_eq!(
            claim_single_item(&s2, plain_meta2, Vec::new(), &grants, true, 46).err(),
            Some(Error::Denied)
        );
    }
}

#[test]
fn client_state_payload_limit_boundaries_law() {
    // 1. wait_request enforces MAX_SOCKETS, MAX_SOCKET_STATE, MAX_TOTAL_STATE.
    for (max_sockets, max_socket_state_bytes, max_total_state_bytes, expect_ok) in [
        (MAX_SOCKETS, MAX_SOCKET_STATE, MAX_TOTAL_STATE, true),
        (MAX_SOCKETS + 1, MAX_SOCKET_STATE, MAX_TOTAL_STATE, false),
        (MAX_SOCKETS, MAX_SOCKET_STATE + 1, MAX_TOTAL_STATE, false),
        (MAX_SOCKETS, MAX_SOCKET_STATE, MAX_TOTAL_STATE + 1, false),
    ] {
        let (broker_s, child_s) = UnixStream::pair().unwrap();
        let broker = Channel::new(broker_s).unwrap();
        let mut exporter = Client::connect(child_s, false).unwrap();
        broker
            .send(
                &HandoverRequest {
                    id: 7,
                    deadline_ms: 5000,
                    max_sockets,
                    max_socket_state_bytes,
                    max_total_state_bytes,
                },
                None,
                limit(),
            )
            .unwrap();
        let res = exporter.wait_request(limit());
        if expect_ok {
            assert!(res.is_ok());
        } else {
            assert_eq!(res, Err(Error::LimitExceeded));
        }
    }

    // 2. Client::commit enforces MAX_SOCKET_STATE and MAX_TOTAL_STATE locally,
    //    and transmits an exact MAX_SOCKET_STATE (64 KiB) item cleanly.
    let (_listener, server, _client_sock, port) = loopback_tcp_pair();
    let meta = HandoverSocketMeta {
        origin: Origin::Accepted(port),
        options: TcpOptions::defaults(),
        abandoned: false,
    };
    let fd = Arc::new(OwnedFd::from(server.try_clone().unwrap()));
    let (broker_stream, child_stream) = UnixStream::pair().unwrap();
    let mut broker = Channel::new(broker_stream).unwrap();
    let mut exporter = Client::connect(child_stream, false).unwrap();

    broker
        .send(
            &HandoverRequest {
                id: 11,
                deadline_ms: 5000,
                max_sockets: MAX_SOCKETS,
                max_socket_state_bytes: MAX_SOCKET_STATE,
                max_total_state_bytes: MAX_TOTAL_STATE,
            },
            None,
            limit(),
        )
        .unwrap();
    assert_eq!(exporter.wait_request(limit()).unwrap().id, 11);
    assert!(matches!(
        broker.receive(limit()).unwrap().0,
        ChildHello { .. }
    ));
    exporter.begin(11).unwrap();

    // Single item exceeding MAX_SOCKET_STATE (64 KiB + 1) is refused locally.
    assert_eq!(
        exporter
            .commit(
                11,
                vec![Staged {
                    fd: fd.clone(),
                    meta,
                    state: vec![0xAB; MAX_SOCKET_STATE as usize + 1],
                }],
                limit(),
            )
            .err(),
        Some(Error::LimitExceeded)
    );
    assert!(broker.try_receive().unwrap().is_none());

    // Total state exceeding MAX_TOTAL_STATE (16 MiB + 1) is refused locally.
    let mut over_total: Vec<Staged> = (0..(MAX_TOTAL_STATE / u64::from(MAX_SOCKET_STATE)))
        .map(|_| Staged {
            fd: fd.clone(),
            meta,
            state: vec![0xCD; MAX_SOCKET_STATE as usize],
        })
        .collect();
    over_total.push(Staged {
        fd: fd.clone(),
        meta,
        state: vec![1],
    });
    assert_eq!(
        exporter.commit(11, over_total, limit()).err(),
        Some(Error::LimitExceeded)
    );
    assert!(broker.try_receive().unwrap().is_none());

    // Exact MAX_SOCKET_STATE (64 KiB) item commits cleanly end-to-end.
    let exact_payload = vec![0x5A; MAX_SOCKET_STATE as usize];
    let broker_handle = std::thread::spawn(move || {
        assert_eq!(
            broker.receive(limit()).unwrap().0,
            OfferBegin {
                id: 11,
                count: 1,
                total_state_bytes: u64::from(MAX_SOCKET_STATE),
            }
        );
        broker.send(&OfferGo { id: 11 }, None, limit()).unwrap();
        let (frame, received_fd) = broker.receive(limit()).unwrap();
        assert!(received_fd.is_some());
        match frame {
            OfferItem {
                id: 11,
                seq: 0,
                state,
                ..
            } => assert_eq!(state.len(), MAX_SOCKET_STATE as usize),
            other => panic!("unexpected frame: {other:?}"),
        }
        assert_eq!(broker.receive(limit()).unwrap().0, OfferEnd { id: 11 });
        broker
            .send(&HandoverCommit { id: 11 }, None, limit())
            .unwrap();
    });
    assert!(matches!(
        exporter
            .commit(
                11,
                vec![Staged {
                    fd: fd.clone(),
                    meta,
                    state: exact_payload.clone(),
                }],
                limit(),
            )
            .unwrap(),
        Decision::Committed
    ));
    broker_handle.join().unwrap();

    // 3. Client::claim refuses total > MAX_TOTAL_STATE, refuses item > MAX_SOCKET_STATE,
    //    and accepts an exact MAX_SOCKET_STATE (64 KiB) delivery.
    let grants = [GrantRule::parse("Listen 127.0.0.1/32 0-65535").unwrap()];

    // 3a. DeliverBegin total_state_bytes == MAX_TOTAL_STATE + 1 -> LimitExceeded + Reject.
    let (broker_s, child_s) = UnixStream::pair().unwrap();
    let mut broker = Channel::new(broker_s).unwrap();
    let mut claimant = Client::connect(child_s, true).unwrap();
    let t = std::thread::spawn(move || {
        assert!(matches!(
            broker.receive(limit()).unwrap().0,
            ChildHello { .. }
        ));
        assert!(matches!(
            broker.receive(limit()).unwrap().0,
            ClaimStart { .. }
        ));
        broker
            .send(
                &DeliverBegin {
                    id: 21,
                    count: 1,
                    total_state_bytes: MAX_TOTAL_STATE + 1,
                },
                None,
                limit(),
            )
            .unwrap();
        assert!(matches!(
            broker.receive(limit()).unwrap().0,
            HandoverReject { id: 21, .. }
        ));
    });
    assert_eq!(
        claimant.claim(&grants, None, false, limit()).err(),
        Some(Error::LimitExceeded)
    );
    t.join().unwrap();

    // 3b. DeliverItem state.len() == MAX_SOCKET_STATE + 1 -> LimitExceeded + Reject.
    assert_eq!(
        claim_single_item(
            &server,
            meta,
            vec![0xEE; MAX_SOCKET_STATE as usize + 1],
            &grants,
            false,
            22,
        )
        .err(),
        Some(Error::LimitExceeded)
    );

    // 3c. DeliverItem exact MAX_SOCKET_STATE (64 KiB) -> Ok with exact payload.
    let (claimed_id, items) =
        claim_single_item(&server, meta, exact_payload.clone(), &grants, false, 23).unwrap();
    assert_eq!(claimed_id, 23);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].state, exact_payload);
}
