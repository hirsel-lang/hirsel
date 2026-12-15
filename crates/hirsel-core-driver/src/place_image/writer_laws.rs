use super::*;
use std::io::Write;
use std::sync::atomic::AtomicUsize;

const LIMITS: WriterLimits = WriterLimits {
    waiters: 8,
    producers: 2,
    product_bytes: 1 << 20,
    retained_bytes: 64,
};

fn provenance(n: u8) -> Provenance {
    Provenance {
        recipe: ContentHash([n; 32]),
        toolchain: ContentHash([n ^ 0xff; 32]),
    }
}

fn write(path: &std::path::Path, bytes: &[u8]) -> Result<Option<ContentHash>, NativeStop> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)?
        .write_all(bytes)?;
    Ok(Some(hirsel_mod::digest(bytes)))
}

fn read(product: &Product) -> Vec<u8> {
    let mut bytes = Vec::new();
    (&product.file).read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn concurrent_requests_share_one_build_and_later_requests_hit() {
    let writer = ProductWriter::new(LIMITS);
    let builds = AtomicUsize::new(0);
    let release = AtomicBool::new(false);
    let key = ContentHash([1; 32]);
    let products: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..6)
            .map(|_| {
                scope.spawn(|| {
                    writer.obtain(
                        key,
                        provenance(1),
                        None,
                        None,
                        Box::new(|path| {
                            builds.fetch_add(1, Ordering::SeqCst);
                            while !release.load(Ordering::SeqCst) {
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            write(path, b"module")
                        }),
                    )
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(100));
        release.store(true, Ordering::SeqCst);
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap().unwrap().unwrap())
            .collect()
    });
    assert_eq!(builds.load(Ordering::SeqCst), 1);
    assert_eq!(products.iter().filter(|p| p.built).count(), 1);
    for product in &products {
        assert_eq!(read(product), b"module");
        assert_eq!(product.digest, hirsel_mod::digest(b"module"));
    }
    let hit = writer
        .obtain(key, provenance(1), None, None, Box::new(|_| unreachable!()))
        .unwrap()
        .unwrap();
    assert!(!hit.built);
    assert_eq!(read(&hit), b"module");
}

#[test]
fn a_failed_producer_wakes_its_waiters_with_its_refusal_and_leaves_no_product() {
    let writer = ProductWriter::new(LIMITS);
    let key = ContentHash([2; 32]);
    let started = AtomicBool::new(false);
    let outcomes: Vec<_> = std::thread::scope(|scope| {
        let producer = scope.spawn(|| {
            writer.obtain(
                key,
                provenance(2),
                None,
                None,
                Box::new(|path| {
                    started.store(true, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(150));
                    std::fs::OpenOptions::new()
                        .write(true)
                        .open(path)?
                        .write_all(b"partial")?;
                    Err(NativeStop::Pack7 {
                        row: 7,
                        symbol: "forbidden",
                        class: "exec",
                    })
                }),
            )
        });
        while !started.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        let waiter = scope
            .spawn(|| writer.obtain(key, provenance(2), None, None, Box::new(|_| unreachable!())));
        vec![producer.join().unwrap(), waiter.join().unwrap()]
    });
    for outcome in outcomes {
        assert!(matches!(
            outcome,
            Err(NativeStop::Pack7 {
                row: 7,
                symbol: "forbidden",
                class: "exec"
            })
        ));
    }
    assert_eq!(writer.retained_bytes(), 0);
    let rebuilt = writer
        .obtain(
            key,
            provenance(2),
            None,
            None,
            Box::new(|path| write(path, b"whole")),
        )
        .unwrap()
        .unwrap();
    assert!(rebuilt.built);
    assert_eq!(read(&rebuilt), b"whole");
}

#[test]
fn a_waiter_deadline_or_cancel_ends_only_its_own_interest() {
    let writer = ProductWriter::new(LIMITS);
    let key = ContentHash([3; 32]);
    let started = AtomicBool::new(false);
    let cancel = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let producer = scope.spawn(|| {
            writer.obtain(
                key,
                provenance(3),
                None,
                None,
                Box::new(|path| {
                    started.store(true, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(300));
                    write(path, b"late")
                }),
            )
        });
        while !started.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        let timed = writer.obtain(
            key,
            provenance(3),
            Some(Instant::now() + Duration::from_millis(30)),
            None,
            Box::new(|_| unreachable!()),
        );
        assert!(matches!(&timed, Err(NativeStop::Input(e)) if e.kind() == io::ErrorKind::TimedOut));
        let cancelled = scope.spawn(|| {
            writer.obtain(
                key,
                provenance(3),
                None,
                Some(&cancel),
                Box::new(|_| unreachable!()),
            )
        });
        std::thread::sleep(Duration::from_millis(30));
        cancel.store(true, Ordering::SeqCst);
        assert!(matches!(
            cancelled.join().unwrap(),
            Err(NativeStop::Input(e)) if e.kind() == io::ErrorKind::Interrupted
        ));
        assert!(producer.join().unwrap().unwrap().unwrap().built);
    });
    let hit = writer
        .obtain(key, provenance(3), None, None, Box::new(|_| unreachable!()))
        .unwrap()
        .unwrap();
    assert_eq!(read(&hit), b"late");
}

