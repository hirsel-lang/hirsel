#[test]
fn metered_word_reader_keeps_register_saves_off_the_hot_path() {
    // A fixed-width read has two checks and no separate bounds-error call.
    let source = r#"
fn u16_at(xs: Inline[u8, 2]) -> u64 {
    let word: u16 = inline.word_be(xs, 0)
    int.widen(word)
}
"#;
    let (program, names) = hirsel_core_program_tests::SourceProgram::lower(source, None);
    let leaf = names["u16_at"];
    let name = symbol(&program, leaf);
    let scratch = host_memory::NativeArtifacts::new();
    let path = scratch.path().join("reader.o");
    for target in [Target::X86_64Linux, Target::Aarch64Linux] {
        let bytes = program.llvm_program(target, false, false, &[leaf]);
        std::fs::write(&path, &bytes).unwrap();
        llvm_codegen::check_step_refills(&path, &bytes, target, &name);
    }
}

#[test]
fn release_inlines_std_word_decoder() {
    let source = r#"// library: std
fn decode(raw: Bytes) -> u64 {
    let mut at = 0u64
    match std.codec.take_u64(raw, mut at) {
        Ok(word) => word,
        Error(_) => 0u64,
    }
}
"#;
    let (module, names) = hirsel_core_program_tests::SourceProgram::lower(source, None);
    let reader = module
        .functions
        .iter()
        .position(|f| {
            module.instances[f.instance.index()].definition.to_string() == "std@1/codec/take_u64"
        })
        .unwrap();
    let ir = emit_optimized_ir_for_test(&module, Target::X86_64Linux).unwrap();
    let body = emitted_body(&ir, &symbol(&module, names["decode"]));
    let reader = symbol(&module, FuncId(reader as u32));
    assert!(!body.contains(&format!("@{reader}")), "{body}");
    assert!(
        body.lines()
            .any(|line| line.contains("load i64,") && line.contains("align 1,")),
        "{body}"
    );
}

#[test]
fn work_steps_and_partition_imports_match_cranelift_at_every_opt_level() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/core");
    let source = r#"
