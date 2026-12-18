use hirsel_core_net::protected::Inventory;
use hirsel_rt_host::secret::protected::Entry;
use std::io::Write;

// These standalone contexts have no task stack. Exercise the same admission
// check as a task on a real guarded stack, catching failures before switching back.
pub fn guarded(test: fn()) {
    // SAFETY: the tests run synchronously, without a scheduler or suspension.
    let result = unsafe {
        hirsel_rt_kernel::tasks::on_host_stack(
            true,
            #[cfg(feature = "prof")]
            0,
            || std::panic::catch_unwind(test),
        )
    };
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}

// Deliberately separate from the kit. Neither synthetic inventory nor these
// component offsets are qualification evidence.
pub fn fixture(fields: &str) -> (Inventory, Entry) {
    with_meaning(&"a".repeat(64), fields)
}

pub fn ordinary() -> (Inventory, Entry) {
    with_meaning(
        "10a3ac31a43a006e88a836b64328cd875026331f53333b1706708c3b6fa5eda4",
        "0 0 0 1 - inherit_narrowed 1 ikm kdf existing 0",
    )
}

fn with_meaning(meaning: &str, fields: &str) -> (Inventory, Entry) {
    let fields = format!("{meaning} {fields}");
    let (row, contract_id) = reviewed(&fields);
    (
        Inventory::parse(row.leak()).unwrap(),
        entry(&fields, contract_id),
    )
}

pub fn reviewed(fields: &str) -> (String, [u8; 32]) {
    let mut hash = hirsel_core_ids::sha256::Sha256Writer::default();
    hash.write_all(b"hirsel.protected-contract.v2\0").unwrap();
    hash.write_all(fields.as_bytes()).unwrap();
    let contract_id = hash.finish();
    let row = format!("{} {fields}\n", hirsel_core_ids::hex::encode(&contract_id));
    (row, contract_id)
}

pub fn issuance() -> (Inventory, [Entry; 2], [String; 2]) {
    let mut rows = Vec::new();
    let mut rights = Vec::new();
    let entries = ["access", "renew"].map(|role| {
        let meaning = "a".repeat(64);
        let (check, id) = reviewed(&format!(
            "{meaning} 2 0 1 0 equal - 2 {role} compare child-only 32 reference check child-only 32"
        ));
        let target = format!("{}:{role}:compare", hex::encode(&id));
        let fields = format!(
            "{meaning} 0 0 32 0 - exact:{target}:32..32 1 source issue operator-provisioned 32"
        );
        let (issue, id) = reviewed(&fields);
        rows.extend([check, issue]);
        rights.push(target);
        entry(&fields, id)
    });
    rows.sort();
    (
        Inventory::parse(rows.concat().leak()).unwrap(),
        entries,
        rights.try_into().unwrap(),
    )
}

pub fn entry(fields: &str, contract_id: [u8; 32]) -> Entry {
    let tokens: Vec<_> = fields.split(' ').collect();
    let word = |i: usize| tokens[i].parse::<u64>().unwrap();
    Entry {
        form: word(1),
        input_count: word(7),
        witness: word(2),
        scratch: 0,
        result: word(3),
        steps: 1,
        per: 0,
        block: 0,
        record: word(4),
        component_length: 192,
        entry_offset: 160,
        reserved_zero: 0,
        contract_id,
        implementation_id: [1; 32],
    }
}

pub fn pair() -> (Inventory, Entry, Entry) {
    const ROWS: &str = "031fe1b67b40bd20b5011f94cd7ecde4de25e80054791707c076a1493aebe32d b519a9d9e373c75050105c9efe28a57daa6d360a9f340f530f4778acbe841515 6 0 4 0 status:1 - 1 pair replace child-only@0ae6373925475d81459d1a58ac533b9d3b490fff88358d9511d1e101bdbb41de.1.2 3
156bbc691ab9ffe5a2e203711f1feab96454b110c848fcad9b148e75559ab2a1 9879521f6ba0e5f44262ff84e81e72bfedd4472a8b15c17c8d9fbdb24a013c39 5 0 4 0 status:1 exact:031fe1b67b40bd20b5011f94cd7ecde4de25e80054791707c076a1493aebe32d:pair:replace:3..3 2 left mix operator-provisioned 1 right mix operator-provisioned 2
";
    let mut entries = ROWS.lines().map(|line| {
        let (id, fields) = line.split_once(' ').unwrap();
        entry(fields, hex::decode_lower_32(id).unwrap())
    });
    let update = entries.next().unwrap();
    let combine = entries.next().unwrap();
    (Inventory::parse(ROWS).unwrap(), combine, update)
}

pub fn seal() -> (Inventory, Entry) {
    fixture("4 0 32 2 - kdf_restricted 0")
}

use hirsel_core_ids::hex;
use hirsel_core_layout::Target;
use hirsel_rt_kernel::{
    Context,
    provider::{Buffer, Outcome},
};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Component(pub Entry, pub [u8; 32]);

impl Component {
    pub fn receipt(&self, inventory: &Inventory) -> String {
        let target = Target::from_triple(hirsel_core_net::exec::HOST_TARGET).unwrap();
        // SAFETY: this repr(C) fixture has no padding.
        let bytes = unsafe {
            std::slice::from_raw_parts(std::ptr::from_ref(self).cast::<u8>(), size_of::<Self>())
        };
        let mut hash = hirsel_core_ids::sha256::Sha256Writer::default();
        hash.write_all(bytes).unwrap();
        format!(
            "{} {} llvm {} {} dev {} {}\n",
            hex::encode(&self.0.contract_id),
            hex::encode(&self.0.implementation_id),
            target.triple(),
            target.cpu(),
            hex::encode(&hash.finish()),
            hex::encode(&inventory.sha256())
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn invoke_fixture(
    inventory: &Inventory,
    kernel: impl FnOnce(&[Buffer]) -> u8,
    context: *mut Context,
    entry: &Entry,
    keys: &[u64],
    random: u64,
    a: *const Buffer,
    b: *const Buffer,
    len: u64,
    uses: *const Buffer,
    private_source: *const Buffer,
    out: *mut Buffer,
    site: u64,
) -> Outcome {
    let component = Component(*entry, [0x5a; 32]);
    assert!(entry.component_length <= size_of::<Component>() as u64);
    unsafe {
        hirsel_rt_host::secret::protected::invoke_fixture(
            inventory,
            &component.receipt(inventory),
            kernel,
            context,
            std::ptr::from_ref(&component).cast(),
            keys,
            random,
            a,
            b,
            len,
            uses,
            private_source,
            out,
            site,
        )
    }
}
