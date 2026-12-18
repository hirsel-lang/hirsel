//! Stable reviewed contract semantics and a separate closed implementation identity.
mod declarations;
pub mod qualification;
use crate::{ConstData, Def, ItemRef, Program, TyKind};
use hirsel_core_ids::hex;
use hirsel_core_resolve::{DefinitionId, DefinitionKind, Target};
use std::collections::BTreeMap;
use std::io::Write;

pub const ENTRY_BYTES: usize = 160;
const MEMBERS: usize = 4096;

pub(crate) const SEAL: u8 = 0;
pub(crate) const DISCLOSE: u8 = 1;
pub(crate) const REVEAL: u8 = 2;
pub(crate) const DRAW: u8 = 3;
pub(crate) const SEAL_PRIVATE: u8 = 4;
pub(crate) const COMBINE: u8 = 5;
pub(crate) const UPDATE: u8 = 6;

/// A protected.Contract literal, in declaration order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Contract {
    pub inputs: String,
    pub count: usize,
    meaning: String,
    disclosure: String,
    output: String,
    pub words: [u64; 7],
}

impl Contract {
    /// Reads a closed, target-independent `protected.Contract` constant.
    pub(crate) fn read(p: &Program, constant: u32) -> Result<Self, &'static str> {
        let c = &p.constants[constant as usize];
        let value = match (&c.value, &c.targets) {
            (Some(value), None) => value,
            _ => return Err("a protected contract is a closed literal constant"),
        };
        let contract = matches!(match p.types.kind(c.ty) { TyKind::Adt(d, _) => Some(d.index()), _ => None }, Some(d)
            if p.decls[d].path.package_is("core", "1")
                && p.decls[d].path.0.modules == ["protected"]
                && p.decls[d].path.0.name == "Contract");
        let ConstData::Fields { start, len: 11, .. } = value.data else {
            return Err("a protected contract is a protected.Contract record");
        };
        if !contract {
            return Err("a protected contract is a protected.Contract record");
        };
        let part = |i: u32| p.constant_parts[(start + i) as usize].data;
        let text = |i: u32| -> Result<String, &'static str> {
            let ConstData::StaticString(s) = part(i) else {
                return Err("a protected contract text field is a literal string");
            };
            let bytes = &p.constant_strings[s as usize];
            if !bytes
                .iter()
                .all(|b| b.is_ascii_graphic() || (i == 1 && *b == b' '))
            {
                return Err("a protected contract uses canonical ASCII");
            }
            Ok(String::from_utf8(bytes.clone()).unwrap())
        };
        let mut words = [0; 7];
        for (i, word) in words.iter_mut().enumerate() {
            let ConstData::Bits(bits) = part(4 + i as u32) else {
                return Err("a protected contract size field is a literal u64");
            };
            *word = bits;
        }
        let meaning = text(0)?;
        let inputs = text(1)?;
        let disclosure = text(2)?;
        let output = text(3)?;
        if hex::decode_lower_32(&meaning).is_none() || disclosure.is_empty() || output.is_empty() {
            return Err("a protected contract requires a reviewed meaning, disclosure and output");
        }
        let mut roles = std::collections::BTreeSet::new();
        if !inputs.is_empty() {
            let fields: Vec<_> = inputs.split(' ').collect();
            for group in fields.chunks(4) {
                let [role, capability, class, len] = group else {
                    return Err("incomplete protected input");
                };
                if role.is_empty()
                    || capability.is_empty()
                    || class.is_empty()
                    || !roles.insert(*role)
                    || roles.len() > 4
                    || !len.parse::<u64>().is_ok_and(|n| n.to_string() == *len)
                {
                    return Err("invalid or duplicate protected input role");
                }
            }
        }
        Ok(Self {
            count: roles.len(),
            inputs,
            meaning,
            disclosure,
            output,
            words,
        })
    }

    fn semantics(&self, form: u8) -> String {
        let [witness, _, result, _, _, _, record] = self.words;
        let mut s = format!(
            "{} {form} {witness} {result} {record} {} {} {}",
            self.meaning, self.disclosure, self.output, self.count
        );
        if self.count != 0 {
            s.push(' ');
            s.push_str(&self.inputs);
        }
        s
    }

    fn authority_line(&self, form: u8) -> String {
        let s = self.semantics(form);
        format!("{} {s}", hex::encode(&qualification::contract_id(&s)))
    }

    pub(crate) fn row(&self, form: u8, implementation: &[u8; 32]) -> [u8; ENTRY_BYTES] {
        let mut row = [0; ENTRY_BYTES];
        for (i, word) in [u64::from(form), self.count as u64]
            .into_iter()
            .chain(self.words)
            .enumerate()
        {
            row[8 * i..8 * i + 8].copy_from_slice(&word.to_le_bytes());
        }
        row[96..128].copy_from_slice(&qualification::contract_id(&self.semantics(form)));
        row[128..].copy_from_slice(implementation);
        row
    }
}

