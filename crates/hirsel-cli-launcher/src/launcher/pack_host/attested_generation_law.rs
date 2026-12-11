use super::*;

pub(super) fn check_attested_generation(
    host: &mut Host<'_>,
    runtime: &mut ContainedWorker,
    launcher: &mut UnixStream,
    start: Start,
    work: &Path,
) {
    let attested = [0x61; 32];
    let other = [0x62; 32];
    let assetless = [0; 32];
    let stderr = null().unwrap();

    for (name, generations) in [
        (
            "with-assets",
            [attested, other, assetless, attested].as_slice(),
        ),
        ("assetless", [assetless, attested, assetless].as_slice()),
    ] {
        let store = work.join(name);
        fs::create_dir(&store).unwrap();
        let group = fs::File::open(store).unwrap();
        let mut installed = None;
        for (index, generation) in generations.iter().copied().enumerate() {
            let seq = index as u64 + 1;
            let mut start = start.clone();
            start.launch.group.name = name.into();
            start.launch.generation = generation;
            let Mode::Serving(serving, serve) = &mut start.launch.mode else {
                unreachable!()
            };
            *serving = seq;
            if let Some((version, identity)) = installed {
                serve.activation = version;
                serve.store_id = Some(identity);
            }
            let child = start.launch.child();
            let (control, mut life) = UnixStream::pair().unwrap();
            let (front, mut ingress) = UnixStream::pair().unwrap();
            for stream in [&life, &ingress] {
                stream
                    .set_read_timeout(Some(Duration::from_secs(30)))
                    .unwrap();
            }
            order(
                host,
                runtime,
                Order::Start(Box::new(start)),
                &[
                    control.as_raw_fd(),
                    front.as_raw_fd(),
                    group.as_raw_fd(),
                    stderr.as_raw_fd(),
                ],
            );
            drop((control, front));
            assert_eq!(notice(launcher), Notice::Started(child.clone()));
            let report = reply(&mut life);
            if generation == generations[0] {
                let HostReply::Opened(opened) = report else {
                    panic!("matching generation refused: {report:?}");
                };
                let selection = (opened.version, (opened.store_hi, opened.store_lo));
                if let Some(prior) = installed {
                    assert_eq!(selection, prior);
                } else {
                    assert_eq!(opened.version, 1);
                    installed = Some(selection);
                }
                write_message(&mut life, &HostCommand::StoreAccepted.encode(), &[]).unwrap();
                let route = status_route(&mut ingress);
                check_status(&mut ingress, route, seq, &opened.release);
                order(host, runtime, Order::Stop(child.clone()), &[]);
                assert_eq!(notice(launcher), Notice::Drain(child.clone()));
                write_message(&mut life, &HostCommand::Drain.encode(), &[]).unwrap();
                assert_eq!(notice(launcher), Notice::Ended(child, Status::Code(0)));
            } else {
                assert_eq!(
                    report,
                    HostReply::Refused(
                        "place: store: the store's attested generation differs from the launch's"
                            .into(),
                    ),
                );
                assert!(matches!(notice(launcher), Notice::Ended(ended, _) if ended == child));
                assert_eq!(
                    read_message(&mut ingress).unwrap_err().kind(),
                    std::io::ErrorKind::UnexpectedEof,
                );
            }
        }
    }
}
