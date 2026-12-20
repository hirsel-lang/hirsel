//! Dedicated Direct objects use the registered static kit, never a host C driver.
use super::{Flavour, Installed, MissingInstalledLinkInput, packed_place::ToolchainInputs};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_core_layout::{ObjectFormat, Target};
use std::{
    fs, io,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
};

const MARKER: &str = "__HIRSEL_LINK_INPUTS__";
pub(crate) struct LinkRecipe {
    editor: &'static str,
    linker: PathBuf,
    args: Vec<String>,
    elf: bool,
}

fn digest(path: &Path) -> io::Result<ContentHash> {
    let mut file = fs::File::open(path)?;
    ContentHash::of_stream("hirsel.text.v1", file.metadata()?.len(), |out| {
        io::copy(&mut file, out).map(drop)
    })
}

pub(crate) fn runtime_identity(path: &Path) -> io::Result<ContentHash> {
    Ok(ContentHash::of_parts(
        "hirsel.core-runtime.v2",
        [digest(path)?.0.as_slice()],
    ))
}

pub(super) fn check_runtime(kit: &Installed, target: &str, flavour: Flavour) -> io::Result<()> {
    let path = super::installed_runtime(kit, target, flavour)?;
    let found = digest(&path)?;
    let registered = kit
        .registered_runtime_digest(target, flavour)?
        .ok_or_else(|| io::Error::other("missing runtime registration"))?;
    if registered != found {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "installed runtime archive {} digest mismatch: registered {registered}, found {found}",
                path.display()
            ),
        ));
    }
    Ok(())
}

pub(crate) fn link_closure(inputs: &ToolchainInputs) -> Result<ContentHash, String> {
    let reply = crate::packed_place(
        "link-closure",
        [inputs.link_identity.0, inputs.linked_runtime_digest.0].concat(),
    )?;
    Ok(ContentHash(
        reply
            .try_into()
            .map_err(|_| "invalid link-closure digest")?,
    ))
}

pub(crate) fn dedicated_toolchain(
    identity: CompilerIdentity,
    kit: &Installed,
    target: &str,
    flavour: Flavour,
) -> Result<(PathBuf, LinkRecipe, ToolchainInputs), String> {
    let runtime = super::installed_runtime(kit, target, flavour).map_err(|e| e.to_string())?;
    let runtime_digest = runtime_identity(&runtime).map_err(|e| e.to_string())?;
    let (recipe, link) = LinkRecipe::read(kit, target).map_err(|e| super::diagnostic(&e))?;
    let image = ContentHash::of_parts(
        "hirsel.direct-installed-kit.v1",
        [link.0.as_slice(), &runtime_digest.0],
    );
    let inputs = ToolchainInputs {
        compiler_identity: identity.0.into(),
        runtime_digest: runtime_digest.into(),
        linked_runtime_digest: runtime_digest.into(),
        link_identity: link.into(),
        toolchain_image: image.into(),
        environment_digest: ContentHash::of_bytes(&[]).into(),
        engine_library_digest: [0; 32].into(),
        target_cpu: String::new(),
        llvm_features: String::new(),
    };
    Ok((runtime, recipe, inputs))
}

impl LinkRecipe {
    fn read(kit: &Installed, target: &str) -> io::Result<(Self, ContentHash)> {
        #[derive(serde::Deserialize)]
        struct Recipe {
            schema: u32,
            target: String,
            args: Vec<String>,
        }
        let path = kit
            .link(target)
            .ok_or_else(|| io::Error::other("missing installed linker recipe"))?;
        let recipe: Recipe = serde_json::from_slice(&fs::read(path)?)?;
        let invalid = || io::Error::other("invalid installed link recipe");
        if recipe.schema != 5
            || recipe.target != target
            || recipe.args.iter().filter(|a| *a == MARKER).count() != 1
        {
            return Err(invalid());
        }
        let (elf, editor) = match Target::from_triple(target)
            .ok_or_else(invalid)?
            .object_format()
        {
            ObjectFormat::Elf => (true, "ld.lld"),
            ObjectFormat::MachO => (false, "ld64.lld"),
        };
        let root = kit.root.canonicalize()?;
        let mut files = Vec::new();
        let mut args = recipe.args.clone();
        for arg in &mut args {
            let relative = Path::new(arg.as_str());
            if relative.starts_with("link/kit")
                && relative
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                files.push(relative.to_path_buf());
                *arg = root.join(relative).to_str().ok_or_else(invalid)?.to_owned();
            } else if arg != MARKER
                && (arg.contains('/')
                    || arg.starts_with('@')
                    || elf
                        && !matches!(
                            arg.as_str(),
                            "-pie"
                                | "--eh-frame-hdr"
                                | "--hash-style=gnu"
                                | "-z"
                                | "noexecstack"
                                | "--fix-cortex-a53-843419"
                                | "--undefined=__cxa_thread_atexit_impl"
                                | "-static"
                                | "--no-dynamic-linker"
                                | "text"
                        ))
            {
                return Err(invalid());
            }
        }
        if elf {
            files.sort();
            files.dedup();
        }
        files.push("bin/ld.lld".into());
        if let Some(library) = crate::host::INSTALLED_LINKER_LIBRARY {
            files.push(library.into());
        }
        let mut placed = Vec::new();
        for file in &files {
            let path = root.join(file);
            if !path.is_file() {
                return Err(MissingInstalledLinkInput::at(&path));
            }
            if !path.canonicalize()?.starts_with(&root) {
                return Err(invalid());
            }
            placed.push((file.as_path(), digest(&path)?));
        }
        let pins = placed.iter().map(|(p, h)| (*p, h)).collect::<Vec<_>>();
        let key = hirsel_code_admission::installation::installed_key(
            target,
            editor.as_ref(),
            &recipe.args,
            &pins,
            &[],
        )?;
        Ok((
            Self {
                editor,
                linker: root.join("bin/ld.lld"),
                args,
                elf,
            },
            key,
        ))
    }

    pub(crate) fn link(&self, object: &Path, runtime: &Path, output: &Path) -> io::Result<()> {
        let scratch = tempfile::tempdir_in(output.parent().unwrap())?;
        let mut command = std::process::Command::new(&self.linker);
        command
            .arg0(self.editor)
            .env_clear()
            .current_dir(scratch.path());
        if self.elf {
            let sites = hirsel_core_layout::source_positions::ELF_SECTION;
            fs::write(
                scratch.path().join("layout"),
                format!("SECTIONS {{\n{sites} : {{ *({sites}) }}\n}} INSERT AFTER .eh_frame;\n"),
            )?;
            command
                .args([
                    "--gc-sections",
                    "--undefined=hirsel_code_revision",
                    "--strip-debug",
                    "-T",
                    "layout",
                ])
                .arg(format!("--threads={}", hirsel_guard::jobs().max(1)));
        }
        for arg in &self.args {
            if arg == MARKER {
                command
                    .arg(std::path::absolute(object)?)
                    .arg(std::path::absolute(runtime)?);
            } else {
                command.arg(arg);
            }
        }
        let result = command
            .arg(if self.elf { "-O0" } else { "-S" })
            .args(["-o", "program"])
            .output()?;
        if !result.status.success() {
            return Err(io::Error::other(format!(
                "installed linker {}: {}",
                result.status,
                String::from_utf8_lossy(&result.stderr)
            )));
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "scratch image pending assembly publication"
        )]
        fs::rename(scratch.path().join("program"), output)
    }
}
