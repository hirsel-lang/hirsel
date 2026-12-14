/// Whether `pid` has exited but is not yet reaped (`Z`, or `X` while it is torn down);
/// `None` when no such process exists.
pub(crate) fn zombie(pid: u32) -> Option<bool> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The state follows the last `)`, since the command name may itself contain one.
    let (_, rest) = stat.rsplit_once(')')?;
    Some(rest.trim_start().starts_with(['Z', 'X']))
}
