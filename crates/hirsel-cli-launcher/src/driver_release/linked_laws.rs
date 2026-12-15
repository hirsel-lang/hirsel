//! Laws of the image facts a launch derives from a linked module: the `lanterns`
//! client of the host laws is linked into a real module whose PROG-9
//! descriptors are laid out by hand, and every start goes through
//! [`DriverBoundary::launch`].

use super::boundary::*;
use super::boundary_laws::{Delivered, EVIDENCE, Guest, approval, delivered, start};
use super::host_laws::{id, image, inventory, launch as thunk};
use super::{ImageRefusal, ReleaseRefusal};
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::Target;
use hirsel_mod::{
    Backend, DESCRIPTOR, Density, Entry, EntryRole, Fixup, Header, Image, Kind, SLOTS, Span,
};
use hirsel_rt_host::driver_host::*;

/// The module of `image`: each function at its address in the image's text,
/// a callable entry with a descriptor whose code word names that text, whose
/// identity bytes are the function's and whose revision carrier holds its
/// revision.
pub(super) fn link(image: &ImageInventory) -> Vec<u8> {
    link_with(image, |_| {})
}

pub(super) fn link_with(image: &ImageInventory, edit: impl FnOnce(&mut Image)) -> Vec<u8> {
    let mut functions = image.functions.clone();
    functions.sort_by_key(|f| f.address);
    let mut module = Image {
        header: Header {
            target: Target::X86_64Linux,
            backend: Backend::Cranelift,
            policy: 1,
            abi: hirsel_mod::abi(),
            compiler: ContentHash([0xa2; 32]),
            coreir: ContentHash([0xa3; 32]),
            text_align: 64,
            data_align: 64,
            density: Density::Packed,
        },
        text: vec![0xcc; (image.code.end - image.code.start) as usize],
        data: Vec::new(),
        imports: Vec::new(),
        text_fixups: Vec::new(),
        data_fixups: Vec::new(),
        entries: Vec::new(),
        spans: Vec::new(),
        cfi: Vec::new(),
        sites: Vec::new(),
        names: Vec::new(),
    };
    for (index, f) in functions.iter().enumerate() {
        let text = u32::try_from(f.address - image.code.start).unwrap();
        let at = SLOTS + module.data.len();
        let identity = &f.function.identity;
        let padded = identity.len().next_multiple_of(8);
        let data = &mut module.data;
        // Word zero is the code word the fixup fills; then the identity length
        // and the distance to the revision carrier.
        data.extend_from_slice(&0u64.to_le_bytes());
        data.extend_from_slice(&(identity.len() as u64).to_le_bytes());
        data.extend_from_slice(&((DESCRIPTOR + padded) as u64).to_le_bytes());
        data.extend_from_slice(identity);
        data.resize(data.len() + padded - identity.len(), 0);
        data.extend_from_slice(&32u64.to_le_bytes());
        data.extend_from_slice(&f.function.revision);
        module.data_fixups.push(Fixup {
            site: at as u32,
            kind: Kind::Rel64Text,
            bias: 0,
            addend: i64::from(text),
        });
        module.entries.push(Entry {
            role: EntryRole::Callable,
            identity: ContentHash::of_parts("lanterns.entry", [&identity[..], &text.to_le_bytes()]),
            signature: ContentHash([0x22; 32]),
            text,
            descriptor: at as u32,
            waits: false,
        });
        module.spans.push(Span {
            start: text,
            length: 1,
        });
        module.names.push(format!("f{index}"));
    }
    module.entries.sort_by_key(|e| e.identity);
    edit(&mut module);
    module.encode()
}

/// The client 21 of the host laws with its module rebuilt after `edit`, under
/// the digest of the rebuilt module.
fn relinked(edit: impl FnOnce(&mut Image)) -> Delivered {
    let mut d = delivered(21);
    let inv = inventory(21);
    d.module = link_with(&image(&inv, &["begin", "light"], 0, true), edit);
    d.digest = hirsel_mod::digest(&d.module);
    d
}

/// The image of client 21 with its functions changed by `edit`.
fn reimaged(edit: impl FnOnce(&mut ImageInventory)) -> Delivered {
    let inv = inventory(21);
    let mut image = image(&inv, &["begin", "light"], 0, true);
    edit(&mut image);
    Delivered::linked(&inv, &image)
}

fn launch(
    boundary: &DriverBoundary,
    d: &Delivered,
    invocation: Invocation<'_>,
) -> (Result<Launched<()>, LaunchRefusal>, Guest) {
    let mut guest = Guest::default();
    let launched = boundary.launch(
        start(1, d, EVIDENCE, approval(21), invocation),
        &LaunchCell::default(),
        Pins::new(|| {}),
        &mut guest,
    );
    (launched, guest)
}

#[test]
fn a_launch_takes_its_image_from_the_linked_descriptors_and_refuses_bad_ones_before_guest_code() {
    let boundary = DriverBoundary::default();
    // Every function of client 21 sits at its tag in the module's text; the
    // paired `begin` runs as its launch thunk.
    let d = delivered(21);
    let (launched, guest) = launch(&boundary, &d, Invocation::Host("begin"));
    assert_eq!(launched.unwrap().outcome, LaunchOutcome::Finished(Ok(())));
    assert_eq!(
        guest.target,
        Some(("begin".to_owned(), u64::from(super::host_laws::THUNK)))
    );
    let (launched, guest) = launch(&boundary, &d, Invocation::Public("sum"));
    assert_eq!(launched.unwrap_err(), LaunchRefusal::PublicClosed);
    assert!(guest.calls.is_empty());

    let mut flipped = delivered(21);
    let last = flipped.module.len() - 1;
    flipped.module[last] ^= 1;
    let mut foreign = delivered(21);
    foreign.digest = hirsel_mod::digest(&delivered(22).module);
    // The descriptor of `begin` (at text 1) names the code of function 2.
    let misnamed = relinked(|m| {
        let begin = m.entries.iter().find(|e| e.text == 1).unwrap().descriptor;
        let word = m.data_fixups.iter_mut().find(|f| f.site == begin).unwrap();
        word.addend = 2;
    });
    let image = |refusal| LaunchRefusal::Image(refusal);
    let admit = |refusal| LaunchRefusal::Release(ReleaseRefusal::Admit(refusal));
    let cases = [
        // One byte of the delivered module changed after its digest was recorded.
        (flipped, image(ImageRefusal::Digest)),
        // The module of another build under this delivery's record.
        (foreign, image(ImageRefusal::Digest)),
        (
            relinked(|m| m.header.abi = ContentHash([0; 32])),
            image(ImageRefusal::Abi),
        ),
        (misnamed, image(ImageRefusal::Descriptor(id(1).identity))),
        // One identity at two places in the image.
        (
            reimaged(|i| {
                let mut twin = i.functions[0].clone();
                twin.address = 0x40;
                i.functions.push(twin);
            }),
            image(ImageRefusal::Ambiguous(id(1).identity)),
        ),
        // The image was built from another revision of `begin`.
        (
            reimaged(|i| i.functions[0].function.revision = [9; 32]),
            admit(AdmitError::Revision(id(1).identity)),
        ),
        // The image lacks the launch thunk the release names.
        (
            reimaged(|i| i.functions.retain(|f| f.function != thunk(21))),
            admit(AdmitError::MissingFunction(thunk(21).identity)),
        ),
    ];
    for (d, expected) in cases {
        let (launched, guest) = launch(&boundary, &d, Invocation::Host("begin"));
        assert_eq!(launched.unwrap_err(), expected);
        assert!(guest.calls.is_empty(), "{expected:?}: {:?}", guest.calls);
    }
}
