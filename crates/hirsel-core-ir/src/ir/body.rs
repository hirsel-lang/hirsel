use super::{
    AddressInfo, Anchor, Arg, Block, CallSite, CompactRoot, Edge, Inst, PlaceTy, Step, SwitchArm,
    Terminator, Ty, ValueId,
};
use super::{Identity, InstanceId, Module};
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, Eq, PartialEq, Hash)]
pub struct Pools {
    pub values: Vec<ValueId>,
    pub steps: Vec<Step>,
    pub args: Vec<Arg>,
    pub arms: Vec<SwitchArm>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, Eq, PartialEq, Hash)]
pub struct Body {
    pub callable_parameters: Vec<ValueId>,
    pub values: Vec<Ty>,
    pub slots: Vec<PlaceTy>,
    pub addresses: Vec<AddressInfo>,
    pub blocks: Vec<Block>,
    pub terminators: Vec<Terminator>,
    pub insts: Vec<Inst>,
    pub inst_anchors: Vec<Option<Anchor>>,
    pub calls: Vec<CallSite>,
    pub edges: Vec<Edge>,
    pub pools: Pools,
    pub compact_roots: Vec<CompactRoot>,
}
impl Module {
    pub fn identity(&self, instance: InstanceId) -> Identity {
        let key = &self.instances[instance.index()];
        Identity {
            definition: key.definition.clone(),
            dictionaries: key.dictionaries.clone(),
            closures: key
                .arguments
                .iter()
                .enumerate()
                .map(|(arg_idx, &t)| {
                    let kind = self.instance_arg_closure_kind(key, arg_idx);
                    self.closure_hash(t, kind)
                })
                .collect(),
        }
    }
}
