//! Native Compute Swift packages: one XCFramework of per-slice archives, a typed binding and an
//! owning machine over the `HcApi` table each slice's header names.
use super::package::{platforms, plist};
use super::{Error, codec, export_identifier, slice_condition, upper_camel};
use crate::{ExportKey, check_export_keys};
use hirsel_core_layout::AppleRecord;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// One Apple slice of a Compute product, as `native_compute` built it.
pub struct ComputeSlice<'a> {
    pub apple: &'static AppleRecord,
    pub archive: &'a [u8],
    pub header: &'a str,
    /// The exact `hirsel.compute.v2` section contents the slice's table returns.
    pub descriptor: &'a [u8],
    pub symbol: &'a str,
}

#[derive(Deserialize)]
struct Section {
    descriptor: Descriptor,
}

#[derive(Deserialize)]
struct Descriptor {
    state: Option<String>,
    entries: Vec<Value>,
    #[serde(rename = "wireBytes")]
    wire_bytes: u32,
    sites: Vec<Value>,
    #[serde(rename = "mapKey")]
    map_key: bool,
}

#[derive(Deserialize)]
struct Entry {
    id: u32,
    path: Vec<String>,
    role: String,
    #[serde(rename = "packetGrants", default)]
    packet_grants: bool,
    parameters: Vec<Value>,
    #[serde(rename = "parameterNames")]
    parameter_names: Vec<String>,
    result: Value,
}

const HEADER: &str = "hirsel_compute.h";

