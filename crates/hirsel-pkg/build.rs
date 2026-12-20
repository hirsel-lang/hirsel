use hirsel_config_schema::{pkg_v1, product_v1, toolchain_v1};
use std::{
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

#[path = "src/installed_bindings.rs"]
mod installed;
#[path = "build/vendor.rs"]
mod vendor;

/// The toolchain is not built yet, so this is a discovery read: the structure
/// alone ([`hirsel_config_schema::Config::structure`]).
fn manifest<T: hirsel_config_schema::Config>(path: &Path) -> T {
    println!("cargo:rerun-if-changed={}", path.display());
    T::structure(&fs::read(path).unwrap())
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

type Binding = (String, u32, Option<[u8; 32]>);

fn pin(path: &Path, alias: &str, root: &str) -> [u8; 32] {
    let digits = root
        .strip_prefix("sha256:")
        .filter(|hex| {
            hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
        .unwrap_or_else(|| {
            panic!(
                "{}: dependencies.{alias}: {root:?} is not a sha256 root",
                path.display()
            )
        });
    let mut pinned = [0u8; 32];
    for (i, byte) in pinned.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digits[2 * i..2 * i + 2], 16).unwrap();
    }
    pinned
}

fn installed_row(path: &Path, installed: &[String]) -> (String, u32, Vec<Binding>) {
    let package: pkg_v1::Package = manifest(path);
    let major: u32 = package
        .version
        .split('.')
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("{}: invalid version {:?}", path.display(), package.version));
    let closed = installed::closed(package.dependencies, installed)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut bindings: Vec<Binding> = closed
        .into_iter()
        .map(|(alias, package, major, root)| {
            (package, major, root.map(|root| pin(path, &alias, &root)))
        })
        .collect();
    bindings.sort_unstable();
    (package.name, major, bindings)
}

fn pinned(core: &Path, rows: &[(String, Vec<Binding>)], out: &Path, generated: &mut String) {
    let mut roots = std::collections::BTreeMap::new();
    for (package, bindings) in rows {
        for (name, major, root) in bindings {
            let Some(root) = root else { continue };
            if let Some((other, earlier)) = roots.insert((name, major), (package, *root))
                && earlier != *root
            {
                panic!(
                    "{other} and {package} pin {name}@{major} to {} and {}; the toolchain pins one root per identity",
                    vendor::spelling(&earlier),
                    vendor::spelling(root)
                );
            }
        }
    }
    let directory = core.join("vendor");
    println!("cargo:rerun-if-changed={}", directory.display());
    let vendor::Vendored { entries, records } =
        vendor::read(&directory).unwrap_or_else(|error| panic!("{error}"));
    for ((name, major), (package, root)) in &roots {
        assert!(
            entries.contains_key(root),
            "{package} pins {name}@{major} to {}, which core/vendor does not hold; run core/tools/toolchain_pins.py",
            vendor::spelling(root)
        );
    }
    let copies = out.join("vendor");
    fs::create_dir_all(&copies).unwrap();
    generated.push_str("pub const PINNED: &[([u8; 32], &[u8])] = &[\n");
    for (root, content) in entries {
        let name = vendor::spelling(&root)[7..].to_owned();
        fs::write(copies.join(&name), content).unwrap();
        writeln!(
            generated,
            "    ({root:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/vendor/{name}\"))),"
        )
        .unwrap();
    }
    generated.push_str("];\n");
    generated.push_str("pub const PINNED_RECORDS: &[([u8; 32], [u8; 32])] = &[\n");
    for (source, root) in records {
        writeln!(generated, "    ({source:?}, {root:?}),").unwrap();
    }
    generated.push_str("];\n");
}

fn toolchain_packages(
    core: &Path,
    product: &product_v1::Product,
    out: &Path,
    generated: &mut String,
) {
    let programs = core.join("programs");
    let inventory: toolchain_v1::Packages = manifest(&programs.join("toolchain-packages.hcfg"));
    assert!(
        !inventory.packages.iter().any(|name| name == "std"),
        "toolchain-packages.hcfg: std@1 has its own source inventory and binds no published package"
    );
    generated.push_str(
        "type ToolchainId = (&'static str, u32);\n\
         type ToolchainBinding = (&'static str, u32, Option<[u8; 32]>);\n\
         pub const TOOLCHAIN: &[(ToolchainId, &[ToolchainBinding])] = &[\n    ((\"std\", 1), &[]),\n",
    );
    let mut rows = Vec::new();
    for name in &inventory.packages {
        let path = programs.join(name).join("hirsel.hcfg");
        let (bound, major, bindings) = installed_row(&path, &inventory.packages);
        assert_eq!(&bound, name, "{}", path.display());
        writeln!(generated, "    (({name:?}, {major}), &{bindings:?}),").unwrap();
        rows.push((bound, bindings));
    }
    generated.push_str("];\n");
    let directories: std::collections::BTreeSet<_> = product
        .helpers
        .iter()
        .filter(|(_, helper)| helper.source_workspace.is_none())
        .filter_map(|(_, helper)| helper.package.as_ref())
        .collect();
    for dir in directories {
        assert_eq!(
            Path::new(dir).file_name().and_then(|p| p.to_str()),
            Some(dir.as_str()),
            "invalid helper package directory"
        );
        let (name, _, bindings) =
            installed_row(&programs.join(dir).join("hirsel.hcfg"), &inventory.packages);
        rows.push((name, bindings));
    }
    pinned(core, &rows, out, generated);
}

fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../core");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut generated = String::new();
    let repository = root.parent().unwrap();
    let product: product_v1::Product =
        manifest(&repository.join("tools/toolchain-dist/product.hcfg"));
    toolchain_packages(&root, &product, &out, &mut generated);
    for (symbol, name) in [
        ("LAUNCHER_SOCKET", product.sockets.launcher),
        ("OPERATOR_SOCKET", product.sockets.operator),
    ] {
        writeln!(generated, "pub const {symbol}: &str = {name:?};").unwrap();
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        let target = env::var("TARGET").unwrap();
        let (_, host) = product
            .hosts
            .into_iter()
            .find(|(triple, _)| *triple == target)
            .expect("registered macOS compiler host");
        writeln!(
            generated,
            "pub const DARWIN_LLVM_LIBRARY: &str = {:?};",
            host.llvm_library
        )
        .unwrap();
    }
    fs::write(out.join("bundled.rs"), generated).unwrap();
}
