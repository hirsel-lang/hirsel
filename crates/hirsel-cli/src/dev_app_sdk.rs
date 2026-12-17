use super::{Error, Member, Runtime, STOP, SessionPlan, session};
use hirsel_config_schema::pkg_v1::Grant;
use hirsel_core_driver::app::Capture;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, atomic::Ordering};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Inputs {
    producers: BTreeMap<String, session::Current>,
    consumers: BTreeMap<String, BTreeMap<String, Vec<PathBuf>>>,
    running: Mutex<BTreeMap<String, Vec<u64>>>,
}

impl Inputs {
    pub(super) fn derive(
        plan: &SessionPlan,
        capture: &Capture,
        places: &BTreeMap<String, Member>,
    ) -> Result<Self, Error> {
        let mut inputs = Self::default();
        let outputs: Vec<_> = places
            .iter()
            .flat_map(|(key, place)| {
                place
                    .options
                    .sdk
                    .iter()
                    .map(move |output| (key.as_str(), output.path()))
            })
            .collect();
        if outputs.is_empty() {
            return Ok(inputs);
        }
        let cwd = std::env::current_dir()?;
        for m in plan
            .members
            .iter()
            .filter(|m| m.runtime == Runtime::Program)
        {
            let member = capture
                .resolution()
                .workspace
                .members
                .values()
                .find(|p| {
                    p.directory == Path::new(&m.package)
                        || (p.directory.as_os_str().is_empty() && m.package == ".")
                })
                .ok_or_else(|| format!("{} names no captured package", m.key))?;
            if let Some(grants) = member
                .package
                .program
                .as_ref()
                .and_then(|p| p.grants.as_ref())
            {
                inputs.bind(&m.key, grants, &cwd, &outputs)?;
            }
        }
        inputs.check(plan)?;
        Ok(inputs)
    }

    fn bind(
        &mut self,
        key: &str,
        grants: &[Grant],
        cwd: &Path,
        outputs: &[(&str, &Path)],
    ) -> io::Result<()> {
        let roots = grants
            .iter()
            .filter_map(|grant| match grant {
                Grant::Dir(path) | Grant::ReadOnlyDir(path) | Grant::DirView { path, .. } => {
                    Some(super::super::directory::resolve(&cwd.join(path)))
                }
                _ => None,
            })
            .collect::<io::Result<Vec<_>>>()?;
        for &(place, output) in outputs {
            if roots
                .iter()
                .any(|root| output.starts_with(root) || root.starts_with(output))
            {
                self.producers
                    .entry(place.into())
                    .or_insert_with(|| session::Releases::for_member(place));
                self.consumers
                    .entry(key.into())
                    .or_default()
                    .entry(place.into())
                    .or_default()
                    .push(output.to_owned());
            }
        }
        Ok(())
    }

    fn check(&self, plan: &SessionPlan) -> Result<(), Error> {
        let mut pending: BTreeSet<_> = plan.members.iter().map(|m| &m.key).collect();
        while !pending.is_empty() {
            let next = plan.members.iter().find(|m| {
                pending.contains(&m.key)
                    && !m.waits.iter().any(|(peer, _)| pending.contains(peer))
                    && !self
                        .consumers
                        .get(&m.key)
                        .is_some_and(|sources| sources.keys().any(|peer| pending.contains(peer)))
            });
            let Some(m) = next else {
                return Err(format!("cyclic SDK or readiness dependency among {pending:?}").into());
            };
            pending.remove(&m.key);
        }
        Ok(())
    }

    pub(super) fn current(&self, key: &str) -> session::Current {
        self.producers
            .get(key)
            .cloned()
            .unwrap_or_else(|| session::Releases::for_member(key))
    }

    fn snapshot(&self, key: &str) -> io::Result<Option<Vec<u64>>> {
        let Some(sources) = self.consumers.get(key) else {
            return Ok(Some(Vec::new()));
        };
        let mut generations = Vec::new();
        let mut pending = false;
        // Hold all producer snapshots together, in key order, across the identity check.
        let releases: Vec<_> = sources
            .keys()
            .map(|place| self.producers[place].lock().unwrap())
            .collect();
        for ((place, paths), current) in sources.iter().zip(releases.iter()) {
            let (active, switching) = current.snapshot();
            for path in paths {
                let why = |reason: &str| {
                    io::Error::other(format!(
                        "{key} needs SDK {} from {place}: {reason}",
                        path.display()
                    ))
                };
                if STOP.load(Ordering::Relaxed) {
                    return Err(why("session stopped"));
                }
                if !switching && let Some(state) = current.sdk.get(path) {
                    if let Some(failure) = &state.failure {
                        return Err(why(failure));
                    }
                    if let Some(published) = &state.published
                        && current.identity == Some(published.identity)
                        && active
                            .as_ref()
                            .and_then(|a| a.describe())
                            .is_some_and(|d| d.digest == published.digest)
                    {
                        generations.push(state.generation);
                        continue;
                    }
                }
                if current.ready.expired(Instant::now()) {
                    return Err(why("active output was not published in time"));
                }
                pending = true;
            }
        }
        Ok((!pending).then_some(generations))
    }

    pub(super) fn ready(&self, key: &str) -> io::Result<bool> {
        Ok(self.snapshot(key)?.is_some())
    }

    pub(super) fn record(&self, key: &str) -> io::Result<()> {
        if self.consumers.contains_key(key) {
            let snapshot = self
                .snapshot(key)?
                .ok_or_else(|| io::Error::other(format!("{key}: SDK changed during build")))?;
            self.running.lock().unwrap().insert(key.into(), snapshot);
        }
        Ok(())
    }

    pub(super) fn restart_needed(&self, mut live: impl FnMut(&str) -> bool) -> Vec<String> {
        let mut changed = Vec::new();
        self.running.lock().unwrap().retain(|key, seen| {
            if !live(key) {
                return false;
            }
            let mut versions = seen.iter_mut();
            let mut dirty = false;
            for (place, outputs) in &self.consumers[key] {
                let current = self.producers[place].lock().unwrap();
                for path in outputs {
                    let version = versions.next().unwrap();
                    if let Some(state) = current.sdk.get(path)
                        && state.generation != *version
                    {
                        *version = state.generation;
                        dirty = true;
                    }
                }
            }
            if dirty {
                changed.push(key.clone());
            }
            true
        });
        changed
    }
}

#[cfg(test)]
#[path = "dev_app_sdk_tests.rs"]
mod tests;
