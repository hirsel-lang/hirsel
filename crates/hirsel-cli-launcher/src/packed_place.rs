//! Typed `std.codec` wire framing for `libexec/hirsel/hirsel-packed-place`.
//!
//! Field orders and variant tags match `compiler/hirsel-packed-place/cli.hirsel`,
//! `assemble_dedicated.hirsel`, and `assemble_dedicated_key.hirsel`.
use hirsel_client::codec::{CodecError, Reader, Wire, Writer, decode, encode};
use hirsel_code_admission::{
    AdmissionLimits, AssemblyRecord, ObjectKey, ObjectKind,
    code_store::{CodeStore, Object},
    installation::Installed as AdmissionInstalled,
    limits, listing, packed, packed_build_key,
    publication::bundle_key,
};
use hirsel_core_driver::{
    NativeStop,
    code_admission::{ReleaseLease, RuntimeRelease},
};
use hirsel_core_ids::{CompilerIdentity, ContentHash, launch::GrantKind, sha256::Sha256Writer};
use hirsel_core_ir::release_recipe::{ObjectRef, Recipe, Role, Serve};
use hirsel_pkg::publication_closure::{Key, write_bundle_prefix, write_member_prefix};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// `hirsel_mod::EntryRole::Callable` (`place_project.CALLABLE`)
pub const ROLE_CALLABLE: u32 = hirsel_mod::EntryRole::Callable as u32;
/// `hirsel_mod::EntryRole::Activation`
pub const ROLE_ACTIVATION: u32 = hirsel_mod::EntryRole::Activation as u32;
/// `hirsel_mod::EntryRole::LocalCallable`
pub const ROLE_LOCAL_CALLABLE: u32 = hirsel_mod::EntryRole::LocalCallable as u32;
/// `hirsel_mod::EntryRole::Program` (`place_project.PROGRAM`)
pub const ROLE_PROGRAM: u32 = hirsel_mod::EntryRole::Program as u32;
/// `hirsel_mod::EntryRole::ServingFactory`
pub const ROLE_SERVING_FACTORY: u32 = hirsel_mod::EntryRole::ServingFactory as u32;
/// `hirsel_mod::EntryRole::ClassInstall`
pub const ROLE_CLASS_INSTALL: u32 = hirsel_mod::EntryRole::ClassInstall as u32;
/// `hirsel_mod::EntryRole::Prepare`
pub const ROLE_PREPARE: u32 = hirsel_mod::EntryRole::Prepare as u32;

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
        2 => Proved(toolchain: Hash32),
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

pub fn assemble_packed(request: &PackedRequest) -> Result<PackedReply, String> {
    assemble_packed_with(request, crate::packed_place)
}

pub fn assemble_packed_offline(request: &PackedRequest) -> Result<PackedReply, String> {
    assemble_packed_with(request, |verb, input| {
        crate::packed_place_with(verb, &["--offline-pack7"], input)
    })
}

/// Encode a `PackedRequest` with an optional trailing `std.codec` `Bytes` payload carrying the
/// canonical `HIRSCLOS` closure bundle for `request.recipe`.
pub fn encode_packed_request_with_frame(
    request: &PackedRequest,
    frame: Option<&[u8]>,
) -> Result<Vec<u8>, CodecError> {
    let mut writer = Writer::new(false);
    request.write(&mut writer)?;
    if let Some(frame) = frame {
        writer.count(frame.len())?;
        for byte in frame {
            byte.write(&mut writer)?;
        }
    }
    Ok(writer.finish())
}

pub fn assemble_packed_with_frame(
    request: &PackedRequest,
    frame: Option<&[u8]>,
    offline: bool,
) -> Result<PackedReply, String> {
    let extra: &[&str] = if offline { &["--offline-pack7"] } else { &[] };
    let output = crate::packed_place_stream("assemble-packed", extra, |out| {
        stream_packed_request_header(
            out,
            request.recipe,
            request.recipe_len,
            request.decoded_bytes,
            request.toolchain,
            request.policy,
            request.compiler,
            request.coreir,
            &request.limits,
        )?;
        write_count(out, request.bodies.len())?;
        for body in &request.bodies {
            write_count(out, body.len())?;
            out.write_all(body)?;
        }
        let mut roots = Writer::new(false);
        Wire::write_list(&request.roots, &mut roots)
            .map_err(|e| io::Error::other(format!("encode roots: {e}")))?;
        out.write_all(&roots.finish())?;
        if let Some(frame) = frame {
            write_count(out, frame.len())?;
            out.write_all(frame)?;
        }
        Ok(())
    })?;
    decode(&output).map_err(|e| format!("decode assemble-packed reply: {e}"))
}

