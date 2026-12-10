use super::*;
impl<const RECORD_LOCAL: bool> Resolver<'_, '_, RECORD_LOCAL> {
    pub(super) fn bound_alias_use(&mut self, n: NodeId) {
        self.use_path::<true, false, false>(n);
        if let Some(resolved) = self.out.names.last().filter(|u| u.node == n) {
            match resolved.target {
                Target::Definition(id) if self.index.bound_alias(id).is_some() => {
                    for &symbol in self.index.bound_alias(id).unwrap() {
                        self.check_numeric_bound(n, symbol);
                    }
                }
                Target::Missing => {}
                _ => self.out.diagnostics.push(Refusal::new(
                    "OWN-4",
                    self.site(n),
                    "expected a named bound",
                )),
            }
        }
    }

    pub(super) fn numeric_bound(&mut self, n: NodeId, token: TokenId) {
        self.check_numeric_bound(n, self.name(token));
    }
    fn check_numeric_bound(&mut self, n: NodeId, symbol: Symbol) {
        if matches!(symbol, sym::INTEGER | sym::FLOAT)
            && !(self.numeric_declaration && self.numeric_parameter)
        {
            self.out.diagnostics.push(
                Refusal::new(
                    "OWN-4",
                    self.site(n),
                    "numeric bounds are only permitted on declaration type parameters",
                )
                .with_comparison(
                    format!(
                        "{} bound on {} in package {}",
                        self.index.symbols.text(symbol),
                        if self.numeric_parameter {
                            "a type parameter"
                        } else {
                            "a declaration"
                        },
                        self.index.module_path(self.module).package.name
                    ),
                    "numeric bound on a declaration's type parameter",
                ),
            );
        }
    }
}
