use bytes::Bytes;
use hirsel_core_check::checked::RejectedCheck;
use hirsel_core_check::reachability::authority::card::{carried_names, names};
use hirsel_core_check::{CheckProduct, CheckRequest, Driver, Meter};
use hirsel_core_eval::validate::{Evaluated, evaluate};
use hirsel_core_ids::{CompilerIdentity, ContentHash, encoding, jcs};
use hirsel_pkg::package_content::{Binding, Content, Library, PackageArchive, Root};
use hirsel_pkg::package_dir::PackageDir;
use std::collections::BTreeMap;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;

use crate::{installation, worker_dir};

use hirsel_compiler::check_library::wire::*;

pub struct Registry {
    pub program: &'static [u8],
    pub digest: &'static [u8; 32],
}

impl Registry {
    fn call(&self, input: Vec<u8>, limit: usize) -> Result<Vec<u8>, Failure> {
        let invalid = || Failure::Unavailable("invalid registry check program".into());
        if ContentHash::of_parts("hirsel.registry-check.v1", [self.program]).0 != *self.digest {
            return Err(invalid());
        }
        let (entry, module) = encoding::read_compact(self.program).map_err(|_| invalid())?;
        let (outcome, _) = evaluate(module, entry, input, u64::MAX - 1, isize::MAX as u64);
        match outcome {
            Evaluated::Returned(mut bytes) => match bytes.first() {
                Some(0) => {
                    bytes.remove(0);
                    Ok(bytes)
                }
                Some(1) => Err(Failure::Rejected(
                    String::from_utf8(bytes.split_off(1)).map_err(|_| invalid())?,
                )),
                Some(2) if bytes.len() == 1 => Err(Failure::OutputLimit(format!(
                    "canonical reply exceeds {limit} bytes"
                ))),
                _ => Err(invalid()),
            },
            other => Err(Failure::Unavailable(format!(
                "registry check program: {other:?}"
            ))),
        }
    }

    pub fn serve(&self, compiler: CompilerIdentity) -> i32 {
        if writeln!(
            hirsel_guard::output::stderr().lock(),
            "{ID_PREFIX}{}",
            compiler.0
        )
        .is_err()
        {
            return 2;
        }
        let (status, message) = match self.execute(compiler) {
            Ok((bytes, files)) => {
                let mut stdout = hirsel_guard::output::stdout().lock();
                match stdout.write_all(&bytes).and_then(|()| stdout.flush()) {
                    Ok(()) => (0, format!("{CHECKED_PREFIX}{files}")),
                    Err(error) => (2, format!("check_library: write reply: {error}")),
                }
            }
            Err(Failure::Rejected(message)) => (1, message),
            Err(Failure::Unsupported(reason)) => (2, format!("{UNSUPPORTED_PREFIX}{reason}")),
            Err(Failure::Minimum { required, running }) => {
                (2, format!("{MINIMUM_PREFIX}{required} {running}"))
            }
            Err(Failure::InputLimit(reason)) => (2, format!("{LIMIT_INPUT_PREFIX}{reason}")),
            Err(Failure::OutputLimit(reason)) => (2, format!("{LIMIT_OUTPUT_PREFIX}{reason}")),
            Err(Failure::Unavailable(reason)) => {
                (2, format!("check_library: unavailable: {reason}"))
            }
        };
        let _ = writeln!(hirsel_guard::output::stderr().lock(), "{message}");
        status
    }

