use std::io;
use std::path::Path;

// Exercise the same managed clone3(CLONE_PIDFD | CLONE_INTO_CGROUP), exec and
// reap path as a workload, with the service UID and AppArmor policy in effect.
// Like a workload, the probe runs in a leaf: the root may enable controllers in
// its subtree_control, and cgroup v2 then refuses processes in the root itself.
pub(super) fn preflight_child(state: &Path, root: &Path) -> io::Result<()> {
    let leaf = root.join("preflight");
    match std::fs::create_dir(&leaf) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let probe = (|| {
        let directory = std::fs::File::open(&leaf)?;
        #[expect(
            clippy::disallowed_methods,
            reason = "spawn::start passes only the names set on a command, so this probe has none"
        )]
        let command = std::process::Command::new("/usr/bin/true");
        let child = super::spawn::start(&command, state, Vec::<(_, super::spawn::layout::Stdio)>::new(), Some(&directory), false)
            .map_err(|error| {
                let path = leaf.display();
                let message = format!(
                    "managed clone3/exec in {path}: {error}; enable cgroup v2 delegation and permit clone3 in the service AppArmor and seccomp profiles"
                );
                io::Error::new(error.kind(), message)
            })?;
        if !super::wait_pid(child.pid())?.success() {
            return Err(io::Error::other("managed clone3 probe child failed"));
        }
        Ok(())
    })();
    let removed = std::fs::remove_dir(&leaf);
    probe?;
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::session::Wire;
    use crate::operator::{Answer, Ask};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    struct DevLauncher(Child);

    impl Drop for DevLauncher {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn operator_quota_survives_catalog_restart() {
        let dir = crate::operator_cli::test_root::operator_test_root();
        let state = dir.path().join("state");
        let config = dir.path().join("config");
        let fixture = |name| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(std::env::var_os(name).unwrap())
                .canonicalize()
                .unwrap()
        };
        let binary = fixture("HIRSEL_PLACE_TEST_INSTALL").join("hirsel");
        let platform = fixture("HIRSEL_PLACE_TEST_HOST").join("platform_main");
        let command = || {
            let mut command = Command::new(&binary);
            command
                .current_dir(dir.path())
                .env("XDG_CONFIG_HOME", &config);
            command
        };
        let start = || {
            let mut host = DevLauncher(
                command()
                    .args(["dev", "launcher", "--state"])
                    .arg(&state)
                    .arg("--control")
                    .arg(state.join("launcher.sock"))
                    .arg("--operator-listen")
                    .arg(state.join("operator.sock"))
                    .arg("--platform-host")
                    .arg(&platform)
                    .stdout(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                if let Ok(mut conn) = crate::operator::connect(&state) {
                    conn.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                    if conn.send(&Ask::Identify).is_ok()
                        && matches!(conn.recv(), Ok(Some(Answer::Catalog(..))))
                    {
                        return host;
                    }
                }
                assert!(host.0.try_wait().unwrap().is_none(), "dev launcher exited");
                assert!(Instant::now() < deadline, "operator socket did not answer");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let host = start();
        let login = command()
            .args(["login", "--local"])
            .arg(&state)
            .output()
            .unwrap();
        assert!(
            login.status.success(),
            "{}",
            String::from_utf8_lossy(&login.stderr)
        );

        let quota = |verb, options: &[&str], exit| {
            let out = command()
                .args([
                    "host",
                    "quota",
                    verb,
                    "orders",
                    "--context",
                    "local",
                    "--json",
                ])
                .args(options)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(exit), "{out:?}");
            serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
        };
        let get = || quota("get", &[], 0);
        let absent = get();
        let usage = serde_json::json!({
            "groups": "0", "live": "0", "template_bytes": "0",
            "deploy_until_ms": "0", "deploy_calls": "0",
            "fork_capture_bytes": "0", "fork_reseal_bytes": "0", "fork_workers": "0",
        });
        assert_eq!(absent["contract"], "read");
        assert_eq!(
            absent["result"],
            serde_json::json!({
                "tenant": "orders", "limits": null, "usage": usage,
            })
        );
        for invalid in [
            vec!["--groups", "0"],
            vec!["--groups", "0", "--live", "0", "--fork-workers", "1"],
            vec!["--groups", "+0", "--live", "0"],
            vec!["--groups", "0", "--live", "0", "--deploy-calls", "0"],
            vec![
                "--groups",
                "0",
                "--live",
                "0",
                "--deploy-calls",
                "0",
                "--window-ms",
                "0",
            ],
        ] {
            let answer = quota("set", &invalid, 2);
            assert_eq!(answer["contract"], "submit");
            assert_eq!(answer["outcome"]["effect"], "none");
        }
        assert_eq!(get()["result"], absent["result"]);
        let saved = quota(
            "set",
            &[
                "--groups",
                "0",
                "--live",
                "18446744073709551615",
                "--template-bytes",
                "0",
                "--deploy-calls",
                "0",
                "--window-ms",
                "30000",
                "--fork-capture-bytes",
                "9000",
                "--fork-reseal-bytes",
                "12000",
                "--fork-workers",
                "2",
                "--fork-job-capture-bytes",
                "3000",
                "--fork-job-reseal-bytes",
                "4000",
            ],
            0,
        );
        assert_eq!(saved["contract"], "submit");
        assert_eq!(saved["outcome"]["effect"], "committed");
        assert_eq!(
            saved["result"],
            serde_json::json!({
                "tenant": "orders",
                "limits": {
                    "groups": "0", "live": "18446744073709551615", "template_bytes": "0",
                    "deploy_rate": {"calls": "0", "window_ms": "30000"},
                    "fork": {"capture_bytes": "9000", "reseal_bytes": "12000", "workers": "2",
                        "job_capture_bytes": "3000", "job_reseal_bytes": "4000"},
                },
                "usage": usage,
            })
        );
        {
            let mut socket = crate::operator::connect(&state).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.send(&Ask::Identify).unwrap();
            let Some(Answer::Catalog(hi, lo)) = socket.recv().unwrap() else {
                panic!("expected catalog identity");
            };
            socket
                .send(&Ask::Pinned(
                    hi,
                    lo ^ 1,
                    Ask::QuotaClear("orders".into()).encode(),
                ))
                .unwrap();
            assert_eq!(
                socket.recv().unwrap(),
                Some(Answer::Error(
                    crate::operator::Class::Conflict,
                    "catalog identity changed".into(),
                )),
            );
        }
        assert_eq!(get()["result"], saved["result"]);
        drop(host);
        let _host = start();
        assert_eq!(get()["result"], saved["result"]);
        let replaced = quota("set", &["--groups", "1", "--live", "1"], 0);
        assert_eq!(
            replaced["result"]["limits"],
            serde_json::json!({
                "groups": "1", "live": "1", "template_bytes": null, "deploy_rate": null, "fork": null,
            })
        );
        assert_eq!(get()["result"], replaced["result"]);
        for _ in 0..2 {
            let cleared = quota("clear", &[], 0);
            assert_eq!(cleared["outcome"]["effect"], "committed");
            assert_eq!(cleared["result"], absent["result"]);
        }
        assert_eq!(get()["result"], absent["result"]);
    }
}
