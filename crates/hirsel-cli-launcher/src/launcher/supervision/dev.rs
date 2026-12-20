use super::HostReply;
pub(super) fn stage_verdict(reply: &HostReply) -> Option<bool> {
    match reply {
        HostReply::Staged(..) => Some(true),
        HostReply::InstallRefused(_) | HostReply::StageDeclined(_) => Some(false),
        _ => None,
    }
}
