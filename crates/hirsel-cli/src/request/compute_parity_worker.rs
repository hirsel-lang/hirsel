use super::{Error, Workspace, build_wasm, installed, kit, prepare};
use hirsel_cli_args::{ComputeParityOption, Request};
use hirsel_core_contained::{
    compute_run::{Guest, HELD, Outcome as WasmOutcome, RETIRED},
    wasmtime::{Engine, Module},
};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{
    Driver, Meter,
    compute::{NativeCompute, Role, link_compute_host, native_compute},
    host::HOST_TARGET,
    installation::Flavour,
    native::NativeOptions,
};
use hirsel_core_ids::{
    DefPath,
    encoding::{encode_fixed, read_fixed},
};
use hirsel_pkg::package_lock::Mode;
use hirsel_test_runner::test_run::Runner;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Seek, Write},
    path::Path,
    process::Output,
    sync::LazyLock,
};

const BYTES: u64 = 32 * 1024 * 1024;
const STEPS: u64 = 20_000_000;
const KEYS: [[u64; 2]; 2] = [
    [0x9e37_79b9_7f4a_7c15, 0x243f_6a88_85a3_08d3],
    [0xb7e1_5162_8aed_2a6b, 0x4528_21e6_38d0_1377],
];

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.compute-parity-plan.v1",
                include_bytes!(concat!("../../compute-parity-plan.", "ir")),
                include_bytes!(concat!("../../compute-parity-plan.", "digest")),
            )
            .expect("sealed compute parity plan"),
        )
    });
    let bytes = encode_fixed(&input).expect("compute parity input");
    read_fixed(&PROGRAM(bytes).expect("compute parity worker"))
        .expect("sealed compute parity reply")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    export: String,
    input: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frames {
    open: Option<Input>,
    frames: Vec<Input>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    Pair(Input),
    Trace(Frames),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct CauseWire {
    pub kind: u32,
    pub site_tag: u8,
    pub site_str: String,
    pub site_raw: u64,
    pub a: u64,
    pub b: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct OutcomeWire {
    pub tag: u8,
    pub bytes: Vec<u8>,
    pub refusal_kind: u32,
    pub refusal_at: u64,
    pub causes: Vec<CauseWire>,
    pub engine_trap: String,
}

impl OutcomeWire {
    fn simple(tag: u8) -> Self {
        Self {
            tag,
            bytes: Vec::new(),
            refusal_kind: 0,
            refusal_at: 0,
            causes: Vec::new(),
            engine_trap: String::new(),
        }
    }
}

fn definition(input: &str) -> Result<DefPath, Error> {
    crate::definition_path::parse(input)
        .ok_or_else(|| crate::definition_path::refusal(input, []).into())
}

fn role_tag(role: Role) -> u8 {
    match role {
        Role::Open => 0,
        Role::Call => 1,
        Role::Step => 2,
        Role::View => 3,
    }
}

type PlannedCase = (String, Vec<u8>);
type PlannedTrace = (bool, Option<PlannedCase>, Vec<PlannedCase>);

pub(super) fn plan_traces_from_options(
    options: Vec<ComputeParityOption>,
) -> Result<(Vec<PlannedTrace>, Vec<DefPath>, Option<String>), Error> {
    let mut exports = Vec::new();
    let mut cli_inputs = Vec::new();
    let mut file = None;
    let mut state = None;
    for option in options {
        match option {
            ComputeParityOption::ComputeExport(path) => {
                let canon = definition(&path)?.to_string();
                exports.push((path, canon));
            }
            ComputeParityOption::ComputeInput(input) => cli_inputs.push(input),
            ComputeParityOption::ComputeInputs(path) => file = Some(path),
            ComputeParityOption::ComputeState(path) => state = Some(path),
        }
    }
    let mut file_entries = Vec::new();
    if let Some(path) = &file
        && cli_inputs.is_empty()
    {
        let entries: Vec<Entry> = serde_json::from_reader(fs::File::open(path)?)
            .map_err(|error| format!("{path}: {error}"))?;
        let mut norm = |Input { export, input }: Input| -> Result<(String, String), Error> {
            Ok((definition(&export)?.to_string(), input))
        };
        for entry in entries {
            file_entries.push(match entry {
                Entry::Pair(input) => (true, None, vec![norm(input)?]),
                Entry::Trace(Frames { open, frames }) => (
                    false,
                    open.map(&mut norm).transpose()?,
                    frames
                        .into_iter()
                        .map(&mut norm)
                        .collect::<Result<_, _>>()?,
                ),
            });
        }
    }
    let (traces, root_names): (Vec<PlannedTrace>, Vec<String>) = call::<Result<_, String>>((
        0u8,
        u64::from(hirsel_config_schema::COMPUTE_WIRE_BYTES_MAX),
        exports,
        cli_inputs,
        file,
        file_entries,
    ))?;
    let roots = root_names
        .into_iter()
        .map(|name| definition(&name))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((traces, roots, state))
}

pub(super) fn validate_traces_plan(
    wire_bytes: u32,
    plan: Vec<(bool, bool, Vec<(String, u8, u64)>)>,
) -> Result<Vec<Vec<String>>, Error> {
    Ok(call::<Result<_, String>>((1u8, wire_bytes, plan))?)
}

pub(super) fn extract_compute_section(wasm: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(call::<Result<_, String>>((2u8, wasm))?)
}

pub(super) fn encode_native_input(wire_bytes: u32, opens: bool, frames: &[Frame<'_>]) -> Vec<u8> {
    call((3u8, wire_bytes, opens, BYTES, STEPS, KEYS[0], frames))
}

pub(super) fn decode_native_trace(
    output: &Output,
    frame_count: usize,
    sites: &SiteResolver,
) -> Result<Vec<OutcomeWire>, Error> {
    if !output.status.success() {
        let mut message = format!("compute host {}", output.status);
        if !output.stderr.is_empty() {
            message.push_str(": ");
            message.push_str(&String::from_utf8_lossy(&output.stderr));
        }
        return Err(message.into());
    }
    let mut outcomes: Vec<OutcomeWire> =
        call::<Result<_, String>>((4u8, &output.stdout, frame_count as u64))?;
    for outcome in &mut outcomes {
        for cause in &mut outcome.causes {
            (cause.site_tag, cause.site_str, cause.site_raw) =
                sites.resolve(cause.site_raw.try_into()?);
        }
    }
    Ok(outcomes)
}

pub(super) fn host_ir(product: &NativeCompute) -> String {
    use std::fmt::Write as _;
    let len = product.descriptor.len();
    let mut ir = format!("@expected = private constant [{len} x i8] c\"");
    for byte in &product.descriptor {
        write!(ir, "\\{byte:02X}").unwrap();
    }
    ir.push_str("\"\n");
    ir.push_str(
        &include_str!("compute_parity_host.ll")
            .replace("HC_PRODUCT", &product.symbol)
            .replace("HC_LENGTH", &len.to_string()),
    );
    ir
}

fn build_host(
    product: &NativeCompute,
    options: &NativeOptions,
    scratch: &Path,
) -> Result<(), Error> {
    let host = hirsel_llvm_lazy::compile_ir_for_target(&host_ir(product), false, HOST_TARGET)?;
    let object = scratch.join("parity.o");
    let archive = scratch.join("libhirsel_compute.a");
    fs::write(&object, host)?;
    fs::write(&archive, &product.archive)?;
    link_compute_host(options, &[object, archive])?;
    Ok(())
}

pub(super) fn compare_traces(native: &[OutcomeWire], wasm: &[OutcomeWire]) -> Vec<(u64, String)> {
    call((5u8, native, wasm))
}

pub(in super::super) fn parity(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: Request<ComputeParityOption>,
) -> Result<i32, Error> {
    let (traces, roots, state) = plan_traces_from_options(request.options)?;
    let dir = Path::new(request.positional.as_deref().unwrap_or("."));
    let installed = installed()?;
    let workspace = Workspace::discover(dir)?;
    let state = super::declared_state(state, workspace.as_ref())?;
    let (mut request, package, profile, wire_bytes, pending_lock) =
        prepare(dir, workspace, None, None, None, Mode::UPDATE, false)?;
    request.capture_sources()?;
    let state = super::resolve_state(state, &request)?;
    if let Some((lock, workspace)) = pending_lock {
        lock.commit(&workspace)?;
    }
    let scratch = tempfile::tempdir()?;
    let target = HOST_TARGET.triple();
    let runtime = crate::toolchain::installed_runtime(&installed, target, Flavour::PLAIN)?;
    let link = crate::toolchain::installed_link(&installed, target)?;
    let options = NativeOptions::development(
        compiler,
        target.into(),
        runtime,
        link,
        scratch.path().join("compute"),
        request.store.clone(),
    );
    let kit = kit(&installed)?;
    let mut driver = Driver::new(compiler);
    let mut meter = Meter::new(false);
    let (descriptor, wasm) = build_wasm(
        &mut driver,
        request.clone(),
        &package,
        &roots,
        state.as_ref(),
        &kit,
        profile,
        hirsel_core_ids::CodegenProfile::Speed,
        wire_bytes,
        &mut meter,
    )?;
    if descriptor.packet_grants() {
        return Err("compute parity does not supply browser traffic grants".into());
    }
    let entries: BTreeMap<_, _> = descriptor
        .exports
        .iter()
        .enumerate()
        .map(|(id, export)| (export.definition.to_string(), (id as u32, export.role)))
        .collect();
    let validation_input = traces
        .iter()
        .map(|(pair, open, frames)| {
            let cases = open.iter().chain(frames).map(|(exp, bytes)| {
                let (_, role) = entries[exp];
                (exp.clone(), role_tag(role), bytes.len() as u64)
            });
            (*pair, open.is_some(), cases.collect())
        })
        .collect();
    let labels = validate_traces_plan(wire_bytes, validation_input)?;
    let (admitted, image) = driver.compile_native_compute_abi(
        request.clone(),
        &package,
        &roots,
        state.as_ref(),
        &kit,
        profile,
        hirsel_core_ids::CodegenProfile::Speed,
        wire_bytes,
        HOST_TARGET,
        &mut meter,
    )?;
    if admitted.exports != descriptor.exports || admitted.state != descriptor.state {
        return Err("native and Wasm32 compute interfaces differ".into());
    }
    let native = native_compute(&image, HOST_TARGET, &options)?;
    let wasm_descriptor = DescriptorSites::read(&extract_compute_section(&wasm)?)?;
    let native_descriptor = DescriptorSites::read(&native.descriptor)?;
    let sources = hirsel_core_ids::published::catch_io(|| {
        let checked = driver.check(request, &mut meter)?;
        let paths = wasm_descriptor
            .site_definitions()
            .chain(native_descriptor.site_definitions())
            .filter(|path| checked.headers.get(path).is_some())
            .collect::<Vec<_>>();
        checked.native_sources(&paths)
    })?;
    let wasm_sites = wasm_descriptor.resolve(&sources)?;
    let native_sites = native_descriptor.resolve(&sources)?;
    build_host(&native, &options, scratch.path())?;
    let engine =
        hirsel_rt_kernel::fiber::with_chained_fault_installer(Engine::default).map_err(|err| {
            hirsel_rt_kernel::run_stop::Stop::from(err)
                .name()
                .to_owned()
        })?;
    let module = Module::new(&engine, &wasm)?;
    let mut failures = 0;
    let mut calls = 0;
    for (trace, row_labels) in traces.iter().zip(&labels) {
        let frames: Vec<_> = trace
            .1
            .iter()
            .chain(&trace.2)
            .map(|(exp, bytes)| (entries[exp].0, bytes.as_slice()))
            .collect();
        let host = native_trace(
            &options.output,
            &frames,
            trace.1.is_some(),
            wire_bytes,
            &native_sites,
        )
        .map_err(|error| format!("{} native: {error}", row_labels[0]))?;
        let mut reported = BTreeSet::new();
        for key in KEYS {
            let wasm = wasm_trace(&module, &frames, trace.1.is_some(), key, &wasm_sites)
                .map_err(|error| format!("{} Wasm32: {error}", row_labels[0]))?;
            for (at, diff) in compare_traces(&host, &wasm) {
                let at = at as usize;
                if reported.insert(at) {
                    eprintln!("{}: {diff}", row_labels.get(at).unwrap_or(&row_labels[0]));
                    failures += 1;
                }
            }
        }
        calls += frames.len();
    }
    if failures == 0 {
        println!("{calls} calls agree on native and Wasm32");
    }
    Ok(i32::from(failures != 0))
}

#[derive(Deserialize)]
pub(super) struct DescriptorSites {
    definitions: Vec<String>,
    sites: Vec<(usize, u32)>,
}

impl DescriptorSites {
    pub(super) fn read(body: &[u8]) -> Result<Self, Error> {
        #[derive(Deserialize)]
        struct Envelope {
            descriptor: DescriptorSites,
        }
        Ok(serde_json::from_slice::<Envelope>(body)?.descriptor)
    }

    fn site_definitions(&self) -> impl Iterator<Item = DefPath> + '_ {
        self.sites
            .iter()
            .filter_map(|&(idx, _)| self.definitions.get(idx))
            .filter_map(|name| DefPath::from_full(name))
    }

    pub(super) fn resolve(
        self,
        sources: &hirsel_core_ir::source::SourceMap,
    ) -> Result<SiteResolver, Error> {
        let positions = sources.positions();
        let mut sites = Vec::with_capacity(self.sites.len());
        for (def_idx, offset) in self.sites {
            let def = self
                .definitions
                .get(def_idx)
                .ok_or("compute descriptor site references missing definition")?;
            let loc = DefPath::from_full(def)
                .and_then(|path| positions.position(&path, offset))
                .map_or_else(
                    || format!("{def}+{offset}"),
                    |(file, line, col)| format!("{}:{line}:{col}", file.path),
                );
            sites.push(loc);
        }
        Ok(SiteResolver(sites))
    }
}

pub(super) struct SiteResolver(Vec<String>);

impl SiteResolver {
    pub(super) fn resolve(&self, site: u32) -> (u8, String, u64) {
        if site == 0 {
            (0, String::new(), 0)
        } else if let Some(resolved) = self.0.get(site as usize - 1) {
            (1, resolved.clone(), 0)
        } else {
            (2, String::new(), u64::from(site))
        }
    }
}

type Frame<'a> = (u32, &'a [u8]);

fn wasm_trace(
    module: &Module,
    frames: &[Frame<'_>],
    opens: bool,
    key: [u64; 2],
    sites: &SiteResolver,
) -> Result<Vec<OutcomeWire>, Error> {
    let mut guest = Guest::new(module)?;
    let mut ended: Option<u8> = None;
    let mut outcomes = Vec::with_capacity(frames.len());
    for (at, &(id, input)) in frames.iter().enumerate() {
        if let Some(tag) = ended {
            outcomes.push(OutcomeWire::simple(tag));
            continue;
        }
        let outcome = guest.invoke(id, input, BYTES, STEPS, key)?;
        if matches!(
            outcome,
            WasmOutcome::HostMemory | WasmOutcome::Null | WasmOutcome::EngineTrap(_)
        ) {
            ended = Some(10);
        } else {
            let (phase, _) = guest.rest()?;
            if opens && at == 0 && phase != HELD {
                ended = Some(4);
            } else if phase == RETIRED {
                ended = Some(5);
            }
        }
        outcomes.push(match outcome {
            WasmOutcome::Returned(bytes) => OutcomeWire {
                bytes,
                ..OutcomeWire::simple(0)
            },
            WasmOutcome::Refused(error) => OutcomeWire {
                refusal_kind: error.kind,
                refusal_at: error.a,
                ..OutcomeWire::simple(1)
            },
            WasmOutcome::Failed(causes) => OutcomeWire {
                causes: causes
                    .into_iter()
                    .map(|cause| {
                        let (site_tag, site_str, site_raw) = sites.resolve(cause.site);
                        CauseWire {
                            kind: cause.kind,
                            site_tag,
                            site_str,
                            site_raw,
                            a: cause.a,
                            b: cause.b,
                        }
                    })
                    .collect(),
                ..OutcomeWire::simple(2)
            },
            WasmOutcome::WireLimit => OutcomeWire::simple(3),
            WasmOutcome::Held(_) => OutcomeWire::simple(6),
            WasmOutcome::HostMemory => OutcomeWire::simple(7),
            WasmOutcome::Null => OutcomeWire::simple(8),
            WasmOutcome::EngineTrap(trap) => OutcomeWire {
                engine_trap: trap.to_string(),
                ..OutcomeWire::simple(9)
            },
        });
    }
    Ok(outcomes)
}

fn native_trace(
    executable: &Path,
    frames: &[Frame<'_>],
    opens: bool,
    wire_bytes: u32,
    sites: &SiteResolver,
) -> Result<Vec<OutcomeWire>, Error> {
    let mut input = tempfile::tempfile()?;
    input.write_all(&encode_native_input(wire_bytes, opens, frames))?;
    input.rewind()?;
    let output = Runner::Native
        .test_command(executable)?
        .stdin(input)
        .output()?;
    decode_native_trace(&output, frames.len(), sites)
}
