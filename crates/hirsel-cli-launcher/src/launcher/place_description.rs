//! Validate packed Describe frames without constructing an SDK schema or binding tree.
use super::session::Reader;
use hirsel_core_ids::launch::{MAX_SIZING_DECLARATION, SIZING_DECLARATION_VERSION};
use std::collections::{HashMap, HashSet};

type Error = Box<dyn std::error::Error>;

pub struct Describe {
    pub digest: Vec<u8>,
    pub target: String,
    pub n_place: u64,
    pub revision: Vec<u8>,
    pub exported: Vec<Exported>,
    pub host_entries: Vec<HostExport>,
}

pub struct HostExport {
    pub entry: hirsel_core_ids::launch::HubEntryBinding,
    pub revision: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryKind {
    Compute,
    Transact,
    Query,
    Granted,
    Room,
    Event,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Recovery {
    Recovered,
    Unrecovered,
    Participating,
}

pub struct Exported {
    pub identity: Vec<u8>,
    pub kind: EntryKind,
    pub recovery: Option<Recovery>,
    pub args_fp: u64,
    pub result_fp: u64,
    pub revision: Vec<u8>,
}

fn end(r: &Reader<'_>) -> Result<(), Error> {
    if !r.finished() {
        return Err("Malformed: trailing bytes".into());
    }
    Ok(())
}

/// Fingerprint an encoded schema or result descriptor as `std.codec.fingerprint_of` does.
pub fn codec_fingerprint(bytes: &[u8]) -> u64 {
    const POLYNOMIAL: u64 = 0xc15d213aa4d7a795;
    let mut fingerprint = POLYNOMIAL;
    for &byte in bytes {
        fingerprint ^= u64::from(byte);
        for _ in 0..8 {
            let bit = fingerprint & 1;
            fingerprint = (fingerprint >> 1) ^ (POLYNOMIAL & 0u64.wrapping_sub(bit));
        }
    }
    fingerprint
}

fn entry_path(identity: &[u8]) -> Result<&str, Error> {
    // PROG-9: version byte followed by UTF-8 D A S. D ends at the first '[' or '('.
    let (version, text) = identity
        .split_first()
        .ok_or("Malformed: entry identity version")?;
    if *version != hirsel_core_ids::CODE_IDENTITY_VERSION {
        return Err("Malformed: entry identity version".into());
    }
    let (path, _) = std::str::from_utf8(text)?
        .split_once(['[', '('])
        .ok_or("Malformed: entry signature")?;
    Ok(path)
}

fn decode_component(component: &str) -> Result<String, Error> {
    let mut out = Vec::new();
    let mut bytes = component.bytes();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let hi = bytes.next().ok_or("Malformed: percent escape")?;
            let lo = bytes.next().ok_or("Malformed: percent escape")?;
            if !hi.is_ascii_hexdigit() || !lo.is_ascii_hexdigit() {
                return Err("Malformed: percent escape".into());
            }
            u8::from_str_radix(std::str::from_utf8(&[hi, lo])?, 16)?
        } else {
            b
        });
    }
    Ok(String::from_utf8(out)?)
}

fn duplicate_stub_name(first: &[u8], second: &[u8]) -> Error {
    format!(
        "DuplicateStubName({:?}, {:?})",
        String::from_utf8_lossy(first),
        String::from_utf8_lossy(second)
    )
    .into()
}

fn export_key(identity: &[u8]) -> Result<Vec<String>, Error> {
    let (package, path) = entry_path(identity)?
        .split_once('/')
        .ok_or("Malformed: definition identity")?;
    if package.is_empty() {
        return Err("Malformed: definition identity".into());
    }
    let parts = path
        .split('/')
        .map(decode_component)
        .collect::<Result<Vec<_>, _>>()?;
    if parts.len() < 2 || parts.iter().any(String::is_empty) {
        return Err("Malformed: export key".into());
    }
    Ok(parts)
}

