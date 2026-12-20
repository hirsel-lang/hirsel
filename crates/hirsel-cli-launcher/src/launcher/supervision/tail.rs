use super::ChildSupervisor;
use crate::launcher::session::{Child, Event, Role, TailOutcome};

impl ChildSupervisor {
    pub(in crate::launcher) fn tail_telemetry(
        &mut self,
        conn: u64,
        child: Child,
        cursor: Vec<u8>,
        max_bytes: u64,
    ) -> Option<Event> {
        if !matches!(child.role, Role::Serving(_)) {
            return Some(Event::TelemetryTailed(conn, TailOutcome::Stopped));
        }
        let Some(kept) = self.children.get(&child) else {
            return Some(Event::TelemetryTailed(conn, TailOutcome::Stopped));
        };
        let Some(process) = kept.process.as_ref() else {
            return Some(Event::TelemetryTailed(conn, TailOutcome::Stopped));
        };
        if let Some(running) = &process.child {
            if running.status.is_some() || running.process.exited() {
                return Some(Event::TelemetryTailed(conn, TailOutcome::Stopped));
            }
            let outcome = match &process.telemetry {
                Some(lease) => match lease.peek(&cursor, max_bytes as usize) {
                    Ok(slice) => TailOutcome::Records {
                        cursor: slice.cursor,
                        gap: slice.gap,
                        records: slice.records,
                    },
                    Err(_) => TailOutcome::Unavailable,
                },
                _ => TailOutcome::Unavailable,
            };
            return Some(Event::TelemetryTailed(conn, outcome));
        }
        Some(Event::TelemetryTailed(conn, TailOutcome::Stopped))
    }
}
