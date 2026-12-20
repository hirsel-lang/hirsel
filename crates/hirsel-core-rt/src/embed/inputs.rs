//! Frame Pipe input views are borrowed only during synchronous start. The worker
//! owns the resulting buffers, grants and descriptors through guest teardown.
use super::{EmbedProgram, abi::*, grants::OpenedDir};
use hirsel_core_ids::{embed::ABI_VERSION, launch::GrantKind};
use hirsel_core_net::{EnvPatterns, EnvSnapshot};
use hirsel_rt_host::{env::Env, secret::Granted};
use hirsel_rt_kernel::provider::Buffer;
use std::{fs::File, io, os::fd::FromRawFd};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HirselEnvValue {
    pub name: HirselBytes,
    pub value: HirselBytes,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HirselSecretValue {
    pub parameter: HirselBytes,
    pub material: HirselBytes,
    pub uses: HirselBytes,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HirselDirHandle {
    pub parameter: HirselBytes,
    pub fd: i32,
    pub access: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HirselEmbedInputs {
    pub size: u32,
    pub abi: u32,
    pub argv: *const HirselBytes,
    pub argc: usize,
    pub env: *const HirselEnvValue,
    pub envc: usize,
    pub secrets: *const HirselSecretValue,
    pub secretc: usize,
    pub dirs: *const HirselDirHandle,
    pub dirc: usize,
}

#[derive(Debug)]
pub(crate) enum StartError {
    Status(HirselStatus),
    Refused(String),
}
impl From<String> for StartError {
    fn from(reason: String) -> Self {
        Self::Refused(reason)
    }
}
impl From<&str> for StartError {
    fn from(reason: &str) -> Self {
        Self::Refused(reason.into())
    }
}
impl From<std::collections::TryReserveError> for StartError {
    fn from(_: std::collections::TryReserveError) -> Self {
        Self::Status(HIRSEL_HOST_MEMORY)
    }
}

pub(super) fn vector<T>(count: usize) -> Result<Vec<T>, StartError> {
    let mut result = Vec::new();
    result.try_reserve_exact(count)?;
    Ok(result)
}
fn copy_name(name: &str) -> Result<String, StartError> {
    let mut owned = String::new();
    owned.try_reserve_exact(name.len())?;
    owned.push_str(name);
    Ok(owned)
}
pub(super) fn copy(bytes: &[u8]) -> Result<Vec<u8>, StartError> {
    let mut result = vector(bytes.len())?;
    result.extend_from_slice(bytes);
    Ok(result)
}

#[derive(Default)]
pub(crate) struct Inputs {
    _args: Vec<Vec<u8>>,
    pub views: Vec<Buffer>,
    pub env: Option<Box<Env>>,
    pub secrets: Vec<(usize, Granted)>,
    pub dirs: Vec<(usize, OpenedDir)>,
    pub charge: u64,
}

impl Inputs {
    pub(super) fn install_env(
        &self,
        program: &EmbedProgram,
        provider: *const hirsel_rt_kernel::provider::Provider,
        grants: &mut Vec<hirsel_rt_kernel::entry::Grant>,
    ) {
        if let Some(env) = &self.env {
            for _ in program.parameters.iter().filter(|r| r.is(GrantKind::Env)) {
                grants.push(hirsel_rt_kernel::entry::Grant {
                    kind: GrantKind::Env as u8,
                    provider,
                    handle: env.handle(),
                    terminal: false,
                });
            }
        }
    }
}

pub(crate) struct Budget(pub u64);
impl Budget {
    pub fn reserve(&mut self, n: usize, element: usize) -> Result<(), StartError> {
        self.0 = n
            .checked_mul(element)
            .and_then(|bytes| self.0.checked_sub(bytes as u64))
            .ok_or(StartError::Status(HIRSEL_TOO_LARGE))?;
        Ok(())
    }
}

unsafe fn rows<'a, T>(p: *const T, n: usize) -> Result<&'a [T], StartError> {
    if n == 0 {
        return Ok(&[]);
    }
    if p.is_null() || !p.is_aligned() {
        return Err(StartError::Status(HIRSEL_ABI_MISMATCH));
    }
    if n > isize::MAX as usize / size_of::<T>()
        || p.addr().checked_add(n * size_of::<T>()).is_none()
    {
        return Err(StartError::Status(HIRSEL_TOO_LARGE));
    }
    // SAFETY: the C caller supplies this many initialized, aligned elements through start.
    Ok(unsafe { std::slice::from_raw_parts(p, n) })
}

fn directory(fd: i32) -> io::Result<File> {
    // SAFETY: fcntl accepts any integer fd and returns a fresh descriptor or an error.
    let dup = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 0) };
    if dup < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the successful duplication transferred ownership to this call.
    let file = unsafe { File::from_raw_fd(dup) };
    if !file.metadata()?.is_dir() {
        return Err(io::Error::from_raw_os_error(libc::ENOTDIR));
    }
    Ok(file)
}

pub(super) struct InputRows<'a> {
    argv: &'a [HirselBytes],
    env: Option<&'a [HirselEnvValue]>,
    secrets: &'a [HirselSecretValue],
    dirs: &'a [HirselDirHandle],
    charge: u64,
}

