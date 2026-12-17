use super::Resolved;
use hirsel_core_driver::app::distribution::{ReleaseStatement, SiteBindings, precedence};
use std::collections::BTreeSet;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Floor {
    pub lineage: [u8; 32],
    pub name: String,
    pub version: String,
    pub mapping: [u8; 32],
}

impl Floor {
    pub fn from_release(s: &ReleaseStatement) -> Result<Self, String> {
        Ok(Self {
            lineage: s.lineage.digest(),
            name: s.scoped_name.clone(),
            version: s.version.clone(),
            mapping: s.mapping()?,
        })
    }
    pub fn check(&self, next: &ReleaseStatement) -> Result<(), String> {
        if self.lineage != next.lineage.digest() || self.name != next.scoped_name {
            return Err("App publisher or name changed".into());
        }
        if precedence(&next.version)? <= precedence(&self.version)? {
            return Err("App update does not exceed the version floor".into());
        }
        Ok(())
    }
}

#[derive(serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Previous {
    pub repair: bool,
    pub revision: [u8; 32],
    pub id: [u8; 16],
    pub floor: Option<Floor>,
    pub bindings: Vec<u8>,
    pub members: Vec<String>,
}

impl Resolved {
    pub fn review(
        &self,
        alias: &str,
        updating: bool,
        previous: Option<&Previous>,
        guard: Option<[u8; 32]>,
        settings: &[String],
    ) -> Result<(SiteBindings, serde_json::Value), String> {
        self.review_action(alias, updating, previous, guard, settings, false)
    }

    /// Retiring a published child repeats the accepted mapping exactly. It
    /// cannot authorize a different release, including a version increase.
    pub fn review_retirement(
        &self,
        alias: &str,
        previous: &Previous,
        guard: Option<[u8; 32]>,
        settings: &[String],
    ) -> Result<(SiteBindings, serde_json::Value), String> {
        self.review_action(alias, true, Some(previous), guard, settings, true)
    }

    fn review_action(
        &self,
        alias: &str,
        updating: bool,
        previous: Option<&Previous>,
        guard: Option<[u8; 32]>,
        settings: &[String],
        retiring: bool,
    ) -> Result<(SiteBindings, serde_json::Value), String> {
        if alias.is_empty()
            || alias.len() > 64
            || !alias.bytes().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_' | b'.')
            })
            || !alias.as_bytes()[0].is_ascii_alphanumeric()
        {
            return Err("invalid installation alias".into());
        }
        let mut bindings = SiteBindings::parse(settings)?;
        let mut carried = Vec::new();
        let mut report = self.report();
        report["alias"] = alias.into();
        report["action"] = if updating { "update" } else { "create" }.into();
        let plan = &self.app.plan;
        let members = plan
            .release
            .roots
            .iter()
            .chain(&plan.release.jobs)
            .cloned()
            .collect::<BTreeSet<_>>();
        if members.is_empty() {
            return Err("App requires hosted members".into());
        }
        let mut added = members.clone();
        if updating {
            let release = self
                .app
                .release
                .as_ref()
                .ok_or("installation update requires authenticated lineage")?;
            if let Some(p) = previous {
                if guard.is_some_and(|g| g != p.revision) {
                    return Err("App predecessor conflict".into());
                }
                let floor = p
                    .floor
                    .as_ref()
                    .ok_or("raw App has no publisher update channel")?;
                // Only an exact retained mapping may repair a mixed revision or return
                // from rollback. The host checks both the floor and actual settlement.
                if retiring {
                    if p.repair || !p.members.is_empty() || *floor != Floor::from_release(release)?
                    {
                        return Err("retirement requires the exact settled attachment".into());
                    }
                } else if !p.repair || *floor != Floor::from_release(release)? {
                    floor.check(release)?;
                }
                for key in &p.members {
                    if !added.remove(key) {
                        return Err("member removal requires reviewed retirement".into());
                    }
                }
                carried = bindings.inherit(&p.bindings, &plan.release.sites)?;
                if retiring && bindings.encode() != p.bindings {
                    return Err("retirement changed the accepted bindings".into());
                }
                report["installation"] = hirsel_core_ids::hex::encode(&p.id).into();
                report["previous"] = hirsel_core_ids::hex::encode(&p.revision).into();
            } else {
                report["previous"] = guard.map(|g| hirsel_core_ids::hex::encode(&g)).into();
                report["hold"] = "installation receipt and authenticated floor required".into();
            }
        } else if guard.is_some() || previous.is_some() {
            return Err("installation creation requires an absent alias".into());
        }
        report["added"] = serde_json::json!(added);
        report["carried"] = serde_json::json!(carried);
        report["bindings"] = serde_json::json!(bindings.settings());
        Ok((bindings, report))
    }
}
