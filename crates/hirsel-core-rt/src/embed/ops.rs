//! Grant-gated startup operation tables for embedded Places.
//!
//! The native archive emitter populates each pointer in [`EmbedGrantOps`] only
//! when the Place's entry parameters declare that grant, so embedded Places
//! without `Net`/`Secret`/`Exec`/`Compiler` dead-strip the unused host/crypto/
//! evaluator closures at link time.
use super::grants::{ParsedSecret, check_target_net_rule_full};
use hirsel_rt_kernel::{installed::Installed, run_stop::Execution};
use std::sync::Arc;

/// Grant-gated `Net` startup operations for embedded Places.
pub struct EmbedNetOps {
    pub(crate) check_target_rule: fn(hirsel_core_layout::Target, &str) -> Result<(), String>,
    pub(crate) build_rules:
        fn(&[String]) -> Result<Installed<hirsel_rt_host::net::RulesStorage>, String>,
}

#[unsafe(no_mangle)]
pub static hirsel_embed_net_ops: EmbedNetOps = EmbedNetOps {
    check_target_rule: check_target_net_rule_full,
    build_rules: |rules| {
        let storage = if rules.is_empty() {
            hirsel_rt_host::net::RulesStorage::default()
        } else {
            let parsed = hirsel_core_net::NetGrant::parse(rules)?;
            hirsel_rt_host::net::RulesStorage::new(parsed.rules)
        };
        Ok(Installed::new(storage))
    },
};

/// Grant-gated `Secret` startup operations for embedded Places.
pub struct EmbedSecretOps {
    pub(crate) valid_policy: fn(&str) -> bool,
    pub(crate) material: fn(usize, &str, &[u8]) -> Result<Granted, StartError>,
    pub(crate) file:
        fn(usize, &ParsedSecret, &mut Budget) -> Result<(Granted, Vec<(u64, u64)>), StartError>,
}

use super::inputs::{Budget, StartError, copy, vector};
use hirsel_core_net::{SecretPolicy, secret_aead::SecretBytes};
use hirsel_rt_host::secret::Granted;
use zeroize::Zeroizing;

#[unsafe(no_mangle)]
pub static hirsel_embed_secret_ops: EmbedSecretOps = EmbedSecretOps {
    valid_policy: |policy| SecretPolicy::parse(policy).is_some_and(|p| p.grantable()),
    material: |index, uses, material| {
        let policy = SecretPolicy::parse(uses)
            .filter(SecretPolicy::grantable)
            .ok_or("SecretSource(invalid use policy)")?;
        let bytes = Zeroizing::new(copy(material)?);
        Ok(Granted::embedded_material(policy, index as u64, bytes)?)
    },
    file: |index, source, budget| {
        use std::io::Read;
        let refusal = || format!("SecretSource({})", source.param);
        let policy = SecretPolicy::parse(&source.policy)
            .filter(SecretPolicy::grantable)
            .ok_or_else(refusal)?;
        let (mut file, chain) = hirsel_rt_host::os::directory_grant::pin_secret_file(&source.path)
            .map_err(|_| refusal())?;
        let len = file.metadata().map_err(|_| refusal())?.len();
        let len =
            usize::try_from(len).map_err(|_| StartError::Status(super::abi::HIRSEL_TOO_LARGE))?;
        budget.reserve(1, size_of::<Granted>() + size_of::<SecretBytes>())?;
        budget.reserve(len, 1)?;
        budget.reserve(source.policy.len(), 1)?;
        budget.reserve(
            SecretPolicy::pattern_slots(&source.policy),
            size_of::<hirsel_core_net::Pattern>(),
        )?;
        let mut bytes = Zeroizing::new(vector(len)?);
        bytes.resize(len, 0);
        file.read_exact(&mut bytes).map_err(|_| refusal())?;
        if file
            .read(&mut *Zeroizing::new([0]))
            .map_err(|_| refusal())?
            != 0
        {
            return Err(refusal().into());
        }
        let grant = Granted::embedded_material(policy, index as u64, bytes)?;
        Ok((grant, chain))
    },
};

/// Grant-gated `Exec` startup operations for embedded Places.
pub struct EmbedExecOps {
    pub(crate) parse_request: fn(&str) -> Result<hirsel_core_net::exec::Request, String>,
    pub(crate) start: fn(
        &[hirsel_core_net::exec::Request],
        &[u8],
        u32,
        &Arc<Execution>,
    ) -> Result<Installed<Box<[hirsel_rt_host::exec::Grant]>>, String>,
}

#[unsafe(no_mangle)]
pub static hirsel_embed_exec_ops: EmbedExecOps = EmbedExecOps {
    parse_request: |raw| hirsel_core_net::exec::Request::parse(raw).map_err(String::from),
    start: |requests, helper, timeout, execution| {
        let exec = hirsel_rt_host::host::embed_exec(requests, helper, timeout, execution)?;
        Ok(Installed::new(exec))
    },
};

/// Grant-gated startup operations supplied by the native archive emitter.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EmbedGrantOps {
    pub net: *const EmbedNetOps,
    pub secret: *const EmbedSecretOps,
    pub exec: *const EmbedExecOps,
    pub compiler: *const hirsel_rt_host::entry::CompilerOperations,
}

// SAFETY: `EmbedGrantOps` holds immutable pointers to static operation tables.
unsafe impl Send for EmbedGrantOps {}
unsafe impl Sync for EmbedGrantOps {}

impl EmbedGrantOps {
    #[cfg(any(test, feature = "embed-gate"))]
    pub const fn all() -> Self {
        Self::with_compiler(hirsel_rt_host::host::compiler::operations())
    }

    pub(super) const fn with_compiler(
        compiler: *const hirsel_rt_host::entry::CompilerOperations,
    ) -> Self {
        Self {
            net: &hirsel_embed_net_ops,
            secret: &hirsel_embed_secret_ops,
            exec: &hirsel_embed_exec_ops,
            compiler,
        }
    }
}
