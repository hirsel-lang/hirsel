fn with_link_wrappers(
    dir: &Path,
    name: &str,
    runtime: &Path,
    observer: &Path,
    symbols: &[&str],
) -> (PathBuf, PathBuf) {
    let quote = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "'\\''"));
    let (runtime, args) = match crate::host::HOST_TARGET.object_format() {
        hirsel_core_layout::ObjectFormat::Elf => {
            let flags = symbols
                .iter()
                .map(|symbol| format!(" -Wl,--wrap={symbol}"))
                .collect::<String>();
            (runtime.to_owned(), format!("{}{flags}", quote(observer)))
        }
        hirsel_core_layout::ObjectFormat::MachO => {
            let cc = native_options(Backend::Cranelift, dir).link;
            let objcopy = cc.driver().with_file_name("llvm-objcopy");
            let rename = |input: &Path, output: &Path, from: &str, to: &str| {
                let mut args = Command::new(&objcopy);
                for symbol in symbols {
                    args.arg(format!("--redefine-sym={from}{symbol}={to}{symbol}"));
                }
                command(args.arg(input).arg(output)).unwrap();
            };
            let wrapped = dir.join("wrapped-runtime.a");
            let aliases = dir.join("wrapped-observer.o");
            rename(runtime, &wrapped, "_", "___real_");
            rename(observer, &aliases, "___wrap_", "_");
            (wrapped, quote(&aliases))
        }
    };
    (runtime, appending_driver(dir, name, &args))
}

#[test]
#[ignore = "explicit native integration target"]
fn a_slab_image_imports_only_what_its_host_defines() {
    if !slab::hosts(Some(crate::host::HOST_TARGET)) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = "
fn ops64(x: f64, y: f64) -> f64 {
    let a = float.sqrt(x) + float.abs(y) + float.floor(x) + float.ceil(x)
    let b = float.trunc(x) + float.round(x) + float.round_even(x)
    a + b + float.mul_add(x, y, x)
}
fn ops32(x: f32, y: f32) -> f32 {
    let a = float.sqrt(x) + float.abs(y) + float.floor(x) + float.ceil(x)
    let b = float.trunc(x) + float.round(x) + float.round_even(x)
    a + b + float.mul_add(x, y, x)
}
pub fn main(arguments: Args) -> Result[(), Exit] {
    let n: f64 = float.from_int(args.len(arguments))
    let m = float.narrow(n)
    let x = ops64(n + 0.5, n) + float.widen(ops32(m + 0.5f32, m))
    if float.gt(x, 1000.0) { Error(Exit(status: 1)) } else { Ok(()) }
}
";
    let mut request = source_request(source, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let options = native_options(Backend::Cranelift, dir.path());
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let built = product.build(&entry, &options).unwrap();
    let script = std::fs::read(&built.executable).unwrap();
    let start =
        hirsel_mod::slab::image_start(&script).expect("a development build is a slab script");
    let image = hirsel_mod::slab::Image::parse(&script[start..]).unwrap();
    let defined: BTreeSet<String> = slab::runtime_names(&std::fs::read(&options.runtime).unwrap())
        .unwrap()
        .into_iter()
        .collect();
    let undefined: BTreeSet<&str> = image
        .imports
        .iter()
        .map(String::as_str)
        .filter(|name| !defined.contains(*name))
        .collect();
    assert!(
        undefined.is_empty(),
        "the slab host defines no {undefined:?}"
    );
}

fn fixture_abi_section() -> &'static str {
    match crate::host::HOST_TARGET.object_format() {
        hirsel_core_layout::ObjectFormat::Elf => ".hirsel_abi",
        hirsel_core_layout::ObjectFormat::MachO => "__TEXT,__hirsel_abi",
    }
}