fn leaf_bump(x: u64) -> u64 { int.wrapping_add(x, 3u64) }
fn stepped_min(a: u64, b: u64) -> u64 {
    let m = if a < b { a } else { b }
    leaf_bump(m)
}
fn view_word(xs: Bytes, at: u64) -> u64 {
    let a: u64 = int.widen(xs[at])
    let b: u64 = int.widen(xs[at + 1u64])
    (a << 8u64) | b
}
fn u16_at(xs: Bytes, at: u64) -> u64 {
    let word: u16 = list.word_be(xs, at)
    int.widen(word)
}
fn packet_budget(budget: u64) -> u64 {
    match (bound steps budget {
        let bit = 1u64 << 59
        let mut state: Simd[u64, 4] = simd.from([bit, 2, bit, bit])
        for _ in 0u64 .. 2u64 {
            state = simd.wrapping_add(state, state)
            state = simd.wrapping_add(state, state)
        }
        simd.bitmask(state)
    }) {
        Ok(v) => v,
        Error(e) => e.steps,
    }
}
fn read_words(budget: u64) -> u64 {
    let raw = b"abc"
    match (bound steps budget {
        let mut acc = 0u64
        for i in 0u64 .. 2u64 {
            acc += u16_at(raw, i)
        }
        acc
    }) {
        Ok(v) => v,
        Error(e) => e.steps,
    }
}
fn read_across_slice(budget: u64) -> u64 {
    let raw = b"abc"
    match (bound steps budget {
        for _ in 0u64 .. 65534u64 {}
        u16_at(raw, 1u64)
    }) {
        Ok(v) => v,
        Error(e) => e.steps,
    }
}
fn unbounded_then_bounded(budget: u64, n: u64) -> u64 {
    // Runs WorkSteps with step_bounds.is_empty(): must not decrement or distort
    // any subsequent step bound.
    let mut xs: List[u64] = list.with_capacity(n)
    list.fill(mut xs, n, 7u64)
    let free_sum = list.sum(xs)
    match (bound steps budget {
        let mut acc = 0u64
        for i in 0u64 .. 8u64 {
            acc += stepped_min(i, 5u64)
        }
        acc + list.sum(xs)
    }) {
        Ok(total) => 1_000_000u64 + total + (free_sum & 15u64),
        Error(e) => e.steps,
    }
}
fn work_exact(budget: u64, n: u64) -> u64 {
    let mut xs: List[u64] = list.with_capacity(n)
    list.fill(mut xs, n, 3u64)
    let raw: Bytes = b"abcdefghij"
    match (bound steps budget {
        let mut acc = 0u64
        for i in 0u64 .. 4u64 {
            acc += view_word(raw, i) + stepped_min(i, 2u64)
        }
        acc + list.sum(xs)
    }) {
        Ok(v) => 10_000_000u64 + v,
        Error(e) => e.steps,
    }
}
fn work_across_slice(budget: u64) -> u64 {
    let mut xs: List[u64] = list.with_capacity(64)
    list.fill(mut xs, 64u64, 1u64)
    match (bound steps budget {
        let mut acc = 0u64
        for _ in 0u64 .. 65534u64 {}
        acc += list.sum(xs)
        acc += stepped_min(9u64, 4u64)
        acc
    }) {
        Ok(v) => 100_000u64 + v,
        Error(e) => e.steps,
    }
}
fn repeat_budget(budget: u64) -> u64 {
    let a = string.with_capacity(12291)
    match (bound steps budget {
        let mut s = take a
        string.fill_within(mut s, '€', 4097)
    }) {
        Ok(true) => 100000u64,
        Ok(false) => 0u64,
        Error(e) => e.steps,
    }
}
fn cursor_rows(budget: u64, n: u64) -> u64 {
    let mut xs: Bytes = list.with_capacity(n)
    list.fill(mut xs, n, 7u8)
    match (bound steps budget {
        let copied: Bytes = clone(xs)
        let mut s = string.with_capacity(3u64 * n)
        let filled = string.fill_within(mut s, '€', n)
        let mut c: Columns[u8] = columns.with_capacity(n)
        columns.fill(mut c, n, 3u8)
        let mut wide: Columns[u64] = columns.with_capacity(n)
        columns.fill(mut wide, n, 98u64)
        let right = match columns.get(wide, n - 1) { Some(98) => true, _ => false }
        if right && filled && string.as_bytes(s)[3u64 * n - 1] == 0xacu8 && copied[n - 1] == 7u8 {
            100000u64 + columns.len(c)
        } else {
            0u64
        }
    }) {
        Ok(v) => v,
        Error(e) => e.steps,
    }
}
fn composite_map_hash(seed: u64) -> u64 {
    let mut words: Map[(u64, u64), u64] = map.new()
    let mut mixed: Map[(u64, u32, String), u64] = map.new()
    for i in 0u64 .. 16u64 {
        let tag = if i & 1u64 == 0u64 { "even" } else { "odd-key-long-enough" }
        map.insert(mut words, (seed + i, i * 5u64), i * 7u64 + 2u64)
        map.insert(mut mixed, (seed + i, int.truncate(i * 3u64), tag), i * 11u64 + 1u64)
    }
    let mut sum = 0u64
    for i in 0u64 .. 16u64 {
        let tag = if i & 1u64 == 0u64 { "even" } else { "odd-key-long-enough" }
        if let Some(v) = map.get(words, (seed + i, i * 5u64)) {
            sum += v
        }
        if let Some(v) = map.get(mixed, (seed + i, int.truncate(i * 3u64), tag)) {
            sum += v
        }
    }
    sum
}
"#;
    let (module, names) =
        hirsel_core_program_tests::SourceProgram::lower_with_core(source, None, &root);

    let ir_facts =
        emit_ir_for_test_with_facts(&module, Target::X86_64Linux, false, false, true).unwrap();
    verify_ir(&ir_facts);
    assert!(
        ir_facts
            .lines()
            .any(|line| line.contains("icmp uge i64") && line.contains(", 9")),
        "expected the wide column cursor to carry an incomplete scalar: {ir_facts}"
    );
    for symbol in ["hirsel_core_work_open", "hirsel_core_work_progress"] {
        assert!(
            ir_facts
                .lines()
                .any(|line| line.contains("call ") && line.contains(symbol)),
            "expected a generated call to {symbol}"
        );
    }
    assert!(
        ir_facts.contains("work_steps_fast") && ir_facts.contains("work_steps_slow"),
        "expected inline WorkSteps fast/slow blocks in LLVM IR"
    );
    assert!(
        ir_facts.contains("@hirsel_core_work_steps("),
        "expected out-of-line hirsel_core_work_steps slow path in LLVM IR"
    );
    for forbidden in [
        "@hirsel_core_map_hash_start(",
        "@hirsel_core_map_hash_add_word(",
        "@hirsel_core_map_hash_finish(",
        "@hirsel_core_map_strong_start(",
    ] {
        assert!(
            !ir_facts.contains(forbidden),
            "expected {forbidden} to be lowered inline in LLVM IR"
        );
    }

    let find_threshold = |function: FuncId, extra: &[u64], ceiling: u64, ok_floor: u64| -> u64 {
        let mut lo = 0u64;
        let mut hi = ceiling;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let mut args = vec![mid];
            args.extend_from_slice(extra);
            let eval::Outcome::Returned(ref out) =
                eval::run(&module, function, &args, 1 << 20).outcome
            else {
                panic!("expected Returned outcome for threshold probe");
            };
            if out[0] >= ok_floor {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    };

    let mut cases = Vec::new();
    for (name, extra, ceiling, ok_floor) in [
        ("unbounded_then_bounded", &[0u64][..], 512, 1_000_000),
        ("unbounded_then_bounded", &[256u64][..], 512, 1_000_000),
        ("cursor_rows", &[4097u64][..], 1024, 100000),
        ("work_exact", &[0u64][..], 512, 10_000_000),
        ("work_exact", &[32u64][..], 512, 10_000_000),
        ("work_exact", &[33u64][..], 512, 10_000_000),
        ("work_exact", &[1024u64][..], 512, 10_000_000),
    ] {
        let function = names[name];
        let total = find_threshold(function, extra, ceiling, ok_floor);
        assert!(total > 1, "{name}{extra:?} threshold={total}");
        for budget in [0, 1, total - 1, total, total + 1] {
            let mut args = vec![budget];
            args.extend_from_slice(extra);
            cases.push(Case {
                function,
                args,
                limit: 1 << 20,
                injection: None,
            });
        }
    }
    let packet = names["packet_budget"];
    let packet_steps = 8;
    for budget in 0..=packet_steps + 1 {
        cases.push(Case {
            function: packet,
            args: vec![budget],
            limit: 1 << 20,
            injection: None,
        });
    }
    // Each iteration charges the call, the word load, the widening and the back edge.
    for budget in 0..=9 {
        cases.push(Case {
            function: names["read_words"],
            args: vec![budget],
            limit: 1 << 20,
            injection: None,
        });
    }
    // After 65534 back edges and the call, the word load ends the slice.
    // The widening needs the first credit drawn after the turn.
    for budget in 65_535..=65_538 {
        cases.push(Case {
            function: names["read_across_slice"],
            args: vec![budget],
            limit: 1 << 20,
            injection: None,
        });
    }
    // One source step and ceil(4097 * 3 / 4096) COPY steps.
    assert_eq!(find_threshold(names["repeat_budget"], &[], 12, 100000), 5);
    for budget in [4, 5] {
        cases.push(Case {
            function: names["repeat_budget"],
            args: vec![budget],
            limit: 1 << 20,
            injection: None,
        });
    }
    let slice_total = find_threshold(names["work_across_slice"], &[], 70_000, 100_000);
    assert!(slice_total > 65_536, "slice_total={slice_total}");
    for budget in [
        0,
        65_535,
        65_536,
        65_537,
        slice_total - 1,
        slice_total,
        slice_total + 1,
    ] {
        cases.push(Case {
            function: names["work_across_slice"],
            args: vec![budget],
            limit: 1 << 20,
            injection: None,
        });
    }
    for seed in [0u64, 7, 12345] {
        cases.push(Case {
            function: names["composite_map_hash"],
            args: vec![seed],
            limit: 1 << 20,
            injection: None,
        });
    }

    let expected: Vec<_> = cases
        .iter()
        .map(|case| eval::run(&module, case.function, &case.args, case.limit).outcome)
        .collect();

    for (case, outcome) in cases.iter().zip(&expected) {
        if case.function == names["read_across_slice"] {
            let budget = case.args[0];
            let value = if budget < 65_537 { budget } else { 0x6263 };
            assert_eq!(
                outcome,
                &eval::Outcome::Returned(vec![value]),
                "budget={budget}"
            );
        }
        if case.function == packet {
            let budget = case.args[0];
            let value = if budget < packet_steps { budget } else { 13 };
            assert_eq!(
                outcome,
                &eval::Outcome::Returned(vec![value]),
                "budget={budget}"
            );
        }
        if case.function == names["read_words"] {
            let budget = case.args[0];
            let value = if budget < 8 { budget } else { 0x6162 + 0x6263 };
            assert_eq!(
                outcome,
                &eval::Outcome::Returned(vec![value]),
                "budget={budget}"
            );
        }
    }

    let exports: Vec<_> = [
        "read_words",
        "packet_budget",
        "read_across_slice",
        "unbounded_then_bounded",
        "work_exact",
        "work_across_slice",
        "cursor_rows",
        "repeat_budget",
        "composite_map_hash",
    ]
    .into_iter()
    .map(|name| names[name])
    .collect();

    let cranelift = module.cranelift_object("x86_64-unknown-linux-gnu", false, false, false);
    let llvm_o0 = hirsel_llvm_lazy::compile_ir(&ir_facts, false).unwrap();
    let llvm_o3 = hirsel_llvm_lazy::compile_ir(&ir_facts, true).unwrap();
    let llvm_release = module.llvm_program(Target::X86_64Linux, false, false, &exports);

    let optimized = emit_optimized_ir_for_test(&module, Target::X86_64Linux).unwrap();
    let caller = emitted_body(&optimized, &symbol(&module, names["read_words"]));
    let reader = symbol(&module, names["u16_at"]);
    assert!(!caller.contains(&format!("@{reader}")), "{caller}");
    assert!(caller.contains("load i16,"), "{caller}");

    let target = Target::X86_64Linux;
    let facts = hirsel_core_ir::roles::Facts::new(&module);
    let export_names: Vec<String> = exports.iter().map(|&f| symbol(&module, f)).collect();
    let Ok(partition_irs) = hirsel_llvm_lazy::lower_release(
        (*module).clone(),
        &hirsel_core_ids::PackageId {
            name: "local".into(),
            version: "0".into(),
        },
        &facts,
        target,
        false,
        false,
        1,
        |_| hirsel_llvm_lazy::ReleaseSchedule::fixed(1, 1),
        tempfile::tempfile,
        &|partition: hirsel_llvm_lazy::ReleasePartition<'_>| partition.print(),
    ) else {
        panic!("partitioned release lowering failed");
    };
    assert!(
        partition_irs.len() > 1,
        "expected multiple partitions at bound=1, got {}",
        partition_irs.len()
    );
    let units: Vec<_> = partition_irs
        .iter()
        .map(|ir| hirsel_llvm_lazy::Unit::Text(ir.as_str()))
        .collect();
    use hirsel_core_ids::CodegenProfile::{Size, Speed};
    let emit = |units: &[hirsel_llvm_lazy::Unit<'_>], profile, jobs| {
        let mut parts = hirsel_llvm_lazy::lower_program(units, target)
            .unwrap()
            .emit(
                profile,
                &export_names,
                jobs,
                &mut hirsel_llvm_lazy::Unheld,
                hirsel_llvm_lazy::Lend::None,
            )
            .unwrap();
        if jobs == 0 {
            parts.objects.pop().unwrap()
        } else {
            hirsel_core_program_tests::combine(&parts.objects, target)
        }
    };
    let llvm_partitioned = emit(&units, Speed, 1);
    let llvm_partitioned_size = emit(&units, Size, 1);
    let llvm_size = emit(&[hirsel_llvm_lazy::Unit::Text(&ir_facts)], Size, 0);

    let ceiling_binding = r#"
extern int setenv(const char *, const char *, int);
__attribute__((constructor)) static void enable_work_ceiling(void) {
    setenv("HIRSEL_TEST_WORK_CEILING", "1", 1);
}
"#;
    for (label, mode, bindings, object) in [
        ("cranelift", Optimization::None, "", cranelift),
        (
            "cranelift-speed",
            Optimization::Speed,
            ceiling_binding,
            module.cranelift_object("x86_64-unknown-linux-gnu", true, false, false),
        ),
        ("llvm-o0", Optimization::None, "", llvm_o0),
        ("llvm-o3", Optimization::Speed, "", llvm_o3),
        ("llvm-size", Optimization::Speed, "", llvm_size),
        (
            "llvm-partitioned-size",
            Optimization::Speed,
            "",
            llvm_partitioned_size,
        ),
        (
            "llvm-release",
            Optimization::Speed,
            "",
            llvm_release.clone(),
        ),
        (
            "llvm-release-ceiling",
            Optimization::Speed,
            ceiling_binding,
            llvm_release,
        ),
        (
            "llvm-partitioned",
            Optimization::Speed,
            "",
            llvm_partitioned.clone(),
        ),
        (
            "llvm-partitioned-ceiling",
            Optimization::Speed,
            ceiling_binding,
            llvm_partitioned,
        ),
    ] {
        for symbol in ["hirsel_core_work_open", "hirsel_core_work_progress"] {
            assert!(
                object
                    .windows(symbol.len())
                    .any(|name| name == symbol.as_bytes()),
                "{label} did not import {symbol}"
            );
        }
        let reports = execute_object(&module, &cases, bindings, "", mode, Some(object));
        assert_eq!(reports.len(), cases.len(), "{label}");
        for ((case, report), want) in cases.iter().zip(reports).zip(&expected) {
            assert_eq!(
                &report.outcome, want,
                "{label}: function={:?} args={:?}",
                case.function, case.args
            );
        }
    }
}

