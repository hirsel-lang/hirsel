//! A development object needs the bodies of precisely the accessors whose
//! result conventions it imports. Follow those imports through recursive calls.
use super::*;
use hirsel_core_ir::extent::{ViewContracts, ViewImports, result_contract_candidate};
use hirsel_core_materialize::{Unit, children_for_functions};
use std::collections::HashMap;
use std::sync::Mutex;

fn imports(module: &Module) -> impl Iterator<Item = FuncId> + '_ {
    module.functions.iter().enumerate().filter_map(|(i, f)| {
        let sig = &module.signatures[f.signature.index()];
        (f.body.is_none() && result_contract_candidate(sig)).then_some(FuncId(i as u32))
    })
}

pub(crate) fn has_imports(module: &Module) -> bool {
    imports(module).next().is_some()
}

#[derive(Clone, Default)]
pub struct Views {
    pub imports: ViewImports,
    pub reads: BTreeSet<DefPath>,
}

impl CheckProduct {
    pub fn view_imports(
        &self,
        module: &Module,
        target: hirsel_core_layout::BuildTarget,
        limit: InstanceLimit,
    ) -> Result<Views, InstanceStop> {
        ViewWalk::new(self, target, limit).imports(module)
    }
}

type Roots = Vec<(Identity, Vec<Arc<hirsel_core_ir::Closure>>)>;

type Slot = Arc<Mutex<Option<Solution>>>;

struct Solution {
    contracts: ViewContracts,
    reads: BTreeSet<DefPath>,
}

pub(super) struct ViewWalk<'a> {
    product: &'a CheckProduct,
    pub(super) target: hirsel_core_layout::BuildTarget,
    limit: InstanceLimit,
    solutions: Mutex<HashMap<Roots, Slot>>,
}

impl<'a> ViewWalk<'a> {
    pub(super) fn new(
        product: &'a CheckProduct,
        target: hirsel_core_layout::BuildTarget,
        limit: InstanceLimit,
    ) -> Self {
        Self {
            product,
            target,
            limit,
            solutions: Mutex::default(),
        }
    }

    fn children(&self, module: &Module) -> Vec<Child> {
        children_for_functions(module, imports(module))
            .into_iter()
            .filter(|c| !self.product.is_foreign(&c.identity.definition))
            .collect()
    }

    pub(super) fn imports(&self, module: &Module) -> Result<Views, InstanceStop> {
        let initial = self.children(module);
        if initial.is_empty() {
            return Ok(Views::default());
        }
        let roots = initial
            .iter()
            .map(|c| (c.identity.clone(), c.closures.clone()))
            .collect();
        let slot = self
            .solutions
            .lock()
            .unwrap()
            .entry(roots)
            .or_default()
            .clone();
        let mut slot = slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let solution = match &*slot {
            Some(solution) => solution,
            None => slot.insert(self.solve(initial)?),
        };
        // Function and destination type numbers belong to the importing module.
        Ok(Views {
            imports: solution.contracts.imports(module, &module.link_symbols()),
            reads: solution.reads.clone(),
        })
    }

    fn solve(&self, initial: Vec<Child>) -> Result<Solution, InstanceStop> {
        let root = initial[0].identity.clone();
        let target = self.target;
        let mut resolver = Resolver::default();
        resolver.add(&initial);
        let mut units = BTreeMap::new();
        let paths = collect_instances(initial.into_iter().map(|c| c.identity), self.limit, |id| {
            let input = |message: String| InstanceStop::Input {
                definition: id.definition.clone(),
                message,
            };
            let product = self
                .product
                .demand_body(&id.definition)
                .map_err(|e| input(e.to_string()))?;
            let mut ir = product
                .transient_ir()
                .map_err(|e| InstanceStop::from_io(id.definition.clone(), e))?;
            let values = self
                .product
                .instance_constants(id, Some(&product), target)?;
            super::materialise::bind_witnesses(&mut ir, &values).map_err(input)?;
            let published = Published {
                module: &ir,
                function: product
                    .check
                    .function
                    .ok_or_else(|| input("view import has no definition".into()))?,
                template: product.check.template.as_ref(),
            };
            let args = resolver
                .arguments(id)
                .map_err(|e| input(format!("unknown view type argument {e}")))?;
            let built = hirsel_core_materialize::materialize(&published, id, &args, target)
                .map_err(input)?;
            let function = built.root();
            let mut ir = built.module;

            if !values.is_empty() {
                ir.bind_constants(|p| {
                    values
                        .iter()
                        .find(|(key, _)| matches!(key, hirsel_core_ir::Deferred::Constant(path) if path == p))
                        .map(|(_, v)| v.value.clone())
                })
                .map_err(|e| input(format!("view import has no constant {e}")))?;
            }
            let next = self.children(&ir);
            resolver.add(&next);
            units.insert(id.clone(), (ir, function));
            Ok(next.into_iter().map(|c| c.identity).collect())
        })?;
        let input = |message| InstanceStop::Input {
            definition: root.definition.clone(),
            message,
        };
        let definitions = units
            .iter()
            .map(|(identity, (module, function))| Unit {
                identity,
                module,
                function: *function,
            })
            .collect::<Vec<_>>();
        let joined = hirsel_core_materialize::join(&definitions, &root)
            .map_err(input)?
            .0;
        let contracts = ViewContracts::resolve(joined).map_err(input)?;
        Ok(Solution {
            contracts,
            reads: paths.into_iter().map(|id| id.definition).collect(),
        })
    }
}

/// Recipe units use function zero as their local entry. Join only definitions
/// with a scoped result, including all members of recursive accessor groups.
pub fn defines_view(module: &Module) -> bool {
    module.functions.iter().any(|f| {
        let signature = &module.signatures[f.signature.index()];
        f.body.is_some() && result_contract_candidate(signature)
    })
}

pub fn recipe_contracts<'a>(
    units: impl IntoIterator<Item = (&'a Identity, std::borrow::Cow<'a, Module>)>,
) -> Result<ViewContracts, crate::NativeStop> {
    let mut units = units
        .into_iter()
        .filter(|(_, module)| defines_view(module))
        .peekable();
    let Some(&(entry, _)) = units.peek() else {
        return Ok(ViewContracts::default());
    };
    let mut join = hirsel_core_materialize::Join::new(entry);
    for (identity, module) in units {
        join.add(identity, module, FuncId(0))
            .map_err(crate::NativeStop::Module)?;
    }
    let (joined, _) = join.finish().map_err(crate::NativeStop::Module)?;
    ViewContracts::resolve(joined).map_err(crate::NativeStop::Module)
}
