use hirsel_test_platform::fault::{self, Armed, InstallScope, Point, Role};
use std::os::unix::net::UnixStream;

fn installed_answer(bytes: &[u8]) -> bool {
    use crate::launcher::session::{HostReply, Wire};
    matches!(HostReply::decode(bytes), Ok(HostReply::Installed(v, false)) if v != 0)
}

#[test]
fn only_a_successful_install_matches_the_reply_cut() {
    use crate::launcher::session::{HostReply, InstallRefusal, Wire};
    assert!(installed_answer(&HostReply::Installed(7, false).encode()));
    for reply in [
        HostReply::Installed(0, false),
        HostReply::Installed(7, true),
        HostReply::InstallRefused(InstallRefusal::Held),
        HostReply::Staged(7, vec![]),
    ] {
        assert!(!installed_answer(&reply.encode()));
    }
    let mut invalid = HostReply::Installed(7, false).encode();
    invalid.push(0);
    assert!(!installed_answer(&invalid));
    invalid.truncate(12);
    assert!(!installed_answer(&invalid));
}

#[test]
fn installer_rejects_the_wrong_role_attempt_and_closed_socket() {
    use fault::{Action, Installer, Plan};
    let scope = InstallScope {
        image: [2; 32],
        store: (3, 4),
        attempt: 5,
    };
    let plan = Plan {
        invocation: 1,
        point: Point::InstallBeforeClaim,
        action: Action::Exit,
        occurrence: 1,
    };
    let (parent, child) = UnixStream::pair().unwrap();
    plan.send(&parent).unwrap();
    assert!(Armed::receive(child, |role| role == Role::Dev).is_err());

    let (parent, child) = UnixStream::pair().unwrap();
    plan.send(&parent).unwrap();
    let armed = Armed::receive(child, |role| role == Role::Installer).unwrap();
    let (relay, subject) = armed.install_pair(scope).unwrap();
    assert!(
        Installer::receive(
            subject,
            InstallScope {
                attempt: 6,
                ..scope
            }
        )
        .is_err()
    );
    drop(relay);
    let (relay, subject) = UnixStream::pair().unwrap();
    drop(relay);
    assert!(Installer::receive(subject, scope).is_err());
}
