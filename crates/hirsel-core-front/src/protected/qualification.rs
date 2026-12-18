use hirsel_core_ids::{hex, sha256::Sha256Writer};
use hirsel_core_layout::Target;
use std::collections::BTreeMap;
use std::io::Write;

pub const AUTHORITY: &str = include_str!("../../../../core/core/protected.authority");
pub const RECEIPTS: &str = include_str!("../../../../core/core/protected.qualified");
pub type Digest = [u8; 32];
pub type Tuple<'a> = [&'a str; 4];
pub const EVAL: Tuple<'static> = ["eval", "coreir", "portable", "interpreted"];

pub fn sha256(bytes: &[u8]) -> Digest {
    let mut hash = Sha256Writer::default();
    hash.write_all(bytes).unwrap();
    hash.finish()
}

pub fn contract_id(semantics: &str) -> Digest {
    let mut hash = Sha256Writer::default();
    hash.write_all(b"hirsel.protected-contract.v2\0").unwrap();
    hash.write_all(semantics.as_bytes()).unwrap();
    hash.finish()
}

pub fn check_tuple(tuple: Tuple<'_>) -> Result<(), &'static str> {
    let [engine, triple, cpu, profile] = tuple;
    if tuple == EVAL
        || matches!(engine, "cranelift" | "llvm")
            && matches!(profile, "dev" | "speed" | "size")
            && Target::from_triple(triple).is_some_and(|t| t.cpu() == cpu)
    {
        Ok(())
    } else {
        Err("invalid protected qualification target")
    }
}

pub struct Evidence<'a>(BTreeMap<(Digest, Digest, Tuple<'a>), Digest>);

