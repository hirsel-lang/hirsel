use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const ENTRY_SOURCES: &[&str] = &[
    "src/data_decode/entry.c",
    "src/host/compiler.c",
    "src/host/defaults.c",
];

const EMBED_SOURCES: &[&str] = &["src/embed/defaults_embed.c"];

const HEADERS: &[&str] = &[
    "include/hirsel_core_rt.h",
    "include/hirsel_core_rt_host.h",
    "include/hirsel_core_rt_isolate.h",
    "include/hirsel_core_rt_publication.h",
    "include/hirsel_core_rt_sites.h",
    "include/hirsel_core_rt_tasks.h",
];

fn tool_path(llvm: Option<&Path>, name: &str) -> PathBuf {
    if let Some(root) = llvm {
        let candidate = root.join("bin").join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(name)
}

fn apple_sdk_root(target: &str) -> String {
    if let Ok(root) = env::var("SDKROOT")
        && !root.is_empty()
    {
        return root;
    }
    let sdk = if target.ends_with("-ios-sim") {
        "iphonesimulator"
    } else if target.contains("-ios") {
        "iphoneos"
    } else {
        "macosx"
    };
    let out = Command::new("xcrun")
        .args(["--sdk", sdk, "--show-sdk-path"])
        .output()
        .expect("run xcrun to locate the Apple SDK");
    assert!(
        out.status.success(),
        "xcrun --sdk {sdk} --show-sdk-path failed"
    );
    String::from_utf8(out.stdout)
        .expect("UTF-8 Apple SDK path")
        .trim()
        .to_string()
}

fn asan_enabled() -> bool {
    if env::var_os("CARGO_FEATURE_SANITIZER_ASAN").is_some() {
        return true;
    }
    env::var("CARGO_ENCODED_RUSTFLAGS")
        .map(|flags| flags.contains("sanitizer=address"))
        .unwrap_or(false)
}

fn compile_archive(
    clang: &Path,
    llvm_ar: &Path,
    target: &str,
    sdk_root: Option<&str>,
    asan: bool,
    out: &Path,
    lib_name: &str,
    sources: &[&str],
) {
    let mut objects = Vec::with_capacity(sources.len());
    for source in sources {
        let stem = Path::new(source)
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("C source stem");
        let object = out.join(format!("{lib_name}_{stem}.o"));
        let mut cmd = Command::new(clang);
        cmd.args([
            "-std=c11",
            "-Oz",
            "-fPIC",
            "-ffunction-sections",
            "-fdata-sections",
            "-I",
            "include",
        ]);
        if let Some(sdk) = sdk_root {
            cmd.args(["-isysroot", sdk]);
        }
        if asan {
            cmd.arg("-fsanitize=address");
        }
        cmd.arg(format!("--target={target}"))
            .args(["-c", source, "-o"])
            .arg(&object);
        let status = cmd
            .status()
            .unwrap_or_else(|e| panic!("run {} for {source}: {e}", clang.display()));
        assert!(status.success(), "compile {source}");
        objects.push(object);
    }
    let archive = out.join(format!("lib{lib_name}.a"));
    let _ = fs::remove_file(&archive);
    let status = Command::new(llvm_ar)
        .arg("crs")
        .arg(&archive)
        .args(&objects)
        .status()
        .unwrap_or_else(|e| panic!("run {} for {lib_name}: {e}", llvm_ar.display()));
    assert!(status.success(), "archive {lib_name}");
    println!("cargo:rustc-link-lib=static={lib_name}");
}

fn nonempty_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

fn find_decode_component(manifest_dir: &Path, target: &str) -> Option<PathBuf> {
    const ARCHIVE: &str = "libhirsel_data_decode_component.a";
    let mut candidates = Vec::new();
    if let Some(val) = env::var_os("HIRSEL_DATA_DECODE_COMPONENT")
        && !val.is_empty()
    {
        let p = PathBuf::from(val);
        if p.is_dir() {
            candidates.push(p.join(target).join(ARCHIVE));
            candidates.push(p.join(ARCHIVE));
        } else {
            candidates.push(p);
        }
    }
    if let Some(val) = env::var_os("HIRSEL_CORE_RT_ARCHIVE")
        && !val.is_empty()
    {
        candidates.push(PathBuf::from(val).with_file_name(ARCHIVE));
    }
    if let Some(val) = env::var_os("HIRSEL_MAC_MAPPED_SRCS")
        && !val.is_empty()
    {
        let dir = PathBuf::from(val);
        candidates.push(dir.join("crates/hirsel-core-rt").join(ARCHIVE));
        candidates.push(dir.join(target).join(ARCHIVE));
        candidates.push(dir.join(ARCHIVE));
    }
    candidates.push(manifest_dir.join(ARCHIVE));
    candidates.into_iter().find(|p| nonempty_file(p))
}

fn main() {
    for path in ENTRY_SOURCES.iter().chain(EMBED_SOURCES).chain(HEADERS) {
        println!("cargo:rerun-if-changed={path}");
    }
    for key in [
        "HIRSEL_METADATA_CHECK",
        "LLVM_SYS_231_PREFIX",
        "SDKROOT",
        "CARGO_ENCODED_RUSTFLAGS",
        "HIRSEL_DATA_DECODE_COMPONENT",
        "HIRSEL_CORE_RT_ARCHIVE",
        "HIRSEL_MAC_MAPPED_SRCS",
    ] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    if env::var_os("HIRSEL_METADATA_CHECK").is_some() {
        return;
    }

    let target = env::var("TARGET").expect("Cargo target triple");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"));
    let llvm = env::var_os("LLVM_SYS_231_PREFIX").map(PathBuf::from);
    let clang = tool_path(llvm.as_deref(), "clang");
    let llvm_ar = tool_path(llvm.as_deref(), "llvm-ar");
    let sdk_root = target.contains("apple").then(|| apple_sdk_root(&target));
    let asan = asan_enabled();

    println!("cargo:rustc-link-search=native={}", out.display());
    compile_archive(
        &clang,
        &llvm_ar,
        &target,
        sdk_root.as_deref(),
        asan,
        &out,
        "hirsel_data_decode_entry",
        ENTRY_SOURCES,
    );
    if env::var_os("CARGO_FEATURE_STANDALONE").is_none() {
        compile_archive(
            &clang,
            &llvm_ar,
            &target,
            sdk_root.as_deref(),
            asan,
            &out,
            "hirsel_embed_defaults",
            EMBED_SOURCES,
        );
    }

    if let Some(component) = find_decode_component(&manifest_dir, &target) {
        println!("cargo:rerun-if-changed={}", component.display());
        let staged = out.join("libhirsel_data_decode_component.a");
        fs::copy(&component, &staged).unwrap_or_else(|e| {
            panic!("stage {} to {}: {e}", component.display(), staged.display())
        });
        println!("cargo:rustc-link-lib=static=hirsel_data_decode_component");
    }
}
