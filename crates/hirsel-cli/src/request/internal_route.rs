#[path = "check_app/mod.rs"]
mod check_app;
use super::Outcome;
use crate::request::launch::dev::compiler;
use hirsel_core_driver::installation::Installed;
use hirsel_core_ids::{
    CompilerIdentity,
    encoding::{encode_fixed, read_fixed},
};
use std::{path::Path, sync::LazyLock};

#[derive(Debug, PartialEq, serde::Deserialize)]
pub(super) enum Action {
    Pass,
    Build,
    Dev,
    Compile,
    Publish,
    Compare,
    Libraries(bool),
    Pack(bool),
    Images,
    Stage(Option<usize>, Option<usize>),
    Invalid(String),
    Docs,
    InstallHelper,
    CheckApp,
    PlanDependencies,
}

fn plan(args: &[String]) -> (bool, Action) {
    type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.internal-route.v1",
                include_bytes!(concat!("../../internal-route.", "ir")),
                include_bytes!(concat!("../../internal-route.", "digest")),
            )
            .expect("sealed internal route"),
        )
    });
    let names = (
        hirsel_core_ids::module_build::WORKER,
        compiler::WORKER,
        hirsel_compiler::grant::module::WORKER,
        hirsel_compiler::PUBLICATION_WORKER,
        hirsel_compiler::grant::app::WORKER_ARG,
        hirsel_compiler::grant::dependencies::WORKER_ARG,
    );
    let input =
        encode_fixed(&(names, args.len(), &args[..args.len().min(6)])).expect("internal arguments");
    read_fixed(&PROGRAM(input).expect("internal route")).expect("sealed internal action")
}

/// Confined Compiler children rely on their parent to hold the generation lease.
pub fn is_compiler_worker(args: &[String]) -> bool {
    plan(args).0
}

pub(super) fn route(args: &[String]) -> Action {
    plan(args).1
}

impl Action {
    pub(super) fn compiler_worker(&self, compiler: CompilerIdentity) -> Option<i32> {
        Some(match self {
            Self::Dev => compiler::run_worker(compiler),
            Self::PlanDependencies => hirsel_compiler_worker::workspace::serve_bounded(
                |caps| caps.total,
                |_, caps, bytes| {
                    hirsel_cli_package::dependencies::plan(
                        compiler,
                        caps.raw,
                        caps.packages,
                        caps.output,
                        bytes,
                    )
                },
            ),
            Self::CheckApp => check_app::serve(compiler),
            Self::Compile => crate::request::module::compile_source(compiler),
            Self::Publish => {
                hirsel_core_driver::native::recipe_build::run_publication_worker(compiler)
            }
            _ => return None,
        })
    }

    pub(super) fn try_run(
        self,
        compiler: CompilerIdentity,
        args: &[String],
    ) -> Result<Option<Outcome>, Box<dyn std::error::Error>> {
        if let Some(request) = crate::app_bundle::image_request(args)? {
            return super::run_compiler(compiler, request, None, false).map(Some);
        }
        let path = |i: usize| Path::new(&args[i]);
        match self {
            Self::Compare => hirsel_store::compare_pack_stores(path(1), path(2), &args[3..])?,
            Self::Libraries(source) => {
                let digest = Installed::prepare_libraries(
                    compiler,
                    path(1),
                    &args[2],
                    source.then(|| path(3)),
                    &args[4..],
                )?;
                println!("{digest}");
            }
            Self::Pack(true) => {
                Installed::reproduce_platform(compiler, path(1), path(2), &args[4], path(6))?
            }
            Self::Pack(false) => {
                use ring::signature::Ed25519KeyPair;
                let key = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
                    .map_err(|_| "creating the platform signing key failed")?;
                let signer = Ed25519KeyPair::from_pkcs8(key.as_ref())
                    .map_err(|_| "invalid platform signing key")?;
                Installed::publish_platform(compiler, path(1), path(2), &args[4], &signer)?;
            }
            Self::Images => {
                let installed = Installed::at(path(1))?
                    .ok_or("toolchain-images requires an installed prefix")?;
                let scratch = tempfile::tempdir()?;
                installed.produce_images(
                    compiler,
                    scratch.path(),
                    &mut hirsel_core_driver::Meter::new(false),
                )?;
            }
            Self::Docs => crate::docs::produce::run_cli(compiler, &args[1..])?,
            Self::InstallHelper => {
                hirsel_core_driver::native::install_elf_helper(path(1), path(2))?
            }
            Self::Stage(libraries, example) => hirsel_cli_package::package_add::edit::stage(
                compiler,
                path(1),
                libraries.map(path),
                example.map(path),
            )?,
            Self::Invalid(message) => return Err(message.into()),
            _ => return Ok(None),
        }
        Ok(Some(Outcome::Exit(0)))
    }
}

#[cfg(test)]
#[path = "internal_route_tests.rs"]
mod tests;
