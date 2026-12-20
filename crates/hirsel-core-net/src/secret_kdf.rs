//! TLS-5 derivations shared by the native provider and the evaluator.
use crate::argon2id::{self, Error, Plan};
use crate::tls_kdf::{self, TlsHash};
use crate::{SecretPolicy, SecretUse};
use base64ct::{Base64, Encoding as _};
use md5::{Digest as _, Md5};
use ring::digest;
use std::mem::MaybeUninit;
use zeroize::{Zeroize as _, Zeroizing};

#[derive(Clone, Copy)]
pub enum DigestAlg {
    Md5 = 0,
    Sha256 = 1,
}

#[derive(Clone, Copy)]
pub enum Inner {
    Raw = 0,
    Base64 = 1,
}

pub enum Derivation {
    Tls13 {
        hash: TlsHash,
        step: tls_kdf::PskStep,
    },
    Hmac,
    Hkdf(u64),
    Digest {
        alg: DigestAlg,
        inner: Inner,
    },
    Argon2id {
        len: usize,
        cost: [u32; 3],
        plan: Plan,
    },
    /// `base64(prefix ++ parent ++ suffix)`, with padding. `affixes` is the
    /// length of the prefix and suffix together.
    Base64 {
        affixes: u64,
    },
}

/// The longest parent `derive_base64` encodes.
pub const BASE64_PARENT_MAX: usize = 2048;
/// The longest prefix and suffix together.
pub(crate) const BASE64_AFFIX_MAX: usize = 1024;
/// The longest child, which every child is charged as: a charge by the real
/// length would tell the parent's.
pub(crate) const BASE64_CHILD_MAX: usize = (BASE64_AFFIX_MAX + BASE64_PARENT_MAX) / 3 * 4;

impl Derivation {
    pub fn tls13(length: u64, step: u64, context: &[u8]) -> Option<Self> {
        let hash = match length {
            32 => TlsHash::Sha256,
            48 => TlsHash::Sha384,
            _ => return None,
        };
        let step = tls_kdf::PskStep::new(step, hash, context)?;
        Some(Self::Tls13 { hash, step })
    }

    pub fn digest(alg: u32, inner: u32, empty_affixes: bool) -> Option<Self> {
        let alg = match alg {
            0 => DigestAlg::Md5,
            1 => DigestAlg::Sha256,
            _ => return None,
        };
        let inner = match inner {
            0 => Inner::Raw,
            1 => Inner::Base64,
            _ => return None,
        };
        if empty_affixes && matches!((alg, inner), (DigestAlg::Sha256, Inner::Raw)) {
            return None;
        }
        Some(Self::Digest { alg, inner })
    }

    /// The requested policy of the child, if the parent's allows it.
    pub fn child(&self, parent: &SecretPolicy, requested: &str) -> Option<SecretPolicy> {
        match self {
            Self::Tls13 { hash, step } => step.child(*hash, parent, requested),
            Self::Base64 { affixes } => parent.encoded(requested, *affixes),
            Self::Hkdf(len) => {
                if !parent.uses().permits(SecretUse::KDF) {
                    return None;
                }
                let mask = crate::protected::requested_uses(requested.as_bytes()).ok()?;
                crate::protected::derived_policy(mask, *len)
            }
            Self::Digest { .. } => parent.derived(SecretUse::DIGEST, requested),
            _ => parent.derived(SecretUse::KDF, requested),
        }
    }

    pub fn base64(prefix_len: u64, suffix_len: u64) -> Option<Self> {
        let affixes = prefix_len.checked_add(suffix_len)?;
        (affixes <= BASE64_AFFIX_MAX as u64).then_some(Self::Base64 { affixes })
    }

    pub fn argon2id(cost: [u32; 3], len: u64, salt_len: u64) -> Option<Self> {
        if !argon2id::valid_input_lengths([0, salt_len, 0, 0]) {
            return None;
        }
        let [memory_kib, passes, lanes] = cost;
        let plan = Plan::new(memory_kib, passes, lanes, len).ok()?;
        Some(Self::Argon2id {
            len: len as usize,
            cost,
            plan,
        })
    }

    /// Child length, extra steps and working bytes.
    pub fn charges(&self) -> (u64, u64, u64) {
        match self {
            Self::Tls13 { hash, .. } => (hash.output_len() as u64, 0, 0),
            Self::Hmac => (32, 0, 0),
            Self::Hkdf(len) => (*len, 0, 0),
            Self::Digest { alg, .. } => match alg {
                DigestAlg::Md5 => (16, 0, 0),
                DigestAlg::Sha256 => (32, 0, 0),
            },
            Self::Argon2id { len, plan, .. } => (*len as u64, plan.steps(), plan.memory_bytes()),
            Self::Base64 { .. } => (BASE64_CHILD_MAX as u64, 0, 0),
        }
    }

