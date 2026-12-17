//! Catalog supplies CallTables on the serving launch. Only the Hub's own
//! incoming calls are supported here. Never derive grants from B's declaration.
use super::{Child, LaunchPlan};
use crate::launcher::session::{Reader, Serve};
use hirsel_core_driver::native::recipe_build::dev_config::{ClosedPlan, HostDirection};
use hirsel_core_net::{LaunchBinding, MaskedGrant};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

#[derive(Clone, Default)]
pub(super) struct Grants {
    entries: BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)>,
}

impl Grants {
    pub(super) fn read(child: &Child, serve: &Serve) -> Option<Self> {
        let bytes = &serve.hub_bindings;
        if bytes.len() > 1 << 20 || serve.classes.len() > 16384 {
            return None;
        }
        let mut r = Reader::new(bytes);
        if r.u32().ok()? != 1
            || r.string().ok()? != child.group.name
            || r.u64().ok()? != serve.activation
        {
            return None;
        }
        let _catalog = r.fixed::<16>().ok()?;
        let count = r.count(4).ok()?;
        if !(1..=16384).contains(&count) {
            return None;
        }
        let mut classes = BTreeMap::new();
        for class in &serve.classes {
            let tag: [u8; 5] = class.tag.as_slice().try_into().ok()?;
            let mut hash = Sha256::new();
            hash.update(b"hirsel.place.class.v1");
            for part in [&child.group.name, &class.name] {
                hash.update(u32::try_from(part.len()).ok()?.to_le_bytes());
                hash.update(part.as_bytes());
            }
            if class.hub.0 != child.group.name
                || class.hub.1 != child.group.incarnation
                || tag != hash.finalize()[..5]
                || classes.insert(tag[..4].to_vec(), class).is_some()
            {
                return None;
            }
        }
        let mut positions = BTreeSet::new();
        let mut parameters = BTreeSet::new();
        let mut grants = Self::default();
        for _ in 0..count {
            let name = r.string().ok()?;
            let tag = r.fixed::<5>().ok()?;
            let class = classes.get(&tag[..4])?;
            if name != class.name || class.tag != tag || r.slice().ok()? != class.fence {
                return None;
            }
            let template = r.option(|r| r.fixed::<32>()).ok()?;
            let param = r.string().ok()?;
            let position = r.u64().ok()?;
            if param.is_empty()
                || !positions.insert((tag, template, position))
                || !parameters.insert((tag, template, param))
                || r.u32().ok()? != 0
                || !hirsel_core_ids::launch::valid_hub_entry(&r.string().ok()?)
            {
                return None;
            }
            let key = r.bytes().ok()?;
            let args = r.bytes().ok()?;
            let result = r.bytes().ok()?;
            if key.len() <= 17
                || key.last() != Some(&0)
                || args.is_empty()
                || result.is_empty()
                || r.u64().ok()? == 0
                || r.u64().ok()? == 0
                || r.u64().ok()? > 65536
            {
                return None;
            }
            let schemas = (args, result);
            if let Some(other) = grants.entries.get(&key) {
                if other != &schemas {
                    return None;
                }
            } else {
                grants.entries.insert(key, schemas);
            }
        }
        // Outbound slots and ChildIn require a different authority.
        (r.u32().ok()? == 0 && r.u32().ok()? == 0 && r.finished()).then_some(grants)
    }

    pub(super) fn provider(
        approved: Option<&Self>,
        selected: &ClosedPlan,
        launch: &LaunchPlan,
    ) -> Option<Input> {
        if !selected.all_non_hub_siblings_absent() {
            return None;
        }
        let Some(hub) = &selected.hub else {
            // Explicit absence (including removal) has its own unit constructor.
            // Every previously installed Hub was checked against these same grants.
            return (selected.needs.is_empty() && selected.call.is_none()).then_some(Input::Unit);
        };
        let grants = approved?;
        let call = selected.call.as_ref()?;
        let [need] = selected.needs.as_slice() else {
            return None;
        };
        if grants.entries.is_empty()
            || hub.entries.is_empty()
            || hub.slots != [need.slot]
            || call.slots != [need.slot]
            || need.kind != "Random"
            || need.purpose != "call"
            || need.operations != ["random"]
        {
            return None;
        }
        // ProviderNeed names the header position. LaunchParameter.index is
        // the ordinal within one capability kind.
        if !matches!(
            launch.parameters.get(need.slot as usize)?.binding,
            LaunchBinding::Masked {
                kind: MaskedGrant::Random,
                granted: true
            }
        ) {
            return None;
        }
        for row in &hub.entries {
            let (HostDirection::ToHub, key, result) = row.host.as_ref()? else {
                return None;
            };
            let (args, reply) = grants.entries.get(key)?;
            if !row.granted || args != &row.schema || reply != result {
                return None;
            }
        }
        Some(Input::Random)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in super::super) enum Input {
    Unit,
    Random,
}

impl Input {
    pub(super) fn acquire(self) -> std::io::Result<Option<u64>> {
        match self {
            Self::Unit => Ok(None),
            Self::Random => {
                let mut bytes = [0; 8];
                std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
                #[cfg(test)]
                super::RANDOM_DRAWS.with_borrow_mut(|draws| draws.push(u64::from_le_bytes(bytes)));
                Ok(Some(u64::from_le_bytes(bytes)))
            }
        }
    }
}
