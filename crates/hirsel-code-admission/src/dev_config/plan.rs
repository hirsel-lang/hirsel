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
            let mut operations = BTreeSet::new();
            if !slots.insert(need.slot)
                || need.kind.is_empty()
                || need.purpose.is_empty()
                || need.operations.is_empty()
                || need
                    .operations
                    .iter()
                    .any(|op| op.is_empty() || !operations.insert(op))
            {
                return Err(bad(format!("invalid provider slot {}", need.slot)));
            }
        }
        let mut used = BTreeSet::new();
        let mut check_slots = |refs: &[u32], name: &str| {
            let mut seen = BTreeSet::new();
            for &slot in refs {
                if !slots.contains(&slot) || !seen.insert(slot) {
                    return Err(bad(format!("invalid {name} provider slot {slot}")));
                }
                used.insert(slot);
            }
            Ok(())
        };
        for (name, group) in [
            ("Wire", &self.wire),
            ("HTTP", &self.http),
            ("Triggers", &self.triggers),
            ("Members", &self.members),
            ("Hub", &self.hub),
        ] {
            let Some(g) = group else { continue };
            let mut routes = BTreeSet::new();
            let mut limits = BTreeSet::new();
            let mut entries = BTreeSet::new();
            let mode_ok = if name == "Wire" {
                matches!(
                    g.mode.as_str(),
                    "implicit" | "Plain" | "DeadlineOnly" | "Watched"
                )
            } else {
                g.mode == name
            };
            if !mode_ok
                || (name != "HTTP" && !g.routes.is_empty())
                || (matches!(g.mode.as_str(), "Hub" | "implicit") && !g.identities.is_empty())
                || (matches!(g.mode.as_str(), "Hub" | "implicit" | "Triggers")
                    && !g.limits.is_empty())
                || g.identities.iter().any(Vec::is_empty)
                || g.routes.iter().any(|(method, path, id)| {
                    method.is_empty()
                        || path.is_empty()
                        || id.is_empty()
                        || !routes.insert((method, path))
                })
                || g.limits
                    .iter()
                    .any(|(key, _)| key.is_empty() || !limits.insert(key))
            {
                return Err(bad(format!("invalid {name} group")));
            }
            for row in &g.entries {
                if !matches!(name, "Hub" | "Triggers" | "Wire")
                    || row.path.is_empty()
                    || row.schema.is_empty()
                    || !entries.insert(&row.path)
                    || (name == "Hub") != row.host.is_some()
                    || (name != "Triggers" && !row.granted)
                    || row.host.as_ref().is_some_and(|(_, key, result)| {
                        key.len() <= row.path.len() + 18
                            || result.is_empty()
                            || key[1..=row.path.len()] != row.path
                            || key[1 + row.path.len()] != b'('
                            || key.last() != Some(&0)
                            || key[key.len() - 17..key.len() - 9]
                                != fingerprint(&row.schema).to_le_bytes()
                            || key[key.len() - 9..key.len() - 1]
                                != fingerprint(result).to_le_bytes()
                    })
                {
                    return Err(bad(format!("invalid {name} entry")));
                }
            }
            check_slots(&g.slots, name)?;
        }
        for (name, mint) in [
            ("attempt", &self.attempt),
            ("bind", &self.bind),
            ("claim", &self.claim),
            ("call", &self.call),
        ] {
            if let Some(m) = mint {
                if m.identity.is_empty() || m.mint_bytes == 0 || m.mint_steps == 0 {
                    return Err(bad(format!("invalid {name} mint")));
                }
                check_slots(&m.slots, name)?;
            }
        }
        if slots != used {
            return Err(bad("unreferenced provider slot".into()));
        }
        if self.attempt.is_some() && self.triggers.is_none()
            || self.attempt.is_none()
                && self
                    .triggers
                    .as_ref()
                    .is_some_and(|group| group.entries.iter().any(|row| row.granted))
        {
            return Err(bad("inconsistent attempt provider".into()));
        }
        if self.bind.is_some()
            != self
                .wire
                .as_ref()
                .is_some_and(|g| matches!(g.mode.as_str(), "Watched" | "DeadlineOnly"))
            || self.call.is_some() && self.hub.is_none() && self.wire.is_none()
            || self.call.is_none()
                && (self.hub.is_some()
                    || self
                        .wire
                        .as_ref()
                        .is_some_and(|g| g.mode == "implicit" || !g.entries.is_empty()))
        {
            return Err(bad("inconsistent call or bind provider".into()));
        }
        Ok(())
    }

    fn deadline_bind(&self) -> Option<(&GroupFact, &MintFact)> {
        let wire = self.wire.as_ref()?;
        let bind = self.bind.as_ref()?;
        (wire.mode == "DeadlineOnly"
            && matches!(wire.identities.as_slice(), [id] if !id.is_empty())
            && wire.slots.is_empty()
            && wire.routes.is_empty()
            && wire.entries.is_empty()
            && matches!(wire.limits.as_slice(), [(bytes, _), (steps, _)] if bytes == "bind_bytes" && steps == "bind_steps")
            && self.hub.is_none()
            && self.call.is_none()
            && self.claim.is_none()
            && self.members.is_none()).then_some((wire, bind))
    }

    pub fn is_unit_wire(&self) -> bool {
        let Some((wire, bind)) = self.deadline_bind() else {
            return false;
        };
        if !self.needs.is_empty()
            || self.http.is_some()
            || !bind.slots.is_empty()
            || wire.limits.iter().any(|(_, value)| *value == 0)
        {
            return false;
        }
        match (&self.triggers, &self.attempt) {
            (None, None) => true,
            (Some(group), Some(attempt)) => {
                group.mode == "Triggers"
                    && group.identities.is_empty()
                    && group.routes.is_empty()
                    && group.limits.is_empty()
                    && group.slots.is_empty()
                    && !group.entries.is_empty()
                    && group
                        .entries
                        .iter()
                        .all(|entry| entry.granted && entry.host.is_none())
                    && attempt.slots.is_empty()
            }
            _ => false,
        }
    }

    pub fn is_bind_fallback(&self) -> bool {
        let (Some(http), Some((_, bind))) = (&self.http, self.deadline_bind()) else {
            return false;
        };
        let expected = [
            (1, "Dir", "http_fallback", "read"),
            (3, "Clock", "bind_verifier", "wall_ms"),
            (8, "Stderr", "http_errors", "write"),
        ];
        self.needs.len() == expected.len()
            && self
                .needs
                .iter()
                .zip(expected)
                .all(|(need, (slot, kind, purpose, op))| {
                    need.slot == slot
                        && need.kind == kind
                        && need.purpose == purpose
                        && need.operations == [op]
                })
            && http.mode == "HTTP"
            && http.slots == [1, 8]
            && http.identities.is_empty()
            && http.routes.is_empty()
            && http.entries.is_empty()
            && bind.slots == [3]
            && self.triggers.is_none()
            && self.attempt.is_none()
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DevProvider<'a> {
    Standard,
    Wire,
    Bind(&'a ClosedPlan),
}

impl DevProvider<'_> {
    pub fn bootstrap(self) -> &'static str {
        match self {
            Self::Standard => "checked_dev_bootstrap",
            Self::Wire => "checked_dev_wire_bootstrap",
            Self::Bind(_) => "checked_dev_bind_bootstrap",
        }
    }
}

