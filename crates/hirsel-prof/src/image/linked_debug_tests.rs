use super::*;

#[test]
fn generated_frame_unwinds_into_the_host_root() {
    let elf = include_bytes!("../../testdata/split-frames.elf");
    let image = Image::parse(elf, SymbolSource::OffsetsOnly, true).unwrap();
    // At the guest's nop, 24 bytes of locals precede the return address.
    let guest = Registers::new(0x400083, 0x8000, 0, 0);
    let mut bytes = [0; 32];
    bytes[24..].copy_from_slice(&0x40007du64.to_le_bytes());
    let stack = Stack {
        base: guest.sp,
        bytes: &bytes,
    };
    let mut context = gimli::UnwindContext::new();
    let Step::Caller(host) = image.unwind_step(guest.pc, &mut context, &guest, &stack, true) else {
        panic!("the generated frame needs its own PC-relative unwind record");
    };
    assert_eq!((host.pc, host.sp), (0x40007d, 0x8020));
    assert!(matches!(
        image.unwind_step(host.pc - 1, &mut context, &host, &stack, false),
        Step::Root
    ));
}

#[test]
fn explicit_debug_directory_selects_the_matching_build_id() {
    use hirsel_native_link::native_debug::{Identity, resolve_symbols};

    let image = include_bytes!("../../testdata/host-guest.elf");
    let debug = include_bytes!("../../testdata/host-guest.debug");
    let dir = tempfile::tempdir().unwrap();
    let images = dir.path().join("images");
    let explicit = dir.path().join("symbols");
    let file = object::File::parse(image.as_slice()).unwrap();
    let identity = Identity::of(&file, image).unwrap();
    let path = identity.path(&explicit.join("fixture"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, include_bytes!("../../testdata/llvm-inline.debug")).unwrap();
    let id = file.build_id().unwrap().unwrap();
    let flat = explicit.join(format!("{}.debug", hirsel_core_ids::hex::encode(id)));
    std::fs::write(flat, debug).unwrap();
    let resolved = resolve_symbols(&images.join("fixture"), image, Some(&explicit)).unwrap();
    let SymbolSource::DetachedDwarf(resolved) = resolved else {
        panic!("the explicit directory contains the matching build ID");
    };
    assert_eq!(resolved, debug);
}

#[test]
fn runtime_crate_paths_and_their_monomorphized_callers_are_runtime() {
    for name in [
        "hirsel_rt_reactor::reactor::uring::Uring::wait",
        "<hirsel_rt_host::net::shared::Set>::settle_served",
        "hirsel_rt_contained::run",
        "hirsel_core_rt::process::run_plain",
        "hirsel_stack::switch",
        "std::thread::spawn::<hirsel_rt_kernel::units::launch>",
        "_RNvMs_NtNtCs1mv9RgaWlfk_17hirsel_rt_reactor7reactor5uringNtB4_5Uring4wait",
    ] {
        assert_eq!(physical_function(name).kind, "runtime", "{name}");
    }
    assert_eq!(
        physical_function("<hirsel_rt_reactor_extra::Wait>::poll").kind,
        "foreign"
    );
    assert_eq!(
        physical_function("foreign::hirsel_rt_reactor::poll").kind,
        "foreign"
    );
}

#[test]
fn detached_profile_keeps_the_native_idle_search_inline() {
    let linked = include_bytes!("../../testdata/worker.elf");
    let debug = hirsel_native_link::native_debug::bind_linked(
        std::iter::empty::<(_, ())>(),
        &hirsel_core_ir::source::SourceMap::default(),
        &[],
        &[],
        linked,
    )
    .unwrap();
    let stripped = include_bytes!("../../testdata/worker.stripped.elf");
    let image = Image::parse(stripped, SymbolSource::DetachedDwarf(debug), true).unwrap();
    let frames = image.frames(0x2012c0).unwrap();
    let observed: Vec<_> = frames
        .iter()
        .map(|frame| {
            let function = frame.function.as_ref().unwrap();
            (function.name.as_str(), function.kind, frame.inlined)
        })
        .collect();
    let [
        ..,
        (idle, "runtime", true),
        ("worker_launch", "runtime", false),
    ] = observed.as_slice()
    else {
        panic!("expected idle search inlined into worker launch: {observed:?}");
    };
    assert!(idle.ends_with("idle_search"), "{observed:?}");
}

#[test]
fn line_zero_does_not_inherit_the_line_programs_file() {
    use gimli::write::{
        Address, AttributeValue as Attr, DwarfUnit, EndianVec, LineProgram, LineString, Sections,
    };

    let encoding = gimli::Encoding {
        format: gimli::Format::Dwarf32,
        version: 5,
        address_size: 8,
    };
    let mut dwarf = DwarfUnit::new(encoding);
    let mut lines = LineProgram::new(
        encoding,
        gimli::LineEncoding::default(),
        LineString::String(b"/hirsel-source".to_vec()),
        None,
        LineString::String(b"Hirsel".to_vec()),
        None,
    );
    let file = lines.add_file(
        LineString::String(b"idle@1/src/lib.hirsel".to_vec()),
        lines.default_directory(),
        None,
    );
    lines.begin_sequence(Some(Address::Constant(0x401000)));
    for (offset, line) in [(0, 7), (4, 0)] {
        let row = lines.row();
        row.file = file;
        row.address_offset = offset;
        row.line = line;
        row.is_statement = line != 0;
        lines.generate_row();
    }
    lines.end_sequence(8);
    let unit = &mut dwarf.unit;
    unit.line_program = lines;
    let root = unit.root();
    unit.get_mut(root)
        .set(gimli::DW_AT_producer, Attr::String(b"Hirsel".to_vec()));
    for (offset, name) in [(0, "idle@1/lib/f"), (4, "core@1/map/try_reserve")] {
        let id = unit.add(root, gimli::DW_TAG_subprogram);
        let entry = unit.get_mut(id);
        entry.set(gimli::DW_AT_name, Attr::String(name.as_bytes().to_vec()));
        entry.set(
            gimli::DW_AT_low_pc,
            Attr::Address(Address::Constant(0x401000 + offset)),
        );
        entry.set(gimli::DW_AT_high_pc, Attr::Udata(4));
    }
    let mut sections = Sections::new(EndianVec::new(LittleEndian));
    dwarf.write(&mut sections).unwrap();
    let dwarf = gimli::Dwarf::load(|id| -> Result<_> {
        let bytes = sections.get(id).map_or(&[][..], |s| s.slice());
        Ok(EndianArcSlice::new(Arc::from(bytes), LittleEndian))
    })
    .unwrap();
    let mut image = Image::parse(
        include_bytes!("../../testdata/host-guest.elf"),
        SymbolSource::OffsetsOnly,
        true,
    )
    .unwrap();
    image.dwarf = Some(addr2line::Context::from_dwarf(dwarf).unwrap());
    let known = &image.frames(0x401000).unwrap()[0];
    assert_eq!(
        (known.file.as_deref(), known.line),
        (Some("idle@1/src/lib.hirsel"), Some(7))
    );
    let unknown = &image.frames(0x401004).unwrap()[0];
    assert_eq!(
        unknown.function.as_ref().unwrap().def_path.as_deref(),
        Some("core@1/map/try_reserve")
    );
    assert_eq!(
        (
            &unknown.file,
            unknown.line,
            unknown.col,
            unknown.source_digest
        ),
        (&None, None, None, None)
    );
}
