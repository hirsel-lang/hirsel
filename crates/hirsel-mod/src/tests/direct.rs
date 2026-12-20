use super::{image, sample};
use crate::{Backend, Density, Header, Malformed, Module, Refused, assemble, named};

#[test]
fn direct_backend_byte_two_is_distinct_from_cranelift() {
    assert_eq!(Backend::Cranelift as u8, 0);
    assert_eq!(Backend::Llvm as u8, 1);
    assert_eq!(Backend::Direct as u8, 2);
    assert_eq!(Backend::of(0), Some(Backend::Cranelift));
    assert_eq!(Backend::of(1), Some(Backend::Llvm));
    assert_eq!(Backend::of(2), Some(Backend::Direct));
    for unknown in [3u8, 4, 0x7f, 0xff] {
        assert_eq!(Backend::of(unknown), None, "unknown byte {unknown}");
        let mut raw = sample();
        raw[12] = unknown;
        assert_eq!(Header::read(&raw), Err(Malformed::Header));
        assert_eq!(Module::parse(&raw).err(), Some(Malformed::Header));
    }

    let mut direct = image();
    direct.header.backend = Backend::Direct;
    direct.header.density = Density::Edit;
    let direct_bytes = direct.encode();
    assert_eq!(direct_bytes[12], 2);
    assert_eq!(direct_bytes[13], Density::Edit as u8);
    let parsed = Module::parse(&direct_bytes).unwrap();
    assert_eq!(parsed.header.backend, Backend::Direct);
    assert_eq!(parsed.header.density, Density::Edit);
    let (hdr, digest) = named(&direct_bytes[..]).unwrap();
    assert_eq!(hdr.backend, Backend::Direct);
    assert_eq!(digest, crate::digest(&direct_bytes));
    let assembled = assemble(&direct_bytes[..], digest, None).unwrap();
    assert_eq!(assembled.module.bytes(), &direct_bytes[..]);

    for density in [Density::Packed, Density::Edit] {
        let mut hist = image();
        hist.header.backend = Backend::Cranelift;
        hist.header.density = density;
        let hist_bytes = hist.encode();
        assert_eq!(hist_bytes[12], 0);
        let parsed = Module::parse(&hist_bytes).unwrap();
        assert_eq!(parsed.header.backend, Backend::Cranelift);
        assert_ne!(parsed.header.backend, Backend::Direct);
        let (named_hdr, hist_digest) = named(&hist_bytes[..]).unwrap();
        assert_eq!(named_hdr.backend, Backend::Cranelift);
        assert_eq!(hist_digest, crate::digest(&hist_bytes));
        let ok = assemble(&hist_bytes[..], hist_digest, None).unwrap();
        assert_eq!(ok.module.digest(), hist_digest);
    }
}

#[test]
fn backend_and_density_matrix_is_enforced() {
    let matrix = [
        (Backend::Cranelift, Density::Edit, true),
        (Backend::Cranelift, Density::Packed, true),
        (Backend::Llvm, Density::Packed, true),
        (Backend::Llvm, Density::Edit, false),
        (Backend::Direct, Density::Edit, true),
        (Backend::Direct, Density::Packed, false),
    ];

    for (backend, density, valid) in matrix {
        assert_eq!(backend.admits_density(density), valid);

        let mut img = image();
        img.header.backend = backend;
        img.header.density = density;
        let write_result = img.try_encode();
        assert_eq!(
            write_result.is_ok(),
            valid,
            "write ({backend:?}, {density:?})"
        );

        let mut raw_img = image();
        raw_img.header.backend = Backend::Cranelift;
        raw_img.header.density = density;
        let mut raw = raw_img.encode();
        raw[12] = backend as u8;
        raw[13] = density as u8;

        assert_eq!(
            Header::read(&raw).is_ok(),
            valid,
            "Header::read ({backend:?}, {density:?})"
        );
        assert_eq!(
            Module::parse(&raw).is_ok(),
            valid,
            "Module::parse ({backend:?}, {density:?})"
        );
        if !valid {
            assert_eq!(Header::read(&raw), Err(Malformed::Header));
            assert_eq!(Module::parse(&raw).err(), Some(Malformed::Header));
            assert_eq!(
                assemble(&raw[..], crate::digest(&raw), None).err(),
                Some(Refused::Malformed(Malformed::Header))
            );
        }
    }
}

#[test]
fn fresh_admission_rejects_mutated_direct_payload_under_stale_digest() {
    let mut direct = image();
    direct.header.backend = Backend::Direct;
    direct.header.density = Density::Edit;
    let bytes = direct.encode();
    let (_, claimed_digest) = named(&bytes[..]).unwrap();

    let fresh = assemble(&bytes[..], claimed_digest, None).unwrap();
    assert_eq!(fresh.module.digest(), claimed_digest);
    assert_eq!(fresh.reused, 0);
    let warm = assemble(&bytes[..], claimed_digest, Some(fresh.module)).unwrap();
    assert_eq!(warm.read, 0);
    assert!(warm.reused > 0);

    let text_off = Module::parse(&bytes).unwrap().geometry().file().sections[0].0;
    let mut mutated = bytes.clone();
    mutated[text_off] ^= 0xff;
    assert_eq!(
        assemble(&mutated[..], claimed_digest, None).err(),
        Some(Refused::Digest)
    );
    assert_ne!(crate::digest(&mutated), claimed_digest);
}