fn write_count(out: &mut dyn Write, count: usize) -> io::Result<()> {
    let n = u32::try_from(count).map_err(|_| io::Error::other("std.codec count overflow"))?;
    out.write_all(&n.to_le_bytes())
}

#[allow(clippy::too_many_arguments)]
fn stream_packed_request_header(
    out: &mut dyn Write,
    recipe: Hash32,
    recipe_len: u64,
    decoded_bytes: u64,
    toolchain: Hash32,
    policy: u64,
    compiler: Hash32,
    coreir: Hash32,
    limits: &Limits,
) -> io::Result<()> {
    let mut header = Writer::new(false);
    recipe
        .write(&mut header)
        .and_then(|()| recipe_len.write(&mut header))
        .and_then(|()| decoded_bytes.write(&mut header))
        .and_then(|()| toolchain.write(&mut header))
        .and_then(|()| policy.write(&mut header))
        .and_then(|()| compiler.write(&mut header))
        .and_then(|()| coreir.write(&mut header))
        .and_then(|()| limits.write(&mut header))
        .map_err(|e| io::Error::other(format!("encode PackedRequest header: {e}")))?;
    out.write_all(&header.finish())
}

pub fn assemble_dedicated(request: &DedicatedRequest) -> Result<DedicatedReply, String> {
    assemble_dedicated_with(request, crate::packed_place)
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

pub(crate) fn pack7_stop(why: &str) -> NativeStop {
    if let Some((row, _, _)) = parse_pack7_refusal(why)
        && let Some(&(symbol, class)) = hirsel_mod::ROWS.get(row as usize)
    {
        return NativeStop::Pack7 {
            row: u32::from(row),
            symbol,
            class: super::pack7_class_name(class),
        };
    }
    NativeStop::Entry(why.to_owned())
}

/// Deterministic packed assembly toolchain digest derived from the installed
/// `hirsel-packed-place.pin`, compiler identity, target triple, and module ABI.
pub(crate) fn packed_toolchain(
    compiler: CompilerIdentity,
    target: &str,
    installed: &AdmissionInstalled,
) -> Result<ContentHash, String> {
    let pin_path = installed.libexec(hirsel_compiler::plans::PACKED_PLACE_PIN_NAME);
    let mut file =
        std::fs::File::open(&pin_path).map_err(|e| format!("{}: {e}", pin_path.display()))?;
    let mut pin = [0u8; 32];
    file.read_exact(&mut pin)
        .map_err(|e| format!("{}: {e}", pin_path.display()))?;
    if pin == [0u8; 32] || file.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
        return Err(format!("invalid pin {}", pin_path.display()));
    }
    Ok(ContentHash::of_parts(
        "hirsel.packed-place-toolchain.v1",
        [
            compiler.0.0.as_slice(),
            target.as_bytes(),
            &hirsel_mod::abi().0,
            &pin,
        ],
    ))
}

