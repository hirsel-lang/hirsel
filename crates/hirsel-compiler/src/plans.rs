//! The grant-free plan programs: `libexec/hirsel/hirsel-plans <plan>` answers
//! one request on standard input with its reply on standard output.
use crate::{Caps, PinnedWorker, Service, pinned::Pinned, worker};
use hirsel_config_schema::install_layout::{LIBEXEC, installed_toolchain_root};
use hirsel_core_ids::ContentHash;
use std::io::{self, Read};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;

/// The plans executable's file name in the toolchain's `libexec/hirsel`.
pub const WORKER_NAME: &str = "hirsel-plans";
/// The file beside it that pins its bytes under [`crate::WORKER_DIGEST_DOMAIN`].
pub const PIN_NAME: &str = "hirsel-plans.pin";

const CAPS: Caps = Caps {
    cpu_seconds: 120,
    memory_bytes: 4 << 30,
    wall_ms: 300_000,
    input_bytes: 256 << 20,
    output_bytes: 256 << 20,
    diagnostics_bytes: 64 << 10,
};

pub struct Plans {
    service: Service,
    _scratch: tempfile::TempDir,
}

impl Plans {
    /// The pinned plans at `worker`. Each run verifies the executable against
    /// its pin before it sends a byte, and refuses a missing or substituted one.
    pub fn new(worker: PinnedWorker) -> io::Result<Self> {
        let scratch = tempfile::Builder::new()
            .prefix("hirsel-plans-")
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
        service.plans = Some(Pinned::new(WORKER_NAME, worker));
        Ok(Self {
            service,
            _scratch: scratch,
        })
    }

    /// The plans installed with the `hirsel` at `compiler`: in `libexec/hirsel`
    /// of its toolchain root, or of its own directory when it is not installed.
    pub fn installed(compiler: &Path) -> io::Result<Self> {
        let root = installed_toolchain_root(compiler)?
            .or_else(|| compiler.parent())
            .ok_or_else(|| io::Error::other("hirsel has no directory"))?
            .join(LIBEXEC);
        Self::new(PinnedWorker {
            digest: read_pin(&root.join(PIN_NAME))?,
            path: root.join(WORKER_NAME),
        })
    }

    /// The reply of `plan` to `input`.
    pub fn run(&self, plan: &'static str, input: Vec<u8>) -> Result<Vec<u8>, String> {
        let reply = worker::run_module(
            &self.service,
            0,
            &AtomicBool::new(false),
            plan,
            CAPS,
            CAPS.diagnostics_bytes,
            move |out| std::io::Write::write_all(out, &input),
        )
        .map_err(|refusal| format!("{plan} plan: {refusal:?}"))?;
        if !reply.status.success() {
            return Err(format!(
                "{plan} plan ended with {}: {}",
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
