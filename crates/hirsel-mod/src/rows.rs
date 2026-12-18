use hirsel_core_ids::{ContentHash, sha256::const_sha256};

macro_rules! table {
    (@private Runner) => { true };
    (@private) => { false };
    ($($symbol:ident $class:ident $($authority:ident)?,)*) => {
        pub const ROWS: &[(&str, $crate::Class)] =
            &[$((stringify!($symbol), $crate::Class::$class)),*];
        pub(super) const CLASSES: &[$crate::Class] = &[$($crate::Class::$class),*];
        const RUNNER_ONLY: &[bool] = &[$(table!(@private $($authority)?)),*];
    };
}
hirsel_core_ids::native_imports!(table);

// `row` binary-searches the table, so a misplaced symbol hides the rows after it.
const _: () = {
    let mut i = 1;
    while i < ROWS.len() {
        assert!(
            precedes(ROWS[i - 1].0, ROWS[i].0),
            "ROWS must be strictly sorted by symbol"
        );
        i += 1;
    }
};

const fn precedes(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
        i += 1;
    }
    a.len() < b.len()
}

pub fn private_runner_row(row: u32) -> bool {
    RUNNER_ONLY.get(row as usize).copied().unwrap_or(false)
}

// Resolve fixed loader imports without linking the compiler's name table.
pub const fn registered_row(symbol: hirsel_core_ids::native_import::Symbol) -> u32 {
    let name = symbol.name();
    let mut i = 0;
    while i < ROWS.len() && precedes(ROWS[i].0, name) {
        i += 1;
    }
    assert!(i < ROWS.len() && !precedes(name, ROWS[i].0));
    i as u32
}

const fn part(out: &mut [u8], at: usize, bytes: &[u8]) -> usize {
    let end = at + 8 + bytes.len();
    let (_, tail) = out.split_at_mut(at);
    let (size, tail) = tail.split_at_mut(8);
    size.copy_from_slice(&(bytes.len() as u64).to_le_bytes());
    tail.split_at_mut(bytes.len()).0.copy_from_slice(bytes);
    end
}

// Native loaders need the ABI digest without the compiler's symbol vocabulary.
pub const fn rows_digest() -> ContentHash {
    const DOMAIN: &[u8] = b"hirsel.mod-rows.v1";
    const LEN: usize = {
        let mut len = 8 + DOMAIN.len();
        let mut i = 0;
        while i < ROWS.len() {
            len += 8 + ROWS[i].0.len() + 8 + 1;
            i += 1;
        }
        len
    };

    const {
        let mut bytes = [0; LEN];
        let mut at = part(&mut bytes, 0, DOMAIN);
        let mut i = 0;
        while i < ROWS.len() {
            let (name, class) = ROWS[i];
            at = part(&mut bytes, at, name.as_bytes());
            at = part(&mut bytes, at, &[class as u8]);
            i += 1;
        }
        assert!(at == LEN);
        ContentHash(const_sha256(&bytes))
    }
}

pub const fn abi() -> ContentHash {
    const DOMAIN: &[u8] = b"hirsel.mod-abi.v1";
    const {
        let mut bytes = [0; 8 + DOMAIN.len() + 8 + size_of::<u32>() + 8 + 32];
        let at = part(&mut bytes, 0, DOMAIN);
        let at = part(&mut bytes, at, &crate::ABI.to_le_bytes());
        let end = part(&mut bytes, at, &rows_digest().0);
        assert!(end == bytes.len());
        ContentHash(const_sha256(&bytes))
    }
}

#[cfg(test)]
#[test]
fn loader_digest_matches_the_full_compiler_import_table() {
    assert_eq!(
        abi().to_string(),
        "8f3865611120cf4cd6174c84e7d045e8448912a162691cae1e5d65faf64de098"
    );
    let classes: Vec<_> = ROWS.iter().map(|(_, class)| [*class as u8]).collect();
    let parts = ROWS
        .iter()
        .zip(&classes)
        .flat_map(|((name, _), class)| [name.as_bytes(), &class[..]]);
    assert_eq!(
        rows_digest(),
        ContentHash::of_parts("hirsel.mod-rows.v1", parts)
    );
}