/// Whether `release` serves as a packed Place module (matching `ServingExecutor::Packed`).
pub(crate) fn is_packed_serving_release(release: &RuntimeRelease) -> Result<bool, String> {
    if !release.serves_place() || release.recipe().has_foreign() {
        return Ok(false);
    }
    if !hirsel_core_layout::Target::from_triple(&release.recipe().launch.target)
        .is_some_and(|t| t.admits(hirsel_core_layout::OutputKind::Module).is_ok())
    {
        return Ok(false);
    }
    for binding in release.entry_bindings()? {
        let dedicated = if binding.kind == GrantKind::Cores {
            binding
                .values
                .first()
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0)
        } else {
            0
        };
        if binding.kind.process_parameter(dedicated) {
            return Ok(false);
        }
        if binding.kind == GrantKind::Net && !binding.values.is_empty() {
            let grant = hirsel_core_net::NetGrant::parse(&binding.values)?;
            if !grant.roots.is_empty() && GrantKind::Net.process_socket("UnixRoot") {
                return Ok(false);
            }
            for rule in &grant.rules {
                let word = match rule {
                    hirsel_core_net::GrantRule::Address(r) => r.direction().word(),
                    hirsel_core_net::GrantRule::Unix(r) => r.direction.word(),
                    hirsel_core_net::GrantRule::Tls(_)
                    | hirsel_core_net::GrantRule::TlsClient(_)
                    | hirsel_core_net::GrantRule::Resolve(_) => continue,
                };
                if GrantKind::Net.process_socket(word) {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

fn read_exact_with(
    open: &impl Fn(ObjectKind, ContentHash) -> io::Result<Object>,
    kind: ObjectKind,
    hash: ContentHash,
    expected_len: u64,
) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(usize::try_from(expected_len).unwrap_or(0));
    open(kind, hash)?
        .take(expected_len.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != expected_len {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("object {hash} length mismatch"),
        ));
    }
    Ok(bytes)
}

fn closure_bundle_with(
    open: &impl Fn(ObjectKind, ContentHash) -> io::Result<Object>,
    root: ContentHash,
    recipe_bytes: &[u8],
    recipe: &Recipe,
    limits: &AdmissionLimits,
) -> io::Result<Vec<u8>> {
    let budget = limits::budget(limits, None);
    let listed =
        listing::listed_objects(root, recipe, limits, &budget.debit()).map_err(io::Error::other)?;
    let mut members = Vec::with_capacity(listed.len() + 1);
    members.push((ObjectKind::Recipe, root, recipe_bytes.to_vec()));
    for (key, row) in listed {
        let bytes = read_exact_with(open, key.kind, key.hash, row.len)?;
        members.push((key.kind, key.hash, bytes));
    }
    encode_closure_bundle(root, members)
}

/// Build a canonical `HIRSCLOS` closure bundle for an already-decoded recipe in `code`.
pub fn closure_bundle_for_recipe(
    code: &CodeStore,
    root: ContentHash,
    recipe_bytes: &[u8],
    recipe: &Recipe,
    limits: &AdmissionLimits,
) -> io::Result<Vec<u8>> {
    closure_bundle_with(&|k, h| code.open(k, h), root, recipe_bytes, recipe, limits)
}

/// Read `root` and its entire listed closure from `code` into a canonical `HIRSCLOS` bundle.
pub fn closure_bundle_from_store(
    code: &CodeStore,
    root: ContentHash,
    limits: &AdmissionLimits,
) -> io::Result<(Recipe, u64, Vec<u8>)> {
    let max = limits.recipe_bytes as u64;
    let mut recipe_bytes = Vec::new();
    code.open(ObjectKind::Recipe, root)?
        .take(max.saturating_add(1))
        .read_to_end(&mut recipe_bytes)?;
    if recipe_bytes.len() as u64 > max {
        return Err(io::Error::new(
            io::ErrorKind::OutOfMemory,
            "recipe exceeds recipe_bytes limit",
        ));
    }
    if Recipe::hash(&recipe_bytes) != root {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "recipe hash mismatch",
        ));
    }
    let budget = limits::budget(limits, None);
    let recipe = Recipe::decode(&recipe_bytes, &budget.debit())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let len = recipe_bytes.len() as u64;
    let frame = closure_bundle_for_recipe(code, root, &recipe_bytes, &recipe, limits)?;
    Ok((recipe, len, frame))
}

