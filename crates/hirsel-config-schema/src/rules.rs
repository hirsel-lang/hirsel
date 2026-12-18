// Built-in schema sources and their rule artifacts. `build.rs` includes this
// file; the library exports it for the generator (`hirsel builtin-rules`),
// so the build and the generator join every schema source the same way.
// tools/self-hosting/config_export.py (SCHEMAS) exports the same files in the same order.

use hirsel_core_ids::{ContentHash, encoding};
use hirsel_data::Descriptor;
use std::{fs, io, path::Path};

pub const MODULES: &[(&str, &[&str], bool)] = &[
    (
        "pkg_v1",
        &[
            "Package",
            "Workspace",
            "VectorTests",
            "Lock",
            "EdgePolicy",
            "SavedAssets",
        ],
        true,
    ),
    ("registry", &["Settings"], false),
    ("user_v1", &["Config"], true),
    (
        "host_v1",
        &[
            "Host",
            "FleetDnsSteering",
            "Decision",
            "Network",
            "DevSession",
            "ResidentSession",
            "PackSession",
        ],
        true,
    ),
    ("exec_v1", &["Policy"], false),
    ("runner_profile_v1", &["RunnerProfileV1"], false),
    ("product_v1", &["Product", "HostInventoryV1"], true),
    ("toolchain_v1", &["Packages"], false),
    ("workloads_v1", &["Config"], true),
];

pub const LOCK_SCHEMA: &str = "../../../core/std/lock-schema.hirsel";

pub fn parts(module: &str, with_grants: bool) -> Vec<String> {
    let mut parts = vec![if module == "registry" {
        "../../../core/programs/registry_policy/policy-schema.hirsel".to_owned()
    } else {
        format!("{module}.hirsel")
    }];
    if module == "host_v1" {
        parts.push("../../../core/programs/platform/host-settings.hirsel".into());
    }
    if module == "pkg_v1" {
        parts.push(LOCK_SCHEMA.into());
        parts.push("../../../core/programs/runner/edge-policy-schema.hirsel".into());
    }
    if with_grants {
        parts.push("grants.hirsel".into());
    }
    parts
}

#[derive(Clone)]
pub struct Sources(pub Vec<(String, String)>);

impl Sources {
    pub fn read(base: &Path, module: &str, with_grants: bool) -> io::Result<Self> {
        parts(module, with_grants)
            .into_iter()
            .map(|path| {
                let text = fs::read_to_string(base.join(&path))?;
                Ok((path, text))
            })
            .collect::<io::Result<_>>()
            .map(Self)
    }

    pub fn joined(&self, include_lock: bool) -> String {
        self.0
            .iter()
            .filter(|(path, _)| include_lock || path != LOCK_SCHEMA)
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn binding(
        &self,
        schema: &Descriptor,
        syntax: fn(&str) -> io::Result<ContentHash>,
    ) -> io::Result<ContentHash> {
        let inputs = self
            .0
            .iter()
            .map(|(path, text)| {
                let digest = syntax(text).map_err(|e| io::Error::other(format!("{path}: {e}")))?;
                Ok((path, digest))
            })
            .collect::<io::Result<Vec<_>>>()?;
        encoding::key("hirsel.builtin.schema.v1", &(schema.digest(), inputs))
    }
}

const VERSION: &str = "hirsel.builtin.rules.v3";

fn seal(binding: ContentHash, witness: &[u8]) -> ContentHash {
    ContentHash::of_parts(VERSION, [&binding.0[..], witness])
}

pub fn artifact(binding: ContentHash, witness: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "{VERSION}\nschema {binding}\nseal {}\n",
        seal(binding, witness)
    )
    .into_bytes();
    out.extend_from_slice(witness);
    out
}

fn open_artifact<'a>(
    bytes: &'a [u8],
    schema: &Descriptor,
    binding: ContentHash,
) -> Result<&'a [u8], String> {
    let mut lines = bytes.splitn(4, |&b| b == b'\n');
    if lines.next() != Some(VERSION.as_bytes()) {
        return Err(format!("expected {VERSION}"));
    }
    if lines.next() != Some(format!("schema {binding}").as_bytes()) {
        return Err("stale schema or validation rules".into());
    }
    let checksum = lines.next();
    let witness = lines.next().ok_or("truncated witness")?;
    if checksum != Some(format!("seal {}", seal(binding, witness)).as_bytes()) {
        return Err("witness checksum mismatch".into());
    }
    let envelope = hirsel_data::guest::Envelope::open(witness)
        .map_err(|_| "invalid or stale compiler witness")?;
    let (actual, plan) = envelope
        .construction()
        .map_err(|_| "invalid construction plan")?;
    if actual.digest() != schema.digest() || actual.bytes() != schema.bytes() {
        return Err("witness describes a different schema".into());
    }
    if !plan.hooks.iter().map(|h| h.nominal).eq(schema.hooks()) {
        return Err("witness validation hooks differ from the schema".into());
    }
    Ok(witness)
}

impl Sources {
    pub fn witness(
        &self,
        schema: &Descriptor,
        path: &Path,
        syntax: fn(&str) -> io::Result<ContentHash>,
    ) -> Result<Vec<u8>, String> {
        let read = || {
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            let binding = self.binding(schema, syntax).map_err(|e| e.to_string())?;
            open_artifact(&bytes, schema, binding).map(<[u8]>::to_vec)
        };
        read().map_err(|e| format!("{}: {e}; run `hirsel builtin-rules`", path.display()))
    }
}
