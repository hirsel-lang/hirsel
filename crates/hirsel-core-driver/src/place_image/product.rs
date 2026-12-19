//! One packed Place module per build identity, from the trusted writer.
use super::writer::{self, Product, Provenance};
use super::*;
use crate::code_admission::{AdmissionLimits, ReleaseLease, RuntimeRelease};
use hirsel_code_admission::packed_build_key;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

pub enum PackedSource<'a, 'store> {
    /// A recipe in a local code store, admitted independently here.
    Local(&'a CodeStore, ContentHash),
    /// A release the caller already admitted, with its collection lease.
    Admitted(&'a RuntimeRelease, &'a ReleaseLease<'store>),
}

pub struct PackedProduct(Product);

impl PackedProduct {
    /// A read-only handle to the sealed module bytes.
    pub fn file(&self) -> &std::fs::File {
        &self.0.file
    }

    pub fn key(&self) -> ContentHash {
        self.0.key
    }

    pub fn toolchain(&self) -> ContentHash {
        self.0.provenance.toolchain
    }

    pub fn recipe(&self) -> ContentHash {
        self.0.provenance.recipe
    }

    pub fn digest(&self) -> ContentHash {
        self.0.digest
    }

    pub fn len(&self) -> u64 {
        self.0.len
    }

    pub fn is_empty(&self) -> bool {
        self.0.len == 0
    }

    /// Whether this request ran the native build rather than reusing a product.
    pub fn built(&self) -> bool {
        self.0.built
    }

    /// Compilation work performed to produce this packed module.
    pub fn work(&self) -> crate::meter::trace::AssemblyWork {
        self.0.work
    }
}

fn place_or_none(
    built: Result<BuildProduct, NativeStop>,
) -> Result<Option<ContentHash>, NativeStop> {
    match built {
        Ok(product) => Ok(Some(product.identity)),
        Err(NativeStop::Module(_)) => Ok(None),
        Err(stop) => Err(stop),
    }
}

/// The packed Place module for `source` under `options`, or None when the
/// release serves in a dedicated process or cannot be a module (PACK-3). An
/// existing product for the same build identity is reused; otherwise this
/// request or one already running for that identity builds it once.
pub fn packed_product(
    source: PackedSource<'_, '_>,
    limits: &AdmissionLimits,
    options: &NativeOptions,
    deadline: Option<Instant>,
    cancel: Option<&AtomicBool>,
) -> Result<Option<PackedProduct>, NativeStop> {
    packed_product_in(
        writer::installed(),
        source,
        limits,
        options,
        deadline,
        cancel,
    )
}

pub(crate) fn packed_product_in(
    writer: &writer::ProductWriter,
    source: PackedSource<'_, '_>,
    limits: &AdmissionLimits,
    options: &NativeOptions,
    deadline: Option<Instant>,
    cancel: Option<&AtomicBool>,
) -> Result<Option<PackedProduct>, NativeStop> {
    let product = match source {
        PackedSource::Local(store, root) => {
            let verified = admit_local(options.compiler, store, root, limits, &NativeSemantics)?;
            let plan = verified.launch_plan(options)?;
            if verified.serving_executor(&plan) != ServingExecutor::Packed {
                return Ok(None);
            }
            let (_, annex) = verified.serve_body();
            let parameters = annex
                .1
                .as_deref()
                .ok_or_else(|| NativeStop::Entry("Serve lacks startup parameters".into()))?;
            let toolchain =
                build_identity::packed_toolchain(verified.recipe(), parameters, options)?;
            let provenance = Provenance {
                recipe: root,
                toolchain,
            };
            writer.obtain(
                packed_build_key(root, toolchain)?,
                provenance,
                deadline,
                cancel,
                Box::new(move |output| {
                    let mut options = options.clone();
                    options.output = output.to_owned();
                    place_or_none(verified.assemble_place_from(
                        &options,
                        Default::default(),
                        None,
                        Some(store),
                    ))
                }),
            )?
        }
        PackedSource::Admitted(release, lease) => {
            let (_, executor) = release.serving_plan(options)?;
            if executor != ServingExecutor::Packed {
                return Ok(None);
            }
            let root = release.root();
            let toolchain = release.packed_toolchain(options)?;
            let provenance = Provenance {
                recipe: root,
                toolchain,
            };
            writer.obtain(
                packed_build_key(root, toolchain)?,
                provenance,
                deadline,
                cancel,
                Box::new(move |output| {
                    let mut options = options.clone();
                    options.output = output.to_owned();
                    place_or_none(release.assemble_leased(lease, &options))
                }),
            )?
        }
    };
    Ok(product.map(PackedProduct))
}

impl RuntimeRelease {
    /// The offline planner owns a private writer. Its only product-free
    /// success is a proof. Inconclusive bounds continue through the ordinary
    /// assembler and sealed writer with the same admission, projection and
    /// library selection. No other request can join a plan's flight.
    pub fn offline_pack7(
        &self,
        lease: &ReleaseLease<'_>,
        options: &NativeOptions,
        deadline: Instant,
    ) -> Result<Option<PackedProduct>, NativeStop> {
        if self.serving_plan(options)?.1 != ServingExecutor::Packed {
            return Err(NativeStop::Entry("not a packed serving release".into()));
        }
        let recipe = self.root();
        let toolchain = self.packed_toolchain(options)?;
        let writer = writer::ProductWriter::new(writer::WriterLimits::INSTALLED);
        let product = writer.obtain(
            packed_build_key(recipe, toolchain)?,
            Provenance { recipe, toolchain },
            Some(deadline),
            None,
            Box::new(|output| {
                let mut options = options.clone();
                options.output = output.to_owned();
                let offline = self.recipe().launch.backend == wire::Backend::Llvm
                    && !self.recipe().has_foreign();
                match self.project_leased(lease, &options, offline)? {
                    runtime::Output::Proved => Ok(None),
                    runtime::Output::Product(product) => Ok(Some(product.identity)),
                }
            }),
        )?;
        Ok(product.map(PackedProduct))
    }

    /// Check module bytes against this admitted release before they are
    /// installed: the header it selects, a well-formed module, the Place
    /// entry roots and the serving pool's PACK-7 import mask.
    pub fn validate_packed_module(
        &self,
        options: &NativeOptions,
        module: &[u8],
        limits: &AdmissionLimits,
    ) -> Result<(), NativeStop> {
        let malformed = |why: &str| NativeStop::Module(format!("packed module {why}"));
        if module.len() as u64 > limits.object_bytes {
            return Err(malformed("exceeds the admitted object size"));
        }
        let main = self.recipe().serve().expect("admitted Serve");
        let parameters = self.closure.export.units[&main.identity]
            .annex
            .1
            .as_deref()
            .ok_or_else(|| NativeStop::Entry("Serve lacks startup parameters".into()))?;
        let recipe = &self
            .closure
            .place
            .as_ref()
            .ok_or_else(|| NativeStop::Entry("module requires a Place(binding) Serve".into()))?
            .recipe;
        let (options, _) = build_identity::module_options(self.recipe(), parameters, options)?;
        let parsed = hirsel_mod::Module::parse(module)
            .map_err(|why| malformed(&format!("is malformed: {why:?}")))?;
        let header = &parsed.header;
        let target = hirsel_core_layout::Target::from_triple(&options.target)
            .ok_or_else(|| NativeStop::Entry(format!("unsupported target {}", options.target)))?;
        let backend = match options.backend {
            Backend::Cranelift => hirsel_mod::Backend::Cranelift,
            Backend::Llvm => hirsel_mod::Backend::Llvm,
        };
        if header.target != target
            || header.backend != backend
            || header.policy != u64::from(options.recording)
            || header.abi != hirsel_mod::abi()
            || header.compiler != options.compiler.0
            || header.coreir != self.root()
            || recipe.root != self.root()
        {
            return Err(malformed("header differs from the admitted release"));
        }
        let read = |why: hirsel_mod::Malformed| malformed(&format!("is malformed: {why:?}"));
        let Role::Serve(wire::Serve::Place(placement)) = &main.role else {
            return Err(malformed("missing Place binding"));
        };
        let declaration = self.closure.export.units[&placement.factory.identity]
            .annex
            .declaration()
            .ok_or_else(|| malformed("missing serving declaration"))?;
        let serving = hirsel_mod::row("hirsel_core_serving_entry")
            .filter(|&row| hirsel_mod::private_runner_row(row))
            .ok_or_else(|| malformed("missing private serving import"))?;
        if !parsed.imports().any(|row| row == serving)
            || !parsed
                .entry(&placement.factory.identity.digest())
                .is_some_and(|entry| {
                    entry.role == EntryRole::ServingFactory
                        && entry.signature == declaration.adapter
                        && entry.waits == declaration.waits
                })
        {
            return Err(malformed("serving entry differs from the admitted Place"));
        }
        if !parsed
            .entry(&placement.registration.identity.digest())
            .is_some_and(|entry| entry.role == EntryRole::Activation && !entry.waits)
            || parsed.registration().map_err(read)? != Some(recipe.registration.descriptor())
        {
            return Err(malformed("registration differs from the admitted Place"));
        }
        if parsed.serving_factory().map_err(read)? != Some(recipe.factory.descriptor()) {
            return Err(malformed("serving factory differs from the admitted Place"));
        }
        if parsed
            .binding_table()
            .map_err(read)?
            .and_then(|table| table.schema)
            != Some(recipe.schema)
        {
            return Err(malformed("Store schema differs from the admitted Place"));
        }
        for (role, expected, name) in [
            (EntryRole::ClassInstall, &recipe.install, "class Install"),
            (EntryRole::Prepare, &recipe.prepare, "Prepare"),
        ] {
            let entry = parsed
                .entry(&expected.member)
                .filter(|entry| {
                    entry.role == role
                        && entry.signature == expected.signature
                        && entry.waits == expected.waits
                })
                .ok_or_else(|| {
                    malformed(&format!("{name} entry differs from the admitted Place"))
                })?;
            if role == EntryRole::ClassInstall
                && parsed.descriptor(&entry).map_err(read)?
                    != Some(expected.descriptor.descriptor())
            {
                return Err(malformed(
                    "class Install descriptor differs from the admitted Place",
                ));
            }
        }
        crate::native::placement::check_serving_pack7(&parsed)
    }
}