    /// Run only after admission, with output held in zeroizing host storage.
    pub fn derive(
        self,
        parent: &[u8],
        salt_or_prefix: &[u8],
        info_or_data: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        match self {
            Self::Tls13 { hash, step } => {
                step.derive(hash, parent, info_or_data).ok_or(Error::Params)
            }
            Self::Hkdf(len) => {
                if !(1..=255 * 32).contains(&len) {
                    return Err(Error::Params);
                }
                let mut out = Zeroizing::new(vec![0; len as usize]);
                tls_kdf::hkdf(
                    TlsHash::Sha256,
                    salt_or_prefix,
                    parent,
                    &[info_or_data],
                    &mut out,
                )
                .map_err(|_| Error::Params)?;
                Ok(out)
            }
            Self::Hmac => Ok(crate::secret_grant::derive_hmac_sha256(
                parent,
                salt_or_prefix,
                info_or_data,
            )),
            Self::Digest { alg, inner } => Ok(derive_digest(
                alg,
                inner,
                salt_or_prefix,
                parent,
                info_or_data,
            )),
            Self::Argon2id { len, plan, .. } => {
                if !argon2id::valid_input_lengths([
                    parent.len() as u64,
                    salt_or_prefix.len() as u64,
                    0,
                    0,
                ]) {
                    return Err(Error::Params);
                }
                let mut out = Zeroizing::new(Vec::new());
                out.try_reserve_exact(len).map_err(|_| Error::HostMemory)?;
                out.resize(len, 0);
                plan.hash(parent, salt_or_prefix, &[], &[], &mut out)?;
                Ok(out)
            }
            Self::Base64 { .. } => {
                if parent.len() > BASE64_PARENT_MAX {
                    return Err(Error::Params);
                }
                let mut plain =
                    Zeroizing::new(Vec::with_capacity(BASE64_AFFIX_MAX + BASE64_PARENT_MAX));
                plain.extend_from_slice(salt_or_prefix);
                plain.extend_from_slice(parent);
                plain.extend_from_slice(info_or_data);
                let mut out = Zeroizing::new(vec![0; Base64::encoded_len(&plain)]);
                Base64::encode(&plain, &mut out).expect("an exact Base64 buffer");
                Ok(out)
            }
        }
    }
}

fn derive_digest(
    alg: DigestAlg,
    inner: Inner,
    prefix: &[u8],
    parent: &[u8],
    suffix: &[u8],
) -> Zeroizing<Vec<u8>> {
    let feed = |update: &mut dyn FnMut(&[u8])| {
        update(prefix);
        match inner {
            Inner::Raw => update(parent),
            Inner::Base64 => {
                let mut encoded = Zeroizing::new([0; 1024]);
                // Only the final chunk can need padding.
                for chunk in parent.chunks(768) {
                    let text = Base64::encode(chunk, encoded.as_mut()).unwrap();
                    update(text.as_bytes());
                }
            }
        }
        update(suffix);
    };
    match alg {
        DigestAlg::Md5 => {
            let mut hash = Md5::new();
            feed(&mut |bytes| hash.update(bytes));
            let mut derived = hash.finalize();
            let out = Zeroizing::new(derived.to_vec());
            derived.as_mut_slice().zeroize();
            out
        }
        DigestAlg::Sha256 => Zeroizing::new(sha256_wiped(feed).to_vec()),
    }
}

/// SHA-256 of the pieces `feed` passes, through ring with its context and digest held in
/// [`Wiped`]: ring zeroes neither its pending block nor its output.
pub(crate) fn sha256_wiped(feed: impl FnOnce(&mut dyn FnMut(&[u8]))) -> Zeroizing<[u8; 32]> {
    let mut hash = Wiped::new(digest::Context::new(&digest::SHA256));
    feed(&mut |bytes| hash.get_mut().update(bytes));
    let derived = Wiped::new(hash.read().finish());
    let mut out = Zeroizing::new([0; 32]);
    out.copy_from_slice(derived.get().as_ref());
    out
}

/// A value without drop glue whose bytes are zeroed when the holder drops, for ring's
/// plain `Copy`/`Clone` hash states, keys and outputs.
pub(crate) struct Wiped<T>(MaybeUninit<T>);

impl<T> Wiped<T> {
    pub(crate) fn new(value: T) -> Self {
        const { assert!(!std::mem::needs_drop::<T>()) };
        Self(MaybeUninit::new(value))
    }

    pub(crate) fn get(&self) -> &T {
        // SAFETY: initialised in `new`; only `drop` clears it.
        unsafe { self.0.assume_init_ref() }
    }

    pub(crate) fn get_mut(&mut self) -> &mut T {
        // SAFETY: as in `get`.
        unsafe { self.0.assume_init_mut() }
    }

    /// A bitwise copy for a consuming call; the held bytes are still wiped on drop.
    pub(crate) fn read(&self) -> T {
        // SAFETY: as in `get`; `T` has no drop glue, so the copy and the original never
        // both release anything.
        unsafe { self.0.assume_init_read() }
    }
}

impl<T> Drop for Wiped<T> {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}
