use super::*;
use session::{InstallRefusal, StageDecline};

#[derive(Debug, PartialEq, Eq)]
pub enum PackedStage {
    Staged(u64, Vec<u8>),
    NeedsRestart(String),
    Denied(String),
    Stale,
    Busy,
    Unproved(String),
}

impl PackedStage {
    pub(super) fn from_answer(
        answer: Result<HostReply, String>,
        report_install: impl FnOnce(InstallRefusal),
    ) -> Self {
        match answer {
            Ok(HostReply::Staged(version, describe)) => Self::Staged(version, describe),
            Ok(HostReply::StageDeclined(reason)) => match reason {
                StageDecline::StartupKeyedRecovery => {
                    Self::NeedsRestart("keyed operation recovery requires startup".into())
                }
                StageDecline::Denied => Self::Denied("candidate authorization refused".into()),
                StageDecline::Stale => Self::Stale,
                StageDecline::Busy | StageDecline::Expired => Self::Busy,
            },
            Ok(HostReply::StageRestart(why)) => Self::NeedsRestart(why),
            Ok(HostReply::InstallRefused(reason)) => {
                let verdict = match reason {
                    InstallRefusal::Predecessor(_)
                    | InstallRefusal::WrongVersion(_)
                    | InstallRefusal::Current => Self::Stale,
                    InstallRefusal::Held => Self::Busy,
                    _ => Self::Denied(format!("install refused: {reason:?}")),
                };
                report_install(reason);
                verdict
            }
            Ok(HostReply::Refused(why)) => Self::Denied(why),
            Ok(reply) => Self::Unproved(format!("{reply:?}")),
            Err(why) => Self::Unproved(why),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use session::{Wire, Writer};

    fn verdict(reply: HostReply) -> PackedStage {
        let wire = reply.encode();
        PackedStage::from_answer(Ok(HostReply::decode(&wire).unwrap()), |_| {
            panic!("unexpected install refusal")
        })
    }

    // Exercise the same opaque description and activation pair that the CLI
    // receives from Runner. Only Runner can authorize the operations in it.
    fn description(version: u8, names: &[&str]) -> Vec<u8> {
        let mut out = Writer::default();
        out.u32(u32::MAX);
        out.u32(hirsel_core_ids::launch::DESCRIBE_VERSION);
        out.bytes(&[version; 32]);
        out.bytes(b"x86_64-unknown-linux-gnu");
        out.u64(1 << 20);
        out.bytes(&[version; 32]);
        for _ in 0..4 {
            out.u32(0);
        }
        out.len(names.len());
        for name in names {
            out.u32(0);
            out.bytes(name.as_bytes());
            let mut key = name.as_bytes().to_vec();
            // The empty argument and result schemas fingerprint to the CRC seed.
            for _ in 0..2 {
                key.extend_from_slice(&0xc15d213aa4d7a795_u64.to_le_bytes());
            }
            key.push(0);
            out.bytes(&key);
            out.bytes(&[]);
            out.bytes(&[]);
            out.u64(1024);
            out.u64(1024);
            out.u64(1024);
            out.bytes(&[version; 32]);
        }
        out.u32(0);
        out.0
    }

    #[test]
    fn authorized_edits_preserve_runner_activation_and_exact_candidate_description() {
        let mut previous = Vec::new();
        for (index, entries) in [
            &["read"][..],
            &["read", "write"],
            &["read"],
            &["other"],
            &[],
        ]
        .into_iter()
        .enumerate()
        {
            let version = index as u64 + 1;
            let candidate = description(version as u8, entries);
            let PackedStage::Staged(installed, bytes) =
                verdict(HostReply::Staged(version, candidate.clone()))
            else {
                panic!("an authorized stage must stay live");
            };
            assert_eq!(installed, version);
            assert_ne!(bytes, previous);
            assert_eq!(bytes, candidate);
            let decoded = crate::launcher::place_description::Describe::read(&bytes).unwrap();
            assert_eq!(decoded.digest.len(), 32);
            assert_eq!(decoded.revision.len(), 32);
            assert_eq!(
                decoded
                    .host_entries
                    .iter()
                    .map(|host| host.entry.name.as_str())
                    .collect::<Vec<_>>(),
                entries
            );
            previous = bytes;
        }
    }

    #[test]
    fn only_a_typed_authorized_startup_resource_can_restart() {
        use StageDecline::*;
        for (tag, reason) in [Denied, Stale, Busy, Expired, StartupKeyedRecovery]
            .into_iter()
            .enumerate()
        {
            let reply = HostReply::StageDeclined(reason);
            assert_eq!(
                reply.encode(),
                [40u32.to_le_bytes(), (tag as u32).to_le_bytes()].concat()
            );
            let result = verdict(reply);
            match reason {
                Denied => assert!(matches!(result, PackedStage::Denied(_))),
                Stale => assert_eq!(result, PackedStage::Stale),
                Busy | Expired => assert_eq!(result, PackedStage::Busy),
                StartupKeyedRecovery => assert!(
                    matches!(result, PackedStage::NeedsRestart(why) if why.contains("recovery"))
                ),
            }
        }
        for detail in [
            "the replacement names other grants than its head",
            "StageStartupKeyedRecovery",
            "StageBusy",
            "StageExpired",
            "startup-only resource change requires restart",
        ] {
            assert_eq!(
                verdict(HostReply::Refused(detail.into())),
                PackedStage::Denied(detail.into())
            );
        }
        assert_eq!(
            verdict(HostReply::StageRestart(
                "startup-only resource change requires restart".into()
            )),
            PackedStage::NeedsRestart("startup-only resource change requires restart".into())
        );
    }

    #[test]
    fn timeout_unknown_and_malformed_replies_never_authorize_migration() {
        for reply in [HostReply::Uncertain, HostReply::Drift, HostReply::Published] {
            assert!(matches!(verdict(reply), PackedStage::Unproved(_)));
        }
        assert!(matches!(
            PackedStage::from_answer(Err("deadline".into()), |_| unreachable!()),
            PackedStage::Unproved(_)
        ));
        let mut frame = HostReply::StageDeclined(StageDecline::StartupKeyedRecovery).encode();
        assert!(HostReply::decode(&frame[..7]).is_err());
        frame.push(0);
        assert!(HostReply::decode(&frame).is_err());
        frame.pop();
        frame[4] = 5;
        assert!(HostReply::decode(&frame).is_err());
    }

    #[test]
    fn structured_install_refusal_survives_classification() {
        use InstallRefusal::*;
        for reason in [
            Predecessor(vec![9; 32]),
            WrongVersion(17),
            Current,
            Held,
            Capacity,
            Config,
            Unsettled,
        ] {
            let mut reported = None;
            let reply = HostReply::InstallRefused(reason.clone());
            let result = PackedStage::from_answer(Ok(reply), |r| reported = Some(r));
            assert_eq!(reported.as_ref(), Some(&reason));
            match reason {
                Predecessor(_) | WrongVersion(_) | Current => {
                    assert_eq!(result, PackedStage::Stale)
                }
                Held => assert_eq!(result, PackedStage::Busy),
                _ => assert!(matches!(result, PackedStage::Denied(_))),
            }
        }
    }
}
