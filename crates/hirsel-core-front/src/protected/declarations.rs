use super::*;
use crate::{FnDecl, Mode, Role, TyId, refusal};
use hirsel_core_syntax::NodeKind;

impl Program<'_> {
    pub(crate) fn check_secret_declarations(&mut self) {
        for f in self.fns.base_len()..self.fns.len() {
            let fd = &self.fns[f];
            if fd.path.package_is("core", "1") && fd.path.0.modules == ["cred_intake"] {
                let source = &self.modules[fd.at.module as usize].syntax.source;
                if hirsel_core_ids::ContentHash::of_bytes(source.as_bytes()).to_string()
                    != "25db90355a58faf380db75ca272138131f374b30bb90e617bc1fefb186f10632"
                {
                    self.refusals.push(refusal(
                        "SECRET-2",
                        fd.site,
                        "private credential operations require the checked toolchain module",
                    ));
                }
            }
            if !fd.secret_fn {
                continue;
            }
            if !self.secret_entry(fd) {
                self.refusals.push(refusal("SECRET-2", fd.site,
                    "a secret fn requires a single direct protected operation, a named kernel and a literal contract"));
            }
        }
    }

    fn secret_entry(&self, fd: &FnDecl) -> bool {
        if fd.private_kernel
            || fd.codec_value
            || fd.is_test
            || !fd.generics.is_empty()
            || fd.waits
            || fd.noalloc
            || fd
                .params
                .iter()
                .any(|p| matches!(self.types.kind(p.ty), TyKind::Fn(..)))
        {
            return false;
        }
        let Some(body) = fd.body else { return false };
        let item = self.item(fd.at);
        let [stmt] = item.tree.children(body) else {
            return false;
        };
        if item.tree.node(*stmt).kind != NodeKind::ExpressionStatement {
            return false;
        }
        let [call] = item.tree.children(*stmt) else {
            return false;
        };
        if item.tree.node(*call).kind != NodeKind::Call {
            return false;
        }
        let [callee, kernel, contract, ..] = item.tree.children(*call) else {
            return false;
        };
        let Some(Target::Definition(id)) = self.target(fd.at, *callee) else {
            return false;
        };
        let Some(Def::Fn(f)) = self.by_definition[id.0 as usize] else {
            return false;
        };
        let Some(form) = crate::body::core_ops::protected_form(self.core_operations[f as usize])
        else {
            return false;
        };
        !matches!(form, DRAW | SEAL_PRIVATE)
            && operands(
                self,
                self.target(fd.at, *kernel),
                self.target(fd.at, *contract),
            )
            .is_ok_and(|(k, _)| self.fns[k].private_kernel)
    }

    fn payload_layout(&self, ty: TyId) -> Option<String> {
        let TyKind::Adt(id, args) = self.types.kind(ty) else {
            return None;
        };
        let [payload] = args.as_slice() else {
            return None;
        };
        if self.decls[id.index()].role != Some(Role::Secret)
            || !self.secret_payload(&self.types, *payload)
        {
            return None;
        }
        if self.bytes_payload(&self.types, *payload) {
            return Some(String::new());
        }
        let TyKind::Adt(id, _) = self.types.kind(*payload) else {
            return None;
        };
        let record = &self.decls[id.index()];
        let mut h = Encoder(Default::default());
        h.bytes(b"hirsel.secret-layout.v1\0");
        h.lp(record.path.to_string().as_bytes());
        for field in record.all_fields() {
            h.lp(field.name.as_bytes());
            h.lp(b"core@1/core/List[u8]");
        }
        Some(hex::encode(&h.0.finish()))
    }
}

fn class_layout(class: &str) -> Option<&str> {
    match class {
        "existing" | "operator-provisioned" | "child-only" => Some(""),
        _ => class
            .strip_prefix("child-only@")?
            .split_once('.')
            .map(|x| x.0),
    }
}

