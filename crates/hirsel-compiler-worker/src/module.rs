use hirsel_compiler::check_library::wire::STORE_ENV;
use hirsel_compiler::grant::module::{
    GUEST_CACHE, GUEST_IMAGE_LIMIT, GUEST_STAGING, METRICS, OUTPUT_STATUS,
};
use hirsel_core_check::guest_cache::GuestCache;
use hirsel_core_check::validation::EvaluateRefused;
use hirsel_core_check::{
    Applicability, CheckProduct, CheckRequest, Driver, ExportSelection, Meter, SourceSite,
};
use hirsel_core_eval::validate::Evaluated;
use hirsel_core_ids::{CompilerIdentity, ContentHash, DefPath, encoding};
use hirsel_pkg::package_content::{Binding, Id, Library, PACKAGE_LIMIT, PackageArchive, Source};
use std::io::{self, Read, Write};

/// Why a module worker produced no reply.
pub enum Failure {
    Diagnostics(Vec<u8>),
    Unsupported(String),
    Service(String),
    Input,
    Output,
}

/// A worker input the supervisor named and the worker cannot use.
fn input_failure(error: io::Error) -> Failure {
    if error.kind() == io::ErrorKind::Unsupported {
        Failure::Unsupported(error.to_string())
    } else {
        Failure::Service(error.to_string())
    }
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Self::Service(crate::diagnostic(&e))
    }
}

pub(crate) fn span<'a>(product: &CheckProduct, site: &'a SourceSite) -> (&'a str, [usize; 4]) {
    let line = site.line.unwrap_or(0);
    let column = site.column.unwrap_or(0);
    (
        &site.module,
        product
            .span_positions(&site.module, site.span)
            .unwrap_or([line, column, line, column]),
    )
}

fn primary<'a>(product: &CheckProduct, site: &'a SourceSite) -> (&'a str, Option<[usize; 4]>) {
    let (file, positions) = span(product, site);
    (file, Some(positions))
}

fn diagnostics(product: &CheckProduct, limit: usize) -> io::Result<Failure> {
    let mut rows = product.machine_diagnostics()?;
    rows.extend(product.machine_resources()?);
    rows.extend(product.machine_incomplete()?);
    let count = rows.iter().filter(|d| d.primary.is_some()).count();
    let mut facts = encoding::encode_fixed(&(3u64, limit, count))?;
    let header = facts.len();
    for d in rows {
        let Some(site) = &d.primary else { continue };
        // Fixed lengths cost twice the reply width. After this prefix
        // the next row cannot fit, but the count includes every row.
        if limit < u32::MAX as usize && facts.len() - header > limit.saturating_mul(2) {
            return Ok(Failure::Diagnostics(facts));
        }
        encoding::write_fixed_vec(
            &mut facts,
            &(
                d.rule,
                primary(product, site),
                d.message,
                d.declared,
                d.required,
                d.secondary.len(),
            ),
        )?;
        for related in &d.secondary {
            encoding::write_fixed_vec(
                &mut facts,
                &(span(product, &related.site), related.role.label()),
            )?;
        }
        encoding::write_fixed_vec(&mut facts, &d.fixes.len())?;
        for fix in d.fixes {
            let tag = match fix.applicability {
                Applicability::Safe => 0u8,
                Applicability::Maybe => 1,
                Applicability::Placeholder => 2,
            };
            encoding::write_fixed_vec(&mut facts, &(tag, fix.edits.len()))?;
            for edit in fix.edits {
                let positions = product
                    .span_positions(&edit.module, edit.span)
                    .unwrap_or_default();
                encoding::write_fixed_vec(&mut facts, &(edit.module, positions, edit.text))?;
            }
        }
    }
    Ok(Failure::Diagnostics(facts))
}

struct Submission<'a> {
    diagnostic_limit: usize,
    steps: u64,
    bytes: u64,
    argument: &'a [u8],
    signature: ContentHash,
    spelling: &'a str,
    module: &'a str,
    export: &'a str,
    sources: Vec<(&'a str, &'a str)>,
    archive: &'a [u8],
}

impl Submission<'_> {
    fn issue(&self, path: &str, message: impl AsRef<str>) -> Failure {
        self.rejection("PACK-3", (path, None), message.as_ref(), None, None)
    }

    fn rejection(
        &self,
        rule: &str,
        site: (&str, Option<[usize; 4]>),
        message: &str,
        declared: Option<&str>,
        required: Option<&str>,
    ) -> Failure {
        match encoding::encode_fixed(&(
            3u64,
            self.diagnostic_limit,
            1u64,
            Some(rule),
            site,
            message,
            declared,
            required,
            0usize,
            0usize,
        )) {
            Ok(facts) => Failure::Diagnostics(facts),
            Err(error) => error.into(),
        }
    }
}

