use super::*;
use std::io::ErrorKind;

const STORE: Identity = Identity {
    device: 23,
    inode: 47,
};
const IMAGE: [u8; 32] = [32; 32];
const INVOCATION: u64 = 241;

fn endpoints(options: [u8; 4]) -> (UnixStream, UnixStream) {
    let (mut controller, subject) = UnixStream::pair().unwrap();
    controller
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    controller.write_all(b"HFD1").unwrap();
    controller.write_all(&INVOCATION.to_le_bytes()).unwrap();
    controller.write_all(&IMAGE).unwrap();
    controller.write_all(&STORE.device.to_le_bytes()).unwrap();
    controller.write_all(&STORE.inode.to_le_bytes()).unwrap();
    controller.write_all(&options).unwrap();
    (controller, subject)
}

#[test]
fn rejects_another_store_another_image_and_an_invalid_cut() {
    for (store, image, options) in [
        (Identity { inode: 48, ..STORE }, IMAGE, [6, 1, 0, 0]),
        (STORE, [0; 32], [6, 1, 0, 0]),
        (STORE, IMAGE, [6, 3, 0, 0]),
    ] {
        let (mut controller, subject) = endpoints(options);
        assert!(
            matches!(Disk::receive(subject, store, image), Err(error) if error.kind() == ErrorKind::InvalidData)
        );
        assert_eq!(controller.read(&mut [0]).unwrap(), 0);
    }
}

fn manifest_write() -> Site {
    Site {
        operation: Operation::Write,
        role: FileRole::Manifest,
        identity: Identity { inode: 99, ..STORE },
        name: b"MANIFEST.tmp".to_vec(),
        offset: 703,
        offered: 96,
        ring: false,
    }
}

fn receipt(
    socket: &mut UnixStream,
    phase: u8,
    action: u8,
    sequence: u64,
    ordinal: u64,
    result: i64,
    errno: i32,
) {
    let mut prefix = [0; 6];
    socket.read_exact(&mut prefix).unwrap();
    assert_eq!(prefix, [1, 4, phase, action, 0, 12]);
    assert_eq!(read_u64(socket).unwrap(), INVOCATION);
    assert_eq!(read_u64(socket).unwrap(), sequence);
    assert_eq!(read_u64(socket).unwrap(), ordinal);
    assert_eq!(read_u64(socket).unwrap(), STORE.device);
    assert_eq!(read_u64(socket).unwrap(), 99);
    assert_eq!(read_u64(socket).unwrap(), 703);
    assert_eq!(read_u64(socket).unwrap(), 96);
    assert_eq!(read_u64(socket).unwrap() as i64, result);
    let mut error = [0; 4];
    socket.read_exact(&mut error).unwrap();
    assert_eq!(i32::from_le_bytes(error), errno);
    let mut name = [0; 12];
    socket.read_exact(&mut name).unwrap();
    assert_eq!(&name, b"MANIFEST.tmp");
}

#[test]
fn holds_once_and_preserves_partial_and_refused_completions() {
    let (mut controller, subject) = endpoints([4, 1, 0, 0]);
    let (completed, result) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || {
            let disk = Disk::receive(subject, STORE, IMAGE).unwrap();
            let event = disk.begin(manifest_write()).unwrap();
            completed.send(()).unwrap();
            event.finish(32, 0).unwrap();
            disk.begin(manifest_write())
                .unwrap()
                .finish(-1, libc::ENOSPC)
                .unwrap();
        });
        assert_eq!(read_u64(&controller).unwrap(), INVOCATION);
        receipt(&mut controller, 1, 1, 1, 1, 0, 0);
        assert_eq!(result.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
        controller.write_all(&[2]).unwrap();
        receipt(&mut controller, 2, 0, 2, 1, 32, 0);
        receipt(&mut controller, 1, 0, 3, 2, 0, 0);
        receipt(&mut controller, 2, 0, 4, 2, -1, libc::ENOSPC);
        writer.join().unwrap();
    });
}

#[test]
fn controller_loss_releases_the_wait_with_an_error() {
    let (mut controller, subject) = endpoints([4, 1, 0, 0]);
    let writer = std::thread::spawn(move || {
        let disk = Disk::receive(subject, STORE, IMAGE).unwrap();
        assert!(
            matches!(disk.begin(manifest_write()), Err(error) if error.kind() == ErrorKind::UnexpectedEof)
        );
    });
    assert_eq!(read_u64(&controller).unwrap(), INVOCATION);
    receipt(&mut controller, 1, 1, 1, 1, 0, 0);
    drop(controller);
    writer.join().unwrap();
}