    fn execute(&self, compiler: CompilerIdentity) -> Result<(Vec<u8>, usize), Failure> {
        hirsel_compiler::check_library::seal_worker()
            .map_err(|e| Failure::Unavailable(e.to_string()))?;
        let stdin = io::stdin();
        let mut entries = BTreeMap::new();
        let (head, history, reply_limit) =
            read_wire_request(BufReader::new(stdin.lock()), |claimed: Root, raw| {
                let root = Root::of(&raw);
                if root != claimed {
                    return Err(Failure::Rejected(format!(
                        "root mismatch: expected {claimed}, computed {root}"
                    )));
                }
                if entries.contains_key(&root) {
                    return Err(Failure::Rejected(format!("duplicate package root {root}")));
                }
                let raw = Bytes::from(raw);
                let running = hirsel_pkg::installed::running_version()
                    .map_err(|e| Failure::Unavailable(format!("toolchain version: {e}")))?;
                if let Some(minimum) = Content::unsatisfied_minimum(&raw, running) {
                    return Err(Failure::Minimum {
                        required: minimum.to_string(),
                        running: running.to_string(),
                    });
                }
                let content = Content::decode_for(&raw, false, running)
                    .map_err(|e| Failure::Rejected(format!("content {root}: {e}")))?;
                entries.insert(
                    root,
                    Library {
                        content,
                        encoded: Bytes::new(),
                    },
                );
                Ok(())
            })?;
        let mut input = encoding::encode_fixed(&(
            0u64,
            reply_limit,
            ContentHash(head.0).to_string(),
            entries.len(),
        ))
        .map_err(input_failure)?;
        for (root, library) in &entries {
            let content = &library.content;
            encoding::write_fixed_vec(
                &mut input,
                &(
                    ContentHash(root.0).to_string(),
                    content.id.to_string(),
                    content.version.to_string(),
                    content.min_hirsel.to_string(),
                    content.bindings.len(),
                ),
            )
            .map_err(input_failure)?;
            for (alias, (id, binding)) in &content.bindings {
                let tested = binding
                    .root()
                    .map(|root| ContentHash(root.0).to_string())
                    .unwrap_or_default();
                let floor = match binding {
                    Binding::Floor { minor, patch, .. } => format!("{}.{minor}.{patch}", id.major),
                    _ => String::new(),
                };
                encoding::write_fixed_vec(&mut input, &(alias, id.to_string(), tested, floor))
                    .map_err(input_failure)?;
            }
        }
        encoding::write_fixed_vec(&mut input, &history.len()).map_err(input_failure)?;
        for row in history {
            let canonical = hirsel_pkg::origin::Origin::parse(&row.origin)
                .map(|origin| origin.to_string())
                .unwrap_or_default();
            encoding::write_fixed_vec(
                &mut input,
                &(
                    history_text(&row.origin),
                    canonical,
                    history_text(&row.identity),
                    history_text(&row.version),
                    ContentHash(row.root.0).to_string(),
                ),
            )
            .map_err(input_failure)?;
        }
        let fields = self.call(input, reply_limit)?;
        let archive = PackageArchive {
            head,
            entries,
            docs: None,
        };
        let head_id = archive.entries[&head].content.id.clone();
        let store = worker_dir(STORE_ENV).map_err(input_failure)?;
        let produced = worker_dir(STAGING_ENV).map_err(input_failure)?;
        let installed = installation().map_err(input_failure)?;
        let app = PackageDir::from_archive(&archive, || {
            Ok(installed
                .as_ref()
                .map(|installed| hirsel_pkg::installed::InstalledPackages(installed.cache())))
        })
        .map_err(classify_archive_error)?;
        drop(archive);
        let needs_std = app
            .needs_std()
            .map_err(|error| Failure::Unavailable(format!("read sources: {error}")))?;
        let mut check_request = CheckRequest::from_app(app, None, &store)
            .map_err(|error| Failure::Unavailable(format!("prepare check request: {error}")))?;
        check_request.entry = None;
        let mut files = 0;
        if needs_std && let Some(installed) = &installed {
            let image = installed
                .product(compiler, "std")
                .map_err(|error| {
                    Failure::Unavailable(format!("load installed std product: {error}"))
                })?
                .ok_or_else(|| {
                    Failure::Unavailable("the installed toolchain has no std image".into())
                })?;
            check_request.use_image(image).map_err(|error| {
                Failure::Unavailable(format!("load installed std image: {error}"))
            })?;
            let mut checked = vec![installed.images()];
            checked.extend(std::env::var_os(IMAGES_ENV).map(PathBuf::from));
            files = hirsel_core_check::image::use_package_images(
                compiler,
                &mut check_request,
                Some(&head_id.compiler_id()),
                &hirsel_core_check::image::ImageStores {
                    checked: &checked,
                    produced: &produced,
                },
                None,
                &mut Meter::new(false),
            )
            .map_err(classify_driver_error)?
            .unwrap_or(0);
        }
        let mut driver = Driver::new(compiler);
        let product = match driver.check_for_authority(check_request) {
            Ok(product) => product,
            Err(error) => return Err(classify_driver_error(error)),
        };
        files += product.files.len();
        let mut input = encoding::encode_fixed(&(1u64, reply_limit)).map_err(input_failure)?;
        let diagnostic = (!product.accepted()).then(|| render_product_diagnostics(&product));
        let refusal = diagnostic
            .as_deref()
            .or_else(|| product.authority_refusal());
        if let Some(reason) = refusal {
            encoding::write_fixed_vec(&mut input, &(1u64, reason)).map_err(input_failure)?;
        } else {
            let interface = hirsel_core_check::diagnostics::interface::unfiltered_interface(
                &product,
                head_id.compiler_id(),
            )
            .map_err(|error| Failure::Unavailable(format!("project interface: {error}")))?;
            let empty = Default::default();
            let card = product
                .authority_cards()
                .get(&head_id.compiler_id())
                .unwrap_or(&empty);
            let mut exports: Vec<_> = card.exports.iter().collect();
            exports.sort_by(|(a, _), (b, _)| jcs::key_order(a, b));
            encoding::write_fixed_vec(
                &mut input,
                &(
                    0u64,
                    ContentHash(head.0).to_string(),
                    fields,
                    canonical_fragment(&interface, reply_limit)?,
                    u64::from(card.reached.unresolved.is_some()),
                    canonical_fragment(&names(card.reached.kinds), reply_limit)?,
                    exports.len(),
                ),
            )
            .map_err(input_failure)?;
            for (name, export) in exports {
                let reached = &export.reached;
                encoding::write_fixed_vec(
                    &mut input,
                    &(
                        canonical_fragment(name, reply_limit)?,
                        canonical_fragment(&carried_names(export.carried.takes), reply_limit)?,
                        canonical_fragment(&carried_names(export.carried.returns), reply_limit)?,
                        canonical_fragment(&reached.contained, reply_limit)?,
                        canonical_fragment(&names(reached.kinds), reply_limit)?,
                        canonical_fragment(&reached.operations, reply_limit)?,
                        canonical_fragment(&names(reached.provided), reply_limit)?,
                        canonical_fragment(&reached.unresolved, reply_limit)?,
                    ),
                )
                .map_err(input_failure)?;
            }
        }
        Ok((self.call(input, reply_limit)?, files))
    }
}

