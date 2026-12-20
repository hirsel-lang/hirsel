use super::session::tests::serve_fixture as serve;
use super::session::*;
use super::{Image, Images, Launcher, Lifecycle::*, hex};
use hirsel_core_net::handover_wire::{HANDOVER_WIRE_V1, TCP_OPTION_LAYOUT_V1};
use std::collections::BTreeSet;
use std::fs;
use std::net::TcpStream;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

impl<I: Images> Launcher<I> {
    pub(super) fn ask_request(&mut self, request: Request) -> Vec<Event> {
        let starting = match &request {
            Request::Start(launch) => Some(launch.child()),
            _ => None,
        };
        self.handle(request);
        match starting {
            Some(child) if self.has_pending_starts() => vec![self.wait_start_reply(&child)],
            _ => self.take_events(),
        }
    }
}

#[derive(Default)]
pub(super) struct Scripts {
    scripts: Vec<PathBuf>,
    pub(super) dev_places: Option<hirsel_host_tools::launch::PlacesService>,
    compiler: Option<u8>,
    handover_n_place: Option<u64>,
    objects: PathBuf,
    edge: Option<std::sync::Arc<super::EdgeHost>>,
}

impl Images for Scripts {
    fn dev_image(&self, member: &str, digest: [u8; 32]) -> Result<Image, String> {
        let places = self
            .dev_places
            .clone()
            .ok_or_else(|| format!("no local images for dev member {member}"))?;
        let mut image = self.resolve(digest)?;
        image.services.places = Some(places);
        Ok(image)
    }

    fn resolve(&self, assembly: [u8; 32]) -> Result<Image, String> {
        let path = self
            .scripts
            .get(if assembly == super::CERTS_ASSEMBLY {
                0
            } else {
                assembly[0] as usize
            })
            .ok_or("no such image")?
            .clone();
        Ok(Image {
            sealed: Vec::new(),
            artifact: super::Artifact::Executable {
                path,
                file: super::ImageFile::Script,
            },
            services: hirsel_host_tools::launch::Services {
                compiler: self.compiler == Some(assembly[0]),
                handover: self
                    .handover_n_place
                    .map(|_| (HANDOVER_WIRE_V1, TCP_OPTION_LAYOUT_V1, false)),
                ..Default::default()
            },
            digest: [assembly[0]; 32],
            assembly,
            recipe: (assembly != super::CERTS_ASSEMBLY).then_some([assembly[0].max(1); 32]),
            n_place: self.handover_n_place.unwrap_or(1 << 16),
            place: true,
            prefix: Vec::new(),
            recording: false,
            edge: self.edge.clone(),
            env: None,
        })
    }

    fn for_image(&self, digest: [u8; 32]) -> Result<Image, String> {
        self.resolve(digest)
    }