impl Contract {
    pub(crate) fn check_typed(
        &self,
        p: &Program,
        fd: &FnDecl,
        form: u8,
        call: hirsel_core_syntax::NodeId,
    ) -> Result<(), &'static str> {
        let bad = "protected operands must match the reviewed role, mode and payload";
        let invalid = "protected result or disclosure differs from reviewed authority";
        let item = p.item(fd.at);
        if form == SEAL && self.count == 1 {
            let input = item.tree.children(call).get(3).copied().ok_or(bad)?;
            let param = fd.params.iter().find(|param| {
                item.tree.node(input).kind == NodeKind::Path
                    && item
                        .tree
                        .node(input)
                        .token
                        .is_some_and(|t| item.symbol(t) == param.name)
            });
            let role = self.inputs.split(' ').collect::<Vec<_>>();
            let layout = class_layout(role[2]).ok_or(bad)?;
            if !layout.is_empty() || !param.is_some_and(|r| p.byte_secret(r.ty)) {
                let param = param.ok_or(bad)?;
                if param.mode != Mode::View
                    || role[0] != p.index.symbols.text(param.name)
                    || layout.is_empty()
                    || p.payload_layout(param.ty).as_deref() != Some(layout)
                {
                    return Err(bad);
                }
                let [witness, _, result, _, _, _, record] = self.words;
                if witness != 0 || result == 0 || record != 0 || self.disclosure != "-" {
                    return Err(invalid);
                }
                self.exact_child("", result)?;
                return self.reviewed(form);
            }
        }
        if !matches!(form, COMBINE | UPDATE) {
            return Ok(());
        }
        if self.count == 0 || fd.params.len() != self.count + 3 {
            return Err(bad);
        }
        let args = item.tree.children(call).get(3..).ok_or(bad)?;
        if args.len() != fd.params.len() {
            return Err(bad);
        }
        for (i, (&arg, param)) in args.iter().zip(&fd.params).enumerate() {
            let mode = if i == self.count + 2 || (i == 0 && form == UPDATE) {
                Mode::Mut
            } else {
                Mode::View
            };
            if param.mode != mode {
                return Err(bad);
            }
            let arg = if mode == Mode::Mut {
                let [path] = item.tree.children(arg) else {
                    return Err(bad);
                };
                *path
            } else {
                arg
            };
            if item.tree.node(arg).kind != NodeKind::Path
                || item
                    .tree
                    .node(arg)
                    .token
                    .is_none_or(|t| item.symbol(t) != param.name)
            {
                return Err(bad);
            }
            if i < self.count {
                let mut role = self.inputs.split(' ').skip(4 * i);
                if role.next() != Some(p.index.symbols.text(param.name))
                    || class_layout(role.nth(1).ok_or(bad)?)
                        != Some(p.payload_layout(param.ty).ok_or(bad)?.as_str())
                {
                    return Err(bad);
                }
            }
        }
        let [witness, _, result, _, _, _, record] = self.words;
        let public = self
            .disclosure
            .split_once(':')
            .and_then(|(label, n)| {
                let size = n.parse::<u64>().ok()?;
                (!label.is_empty()
                    && label != "-"
                    && size.to_string() == n
                    && size > 0
                    && size < result)
                    .then_some(size)
            })
            .ok_or(invalid)?;
        if witness != 0 || record != 0 {
            return Err(invalid);
        }
        let length = result - public;
        if form == UPDATE {
            if self.output != "-"
                || self.inputs.split(' ').nth(3).and_then(|s| s.parse().ok()) != Some(length)
            {
                return Err(invalid);
            }
        } else {
            let TyKind::Adt(_, types) = p.types.kind(fd.result) else {
                return Err(invalid);
            };
            let layout = p
                .payload_layout(*types.first().ok_or(invalid)?)
                .ok_or(invalid)?;
            self.exact_child(&layout, length)?;
        }
        self.reviewed(form)
    }

    fn exact_child(&self, layout: &str, length: u64) -> Result<(), &'static str> {
        let invalid = "protected result or disclosure differs from reviewed authority";
        for right in self.output.split(',') {
            let mut fields = right.split(':');
            let (Some("exact"), Some(id), Some(name), Some(cap), Some(range), None) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                return Err(invalid);
            };
            if range != format!("{length}..{length}") {
                return Err(invalid);
            }
            let row = qualification::AUTHORITY
                .lines()
                .find(|line| line.split_once(' ').is_some_and(|x| x.0 == id))
                .ok_or(invalid)?;
            let roles = row.split(' ').skip(9).collect::<Vec<_>>();
            if !roles.chunks_exact(4).any(|role| {
                role[0] == name
                    && role[1] == cap
                    && role[2].starts_with("child-only")
                    && class_layout(role[2]) == Some(layout)
                    && role[3] == length.to_string()
            }) {
                return Err(invalid);
            }
        }

        Ok(())
    }

    fn reviewed(&self, form: u8) -> Result<(), &'static str> {
        let invalid = "protected result or disclosure differs from reviewed authority";
        let authority = self.authority_line(form);
        if !qualification::AUTHORITY
            .lines()
            .any(|line| line == authority)
        {
            return Err(invalid);
        }
        Ok(())
    }
}