#[test]
fn reconstructed_core_cursor_calls_require_toolchain_authority() {
    let (checked, _) = hirsel_core_program_tests::SourceProgram::lower(
        "fn total(xs: List[u64]) -> u64 { list.sum(xs) }",
        None,
    );
    let mut bytes = vec![];
    write_compact_module(&mut bytes, &checked).unwrap();
    let mut module: Module = hirsel_core_ids::encoding::read_compact(&bytes).unwrap();
    assert!(paired_work::uses_cursors(&module));
    assert!(!module.toolchain_cursors);
    let refuse = |m: &Module, reason: &str| {
        let target = Target::X86_64Linux;
        let llvm = emit_ir_for_test_with_facts(m, target, false, false, true).unwrap_err();
        assert_eq!(llvm.to_string(), reason);
        let cl = hirsel_cranelift::core::emit_object_for_test(
            m,
            &hirsel_core_layout::compute(&m.types).unwrap(),
            &hirsel_cranelift::core::Options {
                target: target.triple(),
                codegen: hirsel_core_ids::CodegenProfile::Speed,
                debug_lines: false,
            },
            hirsel_core_ids::ContentHash([0; 32]),
        );
        assert_eq!(cl.err().unwrap().to_string(), reason);
    };
    refuse(&module, "untrusted core work cursor");
    let helper = module
        .instances
        .iter_mut()
        .find(|i| i.definition.0.name == "work_progress")
        .unwrap();
    helper.dictionaries.push("substituted".into());
    module.toolchain_cursors = true;
    refuse(&module, "invalid core work cursor identity");
}

