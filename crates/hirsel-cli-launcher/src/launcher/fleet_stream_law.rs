use super::super::ingress::WAKE_WAITERS;
use super::rig;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// `DialHolder(1, [], [])` as a route stream frame: an odd leg id is the helper's own
/// side, so the ingress answers `HolderRefused(1, Denied)` whatever it serves.
const DIAL: [u8; 25] = [
    21, 0, 0, 0, 11, 4, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const DENIED: [u8; 21] = [
    17, 0, 0, 0, 13, 2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0,
];

/// Same-host synthetic: one launcher and the stock ingress, the test holding the helper's end.
#[test]
fn fleet_route_stream_same_host_synthetic() {
    let host = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_HOST").unwrap())
        .join("platform_main")
        .canonicalize()
        .unwrap();
    let mut rig = rig(&[]);
    let work = rig.work();
    std::fs::create_dir_all(work.join("catalog")).unwrap();
    rig.launcher
        .supervise_ingress(host, work, None, vec![], WAKE_WAITERS)
        .unwrap();
    let mut offer = |rig: &mut super::Rig| {
        let (helper, far) = UnixStream::pair().unwrap();
        rig.launcher.link.route = Some(far);
        let end = Instant::now() + Duration::from_secs(30);
        while rig.launcher.link.route.is_some() {
            assert!(Instant::now() < end, "the ingress never took the stream");
            rig.launcher.turn(Duration::from_millis(20)).unwrap();
        }
        helper
    };
    let refused = |rig: &mut super::Rig, helper: &mut UnixStream| {
        helper.write_all(&DIAL).unwrap();
        helper.set_nonblocking(true).unwrap();
        let mut reply = Vec::new();
        let end = Instant::now() + Duration::from_secs(10);
        while reply.len() < DENIED.len() {
            assert!(Instant::now() < end, "the ingress did not answer on the stream");
            rig.launcher.turn(Duration::from_millis(20)).unwrap();
            let mut chunk = [0; DENIED.len()];
            match helper.read(&mut chunk) {
                Ok(0) => panic!("the ingress refused the stream"),
                Ok(n) => reply.extend_from_slice(&chunk[..n]),
                Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock),
            }
        }
        assert_eq!(reply, DENIED);
    };

    let mut first = offer(&mut rig);
    refused(&mut rig, &mut first);
    let mut second = offer(&mut rig);
    refused(&mut rig, &mut second);
    first.set_nonblocking(false).unwrap();
    first
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    assert_eq!(
        first.read(&mut [0]).unwrap(),
        0,
        "the replaced stream stayed open"
    );
}
