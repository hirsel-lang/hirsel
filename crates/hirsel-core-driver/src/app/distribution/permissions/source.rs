use super::{
    BTreeMap, BTreeSet, DefPath, PermissionKind as Kind, PermissionOffer,
    PermissionRecovery as Recovery, Proof, Result,
};
use hirsel_core_front::{FnDecl, Program, TyId, TyKind, TyRead};
use hirsel_core_resolve::{SourceId, Target, resolve};
use hirsel_core_syntax::{Item, NodeId, NodeKind as N, ParseMode, Symbols, parse_bytes};

const DECLARATION: &str = "app_permissions";

pub(super) fn declared(bytes: &[u8]) -> bool {
    bytes
        .windows(DECLARATION.len())
        .any(|w| w == DECLARATION.as_bytes())
        && parse_bytes(bytes, ParseMode::Source, &mut Symbols::default())
            .syntax
            .items()
            .any(|item| {
                let node = item.tree.node(item.root);
                node.kind == N::Function
                    && node
                        .token
                        .is_some_and(|t| item.tree.token_text(item.text, t) == DECLARATION)
            })
}

struct Body<'a> {
    item: Item<'a>,
    block: NodeId,
    names: BTreeMap<NodeId, DefPath>,
}

impl<'a> Body<'a> {
    fn new(p: &'a Program<'_>, f: &FnDecl) -> Result<Self> {
        let module = p
            .modules
            .get(f.at.module as usize)
            .ok_or("permission entry outside member")?;
        let item = module.syntax.item(f.at.item as usize);
        let resolved = resolve(p.index, module.id, module.source, f.at.item, item);
        let names = resolved
            .names
            .into_iter()
            .filter_map(|used| {
                let Target::Definition(d) = used.target else {
                    return None;
                };
                Some((used.node, p.index.definition_path(d)))
            })
            .collect();
        Ok(Self {
            item,
            block: f.body.ok_or("missing permission source")?,
            names,
        })
    }
    fn text(&self, id: NodeId) -> &str {
        let span = self.item.tree.node(id).origin.span;
        &self.item.source_text()[span.start as usize..span.end as usize]
    }
    fn children(&self, id: NodeId, kind: N) -> Result<&'a [NodeId]> {
        if self.item.tree.node(id).kind != kind {
            return Err(format!(
                "expected static {kind:?} in permission declaration or registration"
            ));
        }
        Ok(self.item.tree.children(id))
    }
    fn single(&self, id: NodeId, kind: N) -> Result<NodeId> {
        let &[value] = self.children(id, kind)? else {
            return Err("expected one static permission expression".into());
        };
        Ok(value)
    }
    fn call(&self, id: NodeId) -> Result<(&DefPath, &'a [NodeId])> {
        let (head, args) = self
            .children(id, N::Call)?
            .split_first()
            .ok_or("missing call")?;
        let path = self
            .names
            .get(head)
            .ok_or_else(|| format!("unresolved permission call {}", self.text(*head)))?;
        Ok((path, args))
    }
    fn operation(&self, id: NodeId) -> Result<DefPath> {
        let id = if self.item.tree.node(id).kind == N::Call {
            let (path, args) = self.call(id)?;
            let [op] = args else {
                return Err("invalid static operation".into());
            };
            if !path.is_core("code.describe") {
                return Err("expected code.describe".into());
            }
            *op
        } else {
            id
        };
        self.names
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("unresolved operation {}", self.text(id)))
    }
    fn identity(&self, id: NodeId) -> Result<DefPath> {
        let [clone, inner] = self.children(id, N::Call)? else {
            return Err("expected cloned identity".into());
        };
        if self.text(*clone) != "clone" {
            return Err("expected cloned identity".into());
        }
        let (path, args) = self.call(*inner)?;
        let [descriptor] = args else {
            return Err("expected code.identity".into());
        };
        if !path.is_core("code.identity") {
            return Err("expected code.identity".into());
        }
        self.operation(*descriptor)
    }
    fn tail(&self) -> Result<NodeId> {
        self.single(self.single(self.block, N::Block)?, N::ExpressionStatement)
    }
    fn number(&self, id: NodeId) -> Result<u64> {
        self.children(id, N::Literal)?;
        let s = self.text(id);
        s.strip_suffix("u64")
            .unwrap_or(s)
            .parse()
            .map_err(|_| "expected decimal permission value".into())
    }
    fn string(&self, id: NodeId) -> Result<String> {
        self.children(id, N::Literal)?;
        self.item
            .tree
            .string_literal_bytes(self.item.text, id)
            .and_then(|b| String::from_utf8(b).ok())
            .ok_or_else(|| "expected literal permission text".into())
    }
    fn offer(
        &self,
        row: NodeId,
        p: &Program<'_>,
        exports: &BTreeMap<DefPath, Export>,
    ) -> Result<PermissionOffer> {
        let (_, fields) = self
            .children(row, N::Call)?
            .split_first()
            .ok_or("missing PermissionOffer")?;
        let mut values = BTreeMap::new();
        for &field in fields {
            let value = self.single(field, N::LabelledArgument)?;
            let token = self
                .item
                .tree
                .node(field)
                .token
                .ok_or("missing permission label")?;
            if values
                .insert(self.item.tree.token_text(self.item.text, token), value)
                .is_some()
            {
                return Err("duplicate permission field".into());
            }
        }
        let field = |k: &str| {
            values
                .get(k)
                .copied()
                .ok_or_else(|| format!("missing permission {k}"))
        };
        let path = self.identity(field("identity")?)?;
        let export = exports
            .get(&path)
            .ok_or_else(|| format!("{path} not registered by the selected Place"))?;
        let kind = match self.text(field("kind")?).rsplit('.').next() {
            Some("Compute") => Kind::Compute,
            Some("Query") => Kind::Query,
            Some("Granted") => Kind::Granted,
            Some("Transact") => Kind::Transact,
            Some("Room") => Kind::Room,
            Some("Event") => Kind::Event,
            _ => return Err("invalid permission kind".into()),
        };
        let recovery = field("recovery")?;
        let recovery = if self.text(recovery) == "None" {
            None
        } else {
            let [some, mode] = self.children(recovery, N::Call)? else {
                return Err("invalid permission recovery".into());
            };
            if self.text(*some) != "Some" {
                return Err("invalid permission recovery".into());
            }
            Some(match self.text(*mode).rsplit('.').next() {
                Some("Recovered") => Recovery::Recovered,
                Some("Unrecovered") => Recovery::Unrecovered,
                Some("Participating") => Recovery::Participating,
                _ => return Err("invalid permission recovery".into()),
            })
        };
        let offer = PermissionOffer {
            key: self.string(field("key")?)?,
            member: self.string(field("member")?)?,
            interface: self.string(field("interface")?)?,
            identity: p
                .function_code_identity(&path)
                .ok_or("operation has no concrete identity")?,
            kind,
            recovery,
            args_fp: self.number(field("args_fp")?)?,
            result_fp: self.number(field("result_fp")?)?,
            args_max: self.number(field("args_max")?)?,
            reply_max: self.number(field("reply_max")?)?,
            review: self.string(field("review")?)?,
        };
        if kind != export.kind || recovery != export.recovery || offer.reply_max != export.reply_max
        {
            return Err(format!(
                "permission contract differs from registration for {path}"
            ));
        }
        let (args, result) = export.schemas(p, &path)?;
        if !offer.matches_schemas(&args, &result) {
            return Err(format!(
                "permission codec mismatch for {path}, expected {} and {}",
                fingerprint(&args),
                fingerprint(&result)
            ));
        }
        Ok(offer)
    }
}