struct Encoder(hirsel_core_ids::sha256::Sha256Writer);

impl Encoder {
    fn bytes(&mut self, b: &[u8]) {
        self.0.write_all(b).unwrap();
    }
    fn u8(&mut self, v: u8) {
        self.bytes(&[v]);
    }
    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    fn lp(&mut self, b: &[u8]) {
        self.u64(b.len() as u64);
        self.bytes(b);
    }
    fn module(&mut self, p: &Program, module: hirsel_core_resolve::ModuleId) {
        let path = p.index.module_path(module);
        self.lp(path.package.name.as_bytes());
        self.lp(path.package.version.as_bytes());
        self.u64(path.modules.len() as u64);
        for m in &path.modules {
            self.lp(m.as_bytes());
        }
    }
}

fn kind(k: DefinitionKind) -> u8 {
    match k {
        DefinitionKind::Function => 0,
        DefinitionKind::Constant => 1,
        DefinitionKind::Type => 2,
        DefinitionKind::Clone => 3,
    }
}

fn item_of(p: &Program, id: DefinitionId) -> Option<ItemRef> {
    let site = p.index.get(id).site;
    if site.item == u32::MAX {
        return None;
    }
    let module = p
        .modules
        .iter()
        .position(|m| m.id == site.module && Some(m.source) == site.source)?;
    Some(ItemRef {
        module: module as u32,
        item: site.item,
    })
}