impl<'a> InputRows<'a> {
    /// # Safety
    /// The caller keeps all arrays and nested byte spans live and immutable for 'a.
    pub unsafe fn read(
        inputs: *const HirselEmbedInputs,
        allowance: u64,
    ) -> Result<Self, StartError> {
        if inputs.is_null() {
            return Ok(Self {
                argv: &[],
                env: None,
                secrets: &[],
                dirs: &[],
                charge: 0,
            });
        }
        // SAFETY: the C caller supplies a readable size prefix and its stated extent.
        let raw = unsafe { read_sized_struct(inputs) }.map_err(StartError::Status)?;
        if raw.abi != ABI_VERSION {
            return Err(StartError::Status(HIRSEL_ABI_MISMATCH));
        }
        let mut budget = Budget(allowance);
        budget.reserve(raw.argc, size_of::<Vec<u8>>() + size_of::<Buffer>())?;
        if !raw.env.is_null() {
            budget.reserve(
                1,
                size_of::<Env>()
                    + size_of::<Vec<hirsel_rt_host::env::Entry>>()
                    + 2 * size_of::<usize>(),
            )?;
        }
        budget.reserve(
            raw.envc,
            size_of::<hirsel_rt_host::env::Entry>() + size_of::<String>(),
        )?;
        budget.reserve(
            raw.secretc,
            size_of::<(usize, Granted)>()
                + size_of::<hirsel_core_net::secret_aead::SecretBytes>()
                + 2 * size_of::<usize>(),
        )?;
        budget.reserve(raw.dirc, size_of::<(usize, OpenedDir)>() + size_of::<i32>())?;
        // SAFETY: row sizes fit, rows checks null/alignment and the caller pins storage.
        let (argv, env, secrets, dirs) = unsafe {
            (
                rows(raw.argv, raw.argc)?,
                rows(raw.env, raw.envc)?,
                rows(raw.secrets, raw.secretc)?,
                rows(raw.dirs, raw.dirc)?,
            )
        };
        let mut span = |b: HirselBytes, copies| {
            if b.ptr.is_null() && b.len != 0 {
                return Err(StartError::Status(HIRSEL_ABI_MISMATCH));
            }
            if b.len > isize::MAX as usize || b.ptr.addr().checked_add(b.len).is_none() {
                return Err(StartError::Status(HIRSEL_TOO_LARGE));
            }
            budget.reserve(b.len, copies)
        };
        for a in argv {
            span(*a, 1)?;
        }
        for e in env {
            span(e.name, 2)?;
            span(e.value, 1)?;
        }
        for s in secrets {
            span(s.material, 1)?;
            span(s.uses, 1)?;
            span(s.parameter, 1)?;
        }
        for d in dirs {
            span(d.parameter, 1)?;
        }
        for s in secrets {
            // SAFETY: the spans are checked above and all belong to this call.
            let uses = unsafe { s.uses.as_slice() }.map_err(StartError::Status)?;
            let uses =
                std::str::from_utf8(uses).map_err(|_| StartError::from("Invalid Secret policy"))?;
            budget.reserve(
                hirsel_core_net::SecretPolicy::pattern_slots(uses),
                size_of::<hirsel_core_net::Pattern>(),
            )?;
        }
        Ok(Self {
            argv,
            env: (!raw.env.is_null()).then_some(env),
            secrets,
            dirs,
            charge: allowance - budget.0,
        })
    }

