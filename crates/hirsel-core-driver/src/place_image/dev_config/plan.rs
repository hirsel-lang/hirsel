//! Canonical decoder and validator for the shared startup configuration plan.
use super::DevConfigRefusal;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostDirection {
    ToHub,
    FromHub,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderNeed {
    pub slot: u32,
    pub kind: String,
    pub purpose: String,
    pub operations: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EntryFact {
    pub path: Vec<u8>,
    pub schema: Vec<u8>,
    pub granted: bool,
    pub host: Option<(HostDirection, Vec<u8>, Vec<u8>)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GroupFact {
    pub mode: String,
    pub identities: Vec<Vec<u8>>,
    pub routes: Vec<(String, String, Vec<u8>)>,
    pub entries: Vec<EntryFact>,
    pub limits: Vec<(String, u64)>,
    pub slots: Vec<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MintFact {
    pub identity: Vec<u8>,
    pub mint_bytes: u64,
    pub mint_steps: u64,
    pub slots: Vec<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClosedPlan {
    pub n_place: u64,
    pub max_sessions: u64,
    pub publisher_bytes: Option<u64>,
    pub needs: Vec<ProviderNeed>,
    pub wire: Option<GroupFact>,
    pub http: Option<GroupFact>,
    pub triggers: Option<GroupFact>,
    pub attempt: Option<MintFact>,
    pub bind: Option<MintFact>,
    pub claim: Option<MintFact>,
    pub members: Option<GroupFact>,
    pub hub: Option<GroupFact>,
    pub call: Option<MintFact>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StartupPlan {
    NoService,
    Fixed(Box<ClosedPlan>),
    FirstValue {
        flag: String,
        value: String,
        yes: Box<ClosedPlan>,
        no: Box<ClosedPlan>,
    },
    HasArg {
        flag: String,
        yes: Box<ClosedPlan>,
        no: Box<ClosedPlan>,
    },
}

impl ClosedPlan {
    pub fn validate(&self) -> Result<(), DevConfigRefusal> {
        let bad = DevConfigRefusal::MalformedPlan;
        let mut slots = BTreeSet::new();
        for need in &self.needs {
            if !slots.insert(need.slot) {
                return Err(bad(format!("duplicate provider slot {}", need.slot)));
            }
            if need.kind.is_empty() || need.purpose.is_empty() {
                return Err(bad(format!(
                    "provider slot {} has empty metadata",
                    need.slot
                )));
            }
        }
        let check_slots = |refs: &[u32], name: &str| {
            for &slot in refs {
                if !slots.contains(&slot) {
                    return Err(bad(format!(
                        "{name} references undeclared provider slot {slot}"
                    )));
                }
            }
            Ok(())
        };
        let check_group = |group: &GroupFact, allowed: &[&str], name: &str| {
            if !allowed.contains(&group.mode.as_str()) {
                return Err(bad(format!("invalid {name} group mode `{}`", group.mode)));
            }
            let mut keys = BTreeSet::new();
            for (k, _) in &group.limits {
                if k.is_empty() || !keys.insert(k.as_str()) {
                    return Err(bad(format!("duplicate or empty {name} limit `{k}`")));
                }
            }
            if name != "http" && !group.routes.is_empty() {
                return Err(bad(format!("non-HTTP group `{name}` carries HTTP routes")));
            }
            check_slots(&group.slots, name)
        };
        if let Some(g) = &self.wire {
            check_group(g, &["implicit", "Plain", "DeadlineOnly", "Watched"], "wire")?;
        }
        if let Some(g) = &self.http {
            check_group(g, &["HTTP"], "http")?;
        }
        if let Some(g) = &self.triggers {
            check_group(g, &["Triggers"], "triggers")?;
        }
        if let Some(m) = &self.attempt {
            check_slots(&m.slots, "attempt")?;
        }
        if let Some(m) = &self.bind {
            check_slots(&m.slots, "bind")?;
        }
        if let Some(m) = &self.claim {
            check_slots(&m.slots, "claim")?;
        }
        if let Some(g) = &self.members {
            check_group(g, &["Members"], "members")?;
        }
        if let Some(g) = &self.hub {
            check_group(g, &["Hub"], "hub")?;
        }
        if let Some(m) = &self.call {
            check_slots(&m.slots, "call")?;
        }
        Ok(())
    }

    pub fn all_non_hub_siblings_absent(&self) -> bool {
        self.wire.is_none()
            && self.http.is_none()
            && self.triggers.is_none()
            && self.attempt.is_none()
            && self.bind.is_none()
            && self.claim.is_none()
            && self.members.is_none()
    }
}

impl StartupPlan {
    pub fn decode(bytes: &[u8]) -> Result<Self, DevConfigRefusal> {
        let mut r = PlanReader { bytes, at: 0 };
        let plan = r.startup_plan()?;
        if r.at != bytes.len() {
            return Err(DevConfigRefusal::MalformedPlan(
                "trailing bytes after StartupPlan".into(),
            ));
        }
        match &plan {
            Self::NoService => {}
            Self::Fixed(closed) => closed.validate()?,
            Self::FirstValue { yes, no, .. } | Self::HasArg { yes, no, .. } => {
                yes.validate()?;
                no.validate()?;
            }
        }
        Ok(plan)
    }

    pub fn resolve(&self, args: &[String]) -> Result<&ClosedPlan, DevConfigRefusal> {
        match self {
            Self::NoService => Err(DevConfigRefusal::NoService),
            Self::Fixed(closed) => Ok(closed),
            Self::FirstValue {
                flag,
                value,
                yes,
                no,
            } => {
                let mut iter = args.iter();
                while let Some(arg) = iter.next() {
                    if arg == flag {
                        return Ok(if iter.next().is_some_and(|v| v == value) {
                            yes
                        } else {
                            no
                        });
                    }
                    if let Some(rest) = arg.strip_prefix(flag).and_then(|s| s.strip_prefix('=')) {
                        return Ok(if rest == value { yes } else { no });
                    }
                }
                Ok(no)
            }
            Self::HasArg { flag, yes, no } => Ok(if args.iter().any(|arg| arg == flag) {
                yes
            } else {
                no
            }),
        }
    }
}

struct PlanReader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> PlanReader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DevConfigRefusal> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&end| end <= self.bytes.len())
            .ok_or_else(|| DevConfigRefusal::MalformedPlan("truncated StartupPlan".into()))?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn u32(&mut self) -> Result<u32, DevConfigRefusal> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64, DevConfigRefusal> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn bool(&mut self) -> Result<bool, DevConfigRefusal> {
        match self.take(1)?[0] {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(DevConfigRefusal::MalformedPlan(format!(
                "invalid bool tag {other}"
            ))),
        }
    }

    fn bytes(&mut self) -> Result<Vec<u8>, DevConfigRefusal> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }

    fn string(&mut self) -> Result<String, DevConfigRefusal> {
        String::from_utf8(self.bytes()?)
            .map_err(|_| DevConfigRefusal::MalformedPlan("invalid UTF-8 string".into()))
    }

    fn count(&mut self, min_elem_bytes: usize) -> Result<usize, DevConfigRefusal> {
        let n = self.u32()? as usize;
        if n.saturating_mul(min_elem_bytes) > self.bytes.len() - self.at {
            return Err(DevConfigRefusal::MalformedPlan(
                "list count exceeds remaining bytes".into(),
            ));
        }
        Ok(n)
    }

    fn option<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, DevConfigRefusal>,
    ) -> Result<Option<T>, DevConfigRefusal> {
        match self.u32()? {
            0 => Ok(None),
            1 => read(self).map(Some),
            tag => Err(DevConfigRefusal::MalformedPlan(format!(
                "invalid Option tag {tag}"
            ))),
        }
    }

    fn startup_plan(&mut self) -> Result<StartupPlan, DevConfigRefusal> {
        match self.u32()? {
            0 => Ok(StartupPlan::NoService),
            1 => Ok(StartupPlan::Fixed(Box::new(self.closed_plan()?))),
            2 => Ok(StartupPlan::FirstValue {
                flag: self.string()?,
                value: self.string()?,
                yes: Box::new(self.closed_plan()?),
                no: Box::new(self.closed_plan()?),
            }),
            3 => Ok(StartupPlan::HasArg {
                flag: self.string()?,
                yes: Box::new(self.closed_plan()?),
                no: Box::new(self.closed_plan()?),
            }),
            tag => Err(DevConfigRefusal::MalformedPlan(format!(
                "invalid StartupPlan tag {tag}"
            ))),
        }
    }

    fn closed_plan(&mut self) -> Result<ClosedPlan, DevConfigRefusal> {
        let n_place = self.u64()?;
        let max_sessions = self.u64()?;
        let publisher_bytes = self.option(Self::u64)?;
        let need_count = self.count(16)?;
        let mut needs = Vec::with_capacity(need_count);
        for _ in 0..need_count {
            let slot = self.u32()?;
            let kind = self.string()?;
            let purpose = self.string()?;
            let op_count = self.count(4)?;
            let mut operations = Vec::with_capacity(op_count);
            for _ in 0..op_count {
                operations.push(self.string()?);
            }
            needs.push(ProviderNeed {
                slot,
                kind,
                purpose,
                operations,
            });
        }
        Ok(ClosedPlan {
            n_place,
            max_sessions,
            publisher_bytes,
            needs,
            wire: self.option(Self::group_fact)?,
            http: self.option(Self::group_fact)?,
            triggers: self.option(Self::group_fact)?,
            attempt: self.option(Self::mint_fact)?,
            bind: self.option(Self::mint_fact)?,
            claim: self.option(Self::mint_fact)?,
            members: self.option(Self::group_fact)?,
            hub: self.option(Self::group_fact)?,
            call: self.option(Self::mint_fact)?,
        })
    }

    fn group_fact(&mut self) -> Result<GroupFact, DevConfigRefusal> {
        let mode = self.string()?;
        let id_count = self.count(4)?;
        let mut identities = Vec::with_capacity(id_count);
        for _ in 0..id_count {
            identities.push(self.bytes()?);
        }
        let route_count = self.count(12)?;
        let mut routes = Vec::with_capacity(route_count);
        for _ in 0..route_count {
            routes.push((self.string()?, self.string()?, self.bytes()?));
        }
        let entry_count = self.count(13)?;
        let mut entries = Vec::with_capacity(entry_count);
        for _ in 0..entry_count {
            let path = self.bytes()?;
            let schema = self.bytes()?;
            let granted = self.bool()?;
            let host = self.option(|r| {
                let dir = match r.u32()? {
                    0 => HostDirection::ToHub,
                    1 => HostDirection::FromHub,
                    tag => {
                        return Err(DevConfigRefusal::MalformedPlan(format!(
                            "invalid HostDirection tag {tag}"
                        )));
                    }
                };
                Ok((dir, r.bytes()?, r.bytes()?))
            })?;
            entries.push(EntryFact {
                path,
                schema,
                granted,
                host,
            });
        }
        let limit_count = self.count(12)?;
        let mut limits = Vec::with_capacity(limit_count);
        for _ in 0..limit_count {
            limits.push((self.string()?, self.u64()?));
        }
        let slot_count = self.count(4)?;
        let mut slots = Vec::with_capacity(slot_count);
        for _ in 0..slot_count {
            slots.push(self.u32()?);
        }
        Ok(GroupFact {
            mode,
            identities,
            routes,
            entries,
            limits,
            slots,
        })
    }

    fn mint_fact(&mut self) -> Result<MintFact, DevConfigRefusal> {
        let identity = self.bytes()?;
        let mint_bytes = self.u64()?;
        let mint_steps = self.u64()?;
        let slot_count = self.count(4)?;
        let mut slots = Vec::with_capacity(slot_count);
        for _ in 0..slot_count {
            slots.push(self.u32()?);
        }
        Ok(MintFact {
            identity,
            mint_bytes,
            mint_steps,
            slots,
        })
    }
}
