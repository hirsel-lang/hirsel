use hirsel_core_ids::{ContentHash, Sha256Digest};
use hirsel_data::Descriptor;
use std::{
    collections::BTreeSet,
    env, fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

#[path = "src/rules.rs"]
#[allow(dead_code)]
mod rules;
use rules::{MODULES, Sources};

const GENERATOR: &str = "../../.buck2/hirsel-config-export/schema-generator";

fn generate(args: &[&str], source: &str) -> String {
    assert!(source.len() <= 1 << 20, "schema bytes");
    let mut child = Command::new(GENERATOR)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("missing prepared schema generator");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{args:?}: {}", output.status);
    String::from_utf8(output.stdout).unwrap()
}

fn syntax_digest(source: &str) -> std::io::Result<ContentHash> {
    Sha256Digest::parse(&generate(&["--syntax"], source))
        .map(|digest| ContentHash(digest.0))
        .ok_or_else(|| std::io::Error::other("invalid schema syntax digest"))
}

fn main() {
    println!("cargo:rerun-if-changed={GENERATOR}");
    println!("cargo:rerun-if-changed=schemas");
    println!("cargo:rerun-if-changed=rules");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let base = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("schemas");
    for path in [
        rules::LOCK_SCHEMA,
        "../../../core/programs/platform/host-settings.hirsel",
        "../../../core/programs/runner/edge-policy-schema.hirsel",
        "../../../core/programs/registry_policy/policy-schema.hirsel",
    ] {
        println!("cargo:rerun-if-changed={}", base.join(path).display());
    }
    let mut out = String::new();
    let mut catalog = vec!["--catalog"];
    let mut shipped: BTreeSet<String> = fs::read_dir(base.join("../rules"))
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    for &(module, roots, with_grants) in MODULES {
        let files = Sources::read(&base, module, with_grants).unwrap();
        let mut args = vec!["--module", module];
        args.extend_from_slice(roots);
        let mut product: &str = generate(&args, &files.joined(true)).leak();
        for &root in roots {
            let (row, rest) = product.split_once('\n').expect("missing schema product");
            product = rest;
            let (digest, json) = row.split_once(' ').expect("missing descriptor digest");
            let schema = Descriptor::embedded(json.as_bytes(), digest).unwrap();
            assert_eq!((schema.module(), schema.root()), (module, root));
            catalog.extend([module, root]);
            if schema.hooked().is_some() {
                let name = format!("{module}.{root}.witness");
                let path = base.join("../rules").join(&name);
                let witness = files
                    .witness(&schema, &path, syntax_digest)
                    .unwrap_or_else(|e| panic!("{e}"));
                shipped.remove(&name);
                fs::write(dir.join(&name), witness).unwrap();
            } else {
                fs::write(dir.join(format!("{module}.{root}.json")), json).unwrap();
            }
        }
        out.push_str(product);
    }
    if let Some(orphan) = shipped.first() {
        panic!(
            "rules/{orphan} belongs to no hooked built-in root; delete it and run `hirsel builtin-rules`"
        );
    }
    out.push_str(&generate(&catalog, ""));
    fs::write(dir.join("schemas.rs"), out).unwrap();
}