fn ty(r: &mut Reader<'_>, key: bool, definitions: u32, depth: usize) -> Result<(), Error> {
    if depth > 512 {
        return Err("Malformed: schema nesting exceeds limit".into());
    }
    let children = match r.u8()? {
        0..=13 | 20 => 0,
        14 | 16 => 1,
        21 if key => 1,
        15 | 17 => 2,
        18 => r.u32()?,
        19 => {
            if r.u32()? >= definitions {
                return Err("Malformed: schema definition reference".into());
            }
            0
        }
        op => return Err(format!("Malformed: schema opcode {op}").into()),
    };
    for _ in 0..children {
        ty(r, key, definitions, depth + 1)?;
    }
    Ok(())
}

fn schema(bytes: &[u8], key: bool) -> Result<(), Error> {
    let mut r = Reader::new(bytes);
    if r.u8()? != if key { 4 } else { 3 } {
        return Err("Malformed: schema version or key/value kind".into());
    }
    let definitions = r.u32()?;
    for _ in 0..definitions {
        r.string()?;
        for _ in 0..r.u32()? {
            ty(&mut r, key, definitions, 0)?;
        }
        match r.u8()? {
            kind @ (0 | 1) => {
                for _ in 0..r.u32()? {
                    if r.u8()? > 1 {
                        return Err("Malformed: schema tombstone".into());
                    }
                    r.string()?;
                    let fields = if kind == 0 { 1 } else { r.u32()? };
                    for _ in 0..fields {
                        ty(&mut r, key, definitions, 0)?;
                    }
                }
            }
            2 => ty(&mut r, key, definitions, 0)?,
            _ => return Err("Malformed: schema definition kind".into()),
        }
    }
    ty(&mut r, key, definitions, 0)?;
    end(&r)
}

fn slots(r: &mut Reader<'_>) -> Result<(), Error> {
    for _ in 0..r.u32()? {
        r.string()?;
        match (r.u32()?, r.slice()?) {
            (1, []) => (),
            (1, _) => return Err("Malformed: cell slot carries a key schema".into()),
            (0 | 2..=4, key) => schema(key, true)?,
            _ => return Err("Malformed: slot kind".into()),
        }
        schema(r.slice()?, false)?; // JSON key
        schema(r.slice()?, false)?; // row
        if r.u8()? > 1 {
            return Err("Malformed: slot disclosure".into());
        }
    }
    Ok(())
}

fn result_schema(kind: EntryKind, bytes: &[u8]) -> Result<(), Error> {
    let mut r = Reader::new(bytes);
    match kind {
        EntryKind::Compute | EntryKind::Granted | EntryKind::Transact => {
            return schema(bytes, false);
        }
        EntryKind::Query => {
            schema(r.slice()?, false)?;
            slots(&mut r)?;
        }
        EntryKind::Room => {
            schema(r.slice()?, false)?;
            let mut rows = Reader::new(r.slice()?);
            slots(&mut rows)?;
            end(&rows)?;
            schema(r.slice()?, false)?; // state
            schema(r.slice()?, false)?; // message
            r.fixed::<16>()?; // peers, spokes, state and message limits
        }
        EntryKind::Event => {
            if r.slice()? != b"hirsel.event.v1" {
                return Err("Malformed: event domain".into());
            }
            schema(r.slice()?, false)?;
            slots(&mut r)?;
            schema(r.slice()?, false)?;
        }
    }
    end(&r)
}

impl Exported {
    fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let kind = match r.u32()? {
            0 => EntryKind::Compute,
            1 => EntryKind::Transact,
            2 => EntryKind::Query,
            3 => EntryKind::Granted,
            4 => EntryKind::Room,
            5 => EntryKind::Event,
            _ => return Err("Malformed: entry kind".into()),
        };
        let identity = r.bytes()?;
        let args = r.slice()?;
        let result = r.slice()?;
        let recovery = match (kind, r.u32()?) {
            (EntryKind::Transact, 1) => Some(match r.u32()? {
                0 => Recovery::Recovered,
                1 => Recovery::Unrecovered,
                2 => Recovery::Participating,
                _ => return Err("Malformed: reply recovery".into()),
            }),
            (EntryKind::Transact, _) | (_, 1..) => {
                return Err("Malformed: entry recovery option".into());
            }
            (_, 0) => None,
        };

