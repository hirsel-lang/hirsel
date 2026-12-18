//! Reviewed contracts bind the ordered input rights and result. Implementation
//! evidence is independently checked by the engine before any private access.
use super::{SecretPolicy, SecretUse};
use crate::secret_aead::AeadAlg;
use std::sync::OnceLock;

pub const MAX_PROTECTED_OPERANDS: usize = 4;
const INVENTORY: &str = include_str!("../../../../core/core/protected.authority");

// The separate grant review binds meaning, role and permission independently
// of the generated inventory. A restriction cannot supply its own root.
const REVIEW: &str = include_str!("../../../../core/core/protected.review");

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Payload {
    Bytes,
    Pair {
        layout: [u8; 32],
        first: u64,
        second: u64,
    },
}

impl Payload {
    fn record(class: &str, len: u64) -> Option<Self> {
        let mut fields = class.strip_prefix("child-only@")?.split('.');
        let layout = hex::decode_lower_32(fields.next()?)?;
        let first = number(fields.next()?)?;
        let second = number(fields.next()?)?;
        (fields.next().is_none() && first != 0 && second != 0 && first.checked_add(second)? == len)
            .then_some(Self::Pair {
                layout,
                first,
                second,
            })
    }
}

#[derive(Clone, Copy)]
pub struct InputGrant<'a> {
    pub policy: &'a SecretPolicy,
    pub source_len: usize,
    pub payload: Payload,
}

