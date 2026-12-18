//! Private standalone kit composed on x86-64 Linux for a named Linux output
//! target. Pin trusted build outputs once and keep the edge outside the
//! writable prefix used for composition and reads.
use hirsel_cli_launcher::native_kit::installed::{self, KitRequest, KitSource};
use hirsel_core_ids::hex;
use hirsel_core_layout::Target;
use hirsel_rt_host::native_kit::{
    BuildEdge, Digest, Kit, KitInput, KitPin, Role, Side, digest, inventory::KitFiles,
    operation_table,
};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;

hirsel_guard::install!();

const ROLE: Role = Role::DirectLayout { standalone: true };
const HOST: Target = Target::X86_64Linux;
const USAGE: &str =
    "direct-kit OUTPUT pin INPUTS | OUTPUT compose ROOT EDGE INPUTS | OUTPUT shell ROOT EDGE
OUTPUT = x86_64-unknown-linux-gnu | aarch64-unknown-linux-gnu
INPUTS = PRODUCER_ORIGIN TARGET_ORIGIN KERNEL PROVIDER SUPERVISOR LOADER TARGET_PROVIDER SHELL";

fn hash(text: &str) -> io::Result<Digest> {
    hex::decode_lower_32(text).ok_or_else(|| io::Error::other("expected lowercase SHA-256"))
}

fn output(text: &OsString) -> io::Result<Target> {
    let target = Target::from_triple(text.to_str().unwrap_or_default())
        .ok_or_else(|| io::Error::other(USAGE))?;
    match target {
        Target::X86_64Linux | Target::Aarch64Linux => Ok(target),
        Target::Aarch64Darwin | Target::Aarch64Ios | Target::Aarch64IosSim => {
            Err(io::Error::other(USAGE))
        }
    }
}

fn edge(text: &str, output: Target) -> io::Result<BuildEdge> {
    let parts: Vec<_> = text.split(':').collect();
    let [p, pi, t, ti] = parts.as_slice() else {
        return Err(io::Error::other("invalid standalone edge"));
    };
    let pin = |side, target, origin, inventory| KitPin {
        origin,
        inventory,
        abi: digest(&operation_table(&[ROLE.operation()])),
        target,
        role: ROLE,
        grants: ROLE.authority(side),
    };
    Ok(BuildEdge {
        producer: pin(Side::Producer, HOST, hash(p)?, hash(pi)?),
        target: Some(pin(Side::Target, output, hash(t)?, hash(ti)?)),
    })
}

struct Supply {
    files: KitFiles,
    kit: Kit,
}

impl Supply {
    fn new<const N: usize>(
        side: Side,
        target: Target,
        origin: &OsString,
        paths: [(KitInput, &OsString); N],
    ) -> io::Result<Self> {
        let files = KitFiles {
            target,
            inputs: paths.map(|(input, path)| (input, path.into())).into(),
        };
        let kit = files
            .inventory(
                side,
                hash(origin.to_str().unwrap_or_default())?,
                operation_table(&[ROLE.operation()]),
                [(ROLE, ROLE.authority(side))].into(),
            )
            .map_err(|error| io::Error::other(format!("{side:?} inventory refused: {error:?}")))?;
        Ok(Self { files, kit })
    }

    fn source(&self) -> KitSource<'_> {
        KitSource {
            files: &self.files,
            kit: &self.kit,
        }
    }
}

fn inputs(args: &[OsString], output: Target) -> io::Result<(Supply, Supply)> {
    use KitInput::*;
    let [
        p,
        t,
        kernel,
        provider,
        supervisor,
        loader,
        target_provider,
        shell,
    ] = args
    else {
        return Err(io::Error::other(USAGE));
    };
    Ok((
        Supply::new(
            Side::Producer,
            HOST,
            p,
            [
                (Kernel, kernel),
                (Provider, provider),
                (Supervisor, supervisor),
                (Loader, loader),
            ],
        )?,
        Supply::new(
            Side::Target,
            output,
            t,
            [(Provider, target_provider), (TargetShell, shell)],
        )?,
    ))
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [target, args @ ..] = args.as_slice() else {
        return Err(io::Error::other(USAGE));
    };
    let output = output(target)?;
    match args {
        [cmd, files @ ..] if cmd == "pin" => {
            let (p, t) = inputs(files, output)?;
            writeln!(
                io::stdout().lock(),
                "{}:{}:{}:{}",
                hex::encode(&p.kit.origin),
                hex::encode(&p.kit.inventory_digest()),
                hex::encode(&t.kit.origin),
                hex::encode(&t.kit.inventory_digest())
            )
        }
        [cmd, root, pins, files @ ..] => {
            let request = KitRequest {
                role: ROLE,
                host: HOST,
                output,
                edge: &edge(pins.to_str().unwrap_or_default(), output)?,
            };
            let root = Path::new(root);
            if cmd == "compose" {
                let (p, t) = inputs(files, output)?;
                installed::compose(root, request, p.source(), Some(t.source()))
            } else if cmd == "shell" && files.is_empty() {
                let shell = installed::read(root, request)?
                    .shell
                    .ok_or_else(|| io::Error::other("missing target shell"))?;
                io::stdout().lock().write_all(&shell)
            } else {
                Err(io::Error::other(USAGE))
            }
        }
        _ => Err(io::Error::other(USAGE)),
    }
}
