use super::function::Function;
use cranelift_codegen::ir::{self, AliasRegion, AliasRegionData, MemFlagsData};

const USER_STEPS: u32 = 1;
const USER_HASH_BASE: u32 = 2;

#[derive(Default)]
pub(super) struct Regions {
    steps: Option<AliasRegion>,
    hash_state: [Option<AliasRegion>; 5],
}

impl Regions {
    pub(super) fn steps(&mut self, func: &mut ir::Function) -> AliasRegion {
        *self.steps.get_or_insert_with(|| {
            func.dfg.alias_regions.insert(AliasRegionData {
                user_id: USER_STEPS,
                description: "context.steps".into(),
            })
        })
    }

    pub(super) fn hash_word(&mut self, func: &mut ir::Function, word: usize) -> AliasRegion {
        *self.hash_state[word].get_or_insert_with(|| {
            func.dfg.alias_regions.insert(AliasRegionData {
                user_id: USER_HASH_BASE + word as u32,
                description: "map_hash.state".into(),
            })
        })
    }
}

impl Function<'_, '_, '_> {
    pub(super) fn step_mem_flags(&mut self) -> MemFlagsData {
        let region = self.regions.steps(self.b.func);
        MemFlagsData::trusted().with_alias_region(Some(region))
    }

    pub(super) fn hash_state_flags(&mut self, word: usize) -> MemFlagsData {
        let region = self.regions.hash_word(self.b.func, word);
        MemFlagsData::trusted().with_alias_region(Some(region))
    }

    pub(super) fn invariant_ctx_flags() -> MemFlagsData {
        MemFlagsData::trusted().with_readonly().with_can_move()
    }

    pub(super) fn program_mem_flags() -> MemFlagsData {
        MemFlagsData::new().with_notrap()
    }
}