        r.u64()?; // reply maximum
        match (kind, r.u32()?) {
            (EntryKind::Query, 1) => match r.u32()? {
                0 => (),
                1 => {
                    r.u64()?;
                }
                _ => return Err("Malformed: query reads".into()),
            },
            (EntryKind::Query, _) | (_, 1..) => return Err("Malformed: entry reads option".into()),
            (_, 0) => (),
        }
        let args_fp = r.u64()?;
        let result_fp = r.u64()?;
        let revision = r.bytes()?;
        if args_fp != codec_fingerprint(args) || result_fp != codec_fingerprint(result) {
            return Err("Malformed: entry schema fingerprint".into());
        }
        schema(args, false)?;
        result_schema(kind, result)?;
        Ok(Self {
            identity,
            kind,
            recovery,
            args_fp,
            result_fp,
            revision,
        })
    }

    fn placement_key(&self) -> Vec<u8> {
        let mut key = self.identity.clone();
        key.extend(self.args_fp.to_le_bytes());
        key.extend(self.result_fp.to_le_bytes());
        key.push(match self.recovery {
            None => 0,
            Some(Recovery::Recovered) => 1,
            Some(Recovery::Unrecovered) => 2,
            Some(Recovery::Participating) => 3,
        });
        key
    }
}

fn http_binding(r: &mut Reader<'_>) -> Result<(), Error> {
    r.string()?;
    if r.u32()? > 4 {
        return Err("Malformed: HTTP binding method".into());
    }
    r.string()?;
    r.slice()?;
    for _ in 0..r.u32()? {
        r.string()?;
        if r.u32()? > 3 {
            return Err("Malformed: HTTP binding source".into());
        }
    }
    if r.u32()? > 3 {
        return Err("Malformed: HTTP binding mode".into());
    }
    r.fixed::<4>()?; // ok and error statuses
    r.fixed::<32>()?; // body, argument, deadline and step limits
    for _ in 0..r.u32()? {
        r.u64()?;
        r.string()?;
        r.slice()?;
    }
    Ok(())
}