fn bodies_with(
    open: &impl Fn(ObjectKind, ContentHash) -> io::Result<Object>,
    recipe: &Recipe,
    limits: &AdmissionLimits,
) -> io::Result<Vec<Vec<u8>>> {
    let budget = limits::budget(limits, None);
    let debit = budget.debit();
    let mut decoded_packs: BTreeMap<usize, hirsel_core_ir::normal::PackedClosure> = BTreeMap::new();
    let mut bodies = Vec::with_capacity(recipe.bodies.len());
    for pair in &recipe.bodies {
        let raw = match pair.pack {
            None => read_exact_with(open, ObjectKind::Body, pair.body.hash, pair.body.len)?,
            Some(pack_idx) => {
                let pack_idx = pack_idx as usize;
                let pack = match decoded_packs.entry(pack_idx) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(slot) => {
                        let pack_ref = recipe.packs.get(pack_idx).ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidData,
                                "body pack index out of range",
                            )
                        })?;
                        let encoded =
                            read_exact_with(open, ObjectKind::Body, pack_ref.hash, pack_ref.len)?;
                        let decoded = packed::decode_pack(&encoded, pack_ref.hash, &debit)
                            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                        slot.insert(decoded)
                    }
                };
                let entry_idx = pack.find_body(pair.body.hash).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "body missing from pack")
                })?;
                pack.unpack_body(entry_idx, pair.body.len, &debit)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "unpacked body length mismatch")
                    })?
            }
        };
        if ObjectKind::Body.hash(&raw) != pair.body.hash {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "body hash mismatch",
            ));
        }
        bodies.push(raw);
    }
    Ok(bodies)
}

/// Read all encoded Core IR bodies referenced by `recipe` from `code`, unpacking any zstd packs.
pub fn bodies_from_store(
    code: &CodeStore,
    recipe: &Recipe,
    limits: &AdmissionLimits,
) -> io::Result<Vec<Vec<u8>>> {
    bodies_with(&|k, h| code.open(k, h), recipe, limits)
}

/// Stream a canonical `HIRSCLOS` closure bundle as a `std.codec` length-prefixed `Bytes`
/// directly into `out`, without buffering the bundle in memory.
pub(crate) fn stream_closure_bundle_with(
    open: &impl Fn(ObjectKind, ContentHash) -> io::Result<Object>,
    root: ContentHash,
    recipe_bytes: &[u8],
    recipe: &Recipe,
    limits: &AdmissionLimits,
    mut out: &mut dyn Write,
) -> io::Result<()> {
    struct CountingWriter(usize);
    impl Write for CountingWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0 = self
                .0
                .checked_add(buf.len())
                .ok_or_else(|| io::Error::other("closure bundle length overflow"))?;
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let budget = limits::budget(limits, None);
    let listed =
        listing::listed_objects(root, recipe, limits, &budget.debit()).map_err(io::Error::other)?;
    let mut ordered: BTreeMap<(u8, [u8; 32]), (ObjectKind, ContentHash, u64)> = BTreeMap::new();
    let root_key = bundle_key(ObjectKind::Recipe, root);
    ordered.insert(
        (root_key.kind, root_key.digest),
        (ObjectKind::Recipe, root, recipe_bytes.len() as u64),
    );
    for (key, row) in listed {
        let bkey = bundle_key(key.kind, key.hash);
        ordered.insert((bkey.kind, bkey.digest), (key.kind, key.hash, row.len));
    }
    let mut total = CountingWriter(0);
    write_bundle_prefix(&mut total, root_key, ordered.len())?;
    for (&(kind_byte, digest), &(_, _, len)) in &ordered {
        let len_usize =
            usize::try_from(len).map_err(|_| io::Error::other("closure member length overflow"))?;
        write_member_prefix(
            &mut total,
            Key {
                kind: kind_byte,
                digest,
            },
            len_usize,
        )?;
        total.0 = total
            .0
            .checked_add(len_usize)
            .ok_or_else(|| io::Error::other("closure bundle length overflow"))?;
    }
    write_count(out, total.0)?;
    write_bundle_prefix(&mut out, root_key, ordered.len())?;
    for ((kind_byte, digest), (kind, hash, len)) in ordered {
        let len_usize =
            usize::try_from(len).map_err(|_| io::Error::other("closure member length overflow"))?;
        write_member_prefix(
            &mut out,
            Key {
                kind: kind_byte,
                digest,
            },
            len_usize,
        )?;
        if kind == ObjectKind::Recipe && hash == root {
            out.write_all(recipe_bytes)?;
        } else {
            let mut reader = open(kind, hash)?.take(len.saturating_add(1));
            let copied = io::copy(&mut reader, &mut out)?;
            if copied != len {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("object {hash} length mismatch"),
                ));
            }
        }
    }
    Ok(())
}