/// The sealed submission program supplied by the worker executable.
#[derive(Clone, Copy)]
pub struct Program {
    pub code: &'static [u8],
    pub digest: &'static [u8; 32],
}

impl Program {
    fn submission(
        self,
        input: &[u8],
        evaluate: bool,
        diagnostic_limit: usize,
    ) -> Result<Submission<'_>, Failure> {
        use std::ops::Range;
        type Field = Range<usize>;
        type Frame = (
            u64,
            u64,
            Field,
            [u8; 32],
            [Field; 3],
            Vec<[Field; 2]>,
            usize,
        );

        let malformed = || {
            Failure::Unsupported(if evaluate {
                "malformed evaluate request".into()
            } else {
                "malformed module request".into()
            })
        };
        let phase = if evaluate { 5u64 } else { 4u64 };
        let plan = self.run([&phase.to_le_bytes()[..], input].concat())?;
        if plan.is_empty() {
            return Err(malformed());
        }
        let (steps, bytes, argument, signature, [spelling, module, export], sources, archive): Frame =
            encoding::read_fixed(&plan)?;
        drop(plan);
        let text = |field: Field| std::str::from_utf8(&input[field]).map_err(|_| malformed());
        Ok(Submission {
            diagnostic_limit,
            steps,
            bytes,
            argument: &input[argument],
            signature: ContentHash(signature),
            spelling: text(spelling)?,
            module: text(module)?,
            export: text(export)?,
            sources: sources
                .into_iter()
                .map(|[path, source]| Ok((text(path)?, text(source)?)))
                .collect::<Result<_, Failure>>()?,
            archive: &input[archive..],
        })
    }

    fn run(self, input: Vec<u8>) -> io::Result<Vec<u8>> {
        hirsel_core_eval::validate::run_program(
            "hirsel.guest-submission.v4",
            self.code,
            self.digest,
            input,
        )
        .map_err(io::Error::other)
    }
}

/// The check request for submission `s`, the export it selects and, when
/// `evaluate`, the adapter that calls it.
fn prepare(
    program: Program,
    s: &Submission<'_>,
    archive_limit: usize,
    evaluate: bool,
    meter: &mut Meter,
) -> Result<(CheckRequest, ExportSelection, DefPath), Failure> {
    let (
        PackageArchive {
            head: template,
            mut entries,
            ..
        },
        _,
    ) = PackageArchive::read_bounded(s.archive, false, archive_limit, PACKAGE_LIMIT)
        .map_err(|message| s.issue("", message))?;
    let mut head = entries.remove(&template).unwrap().content;
    let mut facts = encoding::encode_fixed(&(
        0u64,
        s.module,
        s.export,
        u64::from(evaluate),
        s.sources.len(),
    ))?;
    for &(path, _) in &s.sources {
        let (foreign, rule) = match head.files.get(path) {
            Some(slot) => (head.foreign.contains_key(&slot.module), String::new()),
            None => (
                false,
                hirsel_pkg::package_dir::path_rule(path, ".hirsel")
                    .err()
                    .unwrap_or_default(),
            ),
        };
        encoding::write_fixed_vec(&mut facts, &(path, u64::from(foreign), rule))?;
    }
    if evaluate {
        let occupied = head.files.contains_key("hirsel_evaluate.hirsel");
        let (id, toolchain) = head
            .bindings
            .get("std")
            .map_or_else(Default::default, |(id, binding)| {
                (id.to_string(), u64::from(binding.root().is_none()))
            });
        encoding::write_fixed_vec(&mut facts, &(u64::from(occupied), id, toolchain))?;
    }
    let plan: Result<String, (String, String)> = encoding::read_fixed(&program.run(facts)?)?;
    let adapter = plan.map_err(|(path, message)| s.issue(&path, message))?;
    for &(path, text) in &s.sources {
        let slot = head.files.entry(path.into()).or_insert_with(|| Source {
            module: path
                .strip_suffix(".hirsel")
                .unwrap()
                .split('/')
                .map(Into::into)
                .collect(),
            bytes: Default::default(),
        });
        slot.bytes = text.as_bytes().to_vec().into();
    }
    if evaluate {
        head.bindings.entry("std".into()).or_insert_with(|| {
            (
                Id {
                    name: "std".into(),
                    major: 1,
                },
                Binding::Toolchain,
            )
        });
        head.files.insert(
            "hirsel_evaluate.hirsel".into(),
            Source {
                module: vec!["hirsel_evaluate".into()],
                bytes: adapter.into(),
            },
        );
    }
    let full = format!("{}/{}/{}", head.id, s.module, s.export);
    let path = DefPath::from_full(&full)
        .filter(|path| path.0.package == head.id.compiler_id())
        .ok_or_else(|| {
            s.issue(
                s.sources.first().map_or("", |s| s.0),
                format!(
                    "{}.{} does not name a definition of the head package",
                    s.module, s.export
                ),
            )
        })?;
    let adapter = DefPath::from_full(&format!("{}/hirsel_evaluate/run", head.id)).unwrap();
    let (root, encoded) = head
        .inventory()
        .and_then(|i| i.encode())
        .map_err(|message| s.issue("", message))?;
    entries.insert(
        root,
        Library {
            content: head,
            encoded: encoded.into(),
        },
    );
    let archive = PackageArchive {
        head: root,
        entries,
        docs: None,
    };
    let store = crate::worker_dir(STORE_ENV).map_err(input_failure)?;
    let installed = crate::installation().map_err(input_failure)?;
    let app = hirsel_pkg::package_dir::PackageDir::from_archive(&archive, || {
        Ok(installed
            .as_ref()
            .map(|installed| hirsel_pkg::installed::InstalledPackages(installed.cache())))
    })?;
    let mut request = CheckRequest::from_app(app, None, &store)?;
    request.entry = None;
    meter.finish("module/archive");
    Ok((request, ExportSelection::plain(path), adapter))
}

