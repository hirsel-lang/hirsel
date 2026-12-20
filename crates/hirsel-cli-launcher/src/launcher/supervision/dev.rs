use super::{Child, ChildSupervisor, HostReply, Process, spawn};

impl Process {
    pub(super) fn drain_dev_trace(&mut self) {
        if let Some(spawn::ChildTelemetry::Dev(reader)) = &mut self.telemetry
            && let Err(error) = reader.drain()
        {
            self.telemetry = None;
            eprintln!("hirsel dev: telemetry reader stopped: {error}");
        }
    }
}

impl ChildSupervisor {
    /// The directory of the Place `child` keeps its Store in, while it runs.
    pub(in crate::launcher) fn store_of(&self, child: &Child) -> Option<std::path::PathBuf> {
        let &(place, incarnation) = self.child_place.get(child)?;
        self.places.path(place, incarnation).ok()
    }
}

pub(super) fn stage_verdict(reply: &HostReply) -> Option<bool> {
    match reply {
        HostReply::Staged(..) => Some(true),
        HostReply::InstallRefused(_) | HostReply::StageDeclined(_) => Some(false),
        _ => None,
    }
}