impl StartupPlan {
    pub fn dev_provider(&self) -> Option<DevProvider<'_>> {
        match self {
            Self::NoService => None,
            Self::Fixed(p) if p.is_bind_fallback() => Some(DevProvider::Bind(p)),
            Self::Fixed(p) => p
                .all_non_hub_siblings_absent()
                .then_some(DevProvider::Standard),
            Self::HasArg { yes, no, .. } if yes.is_unit_wire() && no.is_unit_wire() => {
                Some(DevProvider::Wire)
            }
            Self::FirstValue { yes, no, .. } | Self::HasArg { yes, no, .. } => {
                (yes.all_non_hub_siblings_absent() && no.all_non_hub_siblings_absent())
                    .then_some(DevProvider::Standard)
            }
        }
    }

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
        self.select(args).map(|(_, plan)| plan)
    }

    pub fn select(&self, args: &[String]) -> Result<(u64, &ClosedPlan), DevConfigRefusal> {
        let (first, yes, no) = match self {
            Self::NoService => return Err(DevConfigRefusal::NoService),
            Self::Fixed(closed) => return Ok((0, closed)),
            Self::FirstValue {
                flag,
                value,
                yes,
                no,
            } => (
                args.iter()
                    .position(|arg| arg == flag)
                    .and_then(|at| args.get(at + 1))
                    == Some(value),
                yes,
                no,
            ),
            Self::HasArg { flag, yes, no } => (args.contains(flag), yes, no),
        };
        Ok(if first { (0, yes) } else { (1, no) })
    }
}

fn fingerprint(schema: &[u8]) -> u64 {
    const AVRO: u64 = 0xc15d213aa4d7a795;
    let mut crc = AVRO;
    for &byte in schema {
        crc ^= u64::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 0 { 0 } else { AVRO };
        }
    }
    crc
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
