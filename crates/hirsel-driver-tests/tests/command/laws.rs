use super::PackageLaw;

#[test]
fn law_report_totals_each_phase_and_keeps_its_slowest_reads() {
    use hirsel_core_driver::Store;
    use hirsel_core_ids::law_report::now;
    use hirsel_meter::law_report;
    use std::fs::{File, OpenOptions};
    use std::os::unix::fs::OpenOptionsExt;
    use std::time::Duration;

    let fixture = PackageLaw::new();
    let report = fixture.path("tests.jsonl");
    File::create(&report).unwrap();
    let store_root = fixture.path("timing-store");
    let store = Store::new(&store_root).unwrap();
    let slow = hirsel_core_ids::ContentHash([0; 32]);
    assert_eq!(store.get(slow).unwrap(), None);
    let generation = store_root.join("packs/g0");
    std::fs::create_dir_all(&generation).unwrap();

    let _report = law_report::enter(Some(law_report::Report::open(&report).unwrap()));
    let phase = law_report::span("compile_check");
    let start = now();
    let key = store.put(b"known hit").unwrap();
    let write_bound = now() - start;
    let start = now();
    assert_eq!(store.get(key).unwrap().as_deref(), Some(&b"known hit"[..]));
    let hit_bound = now() - start;
    drop(phase);

    let phase = law_report::span("test_preparation");
    let mut fast_ns = 0;
    let mut hits_bound = 0;
    for _ in 0..8 {
        let start = now();
        assert_eq!(store.get(key).unwrap().as_deref(), Some(&b"known hit"[..]));
        let elapsed = now() - start;
        fast_ns = fast_ns.max(elapsed);
        hits_bound += elapsed;
    }
    let delay = Duration::from_nanos(fast_ns) + Duration::from_millis(5);
    let slow_reads: Vec<_> = (0..32)
        .map(|stamp| {
            let fifo = generation.join(format!("{stamp:064x}.hpack"));
            let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
            // SAFETY: the name is an owned, NUL-terminated path in the test directory.
            assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
            std::thread::scope(|scope| {
                let (go, started) = std::sync::mpsc::channel();
                let path = &fifo;
                let writer = scope.spawn(move || {
                    started.recv().unwrap();
                    std::thread::sleep(delay);
                    let mut options = OpenOptions::new();
                    options.write(true).custom_flags(libc::O_NONBLOCK);
                    loop {
                        match options.open(path) {
                            Ok(_) => return true,
                            Err(e) if e.raw_os_error() == Some(libc::ENXIO) => (),
                            Err(e) => panic!("opening {path:?}: {e}"),
                        }
                        if let Err(std::sync::mpsc::RecvTimeoutError::Disconnected) =
                            started.recv_timeout(Duration::from_millis(1))
                        {
                            return false;
                        }
                    }
                });
                let start = now();
                go.send(()).unwrap();
                let miss = store.get(slow);
                let end = now();
                drop(go);
                let paired = writer.join().unwrap();
                std::fs::remove_file(&fifo).unwrap();
                assert!(paired, "no reader for {fifo:?}, got {miss:?}");
                assert_eq!(miss.unwrap(), None);
                start..=end
            })
        })
        .collect();
    drop(phase);

    let rows: Vec<serde_json::Value> = std::fs::read_to_string(report)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let stats = |phase| {
        rows.iter()
            .find(|row| row["phase"] == phase)
            .unwrap()
            .get("store")
            .expect("completed phase must contain its Store totals")
    };
    let compile = stats("compile_check");
    for (outcome, bound) in [("hit", hit_bound), ("write", write_bound)] {
        assert_eq!(compile[outcome]["count"], 1);
        assert!((1..=bound).contains(&compile[outcome]["elapsed_ns"].as_u64().unwrap()));
    }
    assert_eq!(compile["miss"]["count"], 0);

    let prepare = stats("test_preparation");
    assert_eq!(prepare["hit"]["count"], 8);
    assert!((1..=hits_bound).contains(&prepare["hit"]["elapsed_ns"].as_u64().unwrap()));
    assert_eq!(prepare["miss"]["count"], 32);
    assert_eq!(prepare["write"]["count"], 0);
    let shortest = delay.as_nanos() as u64 * 32;
    let longest = slow_reads
        .iter()
        .map(|read| read.end() - read.start())
        .sum();
    let miss_ns = prepare["miss"]["elapsed_ns"].as_u64().unwrap();
    assert!((shortest..=longest).contains(&miss_ns));

    let mut retained = Vec::new();
    let mut retained_ns = 0;
    let mut previous = u64::MAX;
    for sample in prepare["slowest"].as_array().unwrap() {
        let start = sample["start_ns"].as_u64().unwrap();
        let elapsed = sample["elapsed_ns"].as_u64().unwrap();
        assert_eq!(sample["outcome"], "miss");
        assert!((fast_ns + 1..=previous).contains(&elapsed));
        previous = elapsed;
        retained_ns += elapsed;
        retained.push(
            slow_reads
                .iter()
                .position(|read| read.contains(&start) && read.contains(&(start + elapsed)))
                .unwrap(),
        );
    }
    retained.sort_unstable();
    assert_eq!(retained, (0..32).collect::<Vec<_>>());
    assert_eq!(miss_ns, retained_ns);
}