impl Describe {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        let mut r = Reader::new(bytes);
        let description = Self::read_from(&mut r)?;
        end(&r)?;
        Ok(description)
    }

    pub fn read_from(r: &mut Reader<'_>) -> Result<Self, Error> {
        let version = if r.u32()? == u32::MAX { r.u32()? } else { 0 };
        hirsel_core_ids::launch::check_describe_version(version)?;
        let digest = r.bytes()?;
        let target = r.string()?;
        let n_place = r.u64()?;
        let revision = r.bytes()?;
        let mut exported = Vec::new();
        for _ in 0..r.u32()? {
            exported.push(Exported::read(r)?);
        }
        let mut exports = HashMap::new();
        for entry in &exported {
            if let Some(first) =
                exports.insert(export_key(&entry.identity)?, entry.identity.as_slice())
            {
                return Err(duplicate_stub_name(first, &entry.identity));
            }
        }
        for _ in 0..r.u32()? {
            r.string()?;
            r.u32()?; // collection id
            r.u32()?; // owner
            if !matches!(r.u8()?, 1..=6) {
                return Err("Malformed: collection kind".into());
            }
        }
        for _ in 0..r.u32()? {
            http_binding(r)?;
        }
        let hooks = r.u32()?;
        if hooks > 2 {
            return Err("Malformed: session hook count".into());
        }
        for i in 0..hooks {
            let role = r.u32()?;
            if role > 1 || (hooks == 2 && role != i) {
                return Err("Malformed: session hook role".into());
            }
            let identity = r.slice()?;
            r.slice()?; // revision
            if identity.is_empty() || r.u64()? == 0 || r.u64()? == 0 {
                return Err("Malformed: session hook identity or bounds".into());
            }
        }
        let mut host_entries = Vec::new();
        let mut keys: HashSet<_> = exported.iter().map(Exported::placement_key).collect();
        let mut names = HashSet::new();
        for _ in 0..r.u32()? {
            if r.u32()? > 1 {
                return Err("Malformed: host export direction".into());
            }
            let entry = hirsel_core_ids::launch::HubEntryBinding {
                name: r.string()?,
                key: r.bytes()?,
                args: r.bytes()?,
                result: r.bytes()?,
                bytes_max: r.u64()?,
                steps: r.u64()?,
                reply_max: r.u64()?,
            };
            let name = entry.name.as_bytes();
            if name.len() > 64
                || !name.first().is_some_and(u8::is_ascii_lowercase)
                || !name
                    .iter()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
                || entry.key.len() <= 17
                || entry.key.last() != Some(&0)
                || entry.bytes_max == 0
                || entry.steps == 0
                || entry.reply_max > 65536
            {
                return Err("Malformed: Hub entry name, key or bounds".into());
            }
            let suffix = &entry.key[entry.key.len() - 17..];
            if suffix[..8] != codec_fingerprint(&entry.args).to_le_bytes()
                || suffix[8..16] != codec_fingerprint(&entry.result).to_le_bytes()
            {
                return Err("Malformed: Hub entry schema fingerprint".into());
            }

            if !names.insert(entry.name.clone()) || !keys.insert(entry.key.clone()) {
                return Err("Malformed: duplicate Hub entry".into());
            }
            host_entries.push(HostExport {
                entry,
                revision: r.bytes()?,
            });
        }
        match r.u32()? {
            0 => (),
            1 => {
                let raw = r.slice()?;
                if raw.len() > MAX_SIZING_DECLARATION {
                    return Err("Malformed: sizing declaration exceeds its byte bound".into());
                }
                let version = Reader::new(raw).u32()?;
                if version != SIZING_DECLARATION_VERSION {
                    return Err(format!("UnsupportedSizingDeclarationVersion({version}, {SIZING_DECLARATION_VERSION})").into());
                }
            }
            _ => return Err("Malformed: sizing declaration option".into()),
        }
        Ok(Self {
            digest,
            target,
            n_place,
            revision,
            exported,
            host_entries,
        })
    }
}
pub fn place_error(bytes: &[u8]) -> Result<String, Error> {
    let mut r = Reader::new(bytes);
    let message = match r.u32()? {
        0 => format!(
            "PlaceCapacity(Room {{ requested: {}, available: {} }})",
            r.u64()?,
            r.u64()?
        ),
        1 => format!("AlreadyRegistered({:?})", r.bytes()?),
        2 => "Bounds".to_owned(),
        3 => bind_error(&mut r)?,
        4 => {
            let entry = r.bytes()?;
            let entry = String::from_utf8_lossy(entry.get(1..).unwrap_or_default()).into_owned();
            format!(
                "UnservableView({entry}, Room {{ requested: {}, available: {} }})",
                r.u64()?,
                r.u64()?
            )
        }
        5 => format!("Migrate: {}", String::from_utf8_lossy(&r.bytes()?)),
        _ => return Err("Malformed: describe error tag".into()),
    };
    end(&r)?;
    Ok(message)
}