/// Check `request`, refusing unless `selection` is a public callable with the
/// submission's pinned signature.
fn checked(
    program: Program,
    driver: &mut Driver,
    request: CheckRequest,
    selection: &ExportSelection,
    s: &Submission<'_>,
    meter: &mut Meter,
) -> Result<std::sync::Arc<CheckProduct>, Failure> {
    let checked = driver.check_pack_exports(request, std::slice::from_ref(selection), meter);
    let product = match checked {
        Err(error) => {
            if let Some(rejected) = error
                .get_ref()
                .and_then(|e| e.downcast_ref::<hirsel_core_check::checked::RejectedCheck>())
            {
                return Err(diagnostics(&rejected.product, s.diagnostic_limit)?);
            }
            return Err(error.into());
        }
        Ok(product) => product,
    };
    if !product.accepted() {
        return Err(diagnostics(&product, s.diagnostic_limit)?);
    }
    let declared = product
        .index
        .definitions()
        .find(|(id, _)| product.index.definition_path(*id) == selection.definition);
    let decl = product.pack_exports.get(selection);
    let facts = encoding::encode_fixed(&(
        1u64,
        s.module,
        s.export,
        u64::from(declared.is_some_and(|(_, d)| d.visibility.is_public())),
        u64::from(decl.is_some_and(|d| d.is_callable())),
        s.signature.0,
        decl.map_or([0; 32], |d| d.signature.0),
    ))?;
    let verdict: Result<(), (String, String)> = encoding::read_fixed(&program.run(facts)?)?;
    if let Err((rule, message)) = verdict {
        let site = declared
            .map(|(_, d)| product.source_site(&d.site))
            .transpose()?;
        let at = match &site {
            Some(site) => primary(&product, site),
            None => (s.sources.first().map_or("", |s| s.0), None),
        };
        return Err(s.rejection(
            &rule,
            at,
            &message,
            decl.and_then(|d| d.spelling.as_deref()),
            Some(s.spelling),
        ));
    }
    meter.finish("module/check");
    Ok(product)
}