#[test]
fn substituted_cursor_source_is_refused_before_native_emission() {
    let source = "fn sum(xs: List[u64]) -> u64 { list.sum(xs) }";
    let genuine = hirsel_core_program_tests::Checked::source(source, None);
    assert!(genuine.product.diagnostics.is_empty());
    let core = hirsel_core_program_tests::repo().join("core/core");
    let copy = tempfile::tempdir().unwrap();
    for file in std::fs::read_dir(core).unwrap() {
        let file = file.unwrap();
        if file.path().extension().is_none_or(|x| x != "hirsel") {
            continue;
        }
        let mut text = std::fs::read_to_string(file.path()).unwrap();
        if file.file_name() == "int.hirsel" {
            let at = text.find("pkg fn work_open_walk(").unwrap();
            let start = at + text[at..].find("row[0] = units").unwrap();
            text.replace_range(start..start + "row[0] = units".len(), "row[0] = 0");
        }
        std::fs::write(copy.path().join(file.file_name()), text).unwrap();
    }
    let substituted =
        hirsel_core_program_tests::Checked::source_with_core(source, None, copy.path());
    assert!(substituted.product.diagnostics.iter().any(|d| {
        d.rule == "LANG-7"
            && substituted
                .product
                .render_refusal(d)
                .unwrap()
                .contains("work cursors require package-private toolchain definitions")
    }));
}