fn bind_error(r: &mut Reader<'_>) -> Result<String, Error> {
    let op = r.string()?;
    let check = match r.u32()? {
        0 => "NoEntry".to_owned(),
        1 => "Mode".to_owned(),
        2 => "Op".to_owned(),
        3 => "DuplicateOp".to_owned(),
        4 => "Fields".to_owned(),
        5 => "Path".to_owned(),
        6 => format!("Shape({}, {})", r.u8()?, r.u8()?),
        7 => "Status".to_owned(),
        8 => format!("StreamStatus({:?})", r.string()?),
        9 => "Route".to_owned(),
        10 => "MetadataBytes".to_owned(),
        11 => "Reserved".to_owned(),
        _ => return Err("Malformed: HTTP binding check".into()),
    };
    Ok(format!("InvalidBinding({op:?}, {check})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blob(out: &mut Vec<u8>, value: &[u8]) {
        out.extend_from_slice(&(value.len() as u32).to_le_bytes());
        out.extend_from_slice(value);
    }

    fn scalar(op: u8) -> Vec<u8> {
        vec![3, 0, 0, 0, 0, op]
    }
    fn exported_wire(
        module: &str,
        name: &str,
        kind: EntryKind,
        args: &[u8],
        result: &[u8],
        recovery: Option<Recovery>,
    ) -> Vec<u8> {
        let mut wire = Vec::new();
        wire.extend_from_slice(&(kind as u32).to_le_bytes());
        blob(
            &mut wire,
            format!("\x03app@1/{module}/{name}(take u64)->u64").as_bytes(),
        );
        blob(&mut wire, args);
        blob(&mut wire, result);
        wire.extend_from_slice(&u32::from(recovery.is_some()).to_le_bytes());
        if let Some(recovery) = recovery {
            wire.extend_from_slice(&(recovery as u32).to_le_bytes());
        }
        wire.extend_from_slice(&8192u64.to_le_bytes());
        wire.extend_from_slice(&u32::from(kind == EntryKind::Query).to_le_bytes());
        if kind == EntryKind::Query {
            wire.extend_from_slice(&0u32.to_le_bytes()); // Reads::Primary
        }
        wire.extend_from_slice(&codec_fingerprint(args).to_le_bytes());
        wire.extend_from_slice(&codec_fingerprint(result).to_le_bytes());
        blob(&mut wire, &[1; 32]);
        wire
    }

    fn installed(exports: &[&[u8]]) -> Vec<u8> {
        let mut wire = u32::MAX.to_le_bytes().to_vec();
        wire.extend(hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes());
        blob(&mut wire, &[7; 32]);
        blob(&mut wire, b"t");
        wire.extend(17u64.to_le_bytes());
        blob(&mut wire, &[42; 32]);
        wire.extend((exports.len() as u32).to_le_bytes());
        for entry in exports {
            wire.extend_from_slice(entry);
        }
        wire.extend([0; 20]);
        wire
    }

    fn describe_sections(collection: u8, mode: u32, role: u32) -> Vec<u8> {
        let mut wire = vec![255, 255, 255, 255];
        wire.extend(hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes());
        blob(&mut wire, &[]);
        blob(&mut wire, b"t");
        wire.extend(17u64.to_le_bytes());
        blob(&mut wire, &[]);
        wire.extend(0u32.to_le_bytes());
        wire.extend(1u32.to_le_bytes());
        blob(&mut wire, b"items");
        wire.extend(1u32.to_le_bytes());
        wire.extend(0u32.to_le_bytes());
        wire.push(collection);
        wire.extend(1u32.to_le_bytes());
        blob(&mut wire, b"watch");
        wire.extend(0u32.to_le_bytes());
        blob(&mut wire, b"/watch");
        blob(&mut wire, b"entry");
        wire.extend(0u32.to_le_bytes());
        wire.extend(mode.to_le_bytes());
        wire.extend(200u16.to_le_bytes());
        wire.extend(400u16.to_le_bytes());
        for bound in [1024u64, 1024, 1000, 1000] {
            wire.extend(bound.to_le_bytes());
        }
        wire.extend(0u32.to_le_bytes());
        wire.extend(1u32.to_le_bytes());
        wire.extend(role.to_le_bytes());
        blob(&mut wire, b"\x03app@1/main/leave");
        blob(&mut wire, &[1; 32]);
        wire.extend(8192u64.to_le_bytes());
        wire.extend(50u64.to_le_bytes());
        wire.extend(0u32.to_le_bytes()); // host entries
        wire.extend(0u32.to_le_bytes());
        wire
    }

    #[test]
    fn describe_checks_frame_boundaries_and_export_keys() {
        let entry = |name| {
            exported_wire(
                "main",
                name,
                EntryKind::Compute,
                &scalar(6),
                &scalar(6),
                None,
            )
        };
        let mut first = entry("read");
        let mut frame = installed(&[&first]);
        let parsed = Describe::read(&frame).unwrap();
        assert_eq!(parsed.exported[0].kind, EntryKind::Compute);
        assert_eq!(parsed.exported[0].args_fp, 0x8dbfb7fd6918702c);
        for end in 0..frame.len() {
            assert!(Describe::read(&frame[..end]).is_err());
        }
        frame.push(7);
        assert!(Describe::read(&frame).is_err());
        let mut reader = Reader::new(&frame);
        Describe::read_from(&mut reader).unwrap();
        assert_eq!(reader.u8().unwrap(), 7);
        let repeated = installed(&[&first, &entry("r%65ad")]);
        assert!(
            Describe::read(&repeated)
                .err()
                .unwrap()
                .to_string()
                .contains("DuplicateStubName")
        );
        let fp = first.len() - (8 + 8 + 4 + 32);
        first[fp] ^= 1;
        assert!(Describe::read(&installed(&[&first])).is_err());
    }

    #[test]
    fn checks_discarded_fields_and_nested_schema_limits() {
        Describe::read(&describe_sections(6, 3, 1)).unwrap();
        for (collection, mode, role) in [(0, 3, 1), (6, 4, 1), (6, 3, 2)] {
            assert!(Describe::read(&describe_sections(collection, mode, role)).is_err());
        }
        let mut deep = vec![3, 0, 0, 0, 0];
        deep.extend([14; 512]);
        deep.push(0);
        schema(&deep, false).unwrap();
        deep.insert(5, 14);
        assert!(schema(&deep, false).is_err());
        assert!(schema(&[3, 0, 0, 0, 0, 19, 0, 0, 0, 0], false).is_err());
        assert!(schema(&[3, 0, 0, 0, 0, 21, 0], false).is_err());
        schema(&[4, 0, 0, 0, 0, 21, 0], true).unwrap();
        let mut query = Vec::new();
        blob(&mut query, &scalar(6));
        query.extend(0u32.to_le_bytes());
        result_schema(EntryKind::Query, &query).unwrap();
        query.push(0);
        assert!(result_schema(EntryKind::Query, &query).is_err());
    }
    fn slot(
        out: &mut Vec<u8>,
        name: &str,
        kind: u32,
        key: &[u8],
        key_json: &[u8],
        row: &[u8],
        disclosed: bool,
    ) {
        blob(out, name.as_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        for schema in [key, key_json, row] {
            blob(out, schema);
        }
        out.push(u8::from(disclosed));
    }

    fn query_result(value: u8, count: u32) -> Vec<u8> {
        let mut result = Vec::new();
        blob(&mut result, &scalar(value));
        result.extend_from_slice(&count.to_le_bytes());
        result
    }

    fn room_result(peers: u32, state_max: u32, message_max: u32) -> Vec<u8> {
        let mut result = Vec::new();
        blob(&mut result, &scalar(0));
        blob(&mut result, &0u32.to_le_bytes());
        blob(&mut result, &scalar(3));
        blob(&mut result, &scalar(13));
        for limit in [peers, 0, state_max, message_max] {
            result.extend_from_slice(&limit.to_le_bytes());
        }
        result
    }

    fn client_describe() -> Vec<u8> {
        let mut wire = u32::MAX.to_le_bytes().to_vec();
        wire.extend(hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes());
        blob(&mut wire, &[7; 32]);
        blob(&mut wire, "café".as_bytes());
        wire.extend(u64::MAX.to_le_bytes());
        blob(&mut wire, &[8; 32]);
        wire.extend(4u32.to_le_bytes());

        let mut query = query_result(0, 2);
        slot(
            &mut query,
            "cards",
            0,
            &[4, 0, 0, 0, 0, 6],
            &scalar(6),
            &scalar(13),
            true,
        );
        slot(&mut query, "count", 1, &[], &scalar(0), &scalar(5), false);
        wire.extend(exported_wire(
            "m",
            "view",
            EntryKind::Query,
            &scalar(0),
            &query,
            None,
        ));
        wire.extend(exported_wire(
            "m",
            "move",
            EntryKind::Transact,
            &scalar(6),
            &scalar(6),
            Some(Recovery::Participating),
        ));
        wire.extend(exported_wire(
            "m",
            "chat",
            EntryKind::Room,
            &scalar(0),
            &room_result(4, 8, 64),
            None,
        ));
        let mut event = Vec::new();
        blob(&mut event, b"hirsel.event.v1");
        event.extend(query);
        blob(&mut event, &scalar(13));
        wire.extend(exported_wire(
            "m",
            "news",
            EntryKind::Event,
            &scalar(6),
            &event,
            None,
        ));
        wire.extend([0; 20]); // tables, HTTP, hooks, Hub, sizing
        wire
    }

    #[test]
    fn browser_describe_golden() {
        let wire = client_describe();
        Describe::read(&wire).unwrap();
        assert_eq!(
            hirsel_core_ids::hex::encode(&wire),
            include_str!("../../../../tools/sdk-bindings/client/tests/board/describe.hex").trim()
        );
    }
}
