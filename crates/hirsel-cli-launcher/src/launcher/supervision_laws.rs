use super::session::tests::serve_fixture as serve;
use super::session::{Child, Event, Group, Launch, Mode, Phase, Request, Role};
use super::{Artifact, Image, ImageFile, Images, Launcher, Lifecycle};
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct TestImages {
    paths: Vec<PathBuf>,
}

impl Images for TestImages {
    fn resolve(&self, assembly: [u8; 32]) -> Result<Image, String> {
        let path = self
            .paths
            .get(assembly[0] as usize)
            .ok_or("no such image")?
            .clone();
        let recording = path.file_name().is_some_and(|name| name == "recording");
        Ok(Image {
            sealed: Vec::new(),
            artifact: Artifact::Executable {
                path,
                file: ImageFile::Script,
            },
            services: Default::default(),
            digest: [assembly[0]; 32],
            assembly,
            recipe: Some([assembly[0].max(1); 32]),
            n_place: 1 << 16,
            place: true,
            prefix: Vec::new(),
            recording,
            edge: None,
            env: None,
        })
    }

    fn for_image(&self, digest: [u8; 32]) -> Result<Image, String> {
        self.resolve(digest)
    }

    fn collect(
        &self,
        _: &BTreeSet<[u8; 32]>,
        _: &dyn Fn(hirsel_code_admission::ObjectKey) -> bool,
        _: &mut dyn FnMut(),
    ) -> std::io::Result<u64> {
        Ok(0)
    }
}

fn script(dir: &Path, name: &str, body: &str, executable: bool) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    let mode = if executable { 0o755 } else { 0o644 };
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    path
}

fn grp(name: &str) -> Group {
    Group {
        name: name.into(),
        incarnation: 1,
    }
}

fn start_req(group: Group, image: u8, mode: Mode) -> Request {
    let mut assembly = vec![0; 32];
    assembly[0] = image;
    Request::Start(Launch {
        group,
        assembly,
        args: vec![],
        mode,
        recording: None,
        generation: [0; 32],
        place: None,
        seat: None,
        memory: None,
        net_allowances: None,
        core_allowances: None,
    })
}

fn serving_child(group: Group, generation: u64) -> Child {
    Child {
        group,
        role: Role::Serving(generation),
    }
}

#[test]
fn slow_exec_does_not_block_unrelated_start() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let state = work.join("state");
    fs::create_dir_all(&state).unwrap();
    let slow = script(work, "slow-delay-120ms", "exec sleep 30", true);
    let fast = script(work, "fast", "exec sleep 30", true);
    let mut launcher = Launcher::new(&state, Lifecycle::Leader, || {
        Ok(TestImages {
            paths: vec![slow, fast],
        })
    })
    .unwrap();
    let g_slow = grp("slow");
    let g_fast = grp("fast");
    launcher.handle(Request::Bind(
        g_slow.clone(),
        "127.0.0.1:0".into(),
        String::new(),
    ));
    launcher.handle(Request::Bind(
        g_fast.clone(),
        "127.0.0.1:0".into(),
        String::new(),
    ));
    launcher.take_events();

    let slow_child = serving_child(g_slow.clone(), 1);
    let fast_child = serving_child(g_fast.clone(), 1);
    launcher.handle(start_req(g_slow, 0, Mode::Serving(1, serve(1, None))));
    launcher.handle(start_req(g_fast, 1, Mode::Serving(1, serve(1, None))));

    if !crate::host::spawn::PENDING_EXEC {
        assert_eq!(
            launcher.take_events(),
            [
                Event::Launched(slow_child, Phase::Started),
                Event::Launched(fast_child, Phase::Started),
            ]
        );
        return;
    }
    let mut launched_order = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while launched_order.len() < 2 {
        assert!(Instant::now() < deadline, "order={launched_order:?}");
        launcher.turn(Duration::from_millis(5)).unwrap();
        for ev in launcher.take_events() {
            if let Event::Launched(child, Phase::Started) = ev {
                launched_order.push(child);
            }
        }
    }
    assert_eq!(
        launched_order,
        vec![fast_child, slow_child],
        "unrelated fast start must publish Started before the 120ms slow-exec child"
    );
}

#[test]
fn old_readiness_batch_cannot_fire_a_replacement_watch() {
    use super::ready::{READ, Readiness, ReadyEvent};
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;

    let poll = Readiness::new().unwrap();
    let (slot, mut first) = UnixStream::pair().unwrap();
    let previous = poll.watch(slot.as_raw_fd(), READ).unwrap();
    first.write_all(b"old").unwrap();
    let mut events = [ReadyEvent::EMPTY; 4];
    let count = poll
        .wait(Some(Duration::from_secs(1)), &mut events)
        .unwrap();
    assert!(previous.fired(&events[..count]));
    drop(previous);

    let (next, mut second) = UnixStream::pair().unwrap();
    // SAFETY: both descriptors are ours. The slot now owns a duplicate of the
    // successor socket at the same number that produced the saved event.
    assert_eq!(
        unsafe { libc::dup2(next.as_raw_fd(), slot.as_raw_fd()) },
        slot.as_raw_fd()
    );
    let successor = poll.watch(slot.as_raw_fd(), READ).unwrap();
    assert!(
        !successor.fired(&events[..count]),
        "retired readiness reached the successor"
    );
    second.write_all(b"new").unwrap();
    let count = poll
        .wait(Some(Duration::from_secs(1)), &mut events)
        .unwrap();
    assert!(successor.fired(&events[..count]));
}
