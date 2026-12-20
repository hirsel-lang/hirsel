//! The launcher laws over Linux cgroups, compiled only where they run.
#![cfg(target_os = "linux")]

use super::session::tests::serve_fixture as serve;
use super::session::*;
use super::{Images, Launcher, Lifecycle::*};
use std::collections::BTreeSet;
use std::fs;
use std::net::TcpStream;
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

/// Test images: assembly byte 0 picks the script.
pub(super) struct Scripts {
    scripts: Vec<PathBuf>,
}

impl Images for Scripts {
    fn resolve(&self, assembly: [u8; 32]) -> Result<PathBuf, String> {
        self.scripts
            .get(assembly[0] as usize)
            .cloned()
            .ok_or_else(|| "no such image".into())
    }
}

fn images(dir: &Path, scripts: &[&str]) -> Scripts {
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
    Scripts { scripts }
}

pub(super) struct Rig<I = Scripts> {
    pub(super) dir: tempfile::TempDir,
    pub(super) launcher: Launcher<I>,
}

const SINGLE: &str = "exec sleep 30";

pub(super) fn group() -> Group {
    Group {
        name: "g".into(),
        incarnation: 1,
    }
}

fn launch(image: u8, mode: Mode) -> Request {
    let mut assembly = vec![0; 32];
    assembly[0] = image;
    Request::Start(Launch {
        group: group(),
        assembly,
        args: vec!["app".into()],
        mode,
        generation: [0; 32],
    })
}

fn serving(g: u64) -> Child {
    Child {
        group: group(),
        role: Role::Serving(g),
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

    fn inventory(&mut self) -> (Vec<ChildState>, Vec<Group>) {
        match self.ask(Request::Hello).as_slice() {
            [Event::Inventory(children, cold)] => (children.clone(), cold.clone()),
            other => panic!("Hello answered {other:?}"),
        }
    }
}

include!("cgroup_law.rs");
