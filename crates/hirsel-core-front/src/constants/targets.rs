use super::*;
use hirsel_core_layout::BuildTarget as Target;
use hirsel_core_syntax::Tree;

pub(super) fn initialiser(tree: &Tree, kids: &[NodeId]) -> (NodeId, bool) {
    let last = *kids.last().unwrap();
    let before = kids.len().checked_sub(2).map(|i| tree.node(kids[i]).kind);
    let marker = matches!(
        before,
        None | Some(
            NodeKind::Attribute | NodeKind::Public | NodeKind::PackageVisibility | NodeKind::Opaque
        )
    );
    (last, !marker)
}

impl Program<'_> {
    pub(super) fn toolchain(
        &mut self,
        at: ItemRef,
        ty: TyId,
    ) -> Option<[ConstValue; Target::ALL.len()]> {
        let item = self.item(at);
        let name = self
            .index
            .symbols
            .text(item.symbol(item.tree.node(item.root).token.unwrap()));
        let module = self.index.module_path(self.modules[at.module as usize].id);
        let in_target = module.package.name == "core" && module.modules == ["target"];
        let ty_name = match (name, in_target) {
            ("os", true) => "Os",
            ("arch", true) => "Arch",
            _ => {
                self.const_refuse(
                    at,
                    item.root,
                    "a constant needs an initialiser; only the toolchain supplies \
                     `target.os` and `target.arch`",
                );
                return None;
            }
        };
        let TyKind::Adt(d, _) = *self.types.kind(ty) else {
            return None;
        };
        let decl = &self.decls[d.index()];
        let DeclBody::Variant(cases) = &decl.body else {
            return None;
        };
        if decl.path.0.name != ty_name {
            return None;
        }
        let start = self.constant_parts.len() as u32;
        let mut values = [None; Target::ALL.len()];
        for target in Target::ALL {
            let case = if name == "os" {
                target.source_os()
            } else {
                target.source_arch()
            };
            let case = cases.iter().position(|c| c.name == case)? as u32;
            values[target.index()] = Some(ConstValue {
                ty,
                data: ConstData::Fields {
                    start,
                    len: 0,
                    case: Some(case),
                },
            });
        }
        Some(values.map(Option::unwrap))
    }

    pub(super) fn evaluate_constant(&mut self, i: usize, string: Option<TyId>) {
        let c = &self.constants[i];
        let (at, expr, ty) = (c.at, c.expr, c.ty);
        if ty == ERROR {
            return;
        }
        let (refusals, parts, strings) = (
            self.refusals.len(),
            self.constant_parts.len(),
            self.constant_strings.len(),
        );
        let mut constructor_types = BTreeSet::new();
        let (value, targeted) =
            self.evaluate_at(at, expr, ty, string, None, &mut constructor_types);
        if !targeted {
            if value.is_none() {
                self.constant_parts.truncate(parts);
                self.constant_strings.truncate(strings);
            }
            self.constants[i].value = value;
            self.constants[i].constructor_types = constructor_types;
            return;
        }
        self.refusals.truncate(refusals);
        self.constant_parts.truncate(parts);
        self.constant_strings.truncate(strings);
        constructor_types.clear();
        let mut values = [None; Target::ALL.len()];
        for target in Target::ALL {
            let mark = self.refusals.len();
            values[target.index()] = self
                .evaluate_at(
                    at,
                    expr,
                    ty,
                    string,
                    Some(target.index()),
                    &mut constructor_types,
                )
                .0;
            for r in &mut self.refusals[mark..] {
                r.message = format!("{}, for target {}", r.message, target.triple());
            }
            if values[target.index()].is_none() {
                self.constant_parts.truncate(parts);
                self.constant_strings.truncate(strings);
                return;
            }
        }
        self.constants[i].targets = Some(values.map(Option::unwrap));
        self.constants[i].constructor_types = constructor_types;
    }

    fn evaluate_at(
        &mut self,
        at: ItemRef,
        expr: NodeId,
        ty: TyId,
        string: Option<TyId>,
        target: Option<usize>,
        constructor_types: &mut BTreeSet<DefPath>,
    ) -> (Option<ConstValue>, bool) {
        let mut cx = ConstCx {
            p: self,
            at,
            ascribing: false,
            target,
            targeted: false,
            early: false,
            constructor_types: Some(constructor_types),
        };
        let value = if Some(ty) == string {
            cx.static_string(expr, ty)
        } else {
            cx.expr(expr, Some(ty), true)
        };
        (value, cx.targeted)
    }
}

impl ConstCx<'_, '_> {
    pub(super) fn read(&mut self, id: u32) -> Option<ConstValue> {
        let c = &self.p.constants[id as usize];
        match (c.targets, self.target) {
            (Some(values), Some(t)) => Some(values[t]),
            (Some(_), None) => {
                self.targeted = true;
                None
            }
            (None, _) => c.value,
        }
    }
}

