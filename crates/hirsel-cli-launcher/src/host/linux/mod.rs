pub(crate) fn zombie(pid: libc::pid_t) -> Option<bool> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    Some(
        stat.rsplit_once(") ")
            .is_some_and(|(_, state)| state.starts_with('Z')),
    )
}

pub(crate) const SESSION_LEADER: &str = "read -r pid name state parent pgrp sid rest < /proc/$$/stat; test \"$sid\" = \"$$\" || exit 24";