/// Both backends keep paired helpers for charge observation and test hooks.
/// Those children set `HIRSEL_TEST_WORK_CEILING=1` before the runtime caches it
/// on first use. Release children unset it and check the same debits and refusal
/// sites. As with inline `work_steps`, changing the environment after emission
/// cannot switch release code to the instrumented path.
#[test]
fn metered_byte_loops() {
    mod words {
        include!("metered_words.rs");
    }
    let source = r#"
fn digest(raw: Bytes, offset: u64) -> u64 {
    if offset > list.len(raw) || list.len(raw) - offset < 32u64 { return 0 }
    let mut b: Inline[u8, 32] = [0u8; 32]
    for i in 0u64 .. 32 {
        b[i] = raw[offset + i]
    }
    int.widen(b[31])
}
fn order(a: Bytes, b: Bytes) -> u64 {
    match list.compare_bytes(a, b) { Less => 1, Equal => 2, Greater => 3 }
}
fn shift(mut raw: Bytes, src: u64, dst: u64, count: u64) {
    list.copy_within(mut raw, src, dst, count)
}
fn page(mut raw: Bytes, at: u64, count: u64) {
    list.fill_slice(mut raw, at, count, 0u8)
}
type State { start: u64, out: Inline[u8, 256], tail: Inline[u8, 64] }
fn short(mut s: State, b: Bytes, lo: u64, hi: u64) {
    let raw = list.slice(b, lo, hi)
    let n = list.len(raw)
    if n >= 64 {
        for i in 0u64 .. 64 {
            s.tail[i] = raw[n - 64 + i]
        }
    }
    if s.start < 240 {
        let n = list.len(raw)
        let count = if n < 240 - s.start { n } else { 240 - s.start }
        for i in 0u64 .. count {
            s.out[s.start+i] = raw[i]
        }
    }
}
fn init() -> State {
    State(start: 3, out: [0; 256], tail: [0; 64])
}
fn annotate() -> Inline[u8, 240] { [0; 240] }
fn wide() -> Inline[u64, 512] { [0x123456789abcdef0u64; 512] }
fn transfer(mut out: Inline[u8, 32], raw: Bytes, count: u64) {
    for i in 0u64 .. count { out[i] = raw[i] }
}
fn overlap() -> u64 {
    let mut out: Inline[u8, 4] = [1,2,3,4]
    for i in 0u64 .. 3 { out[i+1] = out[i] }
    int.widen(out[3])
}
fn exercise() -> u64 {
    let raw = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZabcd"
    let mut s = init()
    short(mut s, raw, 1, 66)
    let a = annotate()
    int.widen(s.out[3]) + int.widen(s.out[67]) + int.widen(s.tail[0]) +
        int.widen(s.tail[63]) + digest(raw, 2) + int.widen(a[239]) + overlap()
}
fn child(take x: u64) -> u64 {
    let result = exercise()
    task.check_cancel()
    result + x
}
fn cancelled(tasks: Tasks) -> u64 waits {
    let mut h = task.spawn(tasks, bytes 65536, 1u64, child)
    task.cancel(mut h)
    match task.join(take h) {
        Ok(_) => 0,
        Error(Cancelled(take cause)) => { let _ = take cause; 1 },
        Error(Failed(take cause)) => { let _ = take cause; 2 },
    }
}
"#;
    let source = [words::SOURCE, source].concat();
    let (program, names) = hirsel_core_program_tests::SourceProgram::lower(&source, None);
    let ir =
        emit_ir_for_test_with_facts(&program, Target::X86_64Linux, false, false, true).unwrap();
    verify_ir(&ir);
    let target = Target::X86_64Linux;
    let native = emit_ir_for_target(&program, target, false, &program.sites).unwrap();
    let observed = emit_ir_for_target(&program, target, true, &program.sites).unwrap();
    verify_ir(&native);
    for (name, op, helper) in [
        ("shift", "@llvm.memmove", "@hirsel_core_copy_work"),
        ("order", "@core_compare_bytes", "@hirsel_core_compare_work"),
    ] {
        let entry = symbol(&program, names[name]);
        for instrumented in [&ir, &observed] {
            let code = emitted_body(instrumented, &entry);
            assert!(
                code.contains(helper) && !code.contains("pair_paid"),
                "{code}"
            );
        }
        let code = emitted_body(&native, &entry);
        let (before, hit) = code
            .split_once("\npair_paid")
            .unwrap_or_else(|| panic!("{code}"));
        let (hit, miss) = hit.split_once("\npair_checked").unwrap();
        assert!(before.contains("icmp sgt i64"), "{code}");
        assert_eq!(hit.matches("sub i64").count(), 1, "{code}");
        assert!(hit.contains(op) && !hit.contains(helper), "{code}");
        assert!(
            miss.contains(helper) && !code.contains("@hirsel_core_work_steps"),
            "{code}"
        );
        if name == "order" {
            assert!(
                miss.contains("phi i8") && !hit.contains("load i8"),
                "{code}"
            );
        }
    }
    let body = |name| emitted_body(&ir, &symbol(&program, names[name]));
    for (name, count) in [("digest", 1), ("page", 1), ("init", 2), ("annotate", 1)] {
        let ir = body(name);
        let production = emitted_body(&native, &symbol(&program, names[name]));
        assert_eq!(
            production.matches("\nrepeat_paid").count(),
            count,
            "{name}: {production}"
        );
        for paid in production.split("\nrepeat_paid").skip(1) {
            let (hit, checked) = paid.split_once("\nrepeat_checked").unwrap();
            assert_eq!(hit.matches("sub i64").count(), 1, "{hit}");
            assert!(!hit.contains("call ") && !hit.contains("load ptr"), "{hit}");
            assert!(checked.contains("@hirsel_core_work_begin("), "{checked}");
        }
        assert_eq!(
            production.matches("\nrepeat_settle").count(),
            count,
            "{production}"
        );
        assert_eq!(bulk_fills(production).len(), count, "{name}: {production}");
        assert_eq!(bulk_fills(ir).len(), count, "{name}: {ir}");
        assert_eq!(
            ir.matches("@hirsel_core_work_begin(").count(),
            count,
            "{ir}"
        );
        assert_eq!(ir.matches("@hirsel_core_work_next(").count(), count, "{ir}");
        assert!(!ir.contains("work_advance"), "{ir}");
    }
    let page = emitted_body(&native, &symbol(&program, names["page"]));
    assert!(!page.contains("work_advance"), "{page}");
    let wide = emitted_body(&native, &symbol(&program, names["wide"]));
    assert!(
        wide.contains("\nrepeat_paid") && wide.contains("\nrepeat_settle"),
        "{wide}"
    );
    assert!(!wide.contains("work_advance"), "{wide}");
    for (name, n) in [("digest", 1), ("short", 2), ("transfer", 1), ("overlap", 0)] {
        let ir = body(name);
        assert_eq!(ir.matches("\ncopy_paid").count(), n, "{name}: {ir}");
        for paid in ir.split("\ncopy_paid").skip(1) {
            let (fast, slow) = paid.split_once("\ncopy_checked").unwrap();
            assert!(
                fast.contains("call void @llvm.memcpy") && fast.contains("sub i64"),
                "{fast}"
            );
            assert!(slow.contains("@hirsel_core_step_out("), "{slow}");
        }
    }
    let source_site = |name: &str| {
        let body = program.functions[names[name].index()]
            .body
            .as_ref()
            .unwrap();
        let step = body
            .insts
            .iter()
            .position(|i| matches!(i, Inst::Step { .. }))
            .unwrap();
        let site = anchor_word(&program.sites, body.inst_anchors[step]);
        assert_ne!(site, 0);
        site
    };
    let bindings = format!(
        r#"
typedef struct {{ uint8_t *p; uint64_t len, cap; }} Buffer;
static void check_bytes(HirselCoreContext *ctx) {{
    _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t slot[HIRSEL_CORE_BOUND_SLOT_BYTES];
    {mix}
    static uint8_t page[8195];
    memset(page, 7, sizeof page);
    Buffer b = {{page, sizeof page, sizeof page}};
    assert(!hirsel_core_work_steps(ctx, 65534, 0, 0, 1));
    assert(hirsel_core_step_enter(ctx, slot, 4));
    assert(!{page}(ctx, &b, 1, 8193, 0));
    assert(hirsel_core_step_remaining(ctx) == 0);
    hirsel_core_step_leave(ctx);
    for (int i=0; i<8195; ++i) assert(page[i] == ((i==0 || i==8194) ? 7 : 0));
    memset(page, 7, sizeof page);
    assert(hirsel_core_step_enter(ctx, slot, 3));
    assert({page}(ctx, &b, 1, 8193, 0));
    assert(hirsel_core_step_catch(ctx).caught);
    for (int i=0; i<8195; ++i) assert(page[i] == 7);
    for (unsigned len=0; len<=8193; len += len ? 4096 : 1) {{
        unsigned cost = 1 + (len + 4095) / 4096;
        for (unsigned budget=cost-1; budget<=cost+1; ++budget) {{
            memset(page, 7, sizeof page);
            assert(hirsel_core_step_enter(ctx, slot, budget));
            assert({page}(ctx, &b, 1, len, 0) == (budget < cost));
            if (budget < cost) {{
                assert(hirsel_core_step_catch(ctx).caught);
            }} else {{
                assert(hirsel_core_step_remaining(ctx) == budget-cost);
                hirsel_core_step_leave(ctx);
            }}
            for (unsigned i=0; i<sizeof page; ++i)
                assert(page[i] == ((budget>=cost && i>0 && i<=len) ? 0 : 7));
        }}
    }}
    memset(page, 7, sizeof page);
    for (unsigned budget=0; budget<=33; ++budget) {{
        uint8_t out[32] = {{0}};
        assert(hirsel_core_step_enter(ctx, slot, budget));
        assert({transfer}(ctx, out, &b, 32, 0) == (budget<32));
        if (budget<32) {{
            assert(hirsel_core_step_catch(ctx).caught);
        }} else {{
            assert(hirsel_core_step_remaining(ctx) == budget-32);
            hirsel_core_step_leave(ctx);
        }}
        for (unsigned i=0; i<32; ++i) assert(out[i] == (i<=budget ? 7 : 0));
    }}
    for (unsigned len=4095; len<=4097; ++len) {{
        // Each builtin consumes one source step before the byte row.
        unsigned cost = 1 + (len + 4095) / 4096;
        for (unsigned budget=cost-1; budget<=cost+1; ++budget) {{
            uint8_t expected[8195];
            for (unsigned i=0; i<sizeof page; ++i) page[i] = i % 251;
            memcpy(expected, page, sizeof page);
            assert(hirsel_core_step_enter(ctx, slot, budget));
            if (budget < cost) {{
                assert({shift}(ctx, &b, 0, 1, len, 0));
                HirselStepCatch stop = hirsel_core_step_catch(ctx);
                assert(stop.caught && stop.site == {shift_site});
            }} else {{
                assert(!{shift}(ctx, &b, 0, 1, len, 0));
                assert(hirsel_core_step_remaining(ctx) == budget-cost);
                hirsel_core_step_leave(ctx);
                memmove(expected+1, expected, len);
            }}
            assert(!memcmp(expected, page, sizeof page));
        }}
    }}
    Buffer empty = {{NULL, 0, 0}}, one = {{page+2, 1, 1}}, long_span = {{page, 4096, 4096}};
    for (unsigned budget=2; budget<=4; ++budget) {{
        assert(hirsel_core_step_enter(ctx, slot, budget));
        R{order_id} result = {order}(ctx, &one, &long_span, 0);
        if (budget == 2) {{
            assert(result.r1);
            HirselStepCatch stop = hirsel_core_step_catch(ctx);
            assert(stop.caught && stop.site == {order_site});
        }} else {{
            assert(!result.r1 && result.r0 == 3);
            assert(hirsel_core_step_remaining(ctx) == budget-3);
            hirsel_core_step_leave(ctx);
        }}
    }}
    for (unsigned budget=2; budget<=3; ++budget) {{
        assert(hirsel_core_step_enter(ctx, slot, budget));
        assert(!{shift}(ctx, &empty, 0, 0, 0, 0));
        R{order_id} result = {order}(ctx, &empty, &empty, 0);
        assert(!result.r1 && result.r0 == 2);
        assert(hirsel_core_step_remaining(ctx) == budget-2);
        hirsel_core_step_leave(ctx);
    }}
    for (unsigned budget=0; budget<=2; ++budget) {{
        uint64_t out[512] = {{0}};
        assert(hirsel_core_step_enter(ctx, slot, budget));
        if (!budget) {{
            assert({wide}(ctx, out, 0));
            assert(hirsel_core_step_catch(ctx).caught);
        }} else {{
            assert(!{wide}(ctx, out, 0));
            assert(hirsel_core_step_remaining(ctx) == budget-1);
            hirsel_core_step_leave(ctx);
            for (unsigned i=0; i<512; ++i) assert(out[i] == 0x123456789abcdef0ULL);
        }}
    }}
    memset(page, 7, sizeof page);
    b.len=1;
    for (unsigned budget=0; budget<=1; ++budget) {{
        uint8_t out[32] = {{0}};
        assert(hirsel_core_step_enter(ctx, slot, budget));
        assert({transfer}(ctx, out, &b, 2, 0));
        assert(out[0]==7 && out[1]==0);
        assert(hirsel_core_step_catch(ctx).caught == (budget==0));
        if (budget) {{
            HirselCoreCauseCell *cause=hirsel_core_causes_take(ctx);
            assert(cause && hirsel_core_cause_kind(hirsel_core_cause_value(cause))==1);
            hirsel_core_causes_drop(cause);
        }}
    }}
}}
#define SETUP_CASE(ctx) check_bytes(ctx)
"#,
        mix = words::CHECK.replace("MIX_WORDS", &symbol(&program, names["mix_words"])),
        wide = symbol(&program, names["wide"]),
        shift_site = source_site("shift"),
        order_site = source_site("order"),
        shift = symbol(&program, names["shift"]),
        order = symbol(&program, names["order"]),
        order_id = names["order"].index(),
        page = symbol(&program, names["page"]),
        transfer = symbol(&program, names["transfer"])
    );
    let cases = [("exercise", vec![]), ("cancelled", vec![0])].map(|(name, args)| Case {
        function: names[name],
        args,
        limit: 1 << 20,
        injection: None,
    });
    let expected = [49 + 100 + 50 + 100 + 120 + 1, 1].map(|v| eval::Outcome::Returned(vec![v]));
    let exports = [
        "exercise",
        "cancelled",
        "page",
        "transfer",
        "shift",
        "order",
        "wide",
        "mix_words",
    ]
    .map(|name| names[name]);
    let cranelift = program.cranelift_object("x86_64-unknown-linux-gnu", false, false, false);
    let llvm = program.llvm_program(Target::X86_64Linux, false, false, &exports);
    let direct = program.verified_cranelift_object(Target::X86_64Linux, None);
    let optimized = hirsel_llvm_lazy::compile_ir(&native, true).unwrap();
    let llvm_observed = hirsel_llvm_lazy::compile_ir(&observed, true).unwrap();
    let clif_observed = hirsel_cranelift::core::emit_object_with_charge_observation(
        &program,
        &program.link_symbols(),
        &hirsel_core_layout::compute(&program.types).unwrap(),
        &hirsel_cranelift::core::Options {
            target: target.triple(),
            codegen: hirsel_core_ids::CodegenProfile::Speed,
            debug_lines: false,
        },
        hirsel_core_ids::ContentHash([0; 32]),
        true,
    )
    .unwrap()
    .bytes;
    let checked = format!(
        r#"
extern int setenv(const char *, const char *, int);
__attribute__((constructor)) static void checked_work(void) {{
    assert(setenv("HIRSEL_TEST_WORK_CEILING", "1", 1) == 0);
}}
{bindings}"#
    );
    let release = format!(
        r#"
extern int unsetenv(const char *);
__attribute__((constructor)) static void release_work(void) {{
    assert(unsetenv("HIRSEL_TEST_WORK_CEILING") == 0);
}}
{bindings}"#
    );
    for (mode, object, setup) in [
        (Optimization::None, cranelift, &checked),
        (Optimization::Speed, llvm, &checked),
        (Optimization::Speed, clif_observed, &checked),
        (Optimization::Speed, llvm_observed, &checked),
        (Optimization::Speed, direct, &release),
        (Optimization::Speed, optimized, &release),
    ] {
        let reports = execute_object(&program, &cases, setup, "", mode, Some(object));
        assert_eq!(reports.len(), expected.len());
        for (report, outcome) in reports.into_iter().zip(&expected) {
            assert_eq!(&report.outcome, outcome, "{mode:?}");
        }
    }
}
