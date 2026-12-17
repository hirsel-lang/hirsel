//! Private x86-64 Linux standalone kit. Pin trusted build outputs once and
//! keep the edge outside the writable prefix used for composition and reads.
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
const X86: Target = Target::X86_64Linux;
const USAGE: &str = "direct-kit pin INPUTS | compose ROOT EDGE INPUTS | shell ROOT EDGE
INPUTS = PRODUCER_ORIGIN TARGET_ORIGIN KERNEL PROVIDER SUPERVISOR LOADER TARGET_PROVIDER SHELL";

fn hash(text: &str) -> io::Result<Digest> {
    hex::decode_lower_32(text).ok_or_else(|| io::Error::other("expected lowercase SHA-256"))
}

fn edge(text: &str) -> io::Result<BuildEdge> {
    let parts: Vec<_> = text.split(':').collect();
    let [p, pi, t, ti] = parts.as_slice() else {
        return Err(io::Error::other("invalid standalone edge"));
    };
    let pin = |side, origin, inventory| KitPin {
        origin,
        inventory,
        abi: digest(&operation_table(&[ROLE.operation()])),
        target: X86,
        role: ROLE,
        grants: ROLE.authority(side),
    };
    Ok(BuildEdge {
        producer: pin(Side::Producer, hash(p)?, hash(pi)?),
        target: Some(pin(Side::Target, hash(t)?, hash(ti)?)),
    })
}

struct Supply {
    files: KitFiles,
    kit: Kit,
}

impl Supply {
    fn new<const N: usize>(
        side: Side,
        origin: &OsString,
        paths: [(KitInput, &OsString); N],
    ) -> io::Result<Self> {
        let files = KitFiles {
            target: X86,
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

fn inputs(args: &[OsString]) -> io::Result<(Supply, Supply)> {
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
            t,
            [(Provider, target_provider), (TargetShell, shell)],
        )?,
    ))
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [cmd, files @ ..] if cmd == "pin" => {
            let (p, t) = inputs(files)?;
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
                host: X86,
                output: X86,
                edge: &edge(pins.to_str().unwrap_or_default())?,
            };
            let root = Path::new(root);
            if cmd == "compose" {
                let (p, t) = inputs(files)?;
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
