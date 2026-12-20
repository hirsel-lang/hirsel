use super::*;
use hirsel_code_admission::dev_config::StartupPlan;
use hirsel_core_ir::release_recipe::{GrantBinding, ObjectRef};
use hirsel_mod::{DevBinding, InstallEntry, PinnedDescriptor, PrepareRecipe, ServingRecipe};

type Descriptor = (Vec<u8>, Hash32);
type Entry = (Hash32, Hash32, bool, Descriptor);
type Prepare = (Hash32, Descriptor, Entry);
type Serve = (Hash32, Entry, Entry, Descriptor, Hash32, Descriptor);
type Grant = (u32, u8, Vec<String>, Option<(Hash32, u64)>, Option<Hash32>);
type Recipes = (WirePlan, Option<Prepare>, Option<Serve>, u64, Vec<Grant>);
type Dev = (Hash32, Hash32, Hash32, Hash32, Hash32);
type Words = (u64, u64, u64, u64, u64, u64, u64, u64);
type Layout = (Words, u64, u64, u64, u64, Vec<Result<(), u32>>, Vec<u64>);

fn descriptor((identity, revision): Descriptor) -> PinnedDescriptor {
    PinnedDescriptor {
        identity,
        revision: revision.into(),
    }
}

fn entry((member, signature, waits, pin): Entry) -> InstallEntry {
    InstallEntry {
        member: member.into(),
        signature: signature.into(),
        waits,
        descriptor: descriptor(pin),
    }
}

pub(crate) struct Projection {
    pub plan: LaunchPlan,
    pub wire: Vec<u8>,
    pub prepare: Option<PrepareRecipe>,
    pub serving: Option<ServingRecipe>,
    pub n_place: u64,
    pub grants: Vec<GrantBinding>,
}

pub(in crate::launcher) struct Startup {
    pub binding: DevBinding,
    pub plan: StartupPlan,
    pub supply: Supply,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::launcher) enum SupplyInput {
    Word,
    Grant(GrantKind),
}

#[derive(Clone)]
pub(in crate::launcher) struct Supply {
    words: [u64; 8],
    fields: [u64; 4],
    kinds: Vec<SupplyInput>,
    slots: Vec<u64>,
}

impl Supply {
    pub fn input_kinds(&self) -> &[SupplyInput] {
        &self.kinds
    }

    pub fn initialize(
        &self,
        handle: u64,
        arm: u64,
        bytes: u64,
        steps: u64,
        input: &[u64],
    ) -> Option<[u64; 8]> {
        if handle == 0 || arm > 1 || bytes == 0 || steps == 0 || input.len() != self.kinds.len() {
            return None;
        }
        let mut words = self.words;
        for (i, value) in self.fields.into_iter().zip([handle, arm, bytes, steps]) {
            *words.get_mut(usize::try_from(i).ok()?)? = value;
        }
        for ((&i, kind), &value) in self.slots.iter().zip(&self.kinds).zip(input) {
            if matches!(kind, SupplyInput::Grant(_)) && value == 0 {
                return None;
            }
            *words.get_mut(usize::try_from(i).ok()?)? = value;
        }
        Some(words)
    }

    #[cfg(test)]
    pub fn fixture(kinds: Vec<SupplyInput>) -> Self {
        let n = kinds.len() as u64;
        let mut words = [0; 8];
        words[if n == 0 { 4 } else { 0 }] = 1;
        let i = if n == 0 { 0 } else { n + 1 };
        Self {
            words,
            fields: [i, i + 1, i + 2, i + 3],
            kinds,
            slots: (1..=n).collect(),
        }
    }
}

impl Serving<'_> {
    pub(in crate::launcher) fn recipes(&mut self) -> Result<Projection, String> {
        let (plan, prepare, serving, n_place, grants): Recipes = self.exchange(
            "admit-serving",
            &["--recipes"],
            |s| encode(&s.request),
            decode,
        )?;
        let wire = encode(&plan).map_err(|e| e.to_string())?;
        let admitted = Admitted::new(plan).ok_or("invalid serving plan")?;
        if let Some(reason) = admitted.dedicated {
            return Err(reason);
        }
        let prepare = prepare.map(|(root, factory, e)| PrepareRecipe {
            root: root.into(),
            factory: descriptor(factory),
            entry: entry(e),
        });
        let serving = serving.map(|(root, p, i, r, s, f)| ServingRecipe {
            root: root.into(),
            prepare: entry(p),
            install: entry(i),
            registration: descriptor(r),
            schema: s.into(),
            factory: descriptor(f),
        });
        if serving.as_ref().map(|s| s.root) != prepare.as_ref().map(|p| p.root) {
            return Err("inconsistent Prepare recipe".into());
        }
        let grants = grants
            .into_iter()
            .map(|(ordinal, kind, values, archive, policy)| {
                Some(GrantBinding {
                    ordinal,
                    kind: GrantKind::from_tag(kind)?,
                    values,
                    archive: archive.map(|(hash, len)| ObjectRef {
                        hash: hash.into(),
                        len,
                    }),
                    policy: policy.map(Into::into),
                })
            })
            .collect::<Option<_>>()
            .ok_or("invalid serving grant")?;
        Ok(Projection {
            plan: admitted.plan,
            wire,
            prepare,
            serving,
            n_place,
            grants,
        })
    }

    pub(in crate::launcher) fn startup(
        &mut self,
        expected: Option<(&[u8], DevBinding)>,
    ) -> Result<Option<Startup>, String> {
        let projected: Option<(Dev, Vec<u8>, Layout)> = self.exchange(
            "startup-projection",
            &[],
            |s| {
                let mut input = encode(&s.request)?;
                input.extend(encode(&u32::from(expected.is_some()))?);
                if let Some((plan, b)) = expected {
                    input.extend_from_slice(plan);
                    for hash in [b.config, b.constructor, b.table, b.supply, b.output] {
                        input.extend(hash.0);
                    }
                }
                Ok(input)
            },
            decode,
        )?;
        let Some((
            (config, constructor, table, supply, output),
            raw,
            (w, h, a, b, s, inputs, slots),
        )) = projected
        else {
            return Ok(None);
        };
        let binding = DevBinding {
            config: config.into(),
            constructor: constructor.into(),
            table: table.into(),
            supply: supply.into(),
            output: output.into(),
        };
        let kinds = inputs
            .into_iter()
            .map(|k| {
                Some(match k {
                    Ok(()) => SupplyInput::Word,
                    Err(tag) => SupplyInput::Grant(grant_kind(tag)?),
                })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or("invalid supply input")?;
        let fields = [h, a, b, s];
        if expected.is_some_and(|(_, pin)| pin != binding)
            || kinds.len() != slots.len()
            || fields.iter().chain(&slots).any(|&i| i >= 8)
            || fields.iter().chain(&slots).collect::<BTreeSet<_>>().len() != 4 + slots.len()
        {
            return Err("invalid dev projection".into());
        }
        Ok(Some(Startup {
            binding,
            plan: StartupPlan::decode(&raw).map_err(|e| e.to_string())?,
            supply: Supply {
                words: [w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7],
                fields,
                kinds,
                slots,
            },
        }))
    }
}
