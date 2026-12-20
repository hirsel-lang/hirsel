//! The grant-free plan programs: `libexec/hirsel/hirsel-plans <plan>` answers
//! one request on standard input with its reply on standard output.
use crate::{Caps, PinnedWorker, Service, pinned::Pinned, worker};
use hirsel_config_schema::install_layout::{LIBEXEC, installed_toolchain_root};
use hirsel_core_ids::ContentHash;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;

/// The plans executable's file name in the toolchain's `libexec/hirsel`.
pub const WORKER_NAME: &str = "hirsel-plans";
/// The file beside it that pins its bytes under [`crate::WORKER_DIGEST_DOMAIN`].
pub const PIN_NAME: &str = "hirsel-plans.pin";
/// The packed Place tool beside the plans: `hirsel-packed-place <verb>` answers one
/// std codec request on standard input with one reply on standard output.
pub const PACKED_PLACE_NAME: &str = "hirsel-packed-place";
/// The file beside it that pins its bytes.
pub const PACKED_PLACE_PIN_NAME: &str = "hirsel-packed-place.pin";

const CAPS: Caps = Caps {
    cpu_seconds: 120,
    memory_bytes: 4 << 30,
    wall_ms: 300_000,
    input_bytes: 256 << 20,
    output_bytes: 256 << 20,
    diagnostics_bytes: 64 << 10,
};

pub struct Plans {
    name: &'static str,
    service: Service,
    _scratch: tempfile::TempDir,
}

impl Plans {
    /// The pinned plans at `worker`. Each run verifies the executable against
    /// its pin before it sends a byte, and refuses a missing or substituted one.
    pub fn new(worker: PinnedWorker) -> io::Result<Self> {
        Self::named(WORKER_NAME, worker)
    }

    fn named(name: &'static str, worker: PinnedWorker) -> io::Result<Self> {
        let scratch = tempfile::Builder::new()
            .prefix(&format!("{name}-"))
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir()?;
        let mut service = Service::new(
            worker.path.clone(),
            scratch.path().into(),
            CAPS,
            usize::MAX,
            0,
            u64::MAX,
        );
        service.plans = Some(Pinned::new(name, worker));
        Ok(Self {
            name,
            service,
            _scratch: scratch,
        })
    }

    /// The plans installed with the `hirsel` at `compiler`: in `libexec/hirsel`
    /// of its toolchain root, or of its own directory when it is not installed.
    pub fn installed(compiler: &Path) -> io::Result<Self> {
        Self::installed_as(compiler, WORKER_NAME, PIN_NAME)
    }

    /// The packed Place tool installed with the `hirsel` at `compiler`, found as
    /// [`Plans::installed`] finds the plans.
    pub fn packed_place(compiler: &Path) -> io::Result<Self> {
        Self::installed_as(compiler, PACKED_PLACE_NAME, PACKED_PLACE_PIN_NAME)
    }

    fn installed_as(compiler: &Path, name: &'static str, pin: &str) -> io::Result<Self> {
        let root = installed_toolchain_root(compiler)?
            .or_else(|| compiler.parent())
            .ok_or_else(|| io::Error::other("hirsel has no directory"))?
            .join(LIBEXEC);
        Self::named(
            name,
            PinnedWorker {
                digest: read_pin(&root.join(pin))?,
                path: root.join(name),
            },
        )
    }

    /// The reply of `plan` to `input`.
    pub fn run(&self, plan: &'static str, input: Vec<u8>) -> Result<Vec<u8>, String> {
        self.run_with(plan, &[], input)
    }

    /// The reply of `plan`, given the arguments `extra` after it, to `input`.
    pub fn run_with(
        &self,
        plan: &'static str,
        extra: &[&str],
        input: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.run_streaming(plan, extra, move |out| out.write_all(&input))
    }

    /// The reply of `plan`, given the arguments `extra` after it, streaming its
    /// standard input directly into the worker pipe without double-buffering.
    pub fn run_streaming(
        &self,
        plan: &'static str,
        extra: &[&str],
        write: impl FnOnce(&mut dyn std::io::Write) -> io::Result<()> + Send,
    ) -> Result<Vec<u8>, String> {
        let reply = worker::run_module_with(
            &self.service,
            0,
            &AtomicBool::new(false),
            plan,
            extra,
            CAPS,
            CAPS.diagnostics_bytes,
            move |out| write(out),
        )
        .map_err(|refusal| format!("{} {plan}: {refusal:?}", self.name))?;
        if !reply.status.success() {
            return Err(format!(
                "{} {plan} ended with {}: {}",
                self.name,
                reply.status,
                String::from_utf8_lossy(&reply.diagnostics)
            ));
        }
        Ok(reply.bytes)
    }
}

fn read_pin(path: &Path) -> io::Result<ContentHash> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    let mut digest = [0; 32];
    file.read_exact(&mut digest)?;
    if digest == [0; 32] || file.read(&mut [0])? != 0 {
        return Err(io::Error::other(format!("invalid pin {}", path.display())));
    }
    Ok(ContentHash(digest))
}

static INSTALLED: OnceLock<Result<Plans, String>> = OnceLock::new();

/// Serve [`run`] with `plans`, unless a run already resolved its plans.
pub fn install(plans: Plans) {
    let _ = INSTALLED.set(Ok(plans));
}

/// The reply of `plan` to `input` from the plans installed with this `hirsel`.
pub fn run(plan: &'static str, input: Vec<u8>) -> Result<Vec<u8>, String> {
    INSTALLED
        .get_or_init(|| {
            let compiler = std::env::current_exe().map_err(|error| error.to_string())?;
            Plans::installed(&compiler).map_err(|error| format!("{WORKER_NAME}: {error}"))
        })
        .as_ref()
        .map_err(Clone::clone)?
        .run(plan, input)
}

static PACKED_PLACE: OnceLock<Result<Plans, String>> = OnceLock::new();

/// Serve [`packed_place`] with `tool`, unless a run already resolved it.
pub fn install_packed_place(tool: Plans) {
    let _ = PACKED_PLACE.set(Ok(tool));
}

/// The reply of `hirsel-packed-place <verb>` to `input`, from the tool installed
/// with this `hirsel`.
pub fn packed_place(verb: &'static str, input: Vec<u8>) -> Result<Vec<u8>, String> {
    packed_place_with(verb, &[], input)
}

/// [`packed_place`] with the arguments `extra` after `verb`, as in
/// `describe-packed --preview`.
pub fn packed_place_with(
    verb: &'static str,
    extra: &[&str],
    input: Vec<u8>,
) -> Result<Vec<u8>, String> {
    packed_place_stream(verb, extra, move |out| out.write_all(&input))
}

/// Streaming variant of [`packed_place_with`] that writes directly to the child stdin pipe.
pub fn packed_place_stream(
    verb: &'static str,
    extra: &[&str],
    write: impl FnOnce(&mut dyn std::io::Write) -> io::Result<()> + Send,
) -> Result<Vec<u8>, String> {
    PACKED_PLACE
        .get_or_init(|| {
            let compiler = std::env::current_exe().map_err(|error| error.to_string())?;
            Plans::packed_place(&compiler).map_err(|error| format!("{PACKED_PLACE_NAME}: {error}"))
        })
        .as_ref()
        .map_err(Clone::clone)?
        .run_streaming(verb, extra, write)
}
