//! Package one closed, ahead-of-time Compute object. No Place runtime or
//! process-wide entry slot participates in the archive.
use crate::native::{NativeOptions, command};
use crate::tool_inputs::{tool_command, tool_dir};
use hirsel_core_contained::compile;
use hirsel_core_layout::{ObjectFormat, Target};
use sha2::{Digest, Sha256};
use std::{fs, io, path::PathBuf};

mod stack;

pub struct NativeCompute {
    pub archive: Vec<u8>,
    pub header: String,
    pub descriptor: Vec<u8>,
    pub symbol: String,
}

pub fn link_compute_host(
    options: &NativeOptions,
    inputs: &[PathBuf],
) -> Result<(), crate::NativeStop> {
    let (_, recipe) = crate::tool_inputs::toolchain_for_runtime(
        &options.link,
        &options.target,
        &options.runtime,
        options.registered_runtime_digest,
    )?;
    // This host links a foreign archive. The static executable recipe
    // presupposes compiler builtins from the standalone Hirsel runtime.
    let recipe = recipe.native_foreign.as_deref().unwrap_or(&recipe);
    crate::native::direct_link(recipe, inputs, None, &options.output, false, false, false)
}

pub fn native_compute(
    image: &[u8],
    target: Target,
    options: &NativeOptions,
) -> io::Result<NativeCompute> {
    let descriptor = compile::compute_descriptor(image).map_err(io::Error::other)?;
    let envelope: serde_json::Value = serde_json::from_slice(descriptor)?;
    let product = &envelope["descriptor"];
    if product["target"] != target.triple() || options.target != target.triple() {
        return Err(io::Error::other(
            "native Compute target differs from resolved program",
        ));
    }
    let pages = product["memoryPages"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| io::Error::other("invalid Compute memory profile"))?;
    let hash: [u8; 32] = Sha256::digest(image).into();
    let symbol = format!("hirsel_compute_v2_{}", hirsel_core_ids::ContentHash(hash));
    let (ir, graph) = compile::native::lower(
        image,
        pages,
        descriptor,
        &symbol,
        product["privateMemory"]
            .as_bool()
            .ok_or_else(|| io::Error::other("missing Compute memory policy"))?,
    )
    .map_err(io::Error::other)?;
    let object =
        hirsel_llvm_lazy::compile_ir_for_target(&ir, true, target).map_err(io::Error::other)?;
    let bytes = stack::check(&object, &graph)?;
    let header = include_str!("native/compute.h")
        .replace("@STACK@", &bytes.to_string())
        .replace("@SYMBOL@", &symbol);
    let work = tempfile::tempdir()?;
    let dir = tool_dir(&options.link)?;
    let run = |tool: &str, args: &[&str]| {
        command(
            tool_command(dir.join(tool))
                .current_dir(work.path())
                .args(args),
        )
        .map_err(|e| io::Error::other(e.to_string()))
    };
    fs::write(work.path().join("compute.o"), &object)?;
    // The marker relocations are build evidence. Leaving them in a read-only
    // ELF section would require dynamic text relocations in a PIE host.
    let format = match target.object_format() {
        ObjectFormat::Elf => {
            run(
                "llvm-objcopy",
                &["--remove-section=.llvm_stackmaps", "compute.o"],
            )?;
            "--format=gnu"
        }
        ObjectFormat::MachO => "--format=darwin",
    };
    let member = fs::read(work.path().join("compute.o"))?;
    crate::native_entry::component::check_object(
        &symbol,
        &["calloc", "free"],
        &[
            "ceil",
            "ceilf",
            "floor",
            "floorf",
            "trunc",
            "truncf",
            "nearbyint",
            "nearbyintf",
            "roundeven",
            "roundevenf",
            "sqrt",
            "sqrtf",
            "fmin",
            "fminf",
            "fmax",
            "fmaxf",
            "bzero",
            "bcopy",
        ],
        target,
        &member,
    )
    .map_err(|e| {
        io::Error::other(format!(
            "native Compute object violates linkage policy: {e:?}"
        ))
    })?;
    run("llvm-ar", &["rcsD", format, "product.a", "compute.o"])?;
    Ok(NativeCompute {
        archive: fs::read(work.path().join("product.a"))?,
        header,
        descriptor: descriptor.to_vec(),
        symbol,
    })
}

#[test]
fn emitted_objects_carry_measurable_frames_on_every_native_target() {
    // One begin, one detail, and a shared zero-argument body. The last
    // returns the same integer through all four exports. This exercises the
    // actual optimizer, including its treatment of aliased export roots.
    let mut image = b"\0asm\x01\0\0\0".to_vec();
    let mut section = |id: u8, payload: &[u8]| {
        image.extend([id, u8::try_from(payload.len()).unwrap()]);
        image.extend(payload);
    };
    section(
        1,
        &[
            3, 96, 6, 127, 127, 126, 126, 126, 126, 1, 127, 96, 1, 127, 1, 127, 96, 0, 1, 127,
        ],
    );
    section(3, &[3, 0, 1, 2]);
    section(5, &[1, 1, 2, 2]);
    let mut exports = vec![7];
    for (name, kind, index) in [
        ("memory", 2, 0),
        ("hc_begin", 0, 0),
        ("hc_detail", 0, 1),
        ("hc_close", 0, 2),
        ("hc_release", 0, 2),
        ("hc_control", 0, 2),
        ("hc_run", 0, 2),
    ] {
        exports.push(name.len() as u8);
        exports.extend(name.as_bytes());
        exports.extend([kind, index]);
    }
    section(7, &exports);
    section(10, &[3, 4, 0, 32, 0, 11, 4, 0, 32, 0, 11, 4, 0, 65, 0, 11]);
    let name = "hirsel_compute_v2_1234";
    let (ir, graph) = compile::native::lower(&image, 2, b"{}", name, true).unwrap();
    for target in Target::ALL {
        let object = hirsel_llvm_lazy::compile_ir_for_target(&ir, true, target).unwrap();
        let size = stack::check(&object, &graph).unwrap_or_else(|e| panic!("{target:?}: {e}"));
        assert!(size > 65536);
        crate::native_entry::component::check_object(
            name,
            &["calloc", "free"],
            &["bzero"],
            target,
            &object,
        )
        .unwrap();
    }
}