impl Program<'_> {
    pub(crate) fn prepare_constant_branches(&mut self, all: bool) {
        self.branch_base = Some(crate::layer::BranchBase {
            types: self.types.len(),
            parts: self.constant_parts.len() - self.constant_parts.base_len(),
            strings: self.constant_strings.len() - self.constant_strings.base_len(),
        });
        self.check_all_event_limits();
        if all {
            for m in self.library_modules..self.modules.len() {
                for i in 0..self.modules[m].syntax.items().len() {
                    self.decide_item_branches(ItemRef {
                        module: m as u32,
                        item: i as u32,
                    });
                }
            }
        }
    }

    pub fn decide_body_branches(&mut self, f: usize) {
        if self.branch_base.is_some() {
            self.decide_item_branches(self.fns[f].at);
        }
    }

    fn decide_item_branches(&mut self, at: ItemRef) {
        let item = self.item(at);
        if item.range.has_errors || item.tree.node(item.root).kind == NodeKind::Constant {
            return;
        }
        for n in item.range.nodes.clone() {
            let n = NodeId(n);
            let want = match item.tree.node(n).kind {
                NodeKind::Match => None,
                NodeKind::If => Some(BOOL),
                NodeKind::Call => {
                    self.decide_bounded_operands(at, n);
                    continue;
                }
                _ => continue,
            };
            let head = item.tree.children(n)[0];
            if item.tree.node(head).kind != NodeKind::ConditionLet {
                self.decide_branch(at, head, want);
            }
        }
    }

    /// LANG-22: each labelled operand of a bounded field of a record construction
    /// `call`, as a constant expression on each target where it is one. The body's
    /// constructor check reads these values; any other operand is dynamic.
    fn decide_bounded_operands(&mut self, at: ItemRef, call: NodeId) {
        if self.field_bounds.is_empty() {
            return;
        }
        let item = self.item(at);
        let [head, args @ ..] = item.tree.children(call) else {
            return;
        };
        let Some(d) = self.constructed_record(at, *head) else {
            return;
        };
        let DeclBody::Record(fields) = &self.decls[d.index()].body else {
            return;
        };
        let bounded: Vec<(&str, TyId)> = self
            .field_bounds
            .of(d)
            .map(|b| {
                let f = &fields[b.field as usize];
                (f.name.as_str(), f.ty)
            })
            .collect();
        let operands: Vec<(NodeId, TyId)> = args
            .iter()
            .filter_map(|&arg| {
                let node = item.tree.node(arg);
                let label = match node.token {
                    Some(t) if node.kind == NodeKind::LabelledArgument => {
                        item.tree.token_text(item.text, t)
                    }
                    _ => return None,
                };
                let &(_, ty) = bounded.iter().find(|(name, _)| *name == label)?;
                Some((item.tree.children(arg)[0], ty))
            })
            .collect();
        for (operand, ty) in operands {
            if let Some(values) = self.trial_constant(at, operand, Some(ty)) {
                self.bounded_operands.insert((at, operand), values);
            }
        }
    }

    /// The record a construction head names: directly, or as the one visible record
    /// of that name a contextual constructor can select.
    fn constructed_record(&self, at: ItemRef, head: NodeId) -> Option<DeclId> {
        let record = |id: hirsel_core_resolve::DefinitionId| match self.by_definition[id.0 as usize]
        {
            Some(Def::Type(d)) if matches!(self.decls[d.index()].body, DeclBody::Record(_)) => {
                Some(d)
            }
            _ => None,
        };
        match *self.target(at, head)? {
            hirsel_core_resolve::Target::Definition(id) => record(id),
            hirsel_core_resolve::Target::ContextualConstructor { name, module } => {
                let source = &self.modules[at.module as usize];
                let tests = self.index.is_test_source(source.source);
                let text = self.index.symbols.text(name);
                let mut records = self
                    .index
                    .constructor_candidates(source.id, name, module, tests)
                    .filter_map(record)
                    .filter(|d| self.decls[d.index()].path.0.name == text);
                let d = records.next()?;
                records.next().is_none().then_some(d)
            }
            _ => None,
        }
    }

    fn decide_branch(&mut self, at: ItemRef, n: NodeId, want: Option<TyId>) {
        if let Some(values) = self.trial_constant(at, n, want) {
            self.constant_branches.insert((at, n), values);
        }
    }

    pub(super) fn trial_constant(
        &mut self,
        at: ItemRef,
        n: NodeId,
        want: Option<TyId>,
    ) -> Option<[ConstValue; Target::ALL.len()]> {
        let (refusals, gaps, parts, strings) = (
            self.refusals.len(),
            self.gaps.len(),
            self.constant_parts.len(),
            self.constant_strings.len(),
        );
        let mut cx = ConstCx {
            p: self,
            at,
            ascribing: false,
            target: None,
            targeted: false,
            early: false,
            constructor_types: None,
        };
        let value = cx.expr(n, want, true);
        let values = if cx.targeted {
            cx.p.refusals.truncate(refusals);
            cx.p.gaps.truncate(gaps);
            cx.p.constant_parts.truncate(parts);
            cx.p.constant_strings.truncate(strings);
            Target::ALL.map(|t| {
                cx.target = Some(t.index());
                cx.expr(n, want, true)
            })
        } else {
            [value; Target::ALL.len()]
        };
        let failed = refusals != self.refusals.len() || gaps != self.gaps.len();
        self.refusals.truncate(refusals);
        self.gaps.truncate(gaps);
        if !failed && values.iter().all(Option::is_some) {
            Some(values.map(Option::unwrap))
        } else {
            self.constant_parts.truncate(parts);
            self.constant_strings.truncate(strings);
            None
        }
    }
}