/// Stream an `assemble-packed` request directly from an admitted release and its lease
/// without holding unpacked bodies, the closure bundle, and the encoded request in RAM
/// simultaneously.
pub(crate) fn assemble_packed_from_admitted(
    compiler: CompilerIdentity,
    toolchain: ContentHash,
    release: &RuntimeRelease,
    lease: &ReleaseLease<'_>,
    limits: &AdmissionLimits,
    offline: bool,
) -> Result<PackedReply, String> {
    let reservation = lease.reservation();
    let root = release.root();
    let recipe_bytes = release.recipe_bytes();
    let recipe = release.recipe();
    let wire_limits = Limits::from(limits);
    let extra: &[&str] = if offline { &["--offline-pack7"] } else { &[] };
    let output = crate::packed_place_stream("assemble-packed", extra, move |out| {
        let open = |kind: ObjectKind, hash: ContentHash| reservation.open(ObjectKey { kind, hash });
        stream_packed_request_header(
            out,
            root.into(),
            recipe_bytes.len() as u64,
            limits.decoded_bytes as u64,
            toolchain.into(),
            0,
            compiler.0.into(),
            root.into(),
            &wire_limits,
        )?;
        write_count(out, recipe.bodies.len())?;
        let budget = limits::budget(limits, None);
        let debit = budget.debit();
        let mut last_pack: Option<(usize, hirsel_core_ir::normal::PackedClosure)> = None;
        for pair in &recipe.bodies {
            let raw = match pair.pack {
                None => read_exact_with(&open, ObjectKind::Body, pair.body.hash, pair.body.len)?,
                Some(pack_idx) => {
                    let pack_idx = pack_idx as usize;
                    if !matches!(&last_pack, Some((cached, _)) if *cached == pack_idx) {
                        drop(last_pack.take());
                        let pack_ref = recipe.packs.get(pack_idx).ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidData,
                                "body pack index out of range",
                            )
                        })?;
                        let encoded =
                            read_exact_with(&open, ObjectKind::Body, pack_ref.hash, pack_ref.len)?;
                        let decoded = packed::decode_pack(&encoded, pack_ref.hash, &debit)
                            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                        last_pack = Some((pack_idx, decoded));
                    }
                    let pack = &last_pack.as_ref().expect("pack loaded").1;
                    let entry_idx = pack.find_body(pair.body.hash).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "body missing from pack")
                    })?;
                    pack.unpack_body(entry_idx, pair.body.len, &debit)
                        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
                        .ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidData,
                                "unpacked body length mismatch",
                            )
                        })?
                }
            };
            if ObjectKind::Body.hash(&raw) != pair.body.hash {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "body hash mismatch",
                ));
            }
            write_count(out, raw.len())?;
            out.write_all(&raw)?;
        }
        drop(last_pack);
        write_count(out, 0)?;
        stream_closure_bundle_with(&open, root, recipe_bytes, recipe, limits, out)
    })?;
    decode(&output).map_err(|e| format!("decode assemble-packed reply: {e}"))
}

