//! Typed `std.codec` wire framing for `libexec/hirsel/hirsel-packed-place`.
//!
//! Field orders and variant tags match `compiler/hirsel-packed-place/cli.hirsel`,
//! `assemble_dedicated.hirsel`, and `assemble_dedicated_key.hirsel`.
use hirsel_client::codec::{CodecError, Reader, Wire, Writer, decode, encode};
use hirsel_code_admission::{AdmissionLimits, ObjectKind, publication::bundle_key};
use hirsel_core_ids::ContentHash;
use hirsel_pkg::publication_closure::{Key, write_bundle_prefix, write_member_prefix};
use std::collections::BTreeMap;
use std::io;

/// `place_project.CALLABLE`
pub const ROLE_CALLABLE: u32 = 0;
/// `hirsel_mod::EntryRole::ServingFactory`
pub const ROLE_SERVING_FACTORY: u32 = 1;
/// `place_project.PROGRAM`
pub const ROLE_PROGRAM: u32 = 3;
/// `hirsel_mod::EntryRole::ServingMethod`
pub const ROLE_SERVING_METHOD: u32 = 4;
/// `hirsel_mod::EntryRole::ServingHandler`
pub const ROLE_SERVING_HANDLER: u32 = 5;
/// `hirsel_mod::EntryRole::ServingTask`
pub const ROLE_SERVING_TASK: u32 = 6;

/// `Inline[u8, 32]` in `std.codec`: 32 raw bytes with no length prefix.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Hash32(pub [u8; 32]);

impl From<ContentHash> for Hash32 {
    fn from(hash: ContentHash) -> Self {
        Self(hash.0)
    }
}

impl From<Hash32> for ContentHash {
    fn from(hash: Hash32) -> Self {
        ContentHash(hash.0)
    }
}

