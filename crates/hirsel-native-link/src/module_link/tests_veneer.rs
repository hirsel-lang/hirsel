use super::aarch64::{paired, word, words};
use super::*;

const MOV_W0: u32 = 0x5280_0000;
const RET: u32 = 0xd65f_03c0;
const BL: u32 = 0x9400_0000;
const B: u32 = 0x1400_0000;
const BRK: u32 = 0xd420_0000;

/// The caller's code sits this far into its own section, past the reach of a
/// B or BL to anything laid out before that section.
const CODE: u64 = 1 << 27;

/// Decode a veneer per the Arm ARM: ADRP x16, ADD x16, x16 (no shift, no
/// flags), BR x16 and a trap. Returns where it jumps.
fn veneer_target(text: &[u8], at: u64) -> Option<u64> {
    let [adrp, add, br, trap] = [0, 4, 8, 12].map(|n| word(text, at + n));
    (adrp & 0x9f00_001f == 0x9000_0010
        && add & 0xffc0_03ff == 0x9100_0210
        && br == 0xd61f_0200
        && trap == BRK)
        .then(|| paired(at, adrp, add, 0))
}

/// Every address a B or BL at `at` passes through on its way to a routine.
fn hops(text: &[u8], at: u64) -> Vec<u64> {
    let branch = word(text, at);
    assert_eq!(branch & 0x7c00_0000, B, "{at:#x} holds {branch:#010x}");
    let first = at.wrapping_add_signed(i64::from((branch as i32) << 6 >> 4));
    let mut path = vec![first];
    path.extend(veneer_target(text, first));
    path
}

fn named(image: &Image, name: &str) -> u64 {
    let index = image.names.iter().position(|n| n == name);
    let index = index.unwrap_or_else(|| panic!("no {name} among {:?}", image.names));
    u64::from(image.spans[index].start)
}

/// A member whose routines `f` and `g` return `marks`, and whose root, 128 MiB
/// into its section, runs: BL f; B `b_to`; BL an import; BL near; BL f;
/// BL extra. `near` follows the root directly.
fn far_member(marks: [u32; 2], b_to: &str) -> Vec<u8> {
    let mut obj = Object::new(BinaryFormat::Elf, Architecture::Aarch64, Endianness::Little);
    let mut routine = |name, mark: u32| {
        let code = words(&[MOV_W0 | mark << 5, RET]);
        let text = section(
            &mut obj,
            &format!(".text.{name}"),
            SectionKind::Text,
            &code,
            4,
        );
        symbol(&mut obj, name, Some((text, 8)), true)
    };
    let f = routine("f", marks[0]);
    let g = routine("g", marks[1]);
    let mut code = vec![0; CODE as usize];
    code.extend(words(&[BL, B, BL, BL, BL, BL, RET, BRK, RET]));
    let caller = section(&mut obj, ".text.caller", SectionKind::Text, &code, 4);
    obj.add_symbol(Symbol {
        name: ENTRY.as_bytes().to_vec(),
        value: CODE,
        size: 32,
        kind: SymbolKind::Text,
        scope: SymbolScope::Linkage,
        weak: false,
        section: Home::Section(caller),
        flags: SymbolFlags::None,
    });
    let near = obj.add_symbol(Symbol {
        name: b"near".to_vec(),
        value: CODE + 32,
        size: 4,
        kind: SymbolKind::Text,
        scope: SymbolScope::Compilation,
        weak: false,
        section: Home::Section(caller),
        flags: SymbolFlags::None,
    });
    let alloc = symbol(&mut obj, "hirsel_core_alloc", None, true);
    let extra = symbol(&mut obj, "extra", None, true);
    let b_to = if b_to == "f" { f } else { g };
    for (n, target, kind) in [
        (0, f, elf::R_AARCH64_CALL26),
        (1, b_to, elf::R_AARCH64_JUMP26),
        (2, alloc, elf::R_AARCH64_CALL26),
        (3, near, elf::R_AARCH64_CALL26),
        (4, f, elf::R_AARCH64_CALL26),
        (5, extra, elf::R_AARCH64_CALL26),
    ] {
        relocate(&mut obj, caller, CODE + 4 * n, target, kind, 0);
    }
    obj.write().unwrap()
}

