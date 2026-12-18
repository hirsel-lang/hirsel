use super::{
    Granted, append, failure, hirsel_core_capability_handle, hirsel_core_capability_provider, spare,
};
use crate::secret::intake::{Published, Role, admit, stage};
use hirsel_core_net::protected::kit;
use hirsel_rt_kernel::{
    Context,
    host::clock,
    provider::{Buffer, Outcome, os_epoch},
};
use std::sync::MutexGuard;
use zeroize::Zeroizing;

const SOURCE: &str =
    "f7ea42998b1b47d2bed8211519755a4420cd4f05702fe8a6f9196da31dbe37d7:source:validate_reply";
const ACCESS: &str =
    "d0ccaa295eb6e351ac0401d5cab7d727883e7c69d9bee2e264e603f5ac130568:access:use_access";
const REFRESH: &str =
    "eca2d4acad9a94bf205d4f7c7985011e03e93856148511781bc53980b7264587:refresh:renew";
const ACCESS_REF: &str =
    "d0ccaa295eb6e351ac0401d5cab7d727883e7c69d9bee2e264e603f5ac130568:reference:access_reference";
const REFRESH_REF: &str =
    "eca2d4acad9a94bf205d4f7c7985011e03e93856148511781bc53980b7264587:reference:refresh_reference";
const ACCOUNT: u64 = 7;
const PAYER: u64 = 11;
const SCOPE: u64 = 1;
const LIFETIME_MS: u64 = 30_000;
const HEADER: usize = 104;
const REPLY: usize = HEADER + 64;

fn refused() -> Outcome {
    failure(1, 0, 0, 0)
}
fn uncertain() -> Outcome {
    failure(2, 0, 0, 0)
}
fn expired() -> Outcome {
    failure(3, 0, 0, 0)
}

#[derive(Clone, Copy)]
pub(super) struct Issue {
    generation: u64,
    attempt: u64,
    issued_ms: u64,
    expires_ms: u64,
}

impl Issue {
    fn header(self) -> [u8; HEADER] {
        let mut bytes = [0; HEADER];
        let fields = [
            u64::from_le_bytes(*b"HIRCRE01"),
            101,
            103,
            self.generation,
            self.attempt,
            self.issued_ms,
            self.generation,
            ACCOUNT,
            PAYER,
            SCOPE,
            self.expires_ms,
            self.generation,
            self.attempt,
        ];
        for (out, field) in bytes.chunks_exact_mut(8).zip(fields) {
            out.copy_from_slice(&field.to_le_bytes());
        }
        bytes
    }

    fn credential(self, role: Role) -> Zeroizing<Vec<u8>> {
        let mut value = Zeroizing::new(Vec::with_capacity(32));
        value.extend_from_slice(match role {
            Role::Access => b"ACCESS01",
            Role::Refresh => b"RENEWAL1",
        });
        value.extend_from_slice(&self.generation.to_le_bytes());
        value.extend_from_slice(&self.attempt.to_le_bytes());
        value.extend_from_slice(&self.issued_ms.to_le_bytes());
        value
    }

    fn reply(self) -> Zeroizing<Vec<u8>> {
        let mut frame = Zeroizing::new(Vec::with_capacity(REPLY));
        frame.extend_from_slice(&self.header());
        frame.extend_from_slice(&self.credential(Role::Access));
        frame.extend_from_slice(&self.credential(Role::Refresh));
        frame
    }
}

#[derive(Default)]
pub(super) enum Issuer {
    #[default]
    Fresh,
    Pending(Issue),
    Live(Issue, Published),
    Closed,
}

impl Issuer {
    fn issue(&mut self, generation: u64, attempt: u64, now: u64) -> Result<Issue, Outcome> {
        match self {
            Self::Fresh if generation == 0 && attempt == 0 => (),
            Self::Live(current, _)
                if current.generation == generation
                    && attempt > current.attempt
                    && now >= current.issued_ms =>
            {
                ()
            }
            Self::Pending(_) | Self::Closed => return Err(uncertain()),
            _ => return Err(refused()),
        }
        let issue = Issue {
            issued_ms: now,
            generation: generation.checked_add(1).ok_or_else(refused)?,
            attempt,
            expires_ms: now.checked_add(LIFETIME_MS).ok_or_else(refused)?,
        };
        // A lost response must never make the predecessor usable again.
        *self = Self::Pending(issue);
        Ok(issue)
    }

    fn authorize(
        &self,
        call: &Call,
        key: u64,
        generation: u64,
        role: Role,
        now: u64,
    ) -> Result<Issue, Outcome> {
        let Self::Live(current, published) = self else {
            return Err(if matches!(self, Self::Pending(_) | Self::Closed) {
                uncertain()
            } else {
                refused()
            });
        };
        if now < current.issued_ms
            || !unsafe { published.permits(call.context, ACCOUNT, generation, role, key) }
        {
            return Err(refused());
        }
        if matches!(role, Role::Access) && now >= current.expires_ms {
            return Err(expired());
        }
        Ok(*current)
    }
}

struct Call {
    context: *mut Context,
    until: Option<u64>,
}

