use hirsel_core_ids::ContentHash;
use hirsel_mod::{Backend, Entry, Fixup, Header, Image, Kind, NO_DESCRIPTOR, Span};
use hirsel_pack::{Loader, RawCode, RawSlot, TARGET, Worker};

const SIGNATURE: ContentHash = ContentHash([9; 32]);
const IDENTITY: ContentHash = ContentHash([0xaa; 32]);
type Leaf = unsafe extern "C" fn() -> u64;

pub fn load(loader: &Loader, bytes: &[u8], flush: bool) -> RawCode {
    loader
        .load_entry_raw(bytes, &IDENTITY, &SIGNATURE, false, flush)
        .expect("a load")
}

pub unsafe fn call(entry: usize) -> u64 {
    // SAFETY: the caller holds the generated leaf's image through this call.
    unsafe { std::mem::transmute::<usize, Leaf>(entry)() }
}

pub fn dispatch(worker: &mut Worker, slot: &RawSlot) -> Option<u64> {
    let (entry, token) = worker.begin_dispatch(slot)?;
    // SAFETY: these slots only contain generated leaves, pinned by token.
    let answer = unsafe { call(entry) };
    worker.end_dispatch(token);
    Some(answer)
}

pub fn shaped(n: u32, length: usize, align: u32, fixups: u32) -> Vec<u8> {
    let mut text = match TARGET.arch() {
        // mov eax, n; ret
        hirsel_core_layout::Arch::X86_64 => [&[0xb8][..], &n.to_le_bytes(), &[0xc3]].concat(),
        // movz w0, n; ret
        hirsel_core_layout::Arch::Aarch64 => [0x5280_0000 | (n & 0xffff) << 5, 0xd65f_03c0u32]
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect(),
    };
    text.resize(length, 0);
    Image {
        header: Header {
            target: TARGET,
            backend: Backend::Cranelift,
            policy: 0,
            abi: hirsel_mod::abi(),
            compiler: ContentHash([2; 32]),
            coreir: ContentHash(std::array::from_fn(|at| n.to_le_bytes()[at % 4])),
            text_align: align,
            data_align: 64,
            density: hirsel_mod::Density::Packed,
        },
        spans: vec![Span {
            start: 0,
            length: length as u32,
        }],
        names: vec!["leaf".into()],
        text,
        data: vec![0; 8 * fixups as usize],
        imports: vec![],
        text_fixups: vec![],
        data_fixups: (0..fixups)
            .map(|at| Fixup {
                site: hirsel_mod::SLOTS as u32 + 8 * at,
                kind: Kind::Abs64Text,
                bias: 0,
                addend: i64::from(at),
            })
            .collect(),
        entries: vec![Entry {
            role: hirsel_mod::EntryRole::Callable,
            identity: IDENTITY,
            signature: SIGNATURE,
            text: 0,
            descriptor: NO_DESCRIPTOR,
            waits: false,
        }],
        cfi: vec![],
        sites: vec![],
    }
    .encode()
}