// Every permitted history spelling is unchanged by debug escaping. Keep
// controls and quotes in a refused spelling inside a single diagnostic.
fn history_text(text: &str) -> String {
    let quoted = format!("{text:?}");
    quoted[1..quoted.len() - 1].to_owned()
}

fn input_failure(error: io::Error) -> Failure {
    if error.kind() == io::ErrorKind::Unsupported {
        Failure::Unsupported(error.to_string())
    } else {
        Failure::Unavailable(error.to_string())
    }
}

fn classify_archive_error(error: io::Error) -> Failure {
    let message = crate::diagnostic(&error);
    if error.kind() == io::ErrorKind::Unsupported {
        Failure::Unsupported(message)
    } else {
        Failure::Rejected(message)
    }
}

fn classify_driver_error(error: io::Error) -> Failure {
    if let Some(rejected) = error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<RejectedCheck>())
    {
        return Failure::Rejected(render_product_diagnostics(&rejected.product));
    }
    Failure::Rejected(error.to_string())
}

fn render_product_diagnostics(product: &CheckProduct) -> String {
    let mut lines = Vec::new();
    for refusal in &product.diagnostics {
        match product.render_refusal(refusal) {
            Ok(text) => lines.push(text),
            Err(error) => lines.push(format!("{}: {error}", refusal.rule)),
        }
    }
    for resource in &product.resources {
        let site = product
            .render_site(&resource.primary)
            .unwrap_or_else(|_| "<unknown>".into());
        lines.push(format!("{site}: resource {}", resource.message));
    }
    for gap in &product.incomplete {
        let site = product
            .render_site(&gap.primary)
            .unwrap_or_else(|_| "<unknown>".into());
        lines.push(format!("{site}: incomplete {}", gap.message));
    }
    if lines.is_empty() {
        "library check failed".into()
    } else {
        lines.join("\n")
    }
}
