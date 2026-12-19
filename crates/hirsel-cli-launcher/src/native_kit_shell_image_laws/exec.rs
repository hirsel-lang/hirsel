//! Exec-variant shell laws: the RELRO binding pair and the pinned Exec ABI.

use super::*;

fn exec_bytes(target: Target) -> Vec<u8> {
    let dir = Path::new("../..").join(std::env::var_os("HIRSEL_EXEC_SHELLS").unwrap());
    let triple = if target == X86 {
        "x86_64-unknown-linux-gnu"
    } else {
        "aarch64-unknown-linux-gnu"
    };
    std::fs::read(dir.join(triple).join("hirsel-target-shell")).unwrap()
}

const OBJECT: &str = "hirsel_core_os_exec_ops";
const SLOT: &str = "__hirsel_atom_exec_binding";
const MARKER: &str = ".hirsel_exec_binding";

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn exec_shell_requires_the_exact_relro_pair_and_loader_writes() {
    use object::{ObjectSection, ObjectSymbol};
    let mut failures = Vec::new();
    for target in [X86, ARM] {
        let bytes = exec_bytes(target);
        let image = read_shell_image(target, &bytes).unwrap();
        let elf = object::File::parse(&*bytes).unwrap();
        let section = |name| elf.section_by_name(name).unwrap();
        let offset = |name| section(name).file_range().unwrap().0 as usize;
        let address = |name| elf.symbol_by_name(name).unwrap().address();
        let word = |at| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let index = |name| offset(".symtab") + elf.symbol_by_name(name).unwrap().index().0 * 24;
        let slot = address(SLOT);
        let object = address(OBJECT);
        let binding = image.exec_binding.unwrap();
        assert_eq!((binding.slot, binding.object), (slot, object));
        assert_eq!(binding.relative, if target == X86 { 8 } else { 1027 });
        let table = address("__hirsel_atom_host_imports");
        let rela = offset(".rela.dyn");
        let rows = (rela..rela + section(".rela.dyn").size() as usize).step_by(24);
        let row = |site| rows.clone().find(|&at| word(at) == site).unwrap();
        let other = rows
            .clone()
            .find(|&at| {
                word(at) != object
                    && word(at) != slot
                    && !(table..table + 8 * 68).contains(&word(at))
            })
            .unwrap();
        let ph = |kind: u32| {
            (0..usize::from(u16::from_le_bytes(bytes[56..58].try_into().unwrap())))
                .map(|i| word(32) as usize + 56 * i)
                .find(|&at| bytes[at..at + 4] == kind.to_le_bytes())
                .unwrap()
        };
        let dynent = |tag| {
            (offset(".dynamic")..)
                .step_by(16)
                .find(|&at| word(at) == tag)
                .unwrap()
        };
        let mut check = |label: &str, at: usize, value: &[u8], expected| {
            let mut bad = bytes.clone();
            assert_ne!(&bad[at..at + value.len()], value);
            bad[at..at + value.len()].copy_from_slice(value);
            let result = read_shell_image(target, &bad).map(|_| ());
            eprintln!("{target:?} {label}: {result:?}, expected {expected:?}");
            if result != Err(expected) {
                failures.push((target, label.to_owned()));
            }
        };
        use ShellImageRefusal::{Missing, Section};
        let mut reject = |label, at, value: &[u8]| check(label, at, value, Section(MARKER));
        reject(
            "marker absent",
            find(&bytes, b".hirsel_exec_binding\0") + 1,
            b"x",
        );
        reject("slot absent", index(SLOT), &[0; 4]);
        for name in [SLOT, OBJECT] {
            let at = index(name);
            reject("duplicate", index("main"), &bytes[at..at + 4]);
        }
        reject("stale marker", offset(MARKER), b"x");
        reject("function", index(OBJECT) + 4, &[0x12]);
        let mut wrong = |label, at, value: u64| reject(label, at, &value.to_le_bytes());
        wrong("arbitrary RELRO", row(slot) + 16, table);
        wrong("slot points to function", row(slot) + 16, address("main"));
        wrong("object instead of slot", index(SLOT) + 8, object);
        wrong("slot outside image", index(SLOT) + 8, u64::MAX - 7);
        wrong("slot aliases function", index(SLOT) + 8, table);
        wrong("swapped slot", row(slot), object);
        wrong("PLT overlap", offset(".rela.plt"), object - 3);
        for site in [slot, object] {
            wrong("wrong type", row(site) + 8, 0);
            wrong("wrong symbol", row(site) + 8, word(row(site) + 8) | 1 << 32);
            wrong("wrong addend", row(site) + 16, object + 1);
            wrong("missing relocation", row(site), 0);
            for place in [site - 1, site + 1] {
                wrong("partial overlap", other, place);
            }
        }
        for site in [slot, object] {
            reject(
                "duplicate relocation",
                other,
                &bytes[row(site)..row(site) + 24],
            );
        }
        check(
            "missing tasks",
            find(&bytes, b".hirsel_task_abi\0") + 1,
            b"x",
            Missing(".hirsel_task_abi"),
        );
        check(
            "no DT_NULL",
            dynent(0),
            &1u64.to_le_bytes(),
            Section(".dynamic"),
        );
        check("wrong PT_DYNAMIC", ph(2) + 8, &[0; 8], Section(".dynamic"));
        check(
            "wrong DT_RELAENT",
            dynent(9) + 8,
            &16u64.to_le_bytes(),
            Section(".dynamic"),
        );
        check(
            "wrong DT_RELA",
            dynent(7) + 8,
            &[0; 8],
            Section(".rela.dyn"),
        );
        check(
            "wrong DT_RELASZ",
            dynent(8) + 8,
            &[0; 8],
            Section(".rela.dyn"),
        );
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn exec_shell_pins_the_variant_but_refuses_placement() {
    for target in [X86, ARM] {
        let bytes = exec_bytes(target);
        let shell = read_shell_image(target, &bytes).unwrap();
        let live = read_shell_image(target, &shell_bytes(target)).unwrap();
        let producer = inventory(STANDALONE, Side::Producer, X86);
        let mut supplied = inventory(STANDALONE, Side::Target, target);
        bind_target_shell(&mut supplied, &shell).unwrap();
        let pins = edge(STANDALONE, &producer, &supplied);
        let kit = admit_edge(STANDALONE, X86, target, &pins, &producer, Some(&supplied))
            .unwrap()
            .target
            .unwrap();
        let mut layout = plan(&shell);
        let mut old = shell.descriptor.clone();
        old.abi = live.abi;
        let mut prior = supplied.clone();
        prior.inputs.insert(KitInput::TargetShell, old.digest());
        let old_pins = edge(STANDALONE, &producer, &prior);
        assert_eq!(
            admit_edge(
                STANDALONE,
                X86,
                target,
                &old_pins,
                &producer,
                Some(&supplied)
            ),
            Err(KitRefusal::Inventory { side: Side::Target })
        );
        let stale = admit_edge(STANDALONE, X86, target, &old_pins, &producer, Some(&prior))
            .unwrap()
            .target
            .unwrap();
        let expected = match target {
            X86 => "4e7bab64ada40b3590f02ea21942766f58422e840e8b6ba055de91eeab06141e",
            _ => "2c132ea0820d51a94c6c5fa6ed8acc759c7b4fe9236aabf8a1402c29f45ba0b7",
        };
        assert_eq!(hex(&shell.abi), expected);
        assert_eq!(shell.exports, live.exports);
        eprintln!(
            "{target:?} old {} current {} ABI {}",
            hex(&old.digest()),
            hex(&shell.digest()),
            hex(&shell.abi)
        );
        assert_eq!(
            validate_target_shell(&shell, &stale, &layout),
            Err(ShellRefusal::Tampered)
        );
        assert_eq!(
            validate_target_shell(&live, &kit, &layout),
            Err(ShellRefusal::Tampered)
        );
        assert_eq!(
            validate_target_shell(&shell, &kit, &plan(&live)),
            Err(ShellRefusal::Abi)
        );
        assert_eq!(
            verify_shell_image(&shell, &shell_bytes(target)),
            Err(ShellImageRefusal::Substituted)
        );
        layout.relro_growth = shell.geometry.page_align;
        assert_eq!(
            validate_target_shell(&shell, &kit, &layout),
            Err(ShellRefusal::ExecClosed)
        );
        verify_shell_image(&shell, &bytes).unwrap();
        let reused = read_shell_image(target, &bytes).unwrap();
        assert_eq!(
            validate_target_shell(&reused, &kit, &layout),
            Err(ShellRefusal::ExecClosed)
        );
        layout.relro_growth = 0;
        assert_eq!(
            validate_target_shell(&reused, &kit, &layout),
            Err(ShellRefusal::RelroGrowth(0))
        );
        layout.imports.insert(OBJECT.into());
        assert_eq!(
            validate_target_shell(&reused, &kit, &layout),
            Err(ShellRefusal::UnauthorizedImport(OBJECT.into()))
        );
    }
}