impl Call {
    fn now(&self) -> Result<u64, Outcome> {
        unsafe { admit(self.context)? };
        if let Some(at) = self.until
            && clock::monotonic_ns().ok_or_else(refused)? >= at
        {
            return Err(refused());
        }
        clock::wall_ms().ok_or_else(refused)
    }

    unsafe fn open<'a>(
        context: *mut Context,
        cred: u64,
        kind: u8,
        clock: u64,
        at: u64,
    ) -> Result<(Self, MutexGuard<'a, Issuer>), Outcome> {
        unsafe { admit(context)? };
        let until = match kind {
            0 => None,
            1 => {
                let provider = unsafe { &*hirsel_core_capability_provider(context, clock) };
                Some(
                    os_epoch(provider)
                        .and_then(|epoch| epoch.checked_add(at))
                        .ok_or_else(refused)?,
                )
            }
            _ => return Err(refused()),
        };
        let grant =
            unsafe { (hirsel_core_capability_handle(context, cred) as *const Granted).as_ref() }
                .ok_or_else(refused)?;
        let issuer = grant
            .issuer
            .as_ref()
            .ok_or_else(refused)?
            .lock()
            .map_err(|_| refused())?;
        Ok((Self { context, until }, issuer))
    }
}

fn handle(result: Result<u64, Outcome>) -> Outcome {
    match result {
        Ok(value) => Outcome {
            value,
            ..Outcome::default()
        },
        Err(error) => error,
    }
}

/// # Safety
/// The checked issuer wrapper pins its Cred, key and optional Clock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_cred_reference(
    context: *mut Context,
    cred: u64,
    key: u64,
    generation: u64,
    role: u8,
    kind: u8,
    clock: u64,
    at: u64,
    _site: u64,
) -> Outcome {
    handle((|| {
        let (call, issuer) = unsafe { Call::open(context, cred, kind, clock, at)? };
        let (role, right) = match role {
            1 => (Role::Access, ACCESS_REF),
            2 => (Role::Refresh, REFRESH_REF),
            _ => return Err(refused()),
        };
        let issue = issuer.authorize(&call, key, generation, role, call.now()?)?;
        unsafe { stage(context, issue.credential(role), right) }
    })())
}

/// # Safety
/// Only the checked wrapper may issue, after matching the predecessor for renewal.
/// Its expectation buffer is exclusively borrowed for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_cred_begin(
    context: *mut Context,
    cred: u64,
    generation: u64,
    attempt: u64,
    expected: *mut Buffer,
    kind: u8,
    clock: u64,
    at: u64,
    _site: u64,
) -> Outcome {
    handle((|| {
        let (call, mut issuer) = unsafe { Call::open(context, cred, kind, clock, at)? };
        let expected = unsafe { &mut *expected };
        if expected.len != 0 || spare(expected) < HEADER {
            return Err(refused());
        }
        let table = kit().ok_or_else(refused)?;
        for (right, len) in [
            (SOURCE, REPLY),
            (ACCESS, 32),
            (ACCESS_REF, 32),
            (REFRESH, 32),
            (REFRESH_REF, 32),
        ] {
            if !table
                .parse_rights(right)
                .is_some_and(|p| p.child_bytes(len))
            {
                return Err(refused());
            }
        }
        let issue = issuer.issue(generation, attempt, call.now()?)?;
        let header = issue.header();
        let reply = unsafe { stage(context, issue.reply(), SOURCE) }.map_err(|err| {
            *issuer = Issuer::Closed;
            if err.status != 0 { err } else { uncertain() }
        })?;
        unsafe { append(expected, &header) };
        Ok(reply)
    })())
}

/// # Safety
/// The two fresh children are held privately by the same checked invocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_cred_commit(
    context: *mut Context,
    cred: u64,
    access: u64,
    refresh: u64,
    generation: u64,
    attempt: u64,
    kind: u8,
    clock: u64,
    at: u64,
    _site: u64,
) -> Outcome {
    handle(
        (|| {
            let (call, mut issuer) = unsafe { Call::open(context, cred, kind, clock, at)? };
            let Issuer::Pending(issue) = *issuer else {
                return Err(refused());
            };
            *issuer = Issuer::Closed;
            if generation != issue.generation || attempt != issue.attempt {
                return Err(refused());
            }
            let published = unsafe {
                Published::bind(
                    context,
                    ACCOUNT,
                    generation,
                    [access, refresh],
                    [ACCESS, REFRESH],
                )?
            };
            let now = call.now()?;
            if now < issue.issued_ms || now >= issue.expires_ms {
                return Err(uncertain());
            }
            *issuer = Issuer::Live(issue, published);
            Ok(0)
        })()
        .map_err(|err| if err.status != 0 { err } else { uncertain() }),
    )
}

/// # Safety
/// The checked access wrapper pins the same handle it verified against the issuer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_cred_use_checked(
    context: *mut Context,
    cred: u64,
    key: u64,
    generation: u64,
    kind: u8,
    clock: u64,
    at: u64,
    _site: u64,
) -> Outcome {
    handle((|| {
        let (call, issuer) = unsafe { Call::open(context, cred, kind, clock, at)? };
        issuer.authorize(&call, key, generation, Role::Access, call.now()?)?;
        Ok(0)
    })())
}