    pub fn own(self, program: &EmbedProgram) -> Result<Inputs, StartError> {
        let Self {
            argv,
            env,
            secrets,
            dirs,
            charge,
        } = self;
        let bytes = |b: HirselBytes| {
            // SAFETY: caller storage lives through start and as_slice validates null/length.
            unsafe { b.as_slice() }.map_err(StartError::Status)
        };
        let text = |b| std::str::from_utf8(bytes(b)?).map_err(|_| StartError::from("InputUtf8"));
        let wants = |kind| program.parameters.iter().any(|r| r.is(kind));
        let slot = |name, kind| {
            program
                .parameters
                .iter()
                .zip(program.parameter_names)
                .find_map(|(r, &n)| (r.is(kind) && n == name).then_some(r.index))
                .ok_or_else(|| StartError::from("Undeclared input parameter"))
        };
        if !argv.is_empty() && !wants(GrantKind::Args) {
            return Err("GrantOutsideWants(Args)".into());
        }
        if env.is_some() && !wants(GrantKind::Env) {
            return Err("GrantOutsideWants(Env)".into());
        }
        let mut args = vector(argv.len())?;
        let mut views = vector(argv.len())?;
        for &arg in argv {
            let arg = text(arg)?;
            if arg.contains('\0') {
                return Err("Argument contains NUL".into());
            }
            let arg = copy(arg.as_bytes())?;
            views.push(Buffer {
                data: arg.as_ptr().cast_mut(),
                len: arg.len(),
                capacity: 0,
            });
            args.push(arg);
        }
        let env = if let Some(env) = env {
            let mut entries = vector(env.len())?;
            for e in env {
                let name = text(e.name)?;
                let value = bytes(e.value)?;
                if value.contains(&0) {
                    return Err("Invalid explicit Env entry".into());
                }
                entries.push((copy_name(name)?, copy(value)?));
            }
            entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            if entries.windows(2).any(|p| p[0].0 == p[1].0) {
                return Err("Duplicate Env name".into());
            }
            let mut names = vector(entries.len())?;
            for (name, _) in &entries {
                names.push(copy_name(name)?);
            }
            let patterns = EnvPatterns::explicit(names).ok_or("Invalid Env name")?;
            Some(Box::new(Env::new(EnvSnapshot { entries, patterns })?))
        } else {
            None
        };
        let mut material = vector(secrets.len())?;
        for s in secrets {
            let index = slot(text(s.parameter)?, GrantKind::Secret)?;
            if material.iter().any(|(i, _)| *i == index) {
                return Err("Duplicate Secret".into());
            }
            // SAFETY: compiler supplies immutable grant operation tables.
            let ops = unsafe { program.ops.secret.as_ref() }.ok_or("GrantOutsideWants(Secret)")?;
            material.push((
                index,
                (ops.material)(index, text(s.uses)?, bytes(s.material)?)?,
            ));
        }
        let mut pins = vector(dirs.len())?;
        for d in dirs {
            let name = text(d.parameter)?;
            let index = slot(name, GrantKind::Dir)?;
            if pins.iter().any(|(i, _)| *i == index) {
                return Err("Duplicate Dir".into());
            }
            let read_only = match d.access {
                1 => true,
                2 => false,
                _ => return Err("Invalid Dir access".into()),
            };
            let fd = directory(d.fd)
                .map_err(|e| format!("DirUnavailable({name}, {e})"))?
                .into();
            pins.push((
                index,
                OpenedDir {
                    spec: copy_name(name)?,
                    path: Default::default(),
                    fd,
                    read_only,
                },
            ));
        }
        Ok(Inputs {
            _args: args,
            views,
            env,
            secrets: material,
            dirs: pins,
            charge,
        })
    }
}
