use super::{AdmissionError, charge_map, charge_rows};
use crate::fast_map::FxHashMap;
use crate::foreign_header::{Abi, is_state};
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::address::{contained_address, foreign_address};
use hirsel_core_ir::decode::Debit;
use hirsel_core_ir::release_recipe::{ContainedImport, ForeignFunction, ObjectRef, Recipe};
use sha2::{Digest, Sha256};

pub(super) struct ForeignIndex<'a> {
    pub(super) addresses: FxHashMap<ContentHash, usize>,
    pub(super) functions: Vec<ForeignSlot<'a>>,
}

pub(super) struct ForeignSlot<'a> {
    pub(super) address: ContentHash,
    pub(super) function: &'a ForeignFunction,
    pub(super) abi: Abi<'a>,
    pub(super) archive: ObjectRef,
    pub(super) imports: &'a [ContainedImport],
    pub(super) state: Option<&'a str>,
    pub(super) allocator: Option<u32>,
    pub(super) reached: bool,
}

impl<'a> ForeignIndex<'a> {
    pub(super) fn new(recipe: &'a Recipe, budget: &Debit<'_>) -> Result<Self, AdmissionError> {
        let mut index = Self {
            addresses: FxHashMap::default(),
            functions: Vec::new(),
        };
        for leaf in &recipe.foreign_modules {
            if leaf.functions.is_empty() {
                return Err(AdmissionError::Refused(format!(
                    "Extra(foreign module {})",
                    leaf.module
                )));
            }
            budget.check()?;
            // FFI-16: a contained function is addressed by its module's pin,
            // which is also what its grant binds; a linked one by its
            // archive-set digest, with its target's archive.
            let (code, archive) = match leaf.wasm() {
                Some(module) => (
                    Ok((module.hash.0, leaf.imports().expect("a contained leaf"))),
                    module,
                ),
                None => {
                    let encoded = budget.scratch();
                    let len = leaf.archive_set_encoded_len();
                    charge_rows::<u8>(&encoded, len)?;
                    let mut rows = Vec::with_capacity(len);
                    leaf.encode_archive_set(&mut rows);
                    let archives = ContentHash(Sha256::digest(&rows).into());
                    drop((rows, encoded));
                    let selected = leaf
                        .targets()
                        .binary_search_by(|row| row.target.cmp(&recipe.launch.target))
                        .expect("archive inventory selects a row for each reached module");
                    (Err(archives), leaf.targets()[selected].archive)
                }
            };
            for function in &leaf.functions {
                budget.charge_slots(1)?;
                let abi = Abi::parse(
                    &function.header,
                    leaf.wasm().is_some(),
                    leaf.imports().and_then(|table| table.state.as_deref()),
                )
                .ok_or(AdmissionError::Binding("invalid foreign function header"))?;
                let address = match code {
                    Ok((pin, imports)) => contained_address(function, &leaf.symbols, pin, imports),
                    Err(archives) => foreign_address(function, &leaf.symbols, archives),
                };
                charge_map::<ContentHash, usize>(budget, 1)?;
                if index
                    .addresses
                    .insert(address, index.functions.len())
                    .is_some()
                {
                    return Err(AdmissionError::Binding("duplicate foreign address"));
                }
                budget.reserve(&mut index.functions, 1)?;
                index.functions.push(ForeignSlot {
                    address,
                    function,
                    abi,
                    archive,
                    state: leaf.imports().and_then(|table| table.state.as_deref()),
                    allocator: leaf
                        .imports()
                        .and_then(|t| t.binding.host_allocator.as_ref())
                        .map(|a| a.slot),
                    imports: leaf.imports().map_or(&[], |table| &table.rows),
                    reached: false,
                });
            }
        }
        Ok(index)
    }

    pub(super) fn reach(&mut self, address: ContentHash) -> Option<&ForeignSlot<'a>> {
        let &index = self.addresses.get(&address)?;
        let row = &mut self.functions[index];
        row.reached = true;
        Some(row)
    }

    pub(super) fn extra(&self) -> Option<ContentHash> {
        self.functions
            .iter()
            .find_map(|row| (!row.reached).then_some(row.address))
    }
}