impl PermissionOffer {
    /// Compare complete codec declarations, including result wrappers and slots.
    pub fn matches_schemas(&self, args: &[u8], result: &[u8]) -> bool {
        self.args_fp == fingerprint(args) && self.result_fp == fingerprint(result)
    }
}

fn fingerprint(bytes: &[u8]) -> u64 {
    const POLYNOMIAL: u64 = 0xc15d213aa4d7a795;
    let mut crc = POLYNOMIAL;
    for &byte in bytes {
        crc ^= u64::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (POLYNOMIAL & 0u64.wrapping_sub(crc & 1))
        }
    }
    crc
}

struct Export {
    kind: Kind,
    recovery: Option<Recovery>,
    reply_max: u64,
}

fn arguments<'a>(p: &'a Program<'_>, ty: TyId, name: &str) -> Result<&'a [TyId]> {
    if let TyKind::Adt(id, args) = p.types.kind(ty)
        && p.decls[id.index()].path.to_string() == name
    {
        return Ok(args);
    }
    Err(format!("expected {name} in permission contract"))
}

impl Export {
    fn schemas(&self, p: &Program<'_>, path: &DefPath) -> Result<(Vec<u8>, Vec<u8>)> {
        let f = p.function(path).ok_or("missing registered function")?;
        let schema = |ty| {
            crate::codec_schema::checked(p, ty, &mut BTreeSet::new(), &mut Default::default())
                .map_err(str::to_owned)?
                .to_bytes()
                .map_err(|e| e.to_string())
        };
        let args = schema(f.params.last().ok_or("missing operation argument")?.ty)?;
        let result = arguments(p, f.result, "core@1/core/Result")?[0];
        let result = match self.kind {
            Kind::Compute | Kind::Granted => schema(result)?,
            Kind::Transact => schema(f.result)?,
            Kind::Query => {
                let value = schema(arguments(p, result, "runner@1/runner/Answer")?[0])?;
                let mut out = (value.len() as u32).to_le_bytes().to_vec();
                out.extend(value);
                out.extend(0u32.to_le_bytes());
                out
            }
            _ => return Err("unsupported static operation schema".into()),
        };
        Ok((args, result))
    }
}

fn runner(p: &Program<'_>, path: &DefPath) -> bool {
    path.0
        .package
        .is_toolchain_runner(p.index.supplied_by_toolchain(&path.0.package))
        && path.0.modules == ["runner"]
}