    fn collect(
        &self,
        keep: &BTreeSet<[u8; 32]>,
        _: &dyn Fn(hirsel_code_admission::ObjectKey) -> bool,
        _: &mut dyn FnMut(),
    ) -> std::io::Result<u64> {
        let kept: BTreeSet<_> = keep.iter().map(|k| hex::encode(k)).collect();
        let mut removed = 0;
        for entry in fs::read_dir(&self.objects)? {
            let entry = entry?;
            if !kept.contains(entry.file_name().to_str().unwrap()) {
                fs::remove_file(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

fn images(dir: &Path, scripts: &[&str]) -> Scripts {
    let objects = dir.join("objects");
    fs::create_dir_all(&objects).unwrap();
    let scripts = scripts
        .iter()
        .enumerate()
        .map(|(i, body)| {
            let path = dir.join(format!("image-{i}"));
            let script = format!("#!/bin/sh\n{body}\n");
            crate::host::executable::write(&path, script.as_bytes(), 0o755).unwrap();
            path
        })
        .collect();
    Scripts {
        scripts,
        objects,
        ..Default::default()
    }
}

pub(super) struct Rig<I = Scripts> {
    pub(super) dir: tempfile::TempDir,
    pub(super) launcher: Launcher<I>,
}

pub(super) fn rig(scripts: &[&str]) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let state = super::private_dir(dir.path().join("state")).unwrap();
    let launcher = Launcher::new(&state, Leader, || Ok(images(dir.path(), scripts))).unwrap();
    Rig { dir, launcher }
}

const SLEEP: &str = "trap 'exit 0' TERM\nwhile :; do sleep 0.02; done";

const SINGLE: &str = "exec sleep 30";

pub(super) fn group() -> Group {
    Group {
        name: "g".into(),
        incarnation: 1,
    }
}

pub(super) fn attempt(n: u64) -> Attempt {
    Attempt { hi: n, lo: n }
}

fn launch(image: u8, mode: Mode) -> Request {
    let mut assembly = vec![0; 32];
    assembly[0] = image;
    Request::Start(Launch {
        group: group(),
        assembly,
        args: vec!["app".into()],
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

fn serving(g: u64) -> Child {
    Child {
        group: group(),
        role: Role::Serving(g),
    }
}

fn role(role: Role) -> Child {
    Child {
        group: group(),
        role,
    }
}

fn ended(events: &[Event], child: &Child) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::Ended(c, _) if c == child))
}

impl<I: Images> Rig<I> {
    fn work(&self) -> PathBuf {
        let work = self.group_dir();
        fs::create_dir_all(&work).unwrap();
        work
    }

    fn group_dir(&self) -> PathBuf {
        self.dir.path().join("state/groups/g")
    }

    pub(super) fn ask(&mut self, request: Request) -> Vec<Event> {
        self.launcher.ask_request(request)
    }

    pub(super) fn bind(&mut self) -> std::net::SocketAddr {
        let bind = Request::Bind(group(), "127.0.0.1:0".into(), String::new());
        let events = self.ask(bind);
        let address = self.launcher.listener_addr(&group()).unwrap();
        assert_eq!(
            events,
            [Event::Bound(group(), address.to_string(), String::new())]
        );
        address
    }

    pub(super) fn until(&mut self, done: impl Fn(&[Event]) -> bool) -> Vec<Event> {
        let end = Instant::now() + Duration::from_secs(10);
        let mut seen = self.launcher.take_events();
        while !done(&seen) {
            assert!(Instant::now() < end, "timed out with {seen:?}");
            self.launcher.turn(Duration::from_millis(20)).unwrap();
            seen.extend(self.launcher.take_events());
        }
        seen
    }

    fn idle(&mut self, period: Duration) -> Vec<Event> {
        let end = Instant::now() + period;
        let mut seen = self.launcher.take_events();
        while Instant::now() < end {
            self.launcher.turn(Duration::from_millis(10)).unwrap();
            seen.extend(self.launcher.take_events());
        }
        seen
    }

    fn inventory(&mut self) -> (Vec<ChildState>, Vec<Group>) {
        match self.ask(Request::Hello).as_slice() {
            [Event::Inventory(children, cold, _)] => (children.clone(), cold.clone()),
            other => panic!("Hello answered {other:?}"),
        }
    }
}

#[test]
fn group_one_head() {
    let mut rig = rig(&[SLEEP, "exit 0"]);
    let work = rig.work();
    rig.bind();
    let started = |c| vec![Event::Launched(c, Phase::Started)];
    let held = |c| vec![Event::Refused(c, Refusal::Held)];
    let first = launch(0, Mode::Serving(1, serve(1, None)));
    assert_eq!(rig.ask(first.clone()), started(serving(1)));
    let second = |candidate| launch(0, Mode::Serving(2, serve(2, candidate)));
    assert_eq!(rig.ask(second(None)), held(serving(2)));
    assert_eq!(rig.ask(second(Some(7))), held(serving(2)));
    assert_eq!(rig.ask(second(Some(1))), started(serving(2)));
    assert_eq!(
        rig.ask(launch(0, Mode::Serving(3, serve(2, Some(1))))),
        held(serving(3))
    );
    let preparing = role(Role::Prepare(attempt(9)));
    let prepare = Mode::Prepare(attempt(9), "x".into(), Vec::new());
    assert_eq!(rig.ask(launch(1, prepare)), started(preparing.clone()));
    assert_eq!(rig.ask(first), started(serving(1)));
    assert_eq!(rig.inventory().0.len(), 3);
    rig.until(|e| ended(e, &preparing));
    rig.ask(Request::Kill(serving(1)));
    rig.ask(Request::Kill(serving(2)));
    rig.until(|e| ended(e, &serving(1)) && ended(e, &serving(2)));
    assert_eq!(
        rig.ask(launch(0, Mode::Serving(4, serve(2, None)))),
        started(serving(4))
    );
    rig.ask(Request::Kill(serving(4)));
    rig.until(|e| ended(e, &serving(4)));
}

#[test]
fn end_samples_listener_before_watch() {
    let report = r#"printf "\020\000\000\000\016\000\000\000\001\000\000\000\320\007\000\000\000\000\000\000" >&4"#;
    let stopped = format!("trap '{report}; exit 0' TERM\n: > armed\nwhile :; do sleep 0.02; done");
    let clean = stopped.as_str();

    let mut rig = rig(&[clean]);
    let work = rig.work();
    let address = rig.bind();
    rig.ask(launch(0, Mode::Serving(1, serve(1, None))));
    let waiting = TcpStream::connect(address).unwrap();
    let armed = Instant::now() + Duration::from_secs(10);
    while !work.join("armed").exists() {
        assert!(Instant::now() < armed && rig.idle(Duration::from_millis(20)).is_empty());
    }
    rig.ask(Request::Stop(serving(1)));
    let end = End {
        status: Status::Code(0),
        report: Some(Some(2000)),
        readable: true,
        oom_kills: None,
        ordered_stop: true,
    };
    assert_eq!(
        rig.until(|e| ended(e, &serving(1))),
        [Event::Ended(serving(1), end)]
    );
    assert!(rig.idle(Duration::from_millis(100)).is_empty());
    assert_eq!(rig.inventory().1, [group()]);
    drop(waiting);

    let mut rig = self::rig(&[clean]);
    let work = rig.work();
    let address = rig.bind();
    rig.ask(launch(0, Mode::Serving(1, serve(1, None))));
    rig.ask(Request::Stop(serving(1)));
    let events = rig.until(|e| ended(e, &serving(1)));
    assert!(matches!(
        &events[..],
        [Event::Ended(
            _,
            End {
                readable: false,
                ..
            }
        )]
    ));
    let _client = TcpStream::connect(address).unwrap();
    assert_eq!(rig.until(|e| !e.is_empty()), [Event::Arrived(group())]);
    assert!(rig.idle(Duration::from_millis(100)).is_empty());
    assert_eq!(rig.inventory().1, [group()]);
    for (script, code) in [
        (format!("{report}\nexit 1"), 1),
        (format!("{report}\n{report}\nexit 0"), 0),
        (
            format!(
                r#"{report}
printf "\001\000" >&4
exit 0"#
            ),
            0,
        ),
        (
            format!(
                r#"printf "\004\000\000\000\377\000\000\000" >&4
{report}
exit 0"#
            ),
            0,
        ),
    ] {
        let mut failed = self::rig(&[&script]);
        let work = failed.work();
        failed.bind();
        failed.ask(launch(0, Mode::Serving(1, serve(1, None))));
        let events = failed.until(|events| ended(events, &serving(1)));
        assert!(events.contains(&Event::Ended(
            serving(1),
            End {
                status: Status::Code(code),
                report: None,
                readable: false,
                oom_kills: None,
                ordered_stop: false,
            }
        )));
    }
}

#[path = "restart_law.rs"]
mod restart_law;

include!("collection_laws.rs");

include!("child_mode_law.rs");

include!("../host/linux/cgroup_law.rs");
