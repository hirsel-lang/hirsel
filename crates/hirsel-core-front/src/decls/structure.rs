use super::*;

impl Program<'_> {
    pub(super) fn lower_decl(&mut self, d: DeclId) {
        if self.alias_visit(d) != Visit::Todo as u8 {
            return;
        }
        self.alias_state[d.index() - self.decls.base_len()] = Visit::Open as u8;
        self.alias_stack.push((d, None));
        let at = self.decls[d.index()].at;
        let item = self.item(at);
        let mut generics = self.decls[d.index()].generics.clone();
        for g in &mut generics {
            if !g.region {
                g.bounds |= self.decls[d.index()].declared;
            }
        }
        let mut body = DeclBody::Record(vec![]);
        let visibility = self.decls[d.index()].visibility;
        let opaque = self.decls[d.index()].opaque;
        let structural_codec = self.decls[d.index()].declared & CODEC != 0;
        let mut untagged = false;
        for &c in item.tree.children(item.root) {
            let n = item.tree.node(c);
            match n.kind {
                NodeKind::Was => {
                    let path = &self.decls[d.index()].path.0;
                    let old = format!("{}.{}", path.package.name, item.tree.was_path(item.text, c));
                    self.decls[d.index()].codec_mut().was.push(old);
                }
                NodeKind::CodecVia => {
                    let children = item.tree.children(c);
                    let ty = self.lower_ty(at, children[0], &generics);
                    let via = self.codec_via(at, c, ty, children);
                    self.decls[d.index()].codec_mut().via = Some(via);
                }
                NodeKind::JsonUntagged => {
                    untagged = true;
                    if !structural_codec
                        || self.decls[d.index()]
                            .codec()
                            .is_some_and(|c| c.via.is_some())
                    {
                        self.refusals.push(refusal(
                            "SEM-10",
                            self.site(at, c),
                            "@json(untagged) requires a structural codec sum",
                        ));
                    }
                }
                NodeKind::Fields => {
                    let mut fields = vec![];
                    for (position, &f) in item.tree.children(c).iter().enumerate() {
                        let fnode = item.tree.node(f);
                        let name = item
                            .tree
                            .token_text(item.text, fnode.token.unwrap())
                            .to_owned();
                        let children = item.tree.children(f);
                        let children = if item.tree.node(children[0]).kind == NodeKind::WireName {
                            if !structural_codec
                                || fnode.kind == NodeKind::RemovedField
                                || self.decls[d.index()]
                                    .codec()
                                    .is_some_and(|c| c.via.is_some())
                            {
                                self.refusals.push(refusal(
                                    "SEM-10",
                                    self.site(at, children[0]),
                                    "@wire requires a live field of a structural codec record",
                                ));
                            }
                            &children[1..]
                        } else {
                            children
                        };
                        let tnode = children[0];
                        let ty = self.lower_ty(at, tnode, &generics);
                        if !opaque && fnode.kind != NodeKind::RemovedField {
                            self.check_exposed_type(at, tnode, visibility);
                        }
                        let ty = if self.decls[d.index()].repr == Repr::Region {
                            self.default_field_root(ty, &generics)
                        } else {
                            ty
                        };
                        let field = FieldDecl {
                            name,
                            ty,
                            site: self.site(at, f),
                        };
                        if fnode.kind == NodeKind::RemovedField {
                            let site = field.site;
                            self.decls[d.index()].codec_mut().removed.push(
                                crate::codec_decls::RemovedDecl {
                                    name: field.name.clone(),
                                    position: position as u32,
                                    variant: false,
                                    fields: vec![field],
                                    site,
                                },
                            );
                        } else {
                            fields.push(field);
                        }
                        let rest = &children[1..];
                        let aliases = rest
                            .iter()
                            .take_while(|&&n| item.tree.node(n).kind == NodeKind::Was)
                            .count();
                        if aliases != 0 {
                            self.decls[d.index()].codec_mut().renamed = true;
                        }
                        if let Some(&default) = rest.get(aliases) {
                            if fnode.kind == NodeKind::RemovedField {
                                self.refusals.push(refusal(
                                    "SEM-10",
                                    self.site(at, default),
                                    "a removed field has no default",
                                ));
                            } else if self.decls[d.index()].declared & CODEC == 0 {
                                self.refusals.push(refusal(
                                    "SEM-10",
                                    self.site(at, default),
                                    "a field default requires a codec declaration",
                                ));
                            } else {
                                self.decls[d.index()].codec_mut().defaulted_fields = true;
                                self.check_field_default(at, default, ty);
                            }
                        }
                    }
                    body = DeclBody::Record(fields);
                }
                NodeKind::Variants => {
                    let mut cases = vec![];
                    for (position, &v) in item.tree.children(c).iter().enumerate() {
                        let vnode = item.tree.node(v);
                        let name = item
                            .tree
                            .token_text(item.text, vnode.token.unwrap())
                            .to_owned();
                        let mut fields = vec![];
                        let mut labelled = false;
                        for &p in item.tree.children(v) {
                            let pnode = item.tree.node(p);
                            if pnode.kind == NodeKind::WireName {
                                if !structural_codec
                                    || untagged
                                    || vnode.kind == NodeKind::RemovedVariant
                                    || self.decls[d.index()]
                                        .codec()
                                        .is_some_and(|c| c.via.is_some())
                                {
                                    self.refusals.push(refusal(
                                        "SEM-10",
                                        self.site(at, p),
                                        "@wire requires a live variant of a tagged structural codec sum",
                                    ));
                                }
                                continue;
                            }
                            if pnode.kind == NodeKind::Was {
                                self.decls[d.index()].codec_mut().renamed = true;
                                continue;
                            }
                            let label = pnode
                                .token
                                .map(|t| item.tree.token_text(item.text, t).to_owned());
                            labelled = label.is_some();
                            let tnode = item.tree.children(p)[0];
                            let ty = self.lower_ty(at, tnode, &generics);
                            if !opaque && vnode.kind != NodeKind::RemovedVariant {
                                self.check_exposed_type(at, tnode, visibility);
                            }
                            let ty = if self.decls[d.index()].repr == Repr::Region {
                                self.default_field_root(ty, &generics)
                            } else {
                                ty
                            };
                            fields.push(FieldDecl {
                                name: label.unwrap_or_else(|| fields.len().to_string()),
                                ty,
                                site: self.site(at, tnode),
                            });
                        }
                        if vnode.kind == NodeKind::RemovedVariant {
                            let site = self.site(at, v);
                            self.decls[d.index()].codec_mut().removed.push(
                                crate::codec_decls::RemovedDecl {
                                    name,
                                    position: position as u32,
                                    variant: true,
                                    fields,
                                    site,
                                },
                            );
                        } else {
                            cases.push(CaseDecl {
                                name,
                                labelled,
                                fields,
                            });
                        }
                    }
                    body = DeclBody::Variant(cases);
                }
                NodeKind::TypePath
                | NodeKind::TypeArguments
                | NodeKind::UnitType
                | NodeKind::GroupType
                | NodeKind::TupleType
                | NodeKind::CallableType
                | NodeKind::OwnCallableType
                | NodeKind::ScopedCallableType
                | NodeKind::Anchor => {
                    let ty = self.lower_ty(at, c, &generics);
                    let exposure = self.exposed_type(at, c, visibility);
                    if exposure.restricted() {
                        self.decls[d.index()]
                            .extra
                            .get_or_insert_default()
                            .alias_exposure = exposure;
                    }
                    body = DeclBody::Alias(ty);
                }
                _ => {}
            }
        }
        self.decls[d.index()].body = body;
        let roots = type_queries::declaration_region_params(&self.types, &self.decls[d.index()]);
        self.decls[d.index()].summary.region_params = roots;
        self.alias_state[d.index() - self.decls.base_len()] = Visit::Done as u8;
        self.alias_stack.pop();
    }

    fn default_field_root(&mut self, ty: TyId, generics: &[Generic]) -> TyId {
        let stable = match self.types.kind(ty) {
            TyKind::Adt(d, _) => {
                let decl = &self.decls[d.index()];
                decl.repr == Repr::Region || decl.role.is_some_and(|r| r.kind() == Kind::Region)
            }
            TyKind::Param(i) => generics[*i as usize].bounds & ENCODED != 0,
            _ => false,
        };
        if stable {
            let root = self.types.intern(TyKind::Region(Root::Enclosing));
            return self.types.intern(TyKind::Anchored(ty, root));
        }
        match self.types.kind(ty).clone() {
            TyKind::Tuple(xs) => {
                let xs = xs
                    .into_iter()
                    .map(|x| self.default_field_root(x, generics))
                    .collect::<Vec<_>>();
                if xs.contains(&ERROR) {
                    return ERROR;
                }
                self.types.intern(TyKind::Tuple(xs))
            }
            TyKind::Adt(d, xs) if self.decls[d.index()].structural => {
                let xs = xs
                    .into_iter()
                    .map(|x| self.default_field_root(x, generics))
                    .collect();
                self.types.intern(TyKind::Adt(d, xs))
            }
            _ => ty,
        }
    }
}
