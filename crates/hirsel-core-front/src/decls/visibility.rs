use super::{DeclBody, DeclId, TypeDecl, Visit};
use crate::{Def, ItemRef, Program, refusal};
use hirsel_core_resolve::{Cause, DefinitionId, Target, Visibility};
use hirsel_core_syntax::{NodeId, NodeKind};

#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize, Debug)]
pub(crate) struct Exposure {
    module: Option<DefinitionId>,
    package: Option<DefinitionId>,
}

impl Program<'_> {
    pub(super) fn check_private_body(
        &mut self,
        definition: DefinitionId,
        path: &super::DefPath,
        site: super::Site,
        (private_kernel, body, monomorphic): (bool, bool, bool),
        untrusted: &mut bool,
    ) {
        if std::mem::take(untrusted)
            || hirsel_core_ir::paired_work::cursor_definition(path)
                && (self.index.get(definition).visibility != Visibility::Package
                    || !monomorphic
                    || !body)
        {
            self.refusals.push(refusal(
                "LANG-7",
                site,
                "work cursors require package-private toolchain definitions",
            ));
        }
        if private_kernel && (!body && !path.package_is("core", "1") || !monomorphic) {
            self.refusals.push(refusal(
                "CT-1",
                site,
                "a private kernel requires a monomorphic checked body",
            ));
        }
    }

    pub(crate) fn exposed_type(
        &mut self,
        at: ItemRef,
        node: NodeId,
        visibility: Visibility,
    ) -> Exposure {
        let item = self.item(at);
        let mut exposure = Exposure::default();
        if item.tree.node(node).kind == NodeKind::TypePath
            && let Some(&Target::Definition(id)) = self.target(at, node)
            && let Some(Def::Type(d)) = self.by_definition[id.0 as usize]
        {
            let ty = &self.decls[d.index()];
            exposure = ty
                .extra
                .as_ref()
                .map_or(Exposure::default(), |e| e.alias_exposure);
            match ty.visibility {
                Visibility::Module => exposure.module = Some(id),
                Visibility::Package => exposure.package = Some(id),
                Visibility::Public => {}
            }
            let hidden = match visibility {
                Visibility::Public => exposure.package,
                Visibility::Package => exposure.module,
                Visibility::Module => None,
            };
            if let Some(hidden) = hidden {
                let mut error = refusal(
                    "PROG-2",
                    self.site(at, node),
                    format!(
                        "signature exposes narrower type `{}`",
                        self.index.definition_path(hidden)
                    ),
                );
                error
                    .causal
                    .push(Cause::declared(self.index.get(hidden).site));
                self.refusals.push(error);
            }
        }
        for &child in item.tree.children(node) {
            let part = self.exposed_type(at, child, visibility);
            exposure.module = exposure.module.or(part.module);
            exposure.package = exposure.package.or(part.package);
        }
        exposure
    }

    pub(crate) fn check_exposed_type(&mut self, at: ItemRef, node: NodeId, visibility: Visibility) {
        if visibility != Visibility::Module {
            self.exposed_type(at, node, visibility);
        }
    }
}

impl Exposure {
    pub(crate) fn restricted(self) -> bool {
        self.module.is_some() || self.package.is_some()
    }
}

impl Program<'_> {
    pub(crate) fn representation_visible(&self, at: ItemRef, decl: &TypeDecl) -> bool {
        let reader = self.modules[at.module as usize].id;
        decl.representation_visible_from(self.index, reader)
    }

    pub(crate) fn fields_visible(&self, at: ItemRef, decl: &TypeDecl) -> bool {
        decl.visibility.fields_visible_from(
            self.index,
            decl.site.module,
            self.modules[at.module as usize].id,
            decl.opaque,
        )
    }

    pub(super) fn is_alias(&self, d: DeclId, decl: &TypeDecl) -> bool {
        if self.alias_visit(d) == Visit::Done as u8 {
            return matches!(decl.body, DeclBody::Alias(_));
        }
        let item = self.item(decl.at);
        item.tree.children(item.root).iter().any(|&c| {
            matches!(
                item.tree.node(c).kind,
                NodeKind::TypePath
                    | NodeKind::TypeArguments
                    | NodeKind::UnitType
                    | NodeKind::GroupType
                    | NodeKind::TupleType
                    | NodeKind::CallableType
                    | NodeKind::OwnCallableType
                    | NodeKind::ScopedCallableType
                    | NodeKind::Anchor
            )
        })
    }
}

impl TypeDecl {
    pub(crate) fn representation_refusal(&self) -> String {
        let name = &self.path.0.name;
        if self.opaque {
            format!("`{name}` is opaque outside its module")
        } else {
            format!("`{name}` is private here")
        }
    }

    pub(crate) fn representation_visible_from(
        &self,
        index: &hirsel_core_resolve::NameIndex,
        from: hirsel_core_resolve::ModuleId,
    ) -> bool {
        self.site.module == from
            || !self.opaque && self.visibility.visible_from(index, self.site.module, from)
    }
}

// Source-only manifests can carry the real core without a toolchain flag.
// Authenticate the defining module and every direct caller from the parsed
// bytes. A package spelling or a manifest flag alone grants no authority.
// Update these ContentHash::of_bytes values with reviewed core changes.
pub(super) fn cursor_source(
    index: &hirsel_core_resolve::NameIndex,
    module: &crate::ModuleInput,
) -> bool {
    let source = &module.syntax.source;
    if !["work_open_", "work_progress", "work_reject"]
        .iter()
        .any(|name| source.contains(name))
    {
        return true;
    }
    let path = index.module_path(module.id);
    if path.package != hirsel_core_ids::PackageId::v1("core") {
        return true;
    }
    let [name] = path.modules.as_slice() else {
        return false;
    };
    let expected = match name.as_str() {
        "deque" => "1e931b61ad891cb1a7986e4d07f3b08a912d707b04e56483b4eb0de3c39de933",
        "ed25519" => "a572a49cae828ecc78a01202fb73f1b71bdf4cfe0ee79987a3e0a3e34d62024f",
        "int" => "7b7c4a6e6d9afedc2cf634ff9542f8252db1a220cbfc2012c529d981a3dbb7d2",
        "list" => "80971adf8a052dce89d4d9b7de119d9314beb84394454f9a574ea9200ca7af1d",
        "p256" => "c9e3f9b33d2762571d67ec4a33f9e3b2779f0bfdf95ae6a7117de3f0a9cd45c7",
        "p384" => "4e219e1f8961b0cafa6543b5efa9b4a0c48f64bca2640af66248a5a4f7995ea0",
        "rsa" => "ade977a3ec00fee923c1dfb80eddf61a2b523a10c5df63c8ba727391ff099193",
        "sha3" => "6d78e2e9c264b629e6104b72ce10325dd96e61022287b045d413cb2041f04b5a",
        "string" => "bbe51e6f4b0c926e827dbffe6abea2a088c459e7e5d578022d2a1800fb88d3a0",
        "verify_ecdsa" => "6268181df823a458710d0e246abc03ae8dd8f797e9354de7b31655dc687baf63",
        "verify_ed" => "65d579ef6fc6eb5f7d6ffb8204fb927e069cddec80b8e9d3a990cb259d46736b",
        "verify_hash" => "7627c9db16eaf0c21b9fe351fb30e084996786b65d0345a5ab4eae371ea74a7c",
        "verify_rsa" => "7ab77860eb847ebe51899c56e2286834024f7fb5a150d8cc90b7ed6c60a01db9",
        _ => return false,
    };
    hirsel_core_ids::ContentHash::of_bytes(source.as_bytes()).to_string() == expected
}