/// FFI-12: an import target's checked signature is `(mut s: S, mut m:
/// foreign.GuestMemory, p0, ...) -> R` for the interface's host state `S`, or
/// `(mut m: foreign.GuestMemory, p0, ...) -> R` for unit state, whose by-value
/// scalars and result are exactly the row's recorded lanes.
pub(super) fn callback_matches(
    row: &ContainedImport,
    allocator: bool,
    state: Option<&str>,
    signature: &hirsel_core_ir::Signature,
    module: &hirsel_core_ir::Module,
) -> bool {
    use hirsel_core_ir::{Loan, Param, PlaceTy, Result_};
    use hirsel_core_layout::Ty;
    let state = if allocator { Some("u64") } else { state };
    let params = match state {
        None => &signature.params[..],
        Some(state) => match signature.params.split_first() {
            Some((&first, params)) if is_state(first, module, state) => params,
            _ => return false,
        },
    };
    let Some((&memory, params)) = params.split_first() else {
        return false;
    };
    let memory = matches!(memory, Param::Address { place: PlaceTy::Declared(ty), loan: Loan::Mut }
    if module.types.get(ty.index()).is_some_and(|shape| {
        use hirsel_core_layout::{FieldTy, Repr, Scalar};
        shape.name == GUEST_MEMORY
            && shape.repr == Repr::Scoped
            && shape.finalizer.is_none()
            && matches!(shape.fields(None), Some([token]) if token.ty == FieldTy::Scalar(Scalar::U64))
    }));
    if allocator {
        use hirsel_core_layout::Scalar;
        return memory
            && signature.anchors.is_empty()
            && !signature.never
            && signature.dest.is_none()
            && matches!(
                signature.params.first(),
                Some(Param::Address {
                    place: PlaceTy::Value(Ty::Scalar(Scalar::U64)),
                    loan: Loan::Mut
                })
            )
            && params == [Param::Value(Ty::Scalar(Scalar::U32)); 6]
            && signature.results == [Result_::Value(Ty::Scalar(Scalar::U64))];
    }
    let result = if row.requesting {
        let reply = row
            .result
            .map_or(crate::foreign_header::Return::Unit, |lane| {
                crate::foreign_header::Return::Scalar(lane.scalar())
            });
        crate::foreign_header::Outcome::Request.matches(reply, signature, module)
    } else {
        signature.dest.is_none()
            && match row.result {
                None => signature.results.is_empty(),
                Some(lane) => signature.results == [Result_::Value(Ty::Scalar(lane.scalar()))],
            }
    };
    memory
        && result
        && signature.anchors.is_empty()
        && !signature.never
        && params.len() == row.params.len()
        && params
            .iter()
            .zip(&row.params)
            .all(|(&param, lane)| param == Param::Value(Ty::Scalar(lane.scalar())))
}

const GUEST_MEMORY: &str = "core@1/foreign/GuestMemory";

pub(super) fn checked_reach(
    root: super::MemberIndex,
    groups: &[std::sync::Arc<hirsel_core_ir::address::Group>],
    index: &super::GroupIndex,
    load_body: &mut impl FnMut(
        usize,
        &Debit<'_>,
    ) -> Result<
        std::sync::Arc<hirsel_core_ir::normal::DecodedBody>,
        AdmissionError,
    >,
    budget: &Debit<'_>,
) -> Result<Option<String>, AdmissionError> {
    use hirsel_core_ir::address::Binding;
    let mut seen = std::collections::BTreeSet::new();
    let mut stack = vec![root];
    while let Some(at) = stack.pop() {
        budget.check()?;
        charge_map::<(usize, usize), ()>(budget, 1)?;
        if !seen.insert((at.group, at.member)) {
            continue;
        }
        let row = &groups[at.group].members[at.member];
        let body = index.members[at.group][at.member]
            .body
            .ok_or(AdmissionError::Missing(row.body))?;
        let scratch = budget.scratch();
        let decoded = load_body(body, &scratch)?;
        if let Some(refusal) =
            hirsel_core_ir::release_recipe::guest_import::forbidden_call(&decoded.module)
        {
            return Ok(Some(refusal));
        }
        for (i, binding) in row.slots.iter().enumerate() {
            budget.reserve(&mut stack, 1)?;
            match *binding {
                Binding::Value(_) => {}
                Binding::Internal(member) => stack.push(super::MemberIndex {
                    group: at.group,
                    member: member as usize,
                }),
                Binding::External(address) => match index.addresses.get(&address) {
                    Some(&member) => stack.push(member),
                    None => return Ok(Some("a foreign call".into())),
                },
                // A primitive has no callable body. Its lowered operations
                // were checked above, just as in source admission.
                Binding::Builtin(version) => {
                    if !matches!(
                        decoded.slots.get(i),
                        Some(hirsel_core_ir::normal::Slot::Builtin(path))
                            if hirsel_core_ir::address::builtin_semantics_number(path) == Some(version)
                    ) {
                        return Ok(Some("a builtin call".into()));
                    }
                }
            }
        }
    }
    Ok(None)
}