/// Compiler-free validation of packed module bytes against an admitted Place release.
pub(crate) fn validate_packed_module(
    compiler: CompilerIdentity,
    target: &str,
    release: &RuntimeRelease,
    module: &[u8],
    limits: &AdmissionLimits,
) -> Result<(), NativeStop> {
    use hirsel_mod::EntryRole;
    let malformed = |why: &str| NativeStop::Module(format!("packed module {why}"));
    if module.len() as u64 > limits.object_bytes {
        return Err(malformed("exceeds the admitted object size"));
    }
    let parsed = hirsel_mod::Module::parse(module)
        .map_err(|why| malformed(&format!("is malformed: {why:?}")))?;
    let expected_target = hirsel_core_layout::Target::from_triple(target)
        .ok_or_else(|| NativeStop::Entry(format!("unsupported target {target}")))?;
    let h = &parsed.header;
    if h.target != expected_target
        || h.policy != 0
        || h.abi != hirsel_mod::abi()
        || h.compiler != compiler.0
        || h.coreir != release.root()
    {
        return Err(malformed("header differs from the admitted release"));
    }
    let read = |why: hirsel_mod::Malformed| malformed(&format!("is malformed: {why:?}"));
    let Some(main) = release.recipe().serve() else {
        return Err(malformed("missing Serve export"));
    };
    let Role::Serve(Serve::Place(placement)) = &main.role else {
        return Err(malformed("missing Place binding"));
    };
    let serving = hirsel_mod::row("hirsel_core_serving_entry")
        .filter(|&row| hirsel_mod::private_runner_row(row))
        .ok_or_else(|| malformed("missing private serving import"))?;
    if !parsed.imports().any(|row| row == serving)
        || !parsed
            .entry(&placement.factory.identity.digest())
            .is_some_and(|e| e.role == EntryRole::ServingFactory)
    {
        return Err(malformed("serving entry differs from the admitted Place"));
    }
    if !parsed
        .entry(&placement.registration.identity.digest())
        .is_some_and(|e| e.role == EntryRole::Activation && !e.waits)
        || parsed.registration().map_err(read)?.is_none()
    {
        return Err(malformed("registration differs from the admitted Place"));
    }
    if parsed.serving_factory().map_err(read)?.is_none() {
        return Err(malformed("serving factory differs from the admitted Place"));
    }
    if parsed
        .binding_table()
        .map_err(read)?
        .and_then(|table| table.schema)
        .is_none()
    {
        return Err(malformed("Store schema differs from the admitted Place"));
    }
    let has_install = parsed.entry_records().any(|e| {
        e.role == EntryRole::ClassInstall && parsed.descriptor(&e).ok().flatten().is_some()
    });
    let has_prepare = parsed.entry_records().any(|e| e.role == EntryRole::Prepare);
    if !has_install || !has_prepare {
        return Err(malformed("Place install or prepare entry missing"));
    }
    super::check_serving_pack7(&parsed).map_err(|why| pack7_stop(&why))
}

/// Verify a `PackedReply` returned by `hirsel-packed-place assemble-packed` and build its
/// `AssemblyRecord`, enforcing module parsing, header/digest parity, and serving PACK-7.
pub fn verify_packed_reply(
    recipe: ContentHash,
    recipe_len: u64,
    toolchain: ContentHash,
    target: &str,
    decoded_bytes: u64,
    reply: PackedReply,
) -> Result<(AssemblyRecord, Vec<u8>), String> {
    let (reply_toolchain, reply_key, reply_module, reply_record, reply_record_identity, hmod) =
        match reply {
            PackedReply::Assembled(toolchain, key, module, record, record_identity, hmod) => {
                (toolchain, key, module, record, record_identity, hmod)
            }
            PackedReply::Unassembled(_, why) => return Err(why),
            PackedReply::Proved(_) => {
                return Err("expected assembled module, got offline proof".into());
            }
        };
    if ContentHash::from(reply_toolchain) != toolchain {
        return Err("packed compiler toolchain digest mismatch".into());
    }
    let expected_key =
        packed_build_key(recipe, toolchain).map_err(|e| format!("packed build key: {e}"))?;
    if ContentHash::from(reply_key) != expected_key {
        return Err("packed compiler build key mismatch".into());
    }
    let parsed = hirsel_mod::Module::parse(&hmod)
        .map_err(|why| format!("packed module is malformed: {why:?}"))?;
    if parsed.header.coreir != recipe
        || parsed.header.abi != hirsel_mod::abi()
        || parsed.header.target.triple() != target
    {
        return Err("packed module header differs from the admitted release".into());
    }
    super::check_serving_pack7(&parsed)?;
    let record = AssemblyRecord::new_packed(
        ObjectRef {
            hash: recipe,
            len: recipe_len,
        },
        toolchain,
        decoded_bytes,
        &hmod,
    );
    if record.digest != ContentHash::from(reply_module) {
        return Err("packed module digest mismatch".into());
    }
    if reply_record.as_slice() != record.encode().as_slice()
        || ContentHash::from(reply_record_identity) != record.identity
    {
        return Err("packed assembly record mismatch".into());
    }
    Ok((record, hmod))
}

#[path = "packed_place_dedicated.rs"]
mod dedicated;
pub use dedicated::{
    AssembledExecutable, DedicatedKey, DedicatedOptions, DedicatedReply, DedicatedRequest,
    stage_assembled_executable,
};
pub(crate) use dedicated::{
    assemble_dedicated_from_admitted, dedicated_cache_key, link_assembled_object,
};

#[cfg(test)]
#[path = "packed_place_tests.rs"]
mod wire_laws;
