use std::collections::BTreeMap;
use std::io::{self, Seek, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::process::Command;

use hirsel_core_ids::launch::{
    FRONT_SESSION_FD, RETENTION_ENV, RETENTION_FD, STREAM_LISTENER_ENV, STREAM_LISTENER_FD,
    SupervisionEvidence,
};

pub(crate) trait Destination: Copy {
    fn number(self) -> RawFd;
}

macro_rules! layout {
    ($role:ident { $($name:ident = $fd:expr),* $(,)? }) => {
        #[derive(Clone, Copy)]
        #[repr(i32)]
        pub enum $role {
            Stdin = 0, Stdout = 1, Stderr = 2,
            $($name = $fd,)*
        }

        impl Destination for $role {
            fn number(self) -> RawFd { self as RawFd }
        }
    };
}

layout!(Stdio {});
layout!(Application {
    Control = 4,
    Front = FRONT_SESSION_FD,
    Retention = RETENTION_FD,
    StreamListener = STREAM_LISTENER_FD,
});

#[cfg(test)]
impl Destination for RawFd {
    fn number(self) -> RawFd {
        self
    }
}

pub(super) fn launch_files(
    command: &mut Command,
    slots: &mut Vec<(OwnedFd, Application)>,
    stream_listener: Option<OwnedFd>,
    supervision: Option<&SupervisionEvidence>,
) -> io::Result<()> {
    command.env_remove(STREAM_LISTENER_ENV);
    if supervision.is_some() {
        let mut delivery = Vec::new();
        SupervisionEvidence::encode(&mut delivery, supervision);
        let mut file = tempfile::tempfile()?;
        file.write_all(&delivery)?;
        file.rewind()?;
        slots.push((
            crate::launcher::above_launch_slots(file.as_raw_fd())?,
            Application::Retention,
        ));
        command.env(RETENTION_ENV, RETENTION_FD.to_string());
    }
    if let Some(listener) = stream_listener {
        slots.push((listener, Application::StreamListener));
        command.env(
            STREAM_LISTENER_ENV,
            format!("{}:{STREAM_LISTENER_FD}", std::process::id()),
        );
    }
    Ok(())
}

/// A child's descriptors, each held above every target so installing one
/// cannot clobber the source of another.
pub(crate) struct FdTable {
    slots: BTreeMap<RawFd, OwnedFd>,
}

impl FdTable {
    pub(super) fn new<D: Destination>(
        slots: impl IntoIterator<Item = (OwnedFd, D)>,
    ) -> io::Result<Self> {
        let mut table = BTreeMap::new();
        for (source, slot) in slots {
            let target = slot.number();
            if target < 0 || table.insert(target, source).is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("invalid or duplicate launch descriptor {target}"),
                ));
            }
        }
        let max = table.last_key_value().map_or(2, |(&target, _)| target);
        let floor = max.checked_add(1).ok_or(io::ErrorKind::InvalidInput)?;
        for source in table.values_mut() {
            if source.as_raw_fd() < floor {
                *source = crate::launcher::duplicate_from(source.as_raw_fd(), floor)?;
            }
        }
        Ok(Self { slots: table })
    }

    pub(crate) fn mappings(&self) -> impl Iterator<Item = (RawFd, RawFd)> + '_ {
        self.slots
            .iter()
            .map(|(&target, source)| (source.as_raw_fd(), target))
    }
}

pub(in crate::launcher) fn front_session_pair<D: Destination>(
    slots: &mut Vec<(OwnedFd, D)>,
    slot: D,
) -> io::Result<UnixStream> {
    let (front, place) = UnixStream::pair()?;
    slots.push((
        crate::launcher::above_launch_slots(place.as_raw_fd())?,
        slot,
    ));
    Ok(front)
}