/// The entry identity of `form` running `kernel` under `contract`.
pub(crate) fn identity(
    p: &Program,
    kernel: usize,
    form: u8,
    contract: &Contract,
) -> Result<[u8; 32], &'static str> {
    let root = &p.fns[kernel];
    if !root.private_kernel || !root.generics.is_empty() || root.body.is_none() {
        return Err("a protected kernel is a monomorphic checked private kernel");
    }
    // Members keyed by (kind, DefPath text), which fixes the hashed order.
    let mut members: BTreeMap<(u8, String), ItemRef> = BTreeMap::new();
    let mut work = vec![(0u8, root.path.to_string(), root.at)];
    while let Some((k, path, at)) = work.pop() {
        if members.insert((k, path), at).is_some() {
            continue;
        }
        if members.len() > MEMBERS {
            return Err("a protected kernel's closure is too large");
        }
        for u in &p.items[at.module as usize][at.item as usize]
            .resolution
            .names
        {
            match u.target {
                Target::Missing => return Err("a protected kernel's closure has a missing name"),
                Target::Definition(id) => {
                    let key = (
                        kind(p.index.get(id).kind),
                        p.index.definition_path(id).to_string(),
                    );
                    if !members.contains_key(&key) {
                        let at = item_of(p, id)
                            .ok_or("a protected kernel's closure is compiled with its entry")?;
                        work.push((key.0, key.1, at));
                    }
                }
                _ => {}
            }
        }
    }
    let mut e = Encoder(Default::default());
    e.lp(b"hirsel.protected-implementation.v1");
    e.bytes(&qualification::contract_id(&contract.semantics(form)));
    for w in contract.words {
        e.u64(w);
    }
    e.lp(root.path.to_string().as_bytes());
    e.u64(members.len() as u64);
    for ((k, path), at) in &members {
        e.u8(*k);
        e.lp(path.as_bytes());
        let item = p.item(*at);
        let range = item.range.tokens.clone();
        let tokens: Vec<_> = item.tree.tokens[range.start as usize..range.end as usize]
            .iter()
            .filter(|t| !t.kind.is_trivia())
            .collect();
        e.u64(tokens.len() as u64);
        for t in tokens {
            e.u8(t.line_before.into());
            e.lp(item.text[t.span.start as usize..t.span.end as usize].as_bytes());
        }
        let names = &p.items[at.module as usize][at.item as usize]
            .resolution
            .names;
        e.u64(names.len() as u64);
        for u in names {
            e.u32(u.node.0 - item.range.nodes.start);
            if u.projections.start == u.projections.end {
                e.u8(0);
            } else {
                e.u8(1);
                e.u32(u.projections.start - range.start);
                e.u32(u.projections.end - range.start);
            }
            match u.target {
                Target::Definition(id) => {
                    e.u8(0);
                    e.u8(kind(p.index.get(id).kind));
                    e.lp(p.index.definition_path(id).to_string().as_bytes());
                }
                Target::Module(m) => {
                    e.u8(1);
                    e.module(p, m);
                }
                Target::Binder(i) => {
                    e.u8(2);
                    e.u32(i);
                }
                Target::Builtin(s) => {
                    e.u8(3);
                    e.lp(p.index.symbols.text(s).as_bytes());
                }
                Target::ContextualConstructor { name, module } => {
                    e.u8(4);
                    e.lp(p.index.symbols.text(name).as_bytes());
                    match module {
                        None => e.u8(0),
                        Some(m) => {
                            e.u8(1);
                            e.module(p, m);
                        }
                    }
                }
                Target::Missing => unreachable!("refused while collecting members"),
            }
        }
    }
    Ok(e.0.finish())
}

/// The function a protected form's kernel argument names, and the constant its
/// contract argument names.
pub(crate) fn operands(
    p: &Program,
    kernel: Option<&Target>,
    contract: Option<&Target>,
) -> Result<(usize, u32), &'static str> {
    let Some(&Target::Definition(k)) = kernel else {
        return Err("a protected kernel is named directly");
    };
    let Some(Def::Fn(f)) = p.by_definition[k.0 as usize] else {
        return Err("a protected kernel is named directly");
    };
    let Some(&Target::Definition(c)) = contract else {
        return Err("a protected contract is a named constant");
    };
    let Some(constant) = p.constant_ids[c.0 as usize] else {
        return Err("a protected contract is a named constant");
    };
    Ok((f as usize, constant))
}

pub fn authority_rows(p: &Program) -> Vec<String> {
    let mut rows = std::collections::BTreeSet::new();
    for (m, items) in p.items.iter().enumerate() {
        for i in 0..items.len() {
            let at = ItemRef {
                module: m as u32,
                item: i as u32,
            };
            let item = p.item(at);
            for n in item.range.nodes.clone().map(hirsel_core_syntax::NodeId) {
                if item.tree.node(n).kind != hirsel_core_syntax::NodeKind::Call {
                    continue;
                }
                let kids = item.tree.children(n);
                let target = |i: usize| kids.get(i).and_then(|&k| p.target(at, k));
                let Some(&Target::Definition(callee)) = target(0) else {
                    continue;
                };
                let Some(Def::Fn(f)) = p.by_definition[callee.0 as usize] else {
                    continue;
                };
                let Some(form) =
                    crate::body::core_ops::protected_form(p.core_operations[f as usize])
                else {
                    continue;
                };
                let Ok((kernel, constant)) = operands(p, target(1), target(2)) else {
                    continue;
                };
                let Ok(contract) = Contract::read(p, constant) else {
                    continue;
                };
                if identity(p, kernel, form, &contract).is_ok() {
                    rows.insert(contract.authority_line(form));
                }
            }
        }
    }
    rows.into_iter().collect()
}