fn registration(p: &Program<'_>, path: &DefPath) -> Result<BTreeMap<DefPath, Export>> {
    let f = p.function(path).ok_or("missing Place registration")?;
    p.place_registration_handles(f)
        .ok_or("expected Runner registration")?;
    let body = Body::new(p, f)?;
    let mut exports = BTreeMap::new();
    let statements = body.children(body.block, N::Block)?;
    let reply_max = p
        .constants
        .iter()
        .find_map(|c| {
            if !runner(p, &c.path) || c.path.0.name != "DEFAULT_REPLY_MAX" {
                return None;
            }
            let hirsel_core_front::ConstData::Bits(n) = c.value?.data else {
                return None;
            };
            Some(n)
        })
        .ok_or("missing checked Runner reply bound")?;
    for (i, &stmt) in statements.iter().enumerate() {
        let mut expr = body.single(stmt, N::ExpressionStatement)?;
        if i + 1 != statements.len() {
            // Installing the typed trigger table selector returns unit. It
            // declares no callable and cannot satisfy an offer by itself.
            if let Ok((target, _)) = body.call(expr)
                && runner(p, target)
                && target.0.name == "use_trigger_tables"
            {
                continue;
            }
            expr = body.single(expr, N::Try)?
        }
        let (target, args) = body.call(expr)?;
        if !runner(p, target) {
            return Err("expected direct Runner registrations".into());
        }
        let (kind, recovery) = match target.0.name.as_str() {
            // Fenced trigger attempts are private to the head, not exports.
            "on_permission" | "register_attempt" => continue,
            "compute" => (Kind::Compute, None),
            "granted" | "granted_attempt" => (Kind::Granted, None),
            "transact_recovered" => (Kind::Transact, Some(Recovery::Recovered)),
            "transact_unrecovered" => (Kind::Transact, Some(Recovery::Unrecovered)),
            "transact_participating" => (Kind::Transact, Some(Recovery::Participating)),
            "query" | "query_as" | "query_with_reads" | "query_as_with_reads" => {
                let (slots, inputs) =
                    body.call(*args.get(2).ok_or("missing slot declarations")?)?;
                if !runner(p, slots) || slots.0.name != "slots" || !inputs.is_empty() {
                    return Err("unresolved query slot schemas".into());
                }
                (Kind::Query, None)
            }
            _ => return Err(format!("unresolved Runner registration {target}")),
        };
        let operation = body.operation(*args.get(1).ok_or("missing operation")?)?;
        if exports
            .insert(
                operation,
                Export {
                    kind,
                    recovery,
                    reply_max,
                },
            )
            .is_some()
        {
            return Err("ambiguous permission operation".into());
        }
    }
    Ok(exports)
}

impl Proof {
    fn inspect(
        &self,
        p: &Program<'_>,
        product: &crate::CheckProduct,
    ) -> Result<Vec<PermissionOffer>> {
        let path = if let Some(driver) = &product.driver_launch {
            driver
                .references
                .get("registration")
                .ok_or("missing driver registration")?
                .clone()
        } else if let Some(place) = &product.serving_selection {
            place.registration.definition.clone()
        } else {
            let main = self
                .entry
                .as_ref()
                .and_then(|path| p.function(path))
                .ok_or("missing Place entry")?;
            let entry = Body::new(p, main)?;
            let (launch, args) = entry.call(entry.tail()?)?;
            if !runner(p, launch) || launch.0.name != "launch_server" {
                return Err("missing Runner launch".into());
            }
            entry.operation(*args.get(2).ok_or("missing registration")?)?
        };
        if path.0.package != self.package {
            return Err("registration outside permission owner".into());
        }
        let exported = registration(p, &path)?;
        if self.published && exported.is_empty() {
            return Err("publication requires a checked Runner operation".into());
        }
        let mut declarations = p
            .fns
            .iter()
            .filter(|f| f.path.0.package == self.package && f.path.0.name == DECLARATION);
        let f = match declarations.next() {
            Some(f) => f,
            None if !self.declared => return Ok(Vec::new()),
            None => return Err("missing app_permissions".into()),
        };
        if declarations.next().is_some()
            || !f.params.is_empty()
            || f.waits
            || !f.generics.is_empty()
            || f.is_test
        {
            return Err("expected one static app_permissions declaration".into());
        }
        let ty = arguments(p, f.result, "core@1/core/List")?[0];
        arguments(p, ty, "runner@1/runner/PermissionOffer")?;
        let body = Body::new(p, f)?;
        let offers = body.children(body.tail()?, N::Array)?;
        if offers.len() > 64 {
            return Err("more than 64 permission offers".into());
        }
        offers
            .iter()
            .map(|&id| body.offer(id, p, &exported))
            .collect()
    }
}

impl crate::checked::ProductProof for Proof {
    fn prove(
        &mut self,
        program: &Program<'_>,
        product: &crate::CheckProduct,
        _tests: &BTreeSet<SourceId>,
    ) -> std::io::Result<()> {
        self.offers = Some(
            self.inspect(program, product)
                .map_err(std::io::Error::other)?,
        );
        Ok(())
    }
}
