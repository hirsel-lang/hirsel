use super::{Child, ChildSupervisor, Launch, Mode, Role, cgroup};
use crate::launcher::Image;
use hirsel_core_ids::{hex, launch::SupervisionEvidence};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use std::path::Path;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Term {
    group: String,
    domain: (u64, u64),
    incarnation: u64,
    generation: u64,
    covered: bool,
    exclusive: bool,
}

impl Term {
    fn read(path: &Path) -> io::Result<Option<Self>> {
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(4097).read_to_end(&mut bytes)?;
        let Some((digest, payload)) = bytes.split_at_checked(32) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        if bytes.len() > 4096 || digest != &Sha256::digest(payload)[..] {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Some(serde_json::from_slice(payload)?))
    }

    fn publish(&self, state: &Path, path: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec(self)?;
        let mut file = tempfile::NamedTempFile::new_in(state)?;
        file.write_all(&Sha256::digest(&bytes))?;
        file.write_all(&bytes)?;
        let staged = file.into_temp_path();
        hirsel_durable_publish::durable_publish(&staged, path)?;
        staged.keep()?;
        Ok(())
    }

    fn successor(&self, name: &str, incarnation: u64, generation: u64) -> io::Result<()> {
        if self.group != name || (incarnation, generation) <= (self.incarnation, self.generation) {
            return Err(io::Error::other("stale serving identity"));
        }
        Ok(())
    }
}

fn domain_for(root: &Path) -> io::Result<(u64, u64)> {
    let boot = crate::host::current_boot_id()?.ok_or(io::ErrorKind::Unsupported)?;
    SupervisionEvidence::domain_for(root, &boot)
}

fn term_path(state: &Path, name: &str) -> std::path::PathBuf {
    let key = hex::encode(&Sha256::digest(name.as_bytes()));
    state.join(format!("supervision-{key}"))
}

impl ChildSupervisor {
    pub(in crate::launcher::supervision) fn reservation_matches(
        &self,
        evidence: &SupervisionEvidence,
    ) -> bool {
        let path = term_path(&self.protected.state, &evidence.group);
        Term::read(&path).is_ok_and(|record| {
            record.is_some_and(|term| {
                term.covered
                    && term.exclusive
                    && term.group == evidence.group
                    && term.domain == evidence.domain
                    && term.incarnation == evidence.incarnation
                    && term.generation == evidence.generation
            })
        })
    }

    pub(super) fn retire_exclusive(&self, child: &Child) -> io::Result<()> {
        let (Role::Serving(generation), Some(root)) = (&child.role, &self.cgroup_root) else {
            return Ok(());
        };
        let state = &self.protected.state;
        let path = term_path(state, &child.group.name);
        if let Some(mut term) = Term::read(&path)?
            && term.exclusive
            && term.group == child.group.name
            && term.incarnation == child.group.incarnation
            && term.generation == *generation
            && term.domain == domain_for(root)?
            && cgroup::retired(root, &child.group.name)?
        {
            term.exclusive = false;
            term.publish(state, &path)?;
        }
        Ok(())
    }

    pub(super) fn serving_evidence(
        &mut self,
        launch: &Launch,
        image: &Image,
        exclusive: bool,
    ) -> io::Result<Option<SupervisionEvidence>> {
        if !matches!(launch.mode, Mode::Serving(..) | Mode::Install(..)) {
            return Ok(None);
        }
        let state = &self.protected.state;
        let name = &launch.group.name;
        let incarnation = launch.group.incarnation;
        let path = term_path(state, name);
        let previous = Term::read(&path)?;
        let Some(root) = self.cgroup_root.as_deref() else {
            self.custody.forget(name);
            if previous.as_ref().is_some_and(|term| term.exclusive) {
                return Err(io::Error::other(
                    "managed serving history requires its delegation",
                ));
            }
            if let Some(mut old) = previous
                && old.covered
            {
                old.covered = false;
                old.publish(state, &path)?;
            }
            return Ok(None);
        };
        let domain = domain_for(root)?;
        let Mode::Serving(generation, _) = &launch.mode else {
            self.custody.forget(name);
            if previous.is_none() && !self.groups.path(name)?.try_exists()? {
                Term {
                    group: name.clone(),
                    domain,
                    incarnation,
                    generation: 0,
                    covered: cgroup::retired(root, name)?,
                    exclusive: false,
                }
                .publish(state, &path)?;
            }
            return Ok(None);
        };
        if let Some(old) = &previous {
            old.successor(name, incarnation, *generation)?;
        }
        // inc_active counts this reservation too. Its peers retain custody through
        // pending exec, leader exit and even failed cleanup until the cgroup is gone.
        let alone = self.group_serving_count(&launch.group) == 1
            && !self
                .group_serving
                .keys()
                .any(|g| g.name == *name && g != &launch.group)
            && cgroup::retired(root, name)?;
        if previous
            .as_ref()
            .is_some_and(|old| old.exclusive && (old.domain != domain || !alone))
        {
            return Err(io::Error::other("prior exclusive service has not retired"));
        }
        let identified = self.dev_members.is_none()
            && image.place
            && image.edge.is_none()
            && image.place().is_none()
            && incarnation != 0
            && *generation != 0
            && domain != (0, 0)
            && !name.is_empty()
            && name.len() <= 127;
        let covered = identified
            && match &previous {
                Some(old) => old.covered && old.domain == domain,
                None => !self.groups.path(name)?.try_exists()? && alone,
            };
        let prior_retired = covered && exclusive && alone;
        // Reserve before exec. A lost acknowledgement must never recycle an identity.
        Term {
            group: name.clone(),
            domain,
            incarnation,
            generation: *generation,
            covered,
            exclusive: prior_retired,
        }
        .publish(state, &path)?;
        let evidence = identified.then(|| SupervisionEvidence {
            group: name.clone(),
            domain,
            incarnation,
            generation: *generation,
            prior_retired,
        });
        self.custody.reserve(
            launch,
            image.digest,
            evidence.as_ref(),
            previous.as_ref().map(|old| old.generation),
        );
        Ok(evidence)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supervision_rejects_reuse_and_corrupt_history() {
        let state = tempfile::tempdir().unwrap();
        let path = state.path().join("term");
        let term = Term {
            group: "g".into(),
            domain: (3, 5),
            incarnation: 4,
            generation: 7,
            covered: true,
            exclusive: true,
        };
        term.publish(state.path(), &path).unwrap();
        let prior = Term::read(&path).unwrap().unwrap();
        for (name, incarnation, generation) in
            [("elsewhere", 5, 1), ("g", 3, 100), ("g", 4, 7), ("g", 4, 6)]
        {
            assert!(prior.successor(name, incarnation, generation).is_err());
        }
        prior.successor("g", 4, 8).unwrap();
        prior.successor("g", 5, 1).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[0] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(
            Term::read(&path).err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