fn evaluate(
    program: Program,
    compiler: CompilerIdentity,
    request: &Submission<'_>,
    limit: usize,
    meter: &mut Meter,
) -> Result<Vec<u8>, Failure> {
    let (mut sources, selection, adapter) = prepare(program, request, limit, true, meter)?;
    let mut driver = Driver::new(compiler);
    let target = hirsel_core_check::host::HOST_TARGET.into();
    let cache = (|| {
        let accepted = std::env::var_os(GUEST_CACHE)?.into();
        let staged = std::env::var_os(GUEST_STAGING)?.into();
        let limit = std::env::var(GUEST_IMAGE_LIMIT).ok()?.parse().ok()?;
        GuestCache::new(
            (accepted, staged),
            limit,
            &driver,
            &mut sources,
            &selection,
            request.signature,
            meter,
        )
        .ok()
    })();
    let code = if let Some(code) = cache.as_ref().and_then(|cache| cache.load(meter)) {
        code
    } else {
        let product = checked(program, &mut driver, sources, &selection, request, meter)?;
        let code = match product.evaluate_code(&adapter, target) {
            Ok(code) => code,
            Err(EvaluateRefused::Code(cause)) => {
                let facts = encoding::encode_fixed(&(2u64, request.module, request.export, cause))?;
                let verdict: Result<(), (String, String)> =
                    encoding::read_fixed(&program.run(facts)?)?;
                let (rule, message) = verdict
                    .err()
                    .ok_or_else(|| Failure::Service("missing guest refusal".into()))?;
                let site = product
                    .index
                    .definitions()
                    .find(|(id, _)| product.index.definition_path(*id) == selection.definition)
                    .map(|(_, d)| product.source_site(&d.site))
                    .transpose()?;
                let at = site
                    .as_ref()
                    .map(|site| primary(&product, site))
                    .unwrap_or_default();
                return Err(request.rejection(&rule, at, &message, None, None));
            }
            Err(EvaluateRefused::Unbuilt(reason)) => return Err(Failure::Unsupported(reason)),
        };
        meter.finish("module/admit");
        if let Some(cache) = cache {
            cache.stage(&code, meter);
        }
        code
    };
    let (module, entry) = code;
    let (ended, taken) = hirsel_core_eval::validate::evaluate(
        module,
        entry,
        request.argument.to_vec(),
        request.steps,
        request.bytes,
    );
    meter.finish("module/evaluate");
    let mut facts = encoding::encode_fixed(&(6u64, taken))?;
    let mut payload = Vec::new();
    match ended {
        Evaluated::Returned(output) => {
            facts.push(0);
            payload = output;
        }
        Evaluated::OutOfTime => facts.push(1),
        Evaluated::Capacity => facts.push(2),
        Evaluated::Failed(causes) => encoding::write_fixed_vec(&mut facts, &(3u8, causes))?,
    }
    let mut reply = program.run(facts)?;
    if reply.is_empty() {
        return Err(Failure::Output);
    }
    reply.append(&mut payload);
    Ok(reply)
}

/// Generates a module from a checked submission.
pub type Build =
    fn(CompilerIdentity, &CheckProduct, &ExportSelection, &mut Meter) -> Result<Vec<u8>, Failure>;

/// What a module worker does with its request.
#[derive(Clone, Copy)]
pub enum Serve {
    /// Evaluate the export on the CoreIR interpreter.
    Evaluate,
    /// Generate the export's module.
    Build(Build),
}

pub fn serve(compiler: CompilerIdentity, program: Program, mode: Serve) -> i32 {
    let evaluating = matches!(mode, Serve::Evaluate);
    let mut meter = Meter::new(false);
    let mut run = || -> Result<(), Failure> {
        if evaluating {
            hirsel_compiler::grant::module::seal_evaluate_worker()
                .map_err(|error| Failure::Service(format!("seal evaluate worker: {error}")))?;
        }
        let mut framed = io::stdin().lock();
        let mut length = [0; 8];
        framed.read_exact(&mut length)?;
        let cap = u64::from_le_bytes(length);
        framed.read_exact(&mut length)?;
        let diagnostic_limit = u64::from_le_bytes(length) as usize;
        let mut input = Vec::new();
        framed.take(cap.saturating_add(1)).read_to_end(&mut input)?;
        if input.len() as u64 > cap {
            return Err(Failure::Input);
        }
        let request = program.submission(&input, evaluating, diagnostic_limit)?;
        let limit = cap as usize - (input.len() - request.archive.len());
        meter.finish("module/request");
        let module = match mode {
            Serve::Evaluate => evaluate(program, compiler, &request, limit, &mut meter)?,
            Serve::Build(build) => {
                let (sources, selection, _) = prepare(program, &request, limit, false, &mut meter)?;
                let mut driver = Driver::new(compiler);
                let product = checked(
                    program,
                    &mut driver,
                    sources,
                    &selection,
                    &request,
                    &mut meter,
                )?;
                build(compiler, &product, &selection, &mut meter)?
            }
        };
        hirsel_guard::output::stdout().lock().write_all(&module)?;
        meter.finish("module/reply");
        Ok(())
    };
    let ended = run();
    if let Some(path) = std::env::var_os(METRICS) {
        // Measurement only: a failed write never changes the reply.
        let _ = meter.write_metrics(path);
    }
    match ended {
        Ok(()) => 0,
        Err(Failure::Diagnostics(facts)) => {
            let bytes = match program.run(facts) {
                Ok(bytes) => bytes,
                Err(message) => {
                    eprintln!("{message}");
                    return 3;
                }
            };
            if hirsel_guard::output::stdout()
                .lock()
                .write_all(&bytes)
                .is_ok()
            {
                1
            } else {
                3
            }
        }
        Err(Failure::Unsupported(message)) => {
            // Status 2 makes stderr the typed refusal reason.
            eprint!("{message}");
            2
        }
        Err(Failure::Service(message)) => {
            eprintln!("{message}");
            3
        }
        Err(Failure::Input) => 4,
        Err(Failure::Output) => OUTPUT_STATUS,
    }
}
