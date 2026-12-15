use super::*;
use crate::profile::RunMeta;
use crate::record::CPU_CLOCK;
use crate::{Profile, ProfileWriter};

#[test]
fn dynamic_plt_jump_imports_a_healthy_stack() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plt.hprof");
    let profile = ProfileWriter::create(&path).unwrap();
    let elf = include_bytes!("../../testdata/plt.elf");
    let exe = dir.path().join("plt.elf");
    std::fs::write(&exe, elf).unwrap();
    let identity = Identity::read(&std::fs::File::open(&exe).unwrap()).unwrap();
    let image = Rc::new(Image::parse(elf, image::SymbolSource::SymtabOnly, true).unwrap());
    let mut import = Import::new(
        profile.connection(),
        1,
        SourceRoots::default(),
        image.clone(),
        identity,
    );
    import
        .insert_mapping(
            Mapping {
                start: 0x1000,
                end: 0x2000,
                offset: 0,
                path: exe,
                dev: None,
                inode: 0,
            },
            Some(image),
            0,
        )
        .unwrap();
    import
        .record(Record {
            time: 1,
            pid: 1,
            tid: 1,
            kind: Kind::Sample(Sample {
                pc: 0x13d0,
                kernel: false,
                cpu: Some(0),
                period: 42,
                event: CPU_CLOCK,
                registers: Some(Registers::new(0x13d0, 0x8000, 0x8000, 0x13d0)),
                // RBP is a scratch register, not a physical frame record.
                stack: [0x13b1u64.to_le_bytes(), 0x1000u64.to_le_bytes()].concat(),
                callers: vec![],
            }),
        })
        .unwrap();
    drop(import);
    let stack: (String, String, String, String) = profile
        .connection()
        .query_row(
            "SELECT leaf_fn.name, root_fn.name, s.stack_root, s.unwind_status
         FROM cpu_sample s
         JOIN callsite leaf ON leaf.id = s.callsite_id
         JOIN frame leaf_frame ON leaf_frame.id = leaf.frame_id
         JOIN function leaf_fn ON leaf_fn.id = leaf_frame.function_id
         JOIN callsite root ON root.id = leaf.parent_id AND root.parent_id IS NULL
         JOIN frame root_frame ON root_frame.id = root.frame_id
         JOIN function root_fn ON root_fn.id = root_frame.function_id",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        stack,
        (
            "memmove@plt".into(),
            "_start".into(),
            "host".into(),
            "ok".into()
        )
    );
    profile
        .finish(&RunMeta {
            capture_mode: crate::CaptureMode::Attach,
            target: "linux",
            cmdline: "[]",
            build_id: "",
            image_digest: "",
            symbol_tier: "symtab_only",
            clock: "CLOCK_MONOTONIC",
            primary_event: "cpu-clock",
            primary_unit: "nanoseconds",
            freq_hz: 999,
            fallback_reason: "",
            start_ns: 0,
            duration_ns: 2,
            samples_lost: 0,
        })
        .unwrap();
    let quality = Profile::open(&path).unwrap().quality().unwrap();
    assert_eq!(quality["verdict"], "healthy");
    assert_eq!(quality["unwind_failed"], 0);
}