#[derive(Debug, Eq, PartialEq)]
pub struct ValidatedOutput {
    pub form: u64,
    pub witness: u64,
    pub result: u64,
    pub record: u64,
    pub policy: Option<SecretPolicy>,
    pub payload: Payload,
    pub public_len: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtectedDeny {
    Denied,
    Invalid,
}

use ProtectedDeny::{Denied, Invalid};
use hirsel_core_ids::hex;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Right {
    contract: [u8; 32],
    role: &'static str,
    capability: &'static str,
    class: &'static str,
    payload: Payload,
    len: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectedUse(Arc<[Right]>);

impl ProtectedUse {
    pub fn child_bytes(&self, len: usize) -> bool {
        matches!(self.0.as_ref(), [r] if r.class == "child-only" && len != 0 && r.len == len as u64)
    }

    pub(super) fn exclusive(text: &str) -> Option<Self> {
        if !text.contains(':') {
            return None;
        }
        kit()?.parse_rights(text)
    }

    pub(super) fn exact_len(&self) -> Option<u64> {
        self.0.iter().find_map(|r| (r.len != 0).then_some(r.len))
    }

    pub(super) fn intersect(&self, other: &Self) -> Option<Self> {
        let rights: Vec<_> = self
            .0
            .iter()
            .copied()
            .filter(|r| other.0.contains(r))
            .collect();
        (!rights.is_empty()).then(|| Self(rights.into()))
    }

    pub(super) fn within(&self, other: &Self) -> bool {
        self.0.iter().all(|r| other.0.contains(r))
    }

    pub(super) fn text(&self) -> String {
        self.0
            .iter()
            .map(|r| format!("{}:{}:{}", hex::encode(&r.contract), r.role, r.capability))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl SecretPolicy {
    pub fn grantable(&self) -> bool {
        !matches!(self, Self::Protected(held) if held.0.iter().any(|r| r.class != "operator-provisioned"))
    }
}

const DERIVED_LENGTHS: std::ops::RangeInclusive<u64> = 16..=8160;
const ORDINARY: u32 = SecretUse::MAC.0 | SecretUse::KDF.0 | SecretUse::DIGEST.0 | SecretUse::AEAD.0;

/// No text or carrier survives admission. Nonce rights occupy separate high bits
/// so an empty use set can never stand in for a sealed nonce.
pub fn requested_uses(bytes: &[u8]) -> Result<u64, ProtectedDeny> {
    let text = std::str::from_utf8(bytes).map_err(|_| Invalid)?;
    if text.is_empty() {
        return Ok(0);
    }
    if let Some(name) = text
        .strip_prefix("nonce(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let alg = AeadAlg::from_name(name).ok_or(Invalid)?;
        return Ok(1u64 << (32 + alg.case()));
    }
    let mut mask = 0u32;
    for token in text.split(' ') {
        let word = SecretUse::word(token).ok_or(Invalid)?.0;
        if word & !ORDINARY != 0
            || mask & word != 0
            || (mask & SecretUse::AEAD.0 != 0 && word & SecretUse::AEAD.0 != 0)
        {
            return Err(Invalid);
        }
        mask |= word;
    }
    Ok(mask.into())
}

fn output_policy(mask: u64) -> Option<SecretPolicy> {
    if mask.is_power_of_two() && mask >= 1 << 32 {
        return AeadAlg::from_case(u64::from(mask.trailing_zeros() - 32)).map(SecretPolicy::Nonce);
    }
    let bits = u32::try_from(mask).ok()?;
    if bits == 0 || bits & !ORDINARY != 0 {
        return None;
    }
    // Require canonical implication bits and at most one AEAD construction.
    let mut rest = bits;
    let mut aead = false;
    for (_, word) in SecretUse::WORDS {
        if rest & word.0 == word.0 {
            if word.0 & SecretUse::AEAD.0 != 0 && std::mem::replace(&mut aead, true) {
                return None;
            }
            rest &= !word.0;
        }
    }
    if rest != 0 {
        return None;
    }
    static EMPTY: OnceLock<Arc<[crate::Pattern]>> = OnceLock::new();
    let empty = EMPTY.get_or_init(|| Arc::from([]));
    Some(SecretPolicy::Uses {
        uses: SecretUse(bits),
        send: empty.clone(),
        client: empty.clone(),
        redact: 0,
    })
}

enum Rule {
    None,
    Restricted,
    Inherit,
    Exact {
        mask: u64,
        min: u64,
        max: u64,
        policy: SecretPolicy,
    },
}

struct Contract {
    id: [u8; 32],
    form: u64,
    witness: u64,
    result: u64,
    record: u64,
    roles: Vec<Right>,
    output: Rule,
    public_len: u64,
}

/// Parsed once for the complete kit. A bad or dangling row invalidates the
/// whole inventory, including unrelated operator rights.
pub struct Inventory {
    contracts: Vec<Contract>,
    digest: [u8; 32],
}

fn number(s: &str) -> Option<u64> {
    if (s.starts_with('0') && s.len() > 1) || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn label(s: &str) -> bool {
    !s.is_empty()
        && s != "-"
        && s.bytes()
            .all(|b| b.is_ascii_graphic() && b != b':' && b != b',')
}

fn bounds(s: &str) -> Option<(u64, u64)> {
    let (a, b) = s.split_once("..")?;
    let (min, max) = (number(a)?, number(b)?);
    (min != 0 && min <= max).then_some((min, max))
}

fn digest(fields: &str) -> [u8; 32] {
    use ring::digest::{Context, SHA256};
    let mut h = Context::new(&SHA256);
    h.update(b"hirsel.protected-contract.v2\0");
    h.update(fields.as_bytes());
    let mut id = [0; 32];
    id.copy_from_slice(h.finish().as_ref());
    id
}

impl Inventory {
    pub fn sha256(&self) -> [u8; 32] {
        self.digest
    }

    pub fn contains(&self, id: &[u8; 32]) -> bool {
        self.lookup(id).is_some()
    }

    pub fn parse_rights(&self, text: &str) -> Option<ProtectedUse> {
        self.rights(text.split(' '))
    }

    fn lookup(&self, id: &[u8; 32]) -> Option<&Contract> {
        self.contracts
            .binary_search_by_key(id, |c| c.id)
            .ok()
            .map(|i| &self.contracts[i])
    }

    fn rights<'a>(&self, tokens: impl Iterator<Item = &'a str>) -> Option<ProtectedUse> {
        let mut rights = Vec::<Right>::new();
        let mut length = 0;
        for token in tokens {
            let (id, rest) = token.split_once(':')?;
            let (role, cap) = rest.split_once(':')?;
            let contract = self.lookup(&hex::decode_lower_32(id)?)?;
            let right = contract
                .roles
                .iter()
                .find(|r| r.role == role && r.capability == cap && r.class != "existing")?;
            if rights
                .last()
                .is_some_and(|last| last >= right || last.payload != right.payload)
                || (length != 0 && right.len != 0 && length != right.len)
            {
                return None;
            }
            length = length.max(right.len);
            rights.push(*right);
        }
        (!rights.is_empty()).then(|| ProtectedUse(rights.into()))
    }

    fn rule(&self, s: &str) -> Option<Rule> {
        match s {
            "-" => Some(Rule::None),
            "kdf_restricted" => Some(Rule::Restricted),
            "inherit_narrowed" => Some(Rule::Inherit),
            _ => {
                let (mask, policy, min, max) = if let Some(body) = s.strip_prefix("exact_uses:") {
                    let (powers, range) = body.split_once(':')?;
                    let (min, max) = bounds(range)?;
                    let mask = u64::from(u32::try_from(number(powers)?).ok()?);
                    (mask, output_policy(mask)?, min, max)
                } else {
                    let mut min = 1;
                    let mut max = u64::MAX;
                    let mut tokens = Vec::new();
                    for entry in s.split(',') {
                        let (token, range) = entry.strip_prefix("exact:")?.rsplit_once(':')?;
                        let (a, b) = bounds(range)?;
                        min = min.max(a);
                        max = max.min(b);
                        tokens.push(token);
                    }
                    let held = self.rights(tokens.into_iter())?;
                    if min > max || held.exact_len().is_some_and(|n| n != min || n != max) {
                        return None;
                    }
                    (0, SecretPolicy::Protected(held), min, max)
                };
                Some(Rule::Exact {
                    mask,
                    min,
                    max,
                    policy,
                })
            }
        }
    }

    pub fn parse(data: &'static str) -> Option<Self> {
        if !data.is_ascii() || data.contains('\r') || (!data.is_empty() && !data.ends_with('\n')) {
            return None;
        }
        let mut inventory = Self {
            contracts: Vec::new(),
            digest: ring::digest::digest(&ring::digest::SHA256, data.as_bytes())
                .as_ref()
                .try_into()
                .ok()?,
        };
        let mut rules = Vec::new();
        for line in data.lines() {
            let (contract, fields) = line.split_once(' ')?;
            let id = hex::decode_lower_32(contract)?;
            if digest(fields) != id || inventory.contracts.last().is_some_and(|c| c.id >= id) {
                return None;
            }
            let mut row = fields.split(' ');
            let meaning = row.next()?;
            hex::decode_lower_32(meaning)?;
            let form = number(row.next()?)?;
            let witness = number(row.next()?)?;
            let result = number(row.next()?)?;
            let record = number(row.next()?)?;
            let disclosure = row.next()?;
            let rule = row.next()?;
            let count = usize::try_from(number(row.next()?)?).ok()?;
            if count > MAX_PROTECTED_OPERANDS {
                return None;
            }
            let mut roles = Vec::new();
            for _ in 0..count {
                let role = row.next()?;
                let capability = row.next()?;
                let class = row.next()?;
                let len = number(row.next()?)?;
                if !label(role)
                    || !label(capability)
                    || roles.iter().any(|r: &Right| r.role == role)
                {
                    return None;
                }
                let payload = match class {
                    "existing"
                        if count == 1
                            && len == 0
                            && record == 1
                            && REVIEW == format!("{meaning} {role} {capability}\n") =>
                    {
                        Payload::Bytes
                    }
                    "operator-provisioned" | "child-only"
                        if SecretPolicy::ordinary(capability).is_none() =>
                    {
                        Payload::Bytes
                    }
                    _ if SecretPolicy::ordinary(capability).is_none() => {
                        Payload::record(class, len)?
                    }
                    _ => return None,
                };
                roles.push(Right {
                    contract: id,
                    role,
                    capability,
                    class,
                    payload,
                    len,
                });
            }
            if row.next().is_some() {
                return None;
            }
            if (record == 1) != matches!(roles.as_slice(), [right] if right.class == "existing") {
                return None;
            }
            let mut public_len = 0;
            match (form, record) {
                (0, 0 | 1)
                    if count > 0
                        && witness == 0
                        && disclosure == "-"
                        && (rule == "inherit_narrowed"
                            || rule.starts_with("exact:")
                            || rule.starts_with("exact_uses:")) => {}
                (1 | 2, 0)
                    if count > 0
                        && result != 0
                        && (witness != 0) == (form == 1)
                        && label(disclosure)
                        && rule == "-" =>
                {
                    public_len = result
                }
                (5 | 6, 0) if count > 0 && witness == 0 => {
                    let (name, width) = disclosure.split_once(':')?;
                    public_len = number(width)?;
                    if !label(name) || public_len == 0 || public_len >= result {
                        return None;
                    }
                    match form {
                        5 if rule.starts_with("exact:") => {}
                        6 if rule == "-"
                            && roles[0].len == result - public_len
                            && roles[0].class.starts_with("child-only") => {}
                        _ => return None,
                    }
                }
                (3, 0)
                    if count == 0
                        && result != 0
                        && witness == result
                        && disclosure == "-"
                        && rule == "-" => {}
                (4, 2)
                    if count == 0
                        && result != 0
                        && witness == 0
                        && disclosure == "-"
                        && rule == "kdf_restricted" => {}
                _ => return None,
            }
            inventory.contracts.push(Contract {
                id,
                form,
                witness,
                result,
                record,
                roles,
                output: Rule::None,
                public_len,
            });
            rules.push(rule);
        }
        // Resolve forward references only after validating every input role.
        let mut inherited = false;
        let mut restricted = false;
        for (i, rule) in rules.into_iter().enumerate() {
            let output = inventory.rule(rule)?;
            let contract = &mut inventory.contracts[i];
            match (&output, contract.record) {
                (Rule::Inherit, 1) if contract.result == 0 => inherited = true,
                (
                    Rule::Exact {
                        policy: SecretPolicy::Uses { .. },
                        min,
                        max,
                        ..
                    },
                    1,
                ) if *min == contract.result && min == max && DERIVED_LENGTHS.contains(min) => {
                    restricted = true;
                }
                (Rule::Inherit, _) | (_, 1) => return None,
                _ => {}
            }
            if let Rule::Exact {
                min, max, policy, ..
            } = &output
            {
                let private = contract.result - contract.public_len;
                if contract.form == 5 {
                    let SecretPolicy::Protected(child) = policy else {
                        return None;
                    };
                    if private != *min
                        || min != max
                        || child.0.iter().any(|r| !r.class.starts_with("child-only"))
                    {
                        return None;
                    }
                } else if (private != 0 && !(*min..=*max).contains(&private))
                    || matches!(policy, SecretPolicy::Protected(held) if held.0[0].payload != Payload::Bytes)
                {
                    return None;
                }
            }
            contract.output = output;
        }
        (inherited || !restricted).then_some(inventory)
    }

    pub fn validate_invoke(
        &self,
        contract_id: &[u8; 32],
        inputs: &[InputGrant<'_>],
        requested_uses: u64,
        requested_len: usize,
        private_source: bool,
    ) -> Result<ValidatedOutput, ProtectedDeny> {
        let c = self.lookup(contract_id).ok_or(Denied)?;
        if inputs.len() != c.roles.len() || private_source != (c.form == 4) {
            return Err(Denied);
        }
        for (input, need) in inputs.iter().zip(&c.roles) {
            if input.payload != need.payload {
                return Err(Denied);
            }
            if need.len != 0 && input.source_len as u64 != need.len {
                return Err(Invalid);
            }
            let allowed = match input.policy {
                SecretPolicy::Protected(held) => held.0.contains(need),
                p if need.class == "existing" => {
                    SecretUse::word(need.capability).is_some_and(|u| p.uses().permits(u))
                }
                _ => false,
            };
            if !allowed {
                return Err(Denied);
            }
        }
        let n = requested_len as u64;
        if n == 0 || (c.result != 0 && c.result != n) {
            return Err(Invalid);
        }
        let private_len = n.checked_sub(c.public_len).ok_or(Invalid)?;
        let policy = match &c.output {
            Rule::None if requested_uses == 0 => None,
            Rule::Restricted if requested_uses == 0 => output_policy(SecretUse::KDF.0.into()),
            Rule::Inherit => {
                let policy = output_policy(requested_uses).ok_or(Invalid)?;
                // Prefix-derived keys have a floor. A sealed nonce reaches only
                // the nonce position and must have precisely its wire length.
                if !match policy {
                    SecretPolicy::Nonce(_) => n == 12,
                    _ => DERIVED_LENGTHS.contains(&n),
                } {
                    return Err(Invalid);
                }
                Some(policy)
            }
            Rule::Exact {
                mask,
                min,
                max,
                policy,
            } if *mask == requested_uses && (*min..=*max).contains(&private_len) => {
                Some(policy.clone())
            }
            _ => return Err(Denied),
        };
        let payload = match &policy {
            Some(SecretPolicy::Protected(child)) => child.0[0].payload,
            _ if c.form == 6 => c.roles[0].payload,
            _ => Payload::Bytes,
        };
        Ok(ValidatedOutput {
            payload,
            public_len: c.public_len,
            form: c.form,
            witness: c.witness,
            result: c.result,
            record: c.record,
            policy,
        })
    }
}

pub fn kit() -> Option<&'static Inventory> {
    static TABLE: OnceLock<Option<Inventory>> = OnceLock::new();
    TABLE.get_or_init(|| Inventory::parse(INVENTORY)).as_ref()
}

pub fn validate_invoke(
    contract_id: &[u8; 32],
    inputs: &[InputGrant<'_>],
    requested_uses: u64,
    requested_len: usize,
    private_source: bool,
) -> Result<ValidatedOutput, ProtectedDeny> {
    kit().ok_or(Denied)?.validate_invoke(
        contract_id,
        inputs,
        requested_uses,
        requested_len,
        private_source,
    )
}

#[cfg(test)]
mod tests;
