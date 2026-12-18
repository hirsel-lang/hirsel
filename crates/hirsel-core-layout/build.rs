use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=HIRSEL_METADATA_CHECK");
    if env::var_os("HIRSEL_METADATA_CHECK").is_some() {
        return;
    }
    if cfg!(feature = "abort-renderer") {
        compile(
            "abort",
            "../../tools/native-toolchain/wasm32/rt/abort.c",
            &[
                "-std=c11",
                "-Oz",
                "-ffreestanding",
                "-ffunction-sections",
                "-fdata-sections",
            ],
        );
    }
    if cfg!(feature = "native-fault") {
        let mut flags = vec![
            "-std=c11",
            "-Oz",
            "-fno-asynchronous-unwind-tables",
            "-fno-unwind-tables",
        ];
        if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
            flags.push("-fno-plt");
        }
        compile("fault", "src/stack/fault.c", &flags);
    }
    if cfg!(feature = "native-prof") {
        compile("prof", "src/stack/prof.S", &[]);
    }
    if cfg!(feature = "native-spawn") {
        compile(
            "spawn",
            "src/stack/spawn.c",
            &["-std=c11", "-Oz", "-ffreestanding", "-fno-stack-protector"],
        );
        compile("child", "src/stack/child.S", &[]);
    }
    if cfg!(feature = "native-stack") {
        let arch = env::var("CARGO_CFG_TARGET_ARCH").expect("Cargo target architecture");
        compile("stack", &format!("src/stack/{arch}.S"), &[]);
    }
}

fn compile(name: &str, source: &str, flags: &[&str]) {
    println!("cargo:rerun-if-changed={source}");
    let target = env::var("TARGET")
        .expect("Cargo target triple")
        .replace("-ios-sim", "-ios-simulator");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let llvm = env::var_os("LLVM_SYS_231_PREFIX").map(PathBuf::from);
    let tool = |name: &str| {
        llvm.as_ref()
            .map_or_else(|| PathBuf::from(name), |root| root.join("bin").join(name))
    };
    let object = out.join(format!("{name}.o"));
    let archive = out.join(format!("libhirsel_{name}.a"));
    let compile = Command::new(tool("clang"))
        .args(flags)
        .args(["-fPIC", "-c", source, "-o"])
        .arg(&object)
        .arg(format!("--target={target}"))
        .status()
        .expect("run clang for native runtime object");
    assert!(compile.success(), "compile native runtime object");
    let bundle = Command::new(tool("llvm-ar"))
        .arg("crs")
        .arg(&archive)
        .arg(&object)
        .status()
        .expect("run llvm-ar for native runtime object");
    assert!(bundle.success(), "archive native runtime object");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=hirsel_{name}");
}