/// A member holding `extra`, an 8-aligned routine of `len` bytes. Its class
/// follows every 4-aligned class, so its length moves only the island.
fn extra_member(len: usize) -> Vec<u8> {
    let mut obj = Object::new(BinaryFormat::Elf, Architecture::Aarch64, Endianness::Little);
    let mut code = words(&[RET]);
    code.resize(len, 0);
    let text = section(&mut obj, ".text.extra", SectionKind::Text, &code, 8);
    symbol(&mut obj, "extra", Some((text, 4)), true);
    obj.write().unwrap()
}

fn arm_header() -> Header {
    Header {
        target: Target::Aarch64Linux,
        ..header()
    }
}

#[test]
fn a_veneer_jumps_through_x16_alone_to_either_side_of_a_page_edge() {
    let mut text = vec![0; 0x5000];
    for (at, to) in [
        (0x2000, 0x0ffc),
        (0x2000, 0x1000),
        (0x2ff0, 0x3000),
        (0x2ff0, 0x2ffc),
        (0x2010, 0x4ffc),
        (0x2ff0, 0x0000),
    ] {
        let veneer = veneer::encode(at, to).unwrap();
        text[at as usize..at as usize + 16].copy_from_slice(&words(&veneer));
        assert_eq!(veneer_target(&text, at), Some(to), "{at:#x} -> {to:#x}");
    }
    // ADRP reaches 4 GiB either way.
    let far = (1 << 32) + 0x1000;
    assert!(veneer::encode(0x2000, far).is_ok());
    assert_eq!(
        veneer::encode(0x1000, far).unwrap_err(),
        format!("a veneer at 0x1000 cannot reach {far:#x}")
    );
}

#[test]
fn a_branch_checks_its_site_form_and_endpoint_before_it_takes_a_veneer() {
    let reach = veneer::REACH;
    let unused = |_| panic!("a branch in reach took a veneer");
    let at = 1 << 28;
    let direct = |to: i128| veneer::branch(BL, at, i128::from(at) + to, unused);
    // In reach on both signed edges, a branch is direct, even when a veneer to
    // its destination exists, so x16 survives a near call.
    assert_eq!(direct(reach - 4), Ok(0x95ff_ffff));
    assert_eq!(direct(-reach), Ok(0x9600_0000));
    let via = |to: i128, veneer: u64| veneer::branch(B, at, i128::from(at) + to, |_| Some(veneer));
    assert_eq!(via(reach, at + 8), Ok(0x1400_0002));
    assert_eq!(via(-reach - 4, at - 8), Ok(0x17ff_fffe));
    assert_eq!(
        via(reach, at + reach as u64),
        Err(format!("a veneer out of reach of the branch at {at:#x}"))
    );
    let refused = |word, at, to: i128| veneer::branch(word, at, to, |_| Some(0)).unwrap_err();
    assert_eq!(refused(BL, 2, 8), "a misaligned AArch64 instruction");
    assert_eq!(
        refused(0x5400_0000, 4, 8),
        "a branch relocation on 0x54000000"
    );
    assert_eq!(refused(BL, 4, 1 << 29 | 2), "a misaligned branch");
    let none = veneer::branch(BL, 0, reach, |_| None).unwrap_err();
    assert_eq!(none, "a branch farther than 128 MiB");
    let negative = veneer::branch(BL, 0, -reach - 4, |_| panic!("a negative destination"));
    assert_eq!(negative.unwrap_err(), "a branch farther than 128 MiB");
}

