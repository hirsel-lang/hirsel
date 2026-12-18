use super::*;

pub type EditorType = (Span, String, Option<DefPath>);

/// A match arm that can never run, with the earlier arm that takes every input
/// it could. Both spans are the arms' patterns, relative to the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShadowedArm {
    pub earlier: Span,
    pub later: Span,
}

impl Program<'_> {
    /// Checks body `f` as [`Program::check_lower`] does, and also returns the
    /// editor's types and shadowed arms. A body with any refusal, gap or
    /// resource refusal reports no shadowed arm.
    pub fn check_lower_editor(
        &self,
        f: usize,
        emitter: &mut Emitter,
    ) -> (CoreCheck, Vec<EditorType>, Vec<ShadowedArm>) {
        emitter.editor_types = Some((Vec::new(), Vec::new()));
        let check = self.check_lower(f, emitter);
        let (types, mut shadowed) = emitter.editor_types.take().unwrap();
        if !check.refusals.is_empty() || !check.gaps.is_empty() || check.resource_refusal.is_some()
        {
            shadowed.clear();
        }
        (check, types, shadowed)
    }

    pub fn check_lower(&self, f: usize, e: &mut Emitter) -> CoreCheck {
        crate::cost_scope!("body", self.fns[f].path.to_string());
        let fd = &self.fns[f];
        let _ice = hirsel_core_ids::ice::enter(hirsel_core_ids::ice::Phase::Front, Some(&fd.path));
        if self.refusals.iter().any(|r| {
            r.rule == "FAIL-8"
                && r.primary.source == fd.site.source
                && r.primary.item == fd.site.item
        }) {
            return CoreCheck::default();
        }
        let Some(body) = fd.body else {
            return CoreCheck::default();
        };
        crate::cost_scope!("phase", "body typing");
        let prev_codec = e.allow_codec_recipes;
        let prev_key_codec = e.allow_key_codec_recipes;
        e.allow_codec_recipes = fd
            .generics
            .iter()
            .any(|g| g.bounds & crate::decls::CODEC != 0);
        e.allow_key_codec_recipes = fd.uses_key_of;
        let mut cx = Cx::new(self, f, e);
        cx.run(f, body);
        let mut out = cx.finish();
        e.allow_codec_recipes = prev_codec;
        e.allow_key_codec_recipes = prev_key_codec;
        if self.entry.as_ref() == Some(&fd.path) {
            self.check_entry(fd, &mut out.refusals);
            if !out.refusals.is_empty() {
                out.gaps.clear();
            }
        }
        out
    }
}

impl Cx<'_, '_, '_> {
    pub(super) fn run(&mut self, f: usize, body: NodeId) {
        if !self.admit_type(self.fd.callable, self.header) {
            return;
        }
        if !self.check_codec_walk(body) {
            return;
        }
        if self.is_codec_projection(f) && !self.direct_codec_projection(body) {
            self.refuse(
                "SEM-10",
                body,
                "a codec via projection must return a field view of its argument",
            );
            return;
        }
        let row = self.e.row(self.p, &mut self.t, f);
        self.run_row(row, body);
    }

    pub(super) fn editor_bindings(&mut self) {
        if self.e.editor_types.is_some() {
            let binders = &self.p.items[self.at.module as usize][self.at.item as usize]
                .resolution
                .binders;
            for (id, binder) in binders.iter().enumerate() {
                if let Some(var) = self.vars[id] {
                    self.editor_type(binder.site.span, var.ty);
                }
            }
        }
    }

    pub(super) fn editor_type(&mut self, span: Span, ty: TyId) {
        if ty != ERROR && ty != HOLE && !span.is_empty() {
            let nominal = match self.t.kind(ty) {
                TyKind::Adt(decl, _) => Some(self.p.decls[decl.index()].path.clone()),
                _ => None,
            };
            let text = self.shown(ty);
            self.e
                .editor_types
                .as_mut()
                .unwrap()
                .0
                .push((span, text, nominal));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_types_record_closure_bindings_with_local_interned_types() {
        let source = r#"
fn run[M: plain + inert, I: plain + inert, O: plain + inert](
    entry: fn(M, I) -> (M, O),
    mut memory: M,
    input: I,
) -> (M, O) {
    let previous = view memory
    let call = scoped fn() -> (M, O) {
        let pair = entry(previous, input)
        let seen = view pair
        let _ = seen
        pair
    }
    call()
}
"#;
        let (index, modules) = crate::tests::program_inputs(source);
        let program = Program::declare(&index, &modules);
        let f = program
            .fns
            .iter()
            .position(|f| f.path.0.name == "run")
            .unwrap();
        let mut emitter = Emitter::new();
        let (check, editor_types, _) = program.check_lower_editor(f, &mut emitter);
        assert!(
            check.refusals.is_empty(),
            "unexpected refusals: {:?}",
            check.refusals
        );
        assert!(
            editor_types
                .iter()
                .any(|(_, text, _)| text == "View[($0, $2)]"),
            "expected closure local View[($0, $2)] in editor types, got: {editor_types:?}"
        );
    }
}