#[test]
fn retained_bytes_stay_bounded_and_a_held_handle_survives_eviction() {
    let writer = ProductWriter::new(LIMITS);
    let module = |n: u8| vec![n; 40];
    let first = writer
        .obtain(
            ContentHash([10; 32]),
            provenance(10),
            None,
            None,
            Box::new(|path| write(path, &module(10))),
        )
        .unwrap()
        .unwrap();
    writer
        .obtain(
            ContentHash([11; 32]),
            provenance(11),
            None,
            None,
            Box::new(|path| write(path, &module(11))),
        )
        .unwrap()
        .unwrap();
    assert!(writer.retained_bytes() <= LIMITS.retained_bytes);
    assert_eq!(read(&first), module(10));
    let rebuilt = writer
        .obtain(
            ContentHash([10; 32]),
            provenance(10),
            None,
            None,
            Box::new(|path| write(path, &module(10))),
        )
        .unwrap()
        .unwrap();
    assert!(rebuilt.built);
}

#[test]
fn products_are_read_only_and_must_match_the_digest_their_build_reported() {
    let writer = ProductWriter::new(LIMITS);
    let product = writer
        .obtain(
            ContentHash([20; 32]),
            provenance(20),
            None,
            None,
            Box::new(|path| write(path, b"sealed")),
        )
        .unwrap()
        .unwrap();
    assert!((&product.file).write_all(b"x").is_err());
    let forged = writer.obtain(
        ContentHash([21; 32]),
        provenance(21),
        None,
        None,
        Box::new(|path| {
            write(path, b"actual")?;
            Ok(Some(hirsel_mod::digest(b"claimed")))
        }),
    );
    assert!(forged.is_err());
    assert_eq!(writer.retained_bytes(), b"sealed".len() as u64);
    let conflicting = writer.obtain(
        ContentHash([20; 32]),
        provenance(22),
        None,
        None,
        Box::new(|_| unreachable!()),
    );
    assert!(conflicting.is_err());
}

#[test]
fn product_writer_records_assembly_work_for_builds_and_hits() {
    let writer = ProductWriter::new(LIMITS);
    let key = ContentHash([30; 32]);
    let expected = crate::meter::trace::AssemblyWork {
        app_partitions_lowered: 2,
        installed_object_reads: 5,
        std_lowered: 1,
    };
    let built = writer
        .obtain(
            key,
            provenance(30),
            None,
            None,
            Box::new(move |path| {
                crate::meter::trace::count(
                    crate::meter::trace::APP_OBJECTS_COMPILED,
                    expected.app_partitions_lowered,
                );
                crate::meter::trace::count(
                    crate::meter::trace::INSTALLED_STD_OBJECT_READS,
                    expected.installed_object_reads,
                );
                crate::meter::trace::count(
                    crate::meter::trace::STD_UNITS_LOWERED,
                    expected.std_lowered,
                );
                write(path, b"module-work")
            }),
        )
        .unwrap()
        .unwrap();
    assert!(built.built);
    assert_eq!(built.work, expected);
    let hit = writer
        .obtain(
            key,
            provenance(30),
            None,
            None,
            Box::new(|_| unreachable!()),
        )
        .unwrap()
        .unwrap();
    assert!(!hit.built);
    assert_eq!(hit.work, expected);
}

#[test]
fn writer_limits_scale_down_under_tight_memory_limit() {
    let default = WriterLimits::for_memory_limit(None);
    assert_eq!(default.producers, WriterLimits::INSTALLED.producers);
    assert_eq!(
        default.retained_bytes,
        WriterLimits::INSTALLED.retained_bytes
    );

    let tight = WriterLimits::for_memory_limit(Some(2 << 30));
    assert_eq!(tight.producers, 1);
    assert_eq!(tight.retained_bytes, 256 << 20);

    let generous = WriterLimits::for_memory_limit(Some(8 << 30));
    assert_eq!(generous.producers, WriterLimits::INSTALLED.producers);
    assert_eq!(generous.retained_bytes, 1 << 30);
}