#[test]
fn a_veneer_island_serves_exactly_the_sites_within_its_reach() {
    let reach = veneer::REACH as u64;
    let island = 3 * reach;
    let entry = |_| true;
    // One veneer per destination, in destination order: 0x40 sits at island + 16.
    let plan = veneer::Veneers::plan(
        island,
        vec![
            (island - reach + 20, 0x40),
            (island - 8, 0x10),
            (island - 4, 0x40),
        ],
        entry,
    )
    .unwrap();
    assert_eq!(plan.targets, [0x10, 0x40]);
    assert_eq!(
        (plan.at(0x10), plan.at(0x40), plan.at(0x20)),
        (Some(island), Some(island + 16), None)
    );
    // The farthest site a veneer at island + 16 reaches is reach - 4 before it.
    let edge = |site| veneer::Veneers::plan(island, vec![(island, 0x10), (site, 0x40)], entry);
    assert!(edge(island + 16 - (reach - 4)).is_ok());
    assert_eq!(
        edge(island + 16 - reach).unwrap_err(),
        format!(
            "no veneer island within 128 MiB of the branch at {:#x}",
            island + 16 - reach
        )
    );
    // A destination inside a routine may be a label whose code relies on x16.
    let inside = veneer::Veneers::plan(island, vec![(island - 4, 0x44)], |to| to == 0x40);
    assert_eq!(
        inside.unwrap_err(),
        format!(
            "the branch at {:#x} needs a veneer to 0x44, which starts no routine",
            island - 4
        )
    );
}

#[test]
fn a_far_branch_lands_on_its_own_routine_through_one_veneer_per_destination() {
    let link_far = |marks, b_to| {
        let raw = far_member(marks, b_to);
        link(
            arm_header(),
            &[&raw, &extra_member(16)],
            &root(),
            &[],
            vec![],
            None,
        )
        .unwrap()
    };
    for (marks, b_to) in [([1, 2], "g"), ([2, 1], "g"), ([1, 2], "f")] {
        let image = link_far(marks, b_to);
        let text = &image.text[..];
        let root = named(&image, ENTRY);
        let routine = |name: &str| named(&image, name);
        let body = |at: u64| word(text, at);
        assert!(image.header.text_align >= 4096);
        // Both calls to f share one veneer; the B takes the veneer to its own target.
        let f = hops(text, root);
        assert_eq!(f, [f[0], routine("f")], "{marks:?} {b_to}");
        assert_eq!(hops(text, root + 16), f);
        assert_eq!(body(routine("f")), MOV_W0 | marks[0] << 5);
        let b = hops(text, root + 4);
        assert_eq!(b[1], routine(b_to));
        assert_eq!(b[0] == f[0], b_to == "f");
        let mark = if b_to == "f" { marks[0] } else { marks[1] };
        assert_eq!(body(b[1]), MOV_W0 | mark << 5);
        // The import's veneer reaches its row stub, which loads the slot into x16.
        let import = hops(text, root + 8);
        assert_eq!(import.len(), 2);
        assert!(import[1] < routine("f"));
        assert_eq!(body(import[1]) & 0x9f00_001f, 0x9000_0010);
        assert_eq!(body(import[1] + 8), 0xd61f_0200);
        // A near call never passes through x16.
        assert_eq!(hops(text, root + 12), [root + 32]);
        assert_eq!(hops(text, root + 20), [routine("extra")]);
        // Veneers follow every cell.
        let island = f[0].min(b[0]).min(import[0]);
        assert!(
            image
                .spans
                .iter()
                .all(|s| u64::from(s.start + s.length) <= island)
        );
        // A redirected B leaves g unreached, so the link drops it with its veneer.
        assert_eq!(image.names.iter().any(|n| n == "g"), b_to == "g");
        let veneers = if b_to == "f" { 2 } else { 3 };
        assert_eq!(text.len() as u64, island + 16 * veneers);
    }
}

#[test]
fn a_retained_relink_reroutes_a_branch_whose_veneer_moved() {
    let far = far_member([1, 2], "g");
    let retained = Arc::new(LinkMember::read(&far).unwrap());
    let mut layout = Layout::default();
    let mut islands = Vec::new();
    for (generation, len) in [16, 4096, 16].into_iter().enumerate() {
        let extra = extra_member(len);
        let mut h = arm_header();
        h.coreir = ContentHash([generation as u8; 32]);
        let clean = link(h, &[&far, &extra], &root(), &[], vec![], None).unwrap();
        let edited = Arc::new(LinkMember::read(&extra).unwrap());
        let actual = link_members(
            h,
            &[retained.clone(), edited],
            &root(),
            &[],
            vec![],
            None,
            Some(&mut layout),
        )
        .unwrap();
        islands.push(hops(&clean.text, named(&clean, ENTRY))[0]);
        assert_eq!(clean.encode(), actual.encode(), "generation {generation}");
    }
    assert!(islands[0] != islands[1], "the edit must move the island");
}