impl From<[u8; 32]> for Hash32 {
    fn from(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

impl Wire for Hash32 {
    fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        let mut bytes = [0u8; 32];
        for slot in &mut bytes {
            *slot = u8::read(reader)?;
        }
        Ok(Self(bytes))
    }

    fn write(&self, writer: &mut Writer) -> Result<(), CodecError> {
        for byte in &self.0 {
            byte.write(writer)?;
        }
        Ok(())
    }
}

hirsel_client::wire! {
    struct Limits {
        recipe_bytes: u64,
        closure_objects: u64,
        object_bytes: u64,
        decoded_bytes: u64,
        members: u64,
        edges: u64,
        nesting: u64,
    }
}

impl From<&AdmissionLimits> for Limits {
    fn from(limits: &AdmissionLimits) -> Self {
        Self {
            recipe_bytes: limits.recipe_bytes as u64,
            closure_objects: limits.closure_objects as u64,
            object_bytes: limits.object_bytes,
            decoded_bytes: limits.decoded_bytes as u64,
            members: limits.members as u64,
            edges: limits.edges as u64,
            nesting: limits.nesting as u64,
        }
    }
}

hirsel_client::wire! {
    struct Root {
        definition: String,
        identity: Hash32,
        signature: Hash32,
        role: u32,
    }
}

hirsel_client::wire! {
    struct PackedRequest {
        recipe: Hash32,
        recipe_len: u64,
        decoded_bytes: u64,
        toolchain: Hash32,
        policy: u64,
        compiler: Hash32,
        coreir: Hash32,
        limits: Limits,
        bodies: Vec<Vec<u8>>,
        roots: Vec<Root>,
    }
}

hirsel_client::wire! {
    enum PackedReply {
        0 => Assembled(
            toolchain: Hash32,
            key: Hash32,
            module: Hash32,
            record: Vec<u8>,
            record_identity: Hash32,
            hmod: Vec<u8>
        ),
        1 => Unassembled(toolchain: Hash32, why: String),
    }
}

hirsel_client::wire! {
    enum Backend {
        0 => Direct,
        1 => Cranelift,
        2 => Llvm,
    }
}

impl From<hirsel_core_ir::release_recipe::Backend> for Backend {
    fn from(backend: hirsel_core_ir::release_recipe::Backend) -> Self {
        match backend {
            hirsel_core_ir::release_recipe::Backend::Cranelift => Self::Cranelift,
            hirsel_core_ir::release_recipe::Backend::Llvm => Self::Llvm,
        }
    }
}

hirsel_client::wire! {
    enum CodegenProfile {
        0 => Debug,
        1 => Size,
        2 => Release,
    }
}

impl CodegenProfile {
    pub const fn native_default(backend: &Backend) -> Self {
        match backend {
            Backend::Llvm => Self::Release,
            Backend::Direct | Backend::Cranelift => Self::Debug,
        }
    }
}

hirsel_client::wire! {
    enum OutputKind {
        0 => Executable,
        1 => Module,
        2 => StaticLibrary,
    }
}

hirsel_client::wire! {
    enum EntryMode {
        0 => Serve,
        1 => PackedInstall,
    }
}

hirsel_client::wire! {
    struct StdSideKeys {
        key: Hash32,
        lent_key: Option<Hash32>,
    }
}

hirsel_client::wire! {
    struct ToolchainInputs {
        compiler_identity: Hash32,
        runtime_digest: Hash32,
        linked_runtime_digest: Hash32,
        link_identity: Hash32,
        toolchain_image: Hash32,
        environment_digest: Hash32,
        engine_library_digest: Hash32,
        target_cpu: String,
        llvm_features: String,
    }
}

hirsel_client::wire! {
    struct DedicatedOptions {
        target: String,
        backend: Backend,
        codegen: CodegenProfile,
        output_kind: OutputKind,
        recording: bool,
        profiling: bool,
        debug_lines: bool,
        place_allowance: Option<u64>,
        stack_reserve: Option<u64>,
        instance_limit: Option<u64>,
        exec_grant_bases: Vec<Vec<u8>>,
        replay: Option<Vec<u8>>,
        logical_charge_report: Option<Vec<u8>>,
        source_pin: Option<Hash32>,
        guest_pin: Option<Hash32>,
        has_foreign_grants: bool,
        llvm_facts_disabled: bool,
        llvm_printed_oracle: bool,
        coverage_scope: Option<Vec<u8>>,
        test_admission: bool,
        store_teardown: bool,
        capture: bool,
        sim_world: bool,
        entry_mode: EntryMode,
        toolchain: ToolchainInputs,
        std_side: Option<StdSideKeys>,
    }
}

impl DedicatedOptions {
    /// Mirrors `assemble_dedicated_key.development_options` and launcher `NativeOptions::development`.
    pub fn development(
        target: String,
        backend: Backend,
        recording: bool,
        output_kind: OutputKind,
        toolchain: ToolchainInputs,
    ) -> Self {
        let codegen = CodegenProfile::native_default(&backend);
        Self {
            target,
            backend,
            codegen,
            output_kind,
            recording,
            profiling: false,
            debug_lines: false,
            place_allowance: None,
            stack_reserve: None,
            instance_limit: None,
            exec_grant_bases: Vec::new(),
            replay: None,
            logical_charge_report: None,
            source_pin: None,
            guest_pin: None,
            has_foreign_grants: false,
            llvm_facts_disabled: false,
            llvm_printed_oracle: false,
            coverage_scope: None,
            test_admission: false,
            store_teardown: false,
            capture: false,
            sim_world: false,
            entry_mode: EntryMode::Serve,
            toolchain,
            std_side: None,
        }
    }
}

hirsel_client::wire! {
    struct DedicatedKey {
        recipe_root: Hash32,
        emitter: Hash32,
        image: Hash32,
        codegen: Hash32,
        toolchain_fingerprint: Hash32,
        link_closure: Hash32,
        recording: bool,
        packed_install: bool,
        digest: Hash32,
    }
}

hirsel_client::wire! {
    struct AssembledExecutable {
        key: DedicatedKey,
        entry_function: u32,
        function_count: u64,
        code_bytes: u64,
        image: Vec<u8>,
        image_digest: Hash32,
    }
}

hirsel_client::wire! {
    struct DedicatedRequest {
        root: Hash32,
        frame: Vec<u8>,
        limits: Limits,
        options: DedicatedOptions,
    }
}

hirsel_client::wire! {
    enum DedicatedReply {
        0 => Executable(executable: AssembledExecutable),
        1 => Unexecutable(why: String),
    }
}

pub fn assemble_packed_with(
    request: &PackedRequest,
    run: impl FnOnce(&'static str, Vec<u8>) -> Result<Vec<u8>, String>,
) -> Result<PackedReply, String> {
    let input = encode(request).map_err(|e| format!("encode assemble-packed request: {e}"))?;
    let output = run("assemble-packed", input)?;
    decode(&output).map_err(|e| format!("decode assemble-packed reply: {e}"))
}

pub fn assemble_dedicated_with(
    request: &DedicatedRequest,
    run: impl FnOnce(&'static str, Vec<u8>) -> Result<Vec<u8>, String>,
) -> Result<DedicatedReply, String> {
    let input = encode(request).map_err(|e| format!("encode assemble-dedicated request: {e}"))?;
    let output = run("assemble-dedicated", input)?;
    decode(&output).map_err(|e| format!("decode assemble-dedicated reply: {e}"))
}

/// Encode a canonical `HIRSCLOS` closure bundle for `root`, with members sorted by `(kind, digest)`.
pub fn encode_closure_bundle(
    root: ContentHash,
    members: impl IntoIterator<Item = (ObjectKind, ContentHash, Vec<u8>)>,
) -> io::Result<Vec<u8>> {
    let mut ordered: BTreeMap<(u8, [u8; 32]), Vec<u8>> = BTreeMap::new();
    for (kind, hash, bytes) in members {
        let key = bundle_key(kind, hash);
        ordered.insert((key.kind, key.digest), bytes);
    }
    let root_key = bundle_key(ObjectKind::Recipe, root);
    let mut out = Vec::new();
    write_bundle_prefix(&mut out, root_key, ordered.len())?;
    for ((kind, digest), bytes) in ordered {
        write_member_prefix(&mut out, Key { kind, digest }, bytes.len())?;
        out.extend_from_slice(&bytes);
    }
    Ok(out)
}

/// Parse a `PACK-7: serving pool refuses import row <row> (<symbol>, class <class>)` message.
pub fn parse_pack7_refusal(why: &str) -> Option<(u16, String, String)> {
    let rest = why.strip_prefix("PACK-7: serving pool refuses import row ")?;
    let (row_str, tail) = rest.split_once(" (")?;
    let row = row_str.parse::<u16>().ok()?;
    let inner = tail.strip_suffix(')')?;
    let (symbol, class) = inner.rsplit_once(", class ")?;
    Some((row, symbol.to_owned(), class.to_owned()))
}

#[cfg(test)]
mod wire_laws {
    use super::*;
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    fn sample_limits() -> Limits {
        Limits {
            recipe_bytes: 65_536,
            closure_objects: 8,
            object_bytes: 65_536,
            decoded_bytes: 1_048_576,
            members: 8,
            edges: 8,
            nesting: 8,
        }
    }

    fn sample_toolchain() -> ToolchainInputs {
        ToolchainInputs {
            compiler_identity: Hash32([0x11; 32]),
            runtime_digest: Hash32([0x22; 32]),
            linked_runtime_digest: Hash32([0x22; 32]),
            link_identity: Hash32([0x33; 32]),
            toolchain_image: Hash32([0x44; 32]),
            environment_digest: Hash32([0x55; 32]),
            engine_library_digest: Hash32([0x66; 32]),
            target_cpu: String::new(),
            llvm_features: String::new(),
        }
    }

    #[test]
    fn hash32_encodes_as_32_raw_bytes_without_length_prefix() {
        let raw = encode(&Hash32([0xab; 32])).unwrap();
        assert_eq!(raw.len(), 32);
        assert!(raw.iter().all(|&b| b == 0xab));
        assert_eq!(decode::<Hash32>(&raw).unwrap(), Hash32([0xab; 32]));
    }

    #[test]
    fn packed_and_dedicated_wire_types_roundtrip_and_match_tags() {
        let packed_req = PackedRequest {
            recipe: Hash32([0x0a; 32]),
            recipe_len: 600,
            decoded_bytes: 4096,
            toolchain: Hash32([0x0b; 32]),
            policy: 0,
            compiler: Hash32([0x0c; 32]),
            coreir: Hash32([0x0d; 32]),
            limits: sample_limits(),
            bodies: vec![vec![1, 2, 3]],
            roots: vec![Root {
                definition: "local%2Fapp@1/main/quad".into(),
                identity: Hash32([0x02; 32]),
                signature: Hash32([0x22; 32]),
                role: ROLE_CALLABLE,
            }],
        };
        let bytes = encode(&packed_req).unwrap();
        assert_eq!(decode::<PackedRequest>(&bytes).unwrap(), packed_req);

        let unassembled = PackedReply::Unassembled(Hash32([0x0b; 32]), "PROG-9".into());
        let reply_bytes = encode(&unassembled).unwrap();
        assert_eq!(&reply_bytes[..4], &1u32.to_le_bytes());
        assert_eq!(decode::<PackedReply>(&reply_bytes).unwrap(), unassembled);

        assert_eq!(encode(&Backend::Direct).unwrap(), 0u32.to_le_bytes());
        assert_eq!(encode(&Backend::Cranelift).unwrap(), 1u32.to_le_bytes());
        assert_eq!(encode(&Backend::Llvm).unwrap(), 2u32.to_le_bytes());

        let ded_req = DedicatedRequest {
            root: Hash32([0xaa; 32]),
            frame: b"HIRSCLOS\x01".to_vec(),
            limits: sample_limits(),
            options: DedicatedOptions::development(
                "x86_64-unknown-linux-gnu".into(),
                Backend::Direct,
                false,
                OutputKind::Executable,
                sample_toolchain(),
            ),
        };
        let ded_bytes = encode(&ded_req).unwrap();
        assert_eq!(decode::<DedicatedRequest>(&ded_bytes).unwrap(), ded_req);
    }

    #[test]
    fn pack7_refusal_parser_extracts_row_symbol_and_class() {
        let parsed = parse_pack7_refusal(
            "PACK-7: serving pool refuses import row 42 (hirsel_core_ingress_right, class launch)",
        );
        assert_eq!(
            parsed,
            Some((
                42,
                "hirsel_core_ingress_right".to_owned(),
                "launch".to_owned(),
            ))
        );
        assert_eq!(parse_pack7_refusal("malformed: bad input"), None);
    }

    #[test]
    fn closure_bundle_sorts_members_canonically() {
        let root = ContentHash([0x03; 32]);
        let body = ContentHash([0x01; 32]);
        let group = ContentHash([0x02; 32]);
        let frame = encode_closure_bundle(
            root,
            [
                (ObjectKind::Recipe, root, b"recipe".to_vec()),
                (ObjectKind::Group, group, b"group".to_vec()),
                (ObjectKind::Body, body, b"body".to_vec()),
            ],
        )
        .unwrap();
        assert_eq!(&frame[..8], b"HIRSCLOS");
        assert_eq!(frame[8], 1);
        let mut reader =
            hirsel_pkg::publication_closure::BundleReader::open(&frame[..], 4096).unwrap();
        assert_eq!(
            reader
                .key(|kind| kind == ObjectKind::Recipe.code())
                .unwrap(),
            bundle_key(ObjectKind::Recipe, root)
        );
        assert_eq!(reader.number().unwrap(), 3);
        let mut kinds = Vec::new();
        for _ in 0..3 {
            let (key, len, mut payload) = reader.entry(|_| true).unwrap();
            let mut buf = Vec::new();
            payload.read_to_end(&mut buf).unwrap();
            assert_eq!(buf.len(), len);
            kinds.push(key.kind);
        }
        reader.end().unwrap();
        assert_eq!(
            kinds,
            vec![
                ObjectKind::Body.code(),
                ObjectKind::Group.code(),
                ObjectKind::Recipe.code(),
            ]
        );
    }

    fn locate_dev_packed_place() -> Option<(PathBuf, ContentHash)> {
        let driver = std::env::var_os("HIRSEL_DEV_TEST_DRIVER")?;
        let compiler = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)?
            .join(driver)
            .canonicalize()
            .ok()?;
        let root = hirsel_config_schema::install_layout::installed_toolchain_root(&compiler)
            .ok()
            .flatten()
            .or_else(|| compiler.parent())?
            .join(hirsel_config_schema::install_layout::LIBEXEC);
        let bin = root.join("hirsel-packed-place");
        let pin = root.join("hirsel-packed-place.pin");
        if !bin.is_file() || !pin.is_file() {
            return None;
        }
        let mut digest = [0u8; 32];
        std::fs::File::open(&pin)
            .ok()?
            .read_exact(&mut digest)
            .ok()?;
        Some((bin, ContentHash(digest)))
    }

    fn invoke_dev_binary(bin: &Path, verb: &str, input: Vec<u8>) -> (Option<i32>, Vec<u8>, String) {
        let mut child = Command::new(bin)
            .arg(verb)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn hirsel-packed-place");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&input)
            .expect("write request");
        let output = child.wait_with_output().expect("wait hirsel-packed-place");
        (
            output.status.code(),
            output.stdout,
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }

    #[test]
    fn live_binary_roundtrips_assemble_packed_and_assemble_dedicated() {
        let Some((bin, pin)) = locate_dev_packed_place() else {
            return;
        };
        assert_eq!(
            hirsel_compiler::worker_digest(&bin).unwrap(),
            pin,
            "hirsel-packed-place digest must match its .pin"
        );

        let run = |verb: &'static str, input: Vec<u8>| -> Result<Vec<u8>, String> {
            let (code, stdout, stderr) = invoke_dev_binary(&bin, verb, input);
            if code == Some(0) {
                Ok(stdout)
            } else {
                Err(format!("exit {code:?}: {stderr}"))
            }
        };

        // 1. `assemble-packed`: empty body list yields a decoded `PackedReply::Unassembled`
        //    echoing the caller's toolchain digest.
        let packed_req = PackedRequest {
            recipe: Hash32([0x0a; 32]),
            recipe_len: 64,
            decoded_bytes: 1024,
            toolchain: Hash32([0x0b; 32]),
            policy: 0,
            compiler: Hash32([0x0c; 32]),
            coreir: Hash32([0x0d; 32]),
            limits: sample_limits(),
            bodies: Vec::new(),
            roots: vec![Root {
                definition: "local%2Fapp@1/main/entry".into(),
                identity: Hash32([0x02; 32]),
                signature: Hash32([0x22; 32]),
                role: ROLE_CALLABLE,
            }],
        };
        let packed_reply = assemble_packed_with(&packed_req, run).unwrap();
        match packed_reply {
            PackedReply::Unassembled(toolchain, why) => {
                assert_eq!(toolchain, Hash32([0x0b; 32]));
                assert!(
                    why.contains("local%2Fapp@1/main/entry"),
                    "unexpected unassembled reason: {why}"
                );
            }
            other => panic!("expected Unassembled for missing body, got {other:?}"),
        }

        // 2. `assemble-dedicated`: invalid bundle magic yields a decoded `DedicatedReply::Unexecutable`.
        let ded_req = DedicatedRequest {
            root: Hash32([0xaa; 32]),
            frame: b"00000000".to_vec(),
            limits: sample_limits(),
            options: DedicatedOptions::development(
                "x86_64-unknown-linux-gnu".into(),
                Backend::Direct,
                false,
                OutputKind::Executable,
                sample_toolchain(),
            ),
        };
        let ded_reply = assemble_dedicated_with(&ded_req, run).unwrap();
        match ded_reply {
            DedicatedReply::Unexecutable(why) => {
                assert!(
                    why.contains("unsupported") || why.contains("framing"),
                    "unexpected unexecutable reason: {why}"
                );
            }
            other => panic!("expected Unexecutable for bad magic, got {other:?}"),
        }

        // 3. Unknown verb exits 2 with a diagnostic on stderr.
        let (code, stdout, stderr) = invoke_dev_binary(&bin, "no-such-verb", Vec::new());
        assert_eq!(code, Some(2));
        assert!(stdout.is_empty());
        assert!(stderr.contains("unknown verb"), "stderr: {stderr}");
    }
}