impl<'a> Evidence<'a> {
    pub fn parse(authority: &str, receipts: &'a str) -> Result<Self, &'static str> {
        let mut rows = BTreeMap::new();

        let inventory = hex::encode(&sha256(authority.as_bytes()));
        let mut ids = std::collections::BTreeSet::new();
        let bad = "invalid protected contract inventory";
        for line in authority.strip_suffix('\n').ok_or(bad)?.split('\n') {
            let (id, semantics) = line.split_once(' ').ok_or(bad)?;
            let id = hex::decode_lower_32(id).ok_or(bad)?;
            if !semantics.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
                || semantics.split(' ').any(str::is_empty)
                || id != contract_id(semantics)
                || ids.last().is_some_and(|last| last >= &id)
                || !ids.insert(id)
            {
                return Err(bad);
            }
        }
        if receipts.is_empty() {
            return Ok(Self(rows));
        }
        let bad = "invalid protected qualification";
        for line in receipts.strip_suffix('\n').ok_or(bad)?.split('\n') {
            let fields: Vec<_> = line.splitn(9, ' ').collect();
            let [
                id,
                implementation,
                engine,
                triple,
                cpu,
                profile,
                digest,
                current,
            ] = fields.as_slice()
            else {
                return Err(bad);
            };
            let tuple = [*engine, *triple, *cpu, *profile];
            check_tuple(tuple)?;
            let id = hex::decode_lower_32(id).ok_or(bad)?;
            let implementation = hex::decode_lower_32(implementation).ok_or(bad)?;
            let digest = hex::decode_lower_32(digest).ok_or(bad)?;
            if *current != inventory
                || !ids.contains(&id)
                || rows.insert((id, implementation, tuple), digest).is_some()
            {
                return Err(bad);
            }
        }
        Ok(Self(rows))
    }
    pub fn admits(&self, row: &[u8], tuple: Tuple<'_>, digest: Digest) -> bool {
        if row.len() != 160 || row[88..96] != [0; 8] {
            return false;
        }
        let id = row[96..128].try_into().unwrap();
        let implementation = row[128..160].try_into().unwrap();
        self.0.get(&(id, implementation, tuple)) == Some(&digest)
    }
}

impl Evidence<'_> {
    pub fn has_native(&self, row: &[u8]) -> bool {
        row.len() == 160
            && self.0.keys().any(|(id, implementation, tuple)| {
                *tuple != EVAL && id[..] == row[96..128] && implementation[..] == row[128..]
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn qualification_validates_every_record_before_lookup() {
        let id = &AUTHORITY[..64];
        let inventory = hex::encode(&sha256(AUTHORITY.as_bytes()));
        let mut row = [0; 160];
        row[96..128].copy_from_slice(&hex::decode_lower_32(id).unwrap());
        row[128..].fill(42);
        let receipt = format!(
            "{id} {} {} {} {inventory}\n",
            "2a".repeat(32),
            EVAL.join(" "),
            "ab".repeat(32)
        );
        let evidence = Evidence::parse(AUTHORITY, &receipt).unwrap();
        assert!(evidence.admits(&row, EVAL, [0xab; 32]));
        assert!(!evidence.has_native(&row));
        assert!(!evidence.admits(&row, EVAL, [0; 32]));
        row[128] ^= 1;
        assert!(!evidence.admits(&row, EVAL, [0xab; 32]));
        for bad in [
            receipt.repeat(2),
            receipt.replace(" eval", "  eval"),
            receipt.replace(" eval", "\teval"),
            receipt.replace('\n', "\r\n"),
            receipt.trim_end().into(),
            format!("{receipt}broken\n"),
            receipt.replace("portable", "unknown"),
            receipt.replace(&inventory, &"00".repeat(32)),
        ] {
            assert!(Evidence::parse(AUTHORITY, &bad).is_err(), "{bad:?}");
        }
    }

    const TRIPLE: &str = "x86_64-unknown-linux-gnu";
    const NATIVE: Tuple<'static> = ["llvm", TRIPLE, "x86-64", "dev"];

    fn native_fixture() -> ([u8; 160], String) {
        let id = &AUTHORITY[..64];
        let mut row = [0; 160];
        row[96..128].copy_from_slice(&hex::decode_lower_32(id).unwrap());
        row[128..].fill(42);
        let receipt = format!(
            "{id} {} {} {} {}\n",
            "2a".repeat(32),
            NATIVE.join(" "),
            "cd".repeat(32),
            hex::encode(&sha256(AUTHORITY.as_bytes())),
        );
        (row, receipt)
    }

    #[test]
    fn empty_inventory_keeps_the_row_unqualified() {
        let (row, _) = native_fixture();
        assert!(RECEIPTS.is_empty());
        let evidence = Evidence::parse(AUTHORITY, RECEIPTS).unwrap();
        assert!(!evidence.has_native(&row));
        assert!(!evidence.admits(&row, NATIVE, [0xcd; 32]));
    }

    #[test]
    fn qualification_requires_exact_authority_and_linked_receipt() {
        let (mut row, receipt) = native_fixture();
        for alternate in [
            receipt.replace("llvm", "cranelift"),
            receipt.replace(
                "x86_64-unknown-linux-gnu x86-64",
                "aarch64-unknown-linux-gnu generic",
            ),
            receipt.replace("dev", "speed"),
            receipt.replace(&"2a".repeat(32), &"56".repeat(32)),
        ] {
            let evidence = Evidence::parse(AUTHORITY, &alternate).unwrap();
            assert!(!evidence.admits(&row, NATIVE, [0xcd; 32]));
            let mixed = format!("{alternate}{receipt}");
            let evidence = Evidence::parse(AUTHORITY, &mixed).unwrap();
            assert!(evidence.has_native(&row));
            assert!(evidence.admits(&row, NATIVE, [0xcd; 32]));
            assert!(!evidence.admits(&row, NATIVE, [0; 32]));
        }
        let changed = AUTHORITY.split_once('\n').unwrap().1;
        assert!(Evidence::parse(changed, &receipt).is_err());
        let rebound = receipt.replace(
            &hex::encode(&sha256(AUTHORITY.as_bytes())),
            &hex::encode(&sha256(changed.as_bytes())),
        );
        assert!(Evidence::parse(changed, &rebound).is_err());
        row[88] = 1;
        assert!(
            !Evidence::parse(AUTHORITY, &receipt)
                .unwrap()
                .admits(&row, NATIVE, [0xcd; 32])
        );
    }

    #[test]
    fn invalid_unselected_entries_reject_the_whole_file() {
        let (row, valid) = native_fixture();
        let id = &AUTHORITY[..64];
        let implementation = "2a".repeat(32);
        let digest = "cd".repeat(32);
        let inventory = hex::encode(&sha256(AUTHORITY.as_bytes()));
        let other = valid.replace("llvm", "cranelift").replace("dev", "size");
        let mixed = format!("{valid}{other}");
        let evidence = Evidence::parse(AUTHORITY, &mixed).unwrap();
        assert!(evidence.admits(&row, NATIVE, [0xcd; 32]));
        let reject = |bad: &str| {
            assert!(
                Evidence::parse(AUTHORITY, &format!("{valid}{bad}")).is_err(),
                "{bad:?}"
            );
            assert!(
                Evidence::parse(AUTHORITY, &format!("{bad}{valid}")).is_err(),
                "{bad:?}"
            );
        };
        for bad in [
            "\n".into(),
            "malformed\n".into(),
            other.replace("size ", ""),
            other.replace("size ", "size extra "),
            other.replace("cranelift", "unknown"),
            other.replace("size", "fast"),
            other.replace(TRIPLE, "unknown"),
            other.replace("x86-64", "generic"),
            other.replace(&inventory, &"00".repeat(32)),
            other.replace('\n', "\r\n"),
            other.replace('\n', " \n"),
            format!(" {other}"),
            other.trim_end().into(),
            other.repeat(2),
            format!("{other}{}", other.replace(&digest, &"56".repeat(32))),
            other.replace(id, &"ef".repeat(32)),
        ] {
            reject(&bad);
        }
        for field in [id, &implementation, &digest, &inventory] {
            for bad in [
                "A".repeat(64),
                "a".repeat(63),
                "b".repeat(65),
                "g".repeat(64),
            ] {
                reject(&other.replace(field, &bad));
            }
        }
        for offset in ["0", "+0", "-1", "00", "1", "18446744073709551616"] {
            reject(&other.replace('\n', &format!(" {offset}\n")));
        }
    }

    #[test]
    fn link_and_receipt_fields_have_unambiguous_boundaries() {
        let (_, receipt) = native_fixture();
        let original = NATIVE;
        for i in 0..original.len() {
            for separator in [
                "", " ", "\t", "\r", "\n", "\u{b}", "\u{c}", "\u{a0}", "\u{2003}", "\u{2028}",
            ] {
                let mut fields = original;
                let token = if separator.is_empty() {
                    String::new()
                } else {
                    format!("{}{separator}x", original[i])
                };
                fields[i] = &token;
                assert!(check_tuple(fields).is_err());
                let file = receipt.replace(&original.join(" "), &fields.join(" "));
                assert!(Evidence::parse(AUTHORITY, &file).is_err(), "{file:?}");
            }
        }
    }
}