/// Generates and durably publishes the Swift package `out` for a Compute product. Every slice
/// shares one portable signature; each keeps its own descriptor, symbol and archive.
pub fn publish_compute(out: &Path, name: &str, slices: &[ComputeSlice<'_>]) -> Result<(), Error> {
    let files = render(name, slices)?;
    let bundle = format!("{}Core.xcframework", module_name(name)?);
    let mut optional = BTreeSet::new();
    for apple in hirsel_core_layout::Target::ALL
        .into_iter()
        .filter_map(|target| target.apple())
    {
        let dir = Path::new(&bundle).join(apple.xcframework_slice);
        optional.extend([
            dir.clone(),
            dir.join("Headers"),
            dir.join(format!("lib{name}.a")),
            dir.join("Headers").join(HEADER),
            dir.join("Headers/module.modulemap"),
        ]);
    }
    crate::publish::package(out, &files, |p| optional.contains(p), "Swift Compute")
}

fn module_name(name: &str) -> Result<String, Error> {
    let module = upper_camel(name);
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        || !module.starts_with(|c: char| c.is_ascii_alphabetic())
        || module.starts_with("Hirsel")
        || module == "Foundation"
    {
        return Err(format!("{name:?} does not name a distinct Swift Compute package").into());
    }
    Ok(module)
}

fn render(name: &str, slices: &[ComputeSlice<'_>]) -> Result<BTreeMap<PathBuf, Vec<u8>>, Error> {
    let module = module_name(name)?;
    let core = format!("{module}Core");
    let bundle = PathBuf::from(format!("{core}.xcframework"));
    let archive = format!("lib{name}.a");
    let (first, rest) = slices
        .split_first()
        .ok_or("a Swift Compute package needs at least one Apple slice")?;
    let mut seen = BTreeSet::new();
    let mut parsed = Vec::new();
    for slice in slices {
        if !seen.insert(slice.apple.xcframework_slice) {
            return Err(format!("repeated Apple slice {}", slice.apple.xcframework_slice).into());
        }
        check_slice(slice)?;
        let Section { descriptor } = serde_json::from_slice(slice.descriptor)?;
        parsed.push(descriptor);
    }
    let portable = |d: &Descriptor| {
        let mut entries = d.entries.clone();
        for entry in &mut entries {
            if let Some(fields) = entry.as_object_mut() {
                fields.remove("revision");
            }
        }
        json!({"state": d.state, "entries": entries})
    };
    let signature = portable(&parsed[0]);
    for (slice, descriptor) in rest.iter().zip(&parsed[1..]) {
        if portable(descriptor) != signature {
            return Err(format!(
                "Apple slices {} and {} disagree on the Compute signature",
                first.apple.xcframework_slice, slice.apple.xcframework_slice
            )
            .into());
        }
    }

    let mut swift = format!("import Foundation\nimport {core}\n\n");
    select_slice(&mut swift, slices, &parsed)?;
    bindings(&mut swift, &module, &parsed[0])?;

    let source = PathBuf::from("Sources").join(&module);
    let mut files = BTreeMap::from([
        (
            PathBuf::from("Package.swift"),
            manifest(&module, &core, slices).into_bytes(),
        ),
        (source.join("Codec.swift"), codec::CORE.as_bytes().to_vec()),
        (
            source.join("ComputeRuntime.swift"),
            format!("import {core}\n{}", include_str!("ComputeRuntime.swift")).into_bytes(),
        ),
        (source.join("Compute.swift"), swift.into_bytes()),
        (
            bundle.join("Info.plist"),
            plist(&archive, slices.iter().map(|s| s.apple)).into_bytes(),
        ),
    ]);
    for slice in slices {
        let at = bundle.join(slice.apple.xcframework_slice);
        files.insert(at.join(&archive), slice.archive.to_vec());
        files.insert(
            at.join("Headers").join(HEADER),
            slice.header.as_bytes().to_vec(),
        );
        files.insert(
            at.join("Headers/module.modulemap"),
            format!("module {core} {{\n    header \"{HEADER}\"\n    export *\n}}\n").into_bytes(),
        );
    }
    Ok(files)
}

/// The header must name the archive's own entry symbol, so a slice binds only its own code.
fn check_slice(slice: &ComputeSlice<'_>) -> Result<(), Error> {
    let slice_name = slice.apple.xcframework_slice;
    let hex = slice.symbol.strip_prefix("hirsel_compute_v2_");
    if !hex.is_some_and(|hex| {
        !hex.is_empty() && hex.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
    }) {
        return Err(format!("{slice_name}: invalid Compute symbol {:?}", slice.symbol).into());
    }
    let named = slice.header.match_indices(slice.symbol).any(|(at, _)| {
        let end = at + slice.symbol.len();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        !word(slice.header[..at].chars().next_back()) && !word(slice.header[end..].chars().next())
    });
    if !named {
        return Err(format!("{slice_name}: the header does not name {}", slice.symbol).into());
    }
    if !slice.archive.starts_with(b"!<arch>\n") {
        return Err(format!("{slice_name}: the archive is not a static library").into());
    }
    if std::str::from_utf8(slice.descriptor)?.contains(['\n', '\r']) {
        return Err(format!("{slice_name}: the Compute descriptor is not compact JSON").into());
    }
    Ok(())
}

/// A Swift raw string literal of `text`, delimited past every `"#…` and `\#…` run it contains.
fn raw_string(text: &str) -> String {
    let mut hashes = String::from("#");
    while text.contains(&format!("\"{hashes}")) || text.contains(&format!("\\{hashes}")) {
        hashes.push('#');
    }
    format!("{hashes}\"{text}\"{hashes}")
}

fn select_slice(
    swift: &mut String,
    slices: &[ComputeSlice<'_>],
    parsed: &[Descriptor],
) -> Result<(), Error> {
    writeln!(
        swift,
        "/// The linked slice's own descriptor bytes and limits.\n\
         func computeSlice() -> (descriptor: String, wireBytes: UInt32, sites: UInt32, mapKey: Bool) {{"
    )?;
    for (i, (slice, descriptor)) in slices.iter().zip(parsed).enumerate() {
        let conditional = if i == 0 { "#if" } else { "#elseif" };
        writeln!(swift, "    {conditional} {}", slice_condition(slice.apple))?;
        writeln!(
            swift,
            "    return ({}, {}, {}, {})",
            raw_string(std::str::from_utf8(slice.descriptor)?),
            descriptor.wire_bytes,
            u32::try_from(descriptor.sites.len())?,
            descriptor.map_key
        )?;
    }
    writeln!(
        swift,
        "    #else\n    #error(\"This package requires an Apple XCFramework slice\")\n    #endif\n}}\n"
    )?;
    Ok(())
}

/// Members of one role, nested by export module like the TypeScript binding.
#[derive(Default)]
struct Namespace {
    modules: BTreeMap<String, Namespace>,
    methods: Vec<String>,
}

impl Namespace {
    fn insert(&mut self, key: &ExportKey, method: String) {
        let mut at = self;
        for part in &key.module {
            at = at.modules.entry(part.clone()).or_default();
        }
        at.methods.push(method);
    }

    /// `h_ctx` and `H_n` are outside `export_identifier`'s image, so no export can shadow them.
    fn emit(&self, swift: &mut String, name: &str, context: &str, indent: &str, next: &mut usize) {
        let inner = format!("{indent}    ");
        writeln!(
            swift,
            "{indent}public struct {name}: Sendable {{\n{inner}let h_ctx: {context}"
        )
        .unwrap();
        for (part, child) in &self.modules {
            let ty = format!("H_{next}");
            *next += 1;
            writeln!(
                swift,
                "{inner}public var {}: {ty} {{ {ty}(h_ctx: h_ctx) }}",
                export_identifier(part)
            )
            .unwrap();
            child.emit(swift, &ty, context, &inner, next);
        }
        for method in &self.methods {
            for line in method.lines() {
                writeln!(swift, "{inner}{line}").unwrap();
            }
        }
        writeln!(swift, "{indent}}}").unwrap();
    }
}

fn bindings(swift: &mut String, module: &str, descriptor: &Descriptor) -> Result<(), Error> {
    let entries = descriptor
        .entries
        .iter()
        .map(|entry| Ok(Entry::deserialize(entry)?))
        .collect::<Result<Vec<_>, Error>>()?;
    let keys = entries
        .iter()
        .map(|entry| ExportKey::from_components(entry.path.clone()))
        .collect::<Result<Vec<_>, _>>()?;
    let identities: Vec<String> = keys.iter().map(ToString::to_string).collect();
    check_export_keys(keys.iter().zip(identities.iter().map(|i| i.as_bytes())))?;
    let machine = format!("{module}Machine");
    let mut roles: [Namespace; 4] = Default::default();
    for (index, (entry, key)) in entries.iter().zip(&keys).enumerate() {
        if usize::try_from(entry.id)? != index {
            return Err(format!("Compute entry {key} is out of order").into());
        }
        if entry.packet_grants {
            return Err(format!("{key}: native Compute refuses packet traffic grants").into());
        }
        let id = entry.id;
        let mut params = String::new();
        let mut encode = String::new();
        let mut labels = BTreeSet::new();
        for (i, schema) in entry.parameters.iter().enumerate() {
            let ty = format!("Entry{id}Arg{i}");
            codec::emit(swift, schema, &ty)?;
            let label = entry.parameter_names.get(i).map_or("", String::as_str);
            let label = argument_label(label, &mut labels);
            write!(params, "{label} p{i}: {ty}, ")?;
            writeln!(encode, "    input.append(try {ty}Codec.encode(p{i}))")?;
        }
        let input = if encode.is_empty() {
            "    let input = Data()\n".to_owned()
        } else {
            format!("    var input = Data()\n{encode}")
        };
        let name = export_identifier(&key.name);
        let stateful = descriptor.state.is_some();
        let (at, method) = match (entry.role.as_str(), stateful) {
            ("call", _) | ("step" | "view", true) => {
                codec::emit(swift, &entry.result, &format!("Entry{id}Result"))?;
                let role = &entry.role;
                let at = ["call", "step", "view"]
                    .iter()
                    .position(|r| r == role)
                    .unwrap();
                (
                    at,
                    format!(
                        "public func {name}({params}limits: ComputeLimits) throws -> ComputeOutcome<Entry{id}Result> {{\n\
                         {input}    return try h_ctx.invoke({id}, .{role}, input, limits).decode(Entry{id}ResultCodec)\n}}\n"
                    ),
                )
            }
            ("open", true) => {
                let root = &entry.result["root"];
                let (result, open, codec) = if root == &json!([0]) {
                    (
                        machine.clone(),
                        "openMachine",
                        "HirselCodec(HirselUnit.self)".to_owned(),
                    )
                } else if root[0] == 17 && root[1] == json!([0]) {
                    let failure = format!("Entry{id}Failure");
                    let schema = json!({"root": root[2], "definitions": entry.result["definitions"], "key": false});
                    codec::emit(swift, &schema, &failure)?;
                    (
                        format!("ComputeOpened<{machine}, {failure}>"),
                        "openResult",
                        format!("HirselCodec(HirselResult<HirselUnit, {failure}>.self)"),
                    )
                } else {
                    return Err(format!("{key}: an open must return () or Result[(), E]").into());
                };
                writeln!(swift, "let Entry{id}OpenCodec = {codec}\n")?;
                (
                    3,
                    format!(
                        "public func {name}({params}limits: ComputeLimits) throws -> ComputeOutcome<{result}> {{\n\
                         {input}    return try ComputeSeat.{open}(h_ctx, {id}, input, limits, Entry{id}OpenCodec, {machine}.init)\n}}\n"
                    ),
                )
            }
            (other, _) => {
                return Err(
                    format!("{key}: Compute role {other} does not fit this product").into(),
                );
            }
        };
        roles[at].insert(key, method);
    }
    let mut next = 0;
    let [calls, steps, views, opens] = &roles;
    calls.emit(
        swift,
        &format!("{module}Call"),
        "ComputeSeat",
        "",
        &mut next,
    );
    let stateful = descriptor.state.is_some();
    if stateful {
        opens.emit(
            swift,
            &format!("{module}Open"),
            "ComputeProduct",
            "",
            &mut next,
        );
        steps.emit(
            swift,
            &format!("{module}Step"),
            "ComputeSeat",
            "",
            &mut next,
        );
        views.emit(
            swift,
            &format!("{module}View"),
            "ComputeSeat",
            "",
            &mut next,
        );
    }
    writeln!(
        swift,
        r#"
/// The linked {module} product. Calls share one instance; each open owns a fresh one.
public final class {module}Compute: Sendable {{
    let product: ComputeProduct
    let calls: ComputeSeat

    public init() throws {{
        let slice = computeSlice()
        product = try ComputeProduct(
            descriptor: slice.descriptor, wireBytes: slice.wireBytes, sites: slice.sites, mapKey: slice.mapKey)
        calls = ComputeSeat(product)
    }}

    public var call: {module}Call {{ {module}Call(h_ctx: calls) }}"#
    )?;
    if stateful {
        writeln!(
            swift,
            r#"    public var open: {module}Open {{ {module}Open(h_ctx: product) }}
}}

/// One held state. It rejects reentry and is destroyed with its last reference.
public final class {machine}: Sendable {{
    let core: ComputeMachine
    init(_ core: ComputeMachine) {{ self.core = core }}

    public var step: {module}Step {{ {module}Step(h_ctx: core.seat) }}
    public var view: {module}View {{ {module}View(h_ctx: core.seat) }}
    public var held: UInt64 {{ get throws {{ try core.held }} }}
    public var retired: Bool {{ core.retired }}
    public func close() throws {{ try core.close() }}
}}"#
        )?;
    } else {
        writeln!(swift, "}}")?;
    }
    Ok(())
}

/// An argument label is the source name when Swift can spell it unambiguously, else `_`.
fn argument_label(source: &str, used: &mut BTreeSet<String>) -> String {
    let mut bytes = source.bytes();
    let identifier = bytes
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && bytes.all(|c| c.is_ascii_alphanumeric() || c == b'_');
    if identifier && source != "_" && source != "limits" && used.insert(source.to_owned()) {
        format!("`{source}`")
    } else {
        "_".into()
    }
}

fn manifest(module: &str, core: &str, slices: &[ComputeSlice<'_>]) -> String {
    let platforms = platforms(slices.iter().map(|s| s.apple));
    format!(
        r#"// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "{module}",
    platforms: [{platforms}],
    products: [.library(name: "{module}", targets: ["{module}"])],
    targets: [
        .binaryTarget(name: "{core}", path: "{core}.xcframework"),
        .target(name: "{module}", dependencies: ["{core}"]),
    ]
)
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_layout::Target;
    use std::fs;

    fn apple(target: Target) -> &'static AppleRecord {
        target.apple().unwrap()
    }

    fn section(state: Option<&str>, entries: Value, wire: u32) -> Vec<u8> {
        let descriptor = json!({"entries": entries, "mapKey": true, "sites": [[0, 1]],
            "state": state, "target": "x", "wireBytes": wire});
        serde_json::to_vec(&json!({"descriptor": descriptor, "sha256": "00"})).unwrap()
    }

    fn u64_schema() -> Value {
        json!({"root": [6], "definitions": [], "key": false})
    }

    fn entry(id: u32, path: &[&str], role: &str, names: &[&str], result: Value) -> Value {
        json!({"id": id, "path": path, "role": role, "packetGrants": false,
            "parameters": names.iter().map(|_| u64_schema()).collect::<Vec<_>>(),
            "parameterNames": names, "result": result, "definition": "d"})
    }

    fn slice<'a>(
        target: Target,
        descriptor: &'a [u8],
        header: &'a str,
        symbol: &'a str,
    ) -> ComputeSlice<'a> {
        ComputeSlice {
            apple: apple(target),
            archive: b"!<arch>\n\x00\x01\xff",
            header,
            descriptor,
            symbol,
        }
    }

    const MAC: &str = "hirsel_compute_v2_ab";
    const MAC_HEADER: &str = "#define HC_PRODUCT hirsel_compute_v2_ab\n";
    const SIM: &str = "hirsel_compute_v2_cd";
    const SIM_HEADER: &str = "#define HC_PRODUCT hirsel_compute_v2_cd\n";

    fn text(files: &BTreeMap<PathBuf, Vec<u8>>, path: &str) -> String {
        String::from_utf8(files[Path::new(path)].clone()).unwrap()
    }

    /// Slices differ in target-resolved descriptor fields but must agree on the portable
    /// signature; each slice embeds its own descriptor under its own platform condition.
    #[test]
    fn slices_keep_their_own_descriptors_and_share_one_signature() {
        let entries = json!([entry(0, &["m", "f"], "call", &["x"], u64_schema())]);
        let mac = section(None, entries.clone(), 64);
        let sim = section(None, entries, 128);
        let slices = [
            slice(Target::Aarch64Darwin, &mac, MAC_HEADER, MAC),
            slice(Target::Aarch64IosSim, &sim, SIM_HEADER, SIM),
        ];
        let files = render("digest", &slices).unwrap();
        let swift = text(&files, "Sources/Digest/Compute.swift");
        let mac_at = swift.find("#if os(macOS)").unwrap();
        let sim_at = swift
            .find("#elseif os(iOS) && targetEnvironment(simulator)")
            .unwrap();
        let mac_text = std::str::from_utf8(&mac).unwrap();
        let sim_text = std::str::from_utf8(&sim).unwrap();
        assert!(swift[mac_at..sim_at].contains(&format!("#\"{mac_text}\"#, 64, 1, true")));
        assert!(swift[sim_at..].contains(&format!("#\"{sim_text}\"#, 128, 1, true")));
        // Archives and headers are carried byte for byte, one per slice.
        let lib = &files[Path::new("DigestCore.xcframework/macos-arm64/libdigest.a")];
        assert_eq!(lib, b"!<arch>\n\x00\x01\xff");
        assert_eq!(
            text(
                &files,
                "DigestCore.xcframework/ios-arm64-simulator/Headers/hirsel_compute.h"
            ),
            SIM_HEADER
        );

        let other = section(
            None,
            json!([entry(0, &["m", "f"], "call", &["y"], u64_schema())]),
            64,
        );
        let slices = [
            slice(Target::Aarch64Darwin, &mac, MAC_HEADER, MAC),
            slice(Target::Aarch64IosSim, &other, SIM_HEADER, SIM),
        ];
        let error = render("digest", &slices).err().unwrap().to_string();
        assert!(
            error.contains("disagree on the Compute signature"),
            "{error}"
        );
    }

    /// A header that names another archive's symbol (or a longer one with it as a prefix)
    /// would bind the package to code it does not ship.
    #[test]
    fn header_must_name_its_own_symbol() {
        let d = section(None, json!([]), 8);
        for header in [
            "#define HC_PRODUCT hirsel_compute_v2_cd\n",
            "#define HC_PRODUCT hirsel_compute_v2_abc\n",
        ] {
            let slices = [slice(Target::Aarch64Darwin, &d, header, MAC)];
            assert!(render("digest", &slices).is_err(), "{header}");
        }
    }

    /// A raw-string delimiter must outrun both its closing form and its escape form, or a
    /// failure message in the descriptor would end the literal or start an interpolation.
    #[test]
    fn raw_string_outruns_quote_and_escape_runs() {
        assert_eq!(raw_string("a"), "#\"a\"#");
        assert_eq!(raw_string("\"#"), "##\"\"#\"##");
        assert_eq!(raw_string("\\#(x)"), "##\"\\#(x)\"##");
        assert_eq!(raw_string("\"## \\#"), "###\"\"## \\#\"###");
    }

    #[test]
    fn opens_return_a_machine_or_the_application_refusal() {
        let unit = json!({"root": [0], "definitions": [], "key": false});
        let result = json!({"root": [17, [0], [13]], "definitions": [], "key": false});
        let entries = json!([
            entry(0, &["m", "new"], "open", &[], unit),
            entry(1, &["m", "load"], "open", &["limits", "limits"], result),
            entry(2, &["m", "x", "add"], "step", &["n"], u64_schema()),
        ]);
        let d = section(Some("S"), entries, 8);
        let files = render("doc", &[slice(Target::Aarch64Darwin, &d, MAC_HEADER, MAC)]).unwrap();
        let swift = text(&files, "Sources/Doc/Compute.swift");
        // `limits` is reserved for the budget, so both arguments take positional labels.
        assert!(swift.contains(
            "public func `load`(_ p0: Entry1Arg0, _ p1: Entry1Arg1, limits: ComputeLimits) throws -> ComputeOutcome<ComputeOpened<DocMachine, Entry1Failure>>"
        ));
        assert!(swift.contains("public typealias Entry1Failure = String"));

        // An open whose result is not `()` or `Result[(), E]` has no machine to hand out, and a
        // stateless product has no machine at all.
        for (state, role, result) in [
            (Some("S"), "open", u64_schema()),
            (None, "step", u64_schema()),
        ] {
            let d = section(
                state,
                json!([entry(0, &["m", "new"], role, &[], result)]),
                8,
            );
            assert!(render("doc", &[slice(Target::Aarch64Darwin, &d, MAC_HEADER, MAC)]).is_err());
        }
    }

    #[test]
    fn republish_replaces_a_package_but_never_foreign_files() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("Digest");
        let d = section(None, json!([]), 8);
        let mac = [slice(Target::Aarch64Darwin, &d, MAC_HEADER, MAC)];
        let sim = [slice(Target::Aarch64IosSim, &d, SIM_HEADER, SIM)];
        publish_compute(&out, "digest", &mac).unwrap();
        // Dropping a slice removes its directory from the XCFramework.
        publish_compute(&out, "digest", &sim).unwrap();
        assert!(!out.join("DigestCore.xcframework/macos-arm64").exists());
        assert!(
            out.join("DigestCore.xcframework/ios-arm64-simulator/libdigest.a")
                .is_file()
        );
        let foreign = out.join("DigestCore.xcframework/ios-arm64-simulator/notes.txt");
        fs::write(&foreign, "keep").unwrap();
        assert!(publish_compute(&out, "digest", &mac).is_err());
        assert_eq!(fs::read_to_string(&foreign).unwrap(), "keep");
        fs::remove_file(foreign).unwrap();
        fs::write(out.join("Sources/Digest/Mine.swift"), "").unwrap();
        assert!(publish_compute(&out, "digest", &mac).is_err());
        assert!(out.join("Sources/Digest/Mine.swift").is_file());
    }
}
