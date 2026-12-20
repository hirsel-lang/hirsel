use super::*;
use std::os::unix::fs::PermissionsExt;

#[test]
fn socket_activation_works_without_operator_listen_and_refuses_unlistened() {
    let dir = crate::operator_cli::test_root::operator_test_root();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let driver = manifest
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").unwrap())
        .join("hirsel");
    let program = dir.path().join("platform-host");
    std::fs::write(
        &program,
        r#"#!/usr/bin/env python3
import os, socket, sys
if sys.argv[1] == "ctl":
    assert sys.argv[5] == "operator.sock", sys.argv
    operator = socket.socket(fileno=3)
    operator.settimeout(8)
    try:
        conn, _ = operator.accept()
        with conn:
            print(conn.recv(64, socket.MSG_WAITALL).decode(), flush=True)
    finally:
        sys.exit(64)
assert sys.argv[1] == "ingress"
with socket.socket(socket.AF_UNIX) as ctl:
    ctl.connect("operator.sock")
    ctl.sendall(b"edge activation without flag")
"#,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();

    let edge_state = dir.path().join("edge-state");
    let edge_out = Command::new("python3")
        .arg(manifest.join("../../core/programs/fleet/netns/socket_activation.py"))
        .args(["127.0.0.1", "0", "0"])
        .arg(&driver)
        .args(["dev", "launcher"])
        .arg("--state")
        .arg(&edge_state)
        .arg("--control")
        .arg(edge_state.join("launcher.sock"))
        .arg("--platform-host")
        .arg(&program)
        .args(["--set", "host.operator_listen=127.0.0.1:0"])
        .output()
        .unwrap();
    assert_eq!(
        edge_out.status.code(),
        Some(64),
        "{}",
        String::from_utf8_lossy(&edge_out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&edge_out.stdout)
            .lines()
            .any(|line| line == "edge activation without flag"),
        "{}",
        String::from_utf8_lossy(&edge_out.stderr)
    );

    let op_state = dir.path().join("op-state");
    std::fs::create_dir_all(&op_state).unwrap();
    std::fs::set_permissions(&op_state, std::fs::Permissions::from_mode(0o700)).unwrap();
    let op_prog = dir.path().join("op-host");
    std::fs::write(
        &op_prog,
        r#"#!/usr/bin/env python3
import socket, sys
if sys.argv[1] == "ctl":
    assert sys.argv[5] == "operator.sock", sys.argv
    operator = socket.socket(fileno=3)
    operator.settimeout(8)
    with socket.socket(socket.AF_UNIX) as client:
        client.connect("activated-operator.sock")
        client.sendall(b"inherited operator fd")
    conn, _ = operator.accept()
    with conn:
        print(conn.recv(64, socket.MSG_WAITALL).decode(), flush=True)
    sys.exit(64)
"#,
    )
    .unwrap();
    std::fs::set_permissions(&op_prog, std::fs::Permissions::from_mode(0o700)).unwrap();
    let op_out = Command::new("python3")
        .args([
            "-c",
            r#"
import fcntl, os, socket, sys
sock_path, cmd = sys.argv[1], sys.argv[2:]
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.bind(sock_path)
s.listen()
dup = fcntl.fcntl(s, fcntl.F_DUPFD_CLOEXEC, 10)
s.close()
os.dup2(dup, 3, inheritable=True)
os.close(dup)
os.environ.update(LISTEN_PID=str(os.getpid()), LISTEN_FDS="1", LISTEN_FDNAMES="operator")
os.execv(cmd[0], cmd)
"#,
        ])
        .arg(op_state.join("activated-operator.sock"))
        .arg(&driver)
        .args(["dev", "launcher"])
        .arg("--state")
        .arg(&op_state)
        .arg("--control")
        .arg(op_state.join("launcher.sock"))
        .arg("--platform-host")
        .arg(&op_prog)
        .output()
        .unwrap();
    assert_eq!(
        op_out.status.code(),
        Some(64),
        "{}",
        String::from_utf8_lossy(&op_out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&op_out.stdout)
            .lines()
            .any(|line| line == "inherited operator fd"),
        "{}",
        String::from_utf8_lossy(&op_out.stderr)
    );

    let plain_state = dir.path().join("plain-state");
    for (extra, needle) in [
        (
            vec!["--platform-host", op_prog.to_str().unwrap()],
            "--platform-host requires --operator-listen",
        ),
        (
            vec!["--set", "host.fleet.listen=127.0.0.1:19999"],
            "host.fleet.listen requires --operator-listen",
        ),
        (
            vec!["--set", "host.bucket.cred=sealed:test"],
            "host.bucket requires --operator-listen",
        ),
        (
            vec!["--set", "host.operator_listen=127.0.0.1:0"],
            "host.operator_listen requires --operator-listen",
        ),
    ] {
        let out = Command::new(&driver)
            .env_remove("LISTEN_FDS")
            .env_remove("LISTEN_PID")
            .env_remove("LISTEN_FDNAMES")
            .args(["dev", "launcher"])
            .arg("--state")
            .arg(&plain_state)
            .arg("--control")
            .arg(plain_state.join("launcher.sock"))
            .args(&extra)
            .output()
            .unwrap();
        assert!(!out.status.success(), "{extra:?} unexpectedly succeeded");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(needle), "{extra:?}: {stderr}");
    }

    let bad_out = Command::new("python3")
        .args([
            "-c",
            r#"
import fcntl, os, socket, sys
cmd = sys.argv[1:]
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
dup = fcntl.fcntl(s, fcntl.F_DUPFD_CLOEXEC, 10)
s.close()
os.dup2(dup, 3, inheritable=True)
os.close(dup)
os.environ.update(LISTEN_PID=str(os.getpid()), LISTEN_FDS="1", LISTEN_FDNAMES="operator")
os.execv(cmd[0], cmd)
"#,
        ])
        .arg(&driver)
        .args(["dev", "launcher"])
        .arg("--state")
        .arg(&plain_state)
        .arg("--control")
        .arg(plain_state.join("launcher.sock"))
        .output()
        .unwrap();
    assert!(!bad_out.status.success());
    assert!(
        String::from_utf8_lossy(&bad_out.stderr).contains("systemd socket activation"),
        "{}",
        String::from_utf8_lossy(&bad_out.stderr)
    );
}
