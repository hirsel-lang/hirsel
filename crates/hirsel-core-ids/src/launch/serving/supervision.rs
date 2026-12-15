use super::{Cursor, Metadata};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SupervisionEvidence {
    pub domain: (u64, u64),
    pub group: String,
    pub incarnation: u64,
    pub generation: u64,
    pub prior_retired: bool,
}

impl SupervisionEvidence {
    // Managed group names must fit one hex-encoded cgroup directory component.
    pub const MAX_DELIVERY: u64 = 4 + 16 + 4 + 127 + 16 + 1;

    pub fn encode(out: &mut Vec<u8>, evidence: Option<&Self>) {
        out.extend(u32::from(evidence.is_some()).to_le_bytes());
        if let Some(e) = evidence {
            out.extend(e.domain.0.to_le_bytes());
            out.extend(e.domain.1.to_le_bytes());
            out.extend(
                u32::try_from(e.group.len())
                    .expect("group name")
                    .to_le_bytes(),
            );
            out.extend(e.group.as_bytes());
            out.extend(e.incarnation.to_le_bytes());
            out.extend(e.generation.to_le_bytes());
            out.push(u8::from(e.prior_retired));
        }
    }

    #[cfg(unix)]
    pub fn domain_for(root: &std::path::Path, boot: &str) -> std::io::Result<(u64, u64)> {
        use sha2::{Digest, Sha256};
        use std::os::unix::fs::MetadataExt;
        let info = root.metadata()?;
        if boot.trim().is_empty() {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let hash = Sha256::new()
            .chain_update(boot.trim().as_bytes())
            .chain_update(info.dev().to_le_bytes())
            .chain_update(info.ino().to_le_bytes())
            .finalize();
        Ok((
            u64::from_le_bytes(hash[..8].try_into().unwrap()),
            u64::from_le_bytes(hash[8..16].try_into().unwrap()),
        ))
    }

    #[cfg(unix)]
    pub fn matches_membership(&self, membership: &std::path::Path, boot: &str) -> bool {
        let leaf = format!(
            "c-{}-{}-{}-serving",
            crate::hex::encode(self.group.as_bytes()),
            self.incarnation,
            self.generation
        );
        membership.file_name() == Some(leaf.as_ref())
            && membership
                .parent()
                .is_some_and(|root| Self::domain_for(root, boot).ok() == Some(self.domain))
    }
}

impl Cursor<'_> {
    pub(super) fn supervision(&mut self, generation: u64) -> Option<Option<SupervisionEvidence>> {
        match self.u32()? {
            0 => return Some(None),
            1 => {}
            _ => return None,
        }
        let e = SupervisionEvidence {
            domain: (self.u64()?, self.u64()?),
            group: self.text()?,
            incarnation: self.u64()?,
            generation: self.u64()?,
            prior_retired: self.flag()?,
        };
        (e.domain != (0, 0)
            && !e.group.is_empty()
            && e.group.len() <= 127
            && e.incarnation != 0
            && e.generation == generation
            && generation != 0)
            .then_some(Some(e))
    }
}

impl Metadata {
    pub fn supervision(&self) -> Option<&SupervisionEvidence> {
        self.supervision.as_ref()
    }

    pub fn with_serving_delivery(mut self, bytes: Vec<u8>) -> Option<Self> {
        self.supervision = None;
        self.retention.clear();
        if !bytes.is_empty() {
            let mut cursor = Cursor(&bytes);
            self.supervision = cursor.supervision(self.serving_generation)?;
            if cursor.0.len() as u64 > super::super::MAX_RETENTION_DELIVERY {
                return None;
            }
            self.retention = cursor.0.to_vec();
        }
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supervision_is_scoped_and_precedes_seated() {
        let launch = Metadata::source("t", 1, false).with_serving_generation(9);
        let plain = launch.serving_fields();
        assert_eq!(&plain[55..59], &[0; 4]);
        let old = [&plain[..55], &plain[59..]].concat();
        assert!(Metadata::from_serving_fields(&old).is_none());
        for retired in [false, true] {
            let mut delivery = vec![1, 0, 0, 0];
            delivery.extend(11u64.to_le_bytes());
            delivery.extend(12u64.to_le_bytes());
            delivery.extend([1, 0, 0, 0, b'g']);
            delivery.extend(7u64.to_le_bytes());
            delivery.extend(9u64.to_le_bytes());
            delivery.push(retired.into());
            let mut expected = [&plain[..55], &delivery, &plain[59..]].concat();
            expected[97] = 1;
            delivery.extend([42, 43]);
            expected.splice(103..107, [2, 0, 0, 0, 42, 43]);
            let mut managed = launch.clone().with_serving_delivery(delivery).unwrap();
            managed.set_seated(true);
            assert_eq!(managed.serving_fields(), expected);
            let d = Metadata::from_serving_fields(&expected).unwrap();
            assert_eq!(
                d.supervision(),
                Some(&SupervisionEvidence {
                    domain: (11, 12),
                    group: "g".into(),
                    incarnation: 7,
                    generation: 9,
                    prior_retired: retired,
                })
            );
            assert!(d.with_serving_generation(10).supervision().is_none());
            for end in 55..98 {
                assert!(Metadata::from_serving_fields(&expected[..end]).is_none());
            }
            for (at, value) in [(55, 2), (79, 255), (80, 0), (88, 0), (88, 10), (96, 2)] {
                let mut bad = expected.clone();
                bad[at] = value;
                assert!(Metadata::from_serving_fields(&bad).is_none(), "offset {at}");
            }
            expected[59..75].fill(0);
            assert!(Metadata::from_serving_fields(&expected).is_none());
        }
    }
}
