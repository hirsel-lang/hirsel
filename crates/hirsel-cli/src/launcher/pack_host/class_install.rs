//! One-shot native class Install. The launcher owns the request and answer
//! descriptors for one child, outside its application's grant table.
use super::{BAND_BYTES, Error, INSTALLED_BYTES, hash, path, serving_launch, text};
use crate::launcher::{
    places::install_reply,
    session::{InstallKind, Launch, MAX_FRAME, Mode, Reader, Status, Wire, Writer, malformed},
    spawn::layout::{Destination, PackedInstall},
};
use hirsel_core_driver::{code_store::CodeStore, native::recipe_build::read_packed_launch};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_rt_host::{
    entry::{ExecutionGrants, take_inherited},
    runner_bindings::{ClassInstall, ClassInstallInput},
};
use hirsel_rt_kernel::{process::Entry, run_stop::Execution, units::HostPool};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{Arc, mpsc},
};

// HostReply::InstallRefused(InstallPredecessor) includes a 32-byte binding.
pub(in crate::launcher) const REPLY_MAX: usize = 44;

pub(in crate::launcher) struct Request {
    pub(in crate::launcher) parent: u32,
    pub(in crate::launcher) launch: Launch,
    pub(in crate::launcher) code: PathBuf,
    pub(in crate::launcher) root: ContentHash,
    pub(in crate::launcher) digest: ContentHash,
    pub(in crate::launcher) n_place: u64,
    pub(in crate::launcher) seed: bool,
}

impl Wire for Request {
    fn put(&self, w: &mut Writer) {
        w.u32(self.parent);
        self.launch.put(w);
        w.bytes(text(&self.code));
        w.bytes(&self.root.0);
        w.bytes(&self.digest.0);
        w.u64(self.n_place);
        w.bool(self.seed);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            parent: r.u32()?,
            launch: Launch::get(r)?,
            code: path(r)?,
            root: ContentHash(hash(r)?),
            digest: ContentHash(hash(r)?),
            n_place: r.u64()?,
            seed: r.bool()?,
        })
    }
}

#[doc(hidden)]
/// # Safety
/// Enter only from helper main, with the launcher-transferred slots still unowned.
pub unsafe fn install_packed_class(compiler: CompilerIdentity) -> i32 {
    match run(compiler) {
        Ok(status) => i32::from(status),
        Err(error) => {
            eprintln!("hirsel pack host --class-install: {error}");
            70
        }
    }
}

fn run(compiler: CompilerIdentity) -> Result<u8, Error> {
    let fd = |slot: PackedInstall| take_inherited(slot.number());
    let mut raw = Vec::new();
    File::from(fd(PackedInstall::Request)?)
        .take(MAX_FRAME as u64 + 1)
        .read_to_end(&mut raw)?;
    if raw.len() > MAX_FRAME {
        return Err(malformed("oversized class Install request").into());
    }
    let Request {
        parent,
        launch,
        code,
        root,
        digest,
        n_place,
        seed,
    } = Request::decode(&raw)?;
    hirsel_rt_kernel::host::sys::exit_with_parent(i32::try_from(parent)?)?;
    let Mode::Install(
        generation,
        InstallKind::Class {
            activation,
            store,
            binding,
            candidate,
            ..
        },
        claim,
    ) = launch.mode
    else {
        return Err(malformed("expected class Install").into());
    };
    if generation == 0 || activation == 0 || launch.recording.is_some() || !launch.args.is_empty() {
        return Err(malformed("invalid class Install launch").into());
    }
    let predecessor_binding = ContentHash(
        binding
            .try_into()
            .map_err(|_| malformed("class Install predecessor binding"))?,
    );
    let candidate_binding = ContentHash(
        candidate
            .try_into()
            .map_err(|_| malformed("class Install candidate binding"))?,
    );

    let (recipe, plan) = read_packed_launch(&CodeStore::new(code), root, compiler)?;
    let mut bytes = Vec::new();
    let mut module = File::from(fd(PackedInstall::Module)?);
    module.read_to_end(&mut bytes)?;
    let installer = hirsel_pack::start_serving(hirsel_pack::config(
        0,
        hirsel_mod::Mask::PROVIDER,
        BAND_BYTES,
        INSTALLED_BYTES,
        hirsel_compiler::DEFAULT_RETIRED_BYTES,
    ))
    .map_err(|error| format!("start_serving: {error:?}"))?;
    let installed = installer
        .install_place(&recipe, &bytes, digest)
        .map_err(|error| format!("install: {error:?}"))?;
    drop(bytes);
    let handle = hirsel_pack::loader_handle(installer.loader()).ok_or("missing serving pool")?;
    let execution = Arc::new(Execution::in_pool(handle).ok_or("missing Install Execution")?);
    let metadata = serving_launch(&recipe, digest.0, &plan.target, n_place);
    let input = ClassInstallInput {
        digest,
        factory_revision: recipe.factory.revision,
        target: plan.target.clone(),
        allowance: n_place,
        generation,
        store_id: store,
        claim,
        predecessor_activation: activation,
        predecessor_binding,
        candidate_binding,
    };
    let answer = ClassInstall::bind(&execution, input, REPLY_MAX)?;
    let seed = seed
        .then(|| fd(PackedInstall::Seed).map(UnixStream::from))
        .transpose()?;
    let grants =
        ExecutionGrants::open_class_install(&plan, metadata, fd(PackedInstall::Store)?, seed)
            .map_err(|error| format!("grants: {error:?}"))?;
    let mut output = File::from(fd(PackedInstall::Answer)?);
    let config = grants.config();
    let status = HostPool::scope(1, plan.root_limit, |pool| -> Result<u8, Error> {
        let (retired, status) = mpsc::channel();
        // SAFETY: role 5 fixes the process entry ABI. The installation and grants
        // outlive the pool, which joins the root and every Unit before returning.
        unsafe {
            let entry = std::mem::transmute::<usize, Entry>(installed.class_install());
            pool.admit_entry(execution.clone(), config, entry, move |_, result| {
                let _ = retired.send(result);
            })?;
        }
        status
            .recv()?
            .map_err(|why| format!("Install ended: {why:?}").into())
    })??;
    let payload = answer
        .answer()
        .ok_or("Install ended without a Runner answer")?;
    let reply = install_reply(payload, Status::Code(i32::from(status)), None)
        .ok_or("invalid Runner Install answer or exit status")?;
    if matches!(reply, super::super::session::HostReply::Installed(at, false) if at <= activation) {
        return Err("Install answer did not advance the activation".into());
    }
    drop(grants);
    output.write_all(payload)?;
    Ok(status)
}
