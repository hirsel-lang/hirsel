use super::*;
use hirsel_core_ids::CodegenProfile;
use std::cell::{Cell, RefCell};

fn fixture_body(object: &ObjectModule, function: cranelift_module::FuncId) -> bool {
    let declarations = object.declarations();
    let decl = declarations.get_function_decl(function);
    decl.name.as_deref().is_some_and(|name| {
        name.ends_with(".body")
            || (decl.linkage == Linkage::Preemptible
                && declarations.get_name(&format!("{name}.body")).is_none()
                && declarations.get_name(&format!("{name}.ok-only")).is_none())
    })
}

#[derive(Default)]
struct Code {
    bytes: RefCell<Vec<u8>>,
    clif: RefCell<String>,
    assembly: RefCell<String>,
}

impl profile::Observer for Code {
    type Span = ();
    fn enter(&self, _: &'static str) {}
    fn compile(
        &self,
        object: &ObjectModule,
        function: cranelift_module::FuncId,
        isa: &dyn cranelift_codegen::isa::TargetIsa,
        context: &mut cranelift_codegen::Context,
    ) -> cranelift_codegen::CodegenResult<()> {
        let body = fixture_body(object, function);
        context.set_disasm(body);
        if body {
            *self.clif.borrow_mut() = context.func.display().to_string();
        }
        profile::Observer::compile(&(), object, function, isa, context)?;
        if body {
            let code = context.compiled_code().unwrap();
            *self.bytes.borrow_mut() = code.code_buffer().to_vec();
            *self.assembly.borrow_mut() = code.vcode.clone().unwrap();
        }
        Ok(())
    }
}

#[test]
fn apple_targets_resolve_the_cranelift_c_abi() {
    use cranelift_codegen::{ir::ArgumentExtension, isa::CallConv};

    struct CheckStep(Cell<bool>);
    impl profile::Observer for CheckStep {
        type Span = ();
        fn enter(&self, _: &'static str) {}
        fn compile(
            &self,
            object: &ObjectModule,
            function: cranelift_module::FuncId,
            isa: &dyn cranelift_codegen::isa::TargetIsa,
            context: &mut cranelift_codegen::Context,
        ) -> cranelift_codegen::CodegenResult<()> {
            if fixture_body(object, function) {
                let step = context
                    .func
                    .dfg
                    .signatures
                    .values()
                    .find(|s| matches!(s.returns.as_slice(), [r] if r.value_type == types::I8))
                    .expect("step slow path has a single u8 status result");
                assert_eq!(step.call_conv, CallConv::AppleAarch64);
                assert_eq!(step.returns[0].extension, ArgumentExtension::Uext);
                self.0.set(true);
            }
            profile::Observer::compile(&(), object, function, isa, context)
        }
    }

    let input = text::parse(
        "core v1\nsig g0 = (u64) -> (u64)\n\
         inst n0 = test@0/steps/apple [] []\nfn f0 = n0 g0 {\n\
         b0(v0: u64):\n  step\n  return v0\n}\n",
    )
    .unwrap();
    for target in Target::ALL
        .into_iter()
        .filter(|target| target.apple().is_some())
    {
        let check = CheckStep(Cell::new(false));
        emit_object_profiled(
            &input,
            &[],
            &Options {
                target: target.triple(),
                codegen: hirsel_core_ids::CodegenProfile::Dev,
                debug_lines: false,
            },
            hirsel_core_ids::ContentHash([0; 32]),
            &check,
        )
        .unwrap_or_else(|err| panic!("{}: {err}", target.triple()));
        assert!(check.0.get(), "missing Apple step body");
    }
}

struct Frames(RefCell<Vec<u64>>);
impl profile::Observer for Frames {
    type Span = ();
    fn enter(&self, _: &'static str) {}
    fn compile(
        &self,
        object: &ObjectModule,
        function: cranelift_module::FuncId,
        isa: &dyn cranelift_codegen::isa::TargetIsa,
        context: &mut cranelift_codegen::Context,
    ) -> cranelift_codegen::CodegenResult<()> {
        profile::Observer::compile(&(), object, function, isa, context)?;
        if fixture_body(object, function) {
            let layout = context.compiled_code().unwrap().buffer.frame_layout();
            let frame = u64::from(layout.unwrap().frame_to_fp_offset) + 16;
            self.0.borrow_mut().push(frame);
        }
        Ok(())
    }
}

fn step_chain_frames(ty: &str, chains: usize, steps: usize, optimize: bool) -> Vec<u64> {
    use std::fmt::Write as _;
    let mut source = String::from(
        "core v1\nsig g0 = (u64) -> (u64)\n\
         inst n0 = test@0/steps/serial [] []\nfn f0 = n0 g0 {\nb0(v0: u64):\n",
    );
    let mut next = 1;
    if ty != "u64" {
        writeln!(source, "  v1: {ty} = reinterpret v0").unwrap();
        next = 2;
    }
    let add = if ty == "u64" { "wrapping_add" } else { "add" };
    let mut chain = vec![next - 1; chains];
    for _ in 0..steps {
        source.push_str("  step\n");
        for value in &mut chain {
            writeln!(source, "  v{next}: {ty} = {add} v{value}, v{value}").unwrap();
            *value = next;
            next += 1;
        }
    }
    let mut sum = chain[0];
    for value in &chain[1..] {
        writeln!(source, "  v{next}: {ty} = {add} v{sum}, v{value}").unwrap();
        sum = next;
        next += 1;
    }
    if ty != "u64" {
        writeln!(source, "  v{next}: u64 = reinterpret v{sum}").unwrap();
        sum = next;
    }
    writeln!(source, "  return v{sum}\n}}").unwrap();
    let input = text::parse(&source).unwrap();
    let frames = Frames(RefCell::new(Vec::new()));
    emit_object_profiled(
        &input,
        &[],
        &Options {
            target: "x86_64-unknown-linux-gnu",
            codegen: hirsel_core_ids::CodegenProfile::native_default(optimize),
            debug_lines: false,
        },
        hirsel_core_ids::ContentHash([0x90; 32]),
        &frames,
    )
    .unwrap();
    frames.0.into_inner()
}

#[test]
fn sequential_step_checks_reuse_the_native_frame() {
    // Only the accumulator, Context, site and step word survive a check.
    // Eight 8-byte spill homes, six saved registers, frame/return words
    // and 16-byte call alignment fit in 144 bytes. Allow 256 for ABI scratch;
    // the number of sequential checks must not multiply that storage in
    // optimized code, whose allocator reuses homes across disjoint ranges.
    let frames = step_chain_frames("u64", 1, 512, true);
    let frame = *frames.last().expect("missing sequential Step body");
    assert!(frame <= 256, "sequential Steps reserved {frame} bytes");
}

#[test]
fn dev_spill_slots_are_reused_below_the_frame_ceiling() {
    let frames = step_chain_frames("f64", 64, 10, false);
    let [single_pass, compact] = &frames[..] else {
        panic!("expected both allocation passes: {frames:?}");
    };
    assert!(*single_pass > c::STACK_LEAF_SLOT_BYTES);
    assert!(*single_pass < hirsel_core_layout::stack::FRAME_CEILING);
    assert!(*compact <= 2048, "live accumulators fit in {compact} bytes");
}

/// Bug: a dev body whose single-pass frame passes FAIL-17's ceiling is
/// refused, or defined past the ceiling, instead of being recompiled with
/// the backtracking allocator.
#[test]
fn a_single_pass_frame_past_the_ceiling_falls_back_to_backtracking() {
    let ceiling = hirsel_core_layout::stack::FRAME_CEILING;
    // The single-pass allocator homes every register value live into a block
    // in its own slot, 16 bytes for an x86-64 float register, and each check
    // branches. The 64 values each step but the last defines are live across
    // the next check: steps - 1 = ceiling / 1024 + 1 steps give
    // 64 * 16 * (ceiling / 1024 + 1) bytes of homes, past the ceiling.
    let chains = 64;
    let steps = (ceiling / 1024 + 2) as usize;
    let frames = step_chain_frames("f64", chains, steps, false);
    let (first, last) = (frames[0], *frames.last().unwrap());
    assert!(
        first > ceiling,
        "the single-pass frame of {first} bytes is within the {ceiling}-byte ceiling"
    );
    // Backtracking reuses homes across checks. At most the 64 accumulators
    // (16 bytes each; a call saves no float register) and the Context, site
    // and step word (8 bytes each) are live across one: 1,048 bytes, plus six
    // saved registers, frame/return words and 16-byte alignment, 1,128.
    // Allow 2048 for ABI scratch.
    assert!(last <= 2048, "the backtracking frame is {last} bytes");
}

#[test]
fn fixed_append_copy_does_not_spill_the_index_through_a_libc_call() {
    struct Calls(RefCell<Option<usize>>);
    impl profile::Observer for Calls {
        type Span = ();
        fn enter(&self, _: &'static str) {}
        fn compile(
            &self,
            object: &ObjectModule,
            function: cranelift_module::FuncId,
            isa: &dyn cranelift_codegen::isa::TargetIsa,
            context: &mut cranelift_codegen::Context,
        ) -> cranelift_codegen::CodegenResult<()> {
            profile::Observer::compile(&(), object, function, isa, context)?;
            if fixture_body(object, function) {
                *self.0.borrow_mut() = Some(
                    context
                        .func
                        .layout
                        .blocks()
                        .flat_map(|block| context.func.layout.block_insts(block))
                        .filter(|&inst| context.func.dfg.insts[inst].opcode().is_call())
                        .count(),
                );
            }
            Ok(())
        }
    }
    let input = text::parse(
        "core v1\nsig g0 = (borrow mut(storage seq u8), borrow mut(storage seq u8), u64) -> (u64)\n\
        inst n0 = test@0/append/copy [] []\nfn f0 = n0 g0 {\n\
        addr a0 = v0 index v2 : u8\naddr a1 = v1 : u8\nb0(v0: ptr(storage seq u8), v1: ptr(storage seq u8), v2: u64):\n\
        v3: u64 = const 88\naddress a0\naddress a1\ncopy a0, a1, bytes v3\n\
        v4: u64 = const 1\nv5: u64 = wrapping_add v2, v4\nreturn v5\n}\n",
    )
    .unwrap();
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        for optimize in [false, true] {
            let calls = Calls(RefCell::new(None));
            emit_object_profiled(
                &input,
                &[],
                &Options {
                    target,
                    codegen: hirsel_core_ids::CodegenProfile::native_default(optimize),
                    debug_lines: false,
                },
                hirsel_core_ids::ContentHash([0; 32]),
                &calls,
            )
            .unwrap();
            assert_eq!(
                calls.0.into_inner(),
                Some(0),
                "{target}, optimize={optimize}"
            );
        }
    }
}

#[test]
fn typed_sequence_projections_emit_only_the_memory_offset() {
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        for optimize in [false, true] {
            for (word, offset) in [("len", 8), ("cap", 16)] {
                let emit = |projection: &str| {
                    let input = text::parse(&format!(
                        "core v1\ntype t0 = own \"List\" {{ items: seq u64 }}\n\
                         sig g0 = (&view t0) -> (u64)\ninst n0 = test@0/offset/read [] []\n\
                         fn f0 = n0 g0 {{\n{projection}\nb0(v0: ptr(place t0)):\n\
                         v1: u64 = const {offset}\naddress a0\naddress a1\n\
                         v2: u64 = read a1\nreturn v2\n}}\n"
                    ))
                    .unwrap();
                    let layouts = hirsel_core_layout::compute(&input.types).unwrap();
                    let code = Code::default();
                    emit_object_profiled(
                        &input,
                        &layouts,
                        &Options {
                            target,
                            codegen: hirsel_core_ids::CodegenProfile::native_default(optimize),
                            debug_lines: false,
                        },
                        hirsel_core_ids::ContentHash([0; 32]),
                        &code,
                    )
                    .unwrap();
                    code.bytes.into_inner()
                };
                let plain = emit("addr a0 = v0 : u64\naddr a1 = a0 byte v1 : u64");
                let typed = emit(&format!(
                    "addr a0 = v0 : t0\naddr a1 = a0 field 0 seq {word} : u64"
                ));
                assert!(!plain.is_empty());
                assert_eq!(typed, plain, "{target}, optimize={optimize}, seq {word}");
            }
        }
    }
}

#[test]
fn closed_calls_and_drops_keep_only_unproved_status_branches() {
    struct Shape<'a> {
        callers: &'a [String],
        rows: RefCell<Vec<(usize, usize, usize, usize, usize, usize)>>,
    }
    impl profile::Observer for Shape<'_> {
        type Span = ();
        fn enter(&self, _: &'static str) {}
        fn compile(
            &self,
            object: &ObjectModule,
            function: cranelift_module::FuncId,
            isa: &dyn cranelift_codegen::isa::TargetIsa,
            context: &mut cranelift_codegen::Context,
        ) -> cranelift_codegen::CodegenResult<()> {
            let name = object
                .declarations()
                .get_function_decl(function)
                .name
                .as_deref();
            let shape = self
                .callers
                .iter()
                .position(|caller| Some(caller.as_str()) == name)
                .map(|caller| {
                    let func = &context.func;
                    let blocks = func.layout.blocks().count();
                    let mut calls = 0;
                    let mut branches = 0;
                    let mut merges = 0;
                    for inst in func
                        .layout
                        .blocks()
                        .flat_map(|b| func.layout.block_insts(b))
                    {
                        let opcode = func.dfg.insts[inst].opcode();
                        calls += usize::from(opcode.is_call());
                        branches += usize::from(opcode == ir::Opcode::Brif);
                        merges += usize::from(opcode == ir::Opcode::Bor);
                    }
                    (caller, blocks, calls, branches, merges)
                });
            profile::Observer::compile(&(), object, function, isa, context)?;
            if let Some((caller, blocks, calls, branches, merges)) = shape {
                let bytes = context.compiled_code().unwrap().code_buffer().len();
                self.rows
                    .borrow_mut()
                    .push((caller, blocks, calls, branches, merges, bytes));
            }
            Ok(())
        }
    }

    let module = text::parse(
        r#"core v1
type t0 = own "List" { items: seq u64 }
type t1 = own "Pair" { a: t0, b: t0 }
type t2 = resource "Finalized" drop f10 { items: seq u64 }
sig g0 = (u64, u64) -> (bool)
sig g1 = (u64, u64) -> (u64)
sig g2 = (borrow mut(fn g0), u64, u64) -> (bool)
sig g3 = () -> ()
sig g4 = (borrow mut(pack_entry g3)) -> ()
sig g5 = (&take t1, u64) -> (u64)
sig g6 = (&take t2, u64) -> (u64)
sig g7 = (&mut t2) -> ()
inst n0 = test@0/status/less [] []
inst n1 = test@0/status/divide [] []
inst n2 = test@0/status/import [] []
inst n3 = test@0/status/call_less [] []
inst n4 = test@0/status/call_divide [] []
inst n5 = test@0/status/call_import [] []
inst n6 = test@0/status/call_indirect [] []
inst n7 = test@0/status/call_pack [] []
inst n8 = test@0/status/drop_pair [] []
inst n9 = test@0/status/drop_finalized [] []
inst n10 = test@0/status/finalize [] []
fn f0 = n0 g0 {
b0(v0: u64, v1: u64):
  stack_check
  v2: bool = lt v0, v1
  return v2
}
fn f1 = n1 g1 {
b0(v0: u64, v1: u64):
  v2: u64 = div v0, v1
  return v2
}
fn f2 = n2 g0 extern
fn f3 = n3 g0 {
b0(v0: u64, v1: u64):
  v2: bool = call f0 g0 (v0, v1)
  return v2
}
fn f4 = n4 g1 {
b0(v0: u64, v1: u64):
  v2: u64 = call f1 g1 (v0, v1)
  return v2
}
fn f5 = n5 g0 {
b0(v0: u64, v1: u64):
  v2: bool = call f2 g0 (v0, v1)
  return v2
}
fn f6 = n6 g2 {
b0(v0: ptr(fn g0), v1: u64, v2: u64):
  v3: bool = call v0 g0 (v1, v2)
  return v3
}
fn f7 = n7 g4 {
b0(v0: ptr(pack_entry g3)):
  call export.v0 g3 ()
  return
}
fn f8 = n8 g5 {
  addr a0 = v0 : t1
b0(v0: ptr(place t1), v1: u64):
  address a0
  drop a0 t1
  return v1
}
fn f9 = n9 g6 {
  addr a0 = v0 : t2
b0(v0: ptr(place t2), v1: u64):
  address a0
  drop a0 t2
  return v1
}
fn f10 = n10 g7 {
b0(v0: ptr(place t2)):
  raise bounds
}
"#,
    )
    .unwrap();
    let symbols = module.link_symbols();
    let mut callers = symbols[3..10]
        .iter()
        .map(|name| format!("{name}.body"))
        .collect::<Vec<_>>();
    callers.extend((0..=2).map(|i| format!("hirsel.core.drop.{i}")));
    let observer = Shape {
        callers: &callers,
        rows: RefCell::default(),
    };
    let object = emit_object_profiled(
        &module,
        &hirsel_core_layout::compute(&module.types).unwrap(),
        &Options {
            target: "x86_64-unknown-linux-gnu",
            codegen: hirsel_core_ids::CodegenProfile::Dev,
            debug_lines: false,
        },
        hirsel_core_ids::ContentHash([0; 32]),
        &observer,
    )
    .unwrap();
    assert!(!object.bytes.is_empty());
    let mut rows = observer.rows.into_inner();
    rows.sort_unstable();
    eprintln!(
        "callers (index, CLIF blocks, calls, conditional branches, status merges, code bytes): {rows:?}"
    );
    assert_eq!(rows.len(), 10);
    assert_eq!(
        rows[..7]
            .iter()
            .map(|row| (row.0, row.2, row.3))
            .collect::<Vec<_>>(),
        [
            (0, 1, 0),
            (1, 1, 1),
            (2, 1, 1),
            (3, 1, 1),
            (4, 1, 1),
            (5, 1, 0),
            (6, 1, 1)
        ]
    );
    assert_eq!(
        rows[8].4, 0,
        "the mechanical pair does not merge child statuses"
    );
    assert_ne!(rows[9].4, 0, "the finalizer status still propagates");
}

#[test]
fn batch_emitter_matches_single_instance_emission_bytes() {
    #[derive(Default)]
    struct CleanupLog(std::collections::BTreeMap<hirsel_core_ids::ContentHash, Vec<u8>>);
    impl CleanupObjects for CleanupLog {
        fn require(
            &mut self,
            identity: hirsel_core_ids::ContentHash,
            build: &mut dyn FnMut() -> std::result::Result<Vec<u8>, String>,
        ) -> std::result::Result<(), String> {
            if !self.0.contains_key(&identity) {
                self.0.insert(identity, build()?);
            }
            Ok(())
        }
    }

    let modules = [
        text::parse(
            "core v1\ntype t0 = own \"List\" { items: seq u64 }\n\
             sig g0 = (&take t0, u64) -> (u64)\ninst n0 = test@0/batch/drop_a [] []\n\
             fn f0 = n0 g0 {\naddr a0 = v0 : t0\nb0(v0: ptr(place t0), v1: u64):\n\
             address a0\ndrop a0 t0\nreturn v1\n}\n",
        )
        .unwrap(),
        text::parse(
            "core v1\ntype t0 = own \"List\" { items: seq u64 }\n\
             sig g0 = (&take t0, u64) -> (u64)\ninst n0 = test@0/batch/drop_b [] []\n\
             fn f0 = n0 g0 {\naddr a0 = v0 : t0\nb0(v0: ptr(place t0), v1: u64):\n\
             address a0\ndrop a0 t0\nv2: u64 = const 1\nv3: u64 = wrapping_add v1, v2\nreturn v3\n}\n",
        )
        .unwrap(),
    ];
    let target = "x86_64-unknown-linux-gnu";
    let mut single_cleanup = CleanupLog::default();
    let mut batch_cleanup = CleanupLog::default();
    let mut emitter = BatchEmitter::new(target, hirsel_core_ids::CodegenProfile::Dev).unwrap();
    for (index, module) in modules.iter().enumerate() {
        let symbols = module.link_symbols();
        let layouts = hirsel_core_layout::compute(&module.types).unwrap();
        let key = hirsel_core_ids::ContentHash([index as u8 + 1; 32]);
        let single = emit_instance(
            module,
            &symbols,
            &layouts,
            &Options {
                target,
                codegen: hirsel_core_ids::CodegenProfile::Dev,
                debug_lines: true,
            },
            key,
            false,
            TestHooks::None,
            &mut single_cleanup,
        )
        .unwrap();
        let batched = emitter
            .emit_instance(
                std::borrow::Cow::Owned(module.clone()),
                &symbols,
                &layouts,
                true,
                key,
                false,
                TestHooks::None,
                &mut batch_cleanup,
            )
            .unwrap();
        assert_eq!(batched.bytes, single.bytes, "instance {index} object bytes");
        assert_eq!(batched.debug, single.debug, "instance {index} debug rows");
    }
    assert_eq!(batch_cleanup.0, single_cleanup.0);
}

#[test]
fn cranelift_isa_enables_verifier_and_rejects_malformed_clif() {
    for (optimize, single_pass) in [(false, true), (true, false)] {
        let target_isa = isa(
            Target::X86_64Linux,
            hirsel_core_ids::CodegenProfile::native_default(optimize),
            single_pass,
        )
        .unwrap();
        assert!(
            target_isa.flags().enable_verifier(),
            "verifier must be enabled in debug/test builds (optimize={optimize}, single_pass={single_pass})"
        );
        let mut sig = ir::Signature::new(target_isa.default_call_conv());
        sig.returns.push(AbiParam::new(types::I64));
        let mut context = cranelift_codegen::Context::for_function(
            ir::Function::with_name_signature(ir::UserFuncName::user(0, 0), sig),
        );
        let mut builder_cx = FunctionBuilderContext::new();
        {
            let mut b = FunctionBuilder::new(&mut context.func, &mut builder_cx);
            let entry = b.create_block();
            b.switch_to_block(entry);
            b.seal_block(entry);
            let bad = b.ins().iconst(types::I32, 1);
            b.ins().return_(&[bad]);
            b.finalize(target_isa.frontend_config());
        }
        let err = context
            .compile(&*target_isa, &mut Default::default())
            .expect_err("malformed CLIF must be rejected by the verifier");
        assert!(
            matches!(err.inner, cranelift_codegen::CodegenError::Verifier(_)),
            "expected verifier error, got {:?}",
            err.inner
        );
    }
}

/// Every frame-obligation access (entry reset, `frame_admit` with and without
/// `replace`, `frame_active`, `frame_refund`) addresses its stack slot with the
/// pointer type. The Cranelift verifier, on in test builds, is the oracle.
#[test]
fn frame_obligation_accesses_pass_the_cranelift_verifier() {
    let input = text::parse(
        "core v1\nsig g0 = () -> ()\ninst n0 = test@0/frame/obligation [] []\n\
         fn f0 = n0 g0 {\n  slot s0 = u64\n  addr a0 = s0 : u64\nb0:\n  live s0\n  address a0\n\
         \x20 v0: u64 = const 8\n  v1: u64 = const 16\n\
         \x20 v2: bool, v3: u64 = frame_admit a0 charge v0\n  branch v2, b1, b4\n\
         b1:\n  v4: bool, v5: u64 = frame_admit a0 charge v1 replace\n  branch v4, b2, b2\n\
         b2:\n  v6: bool = frame_active a0\n  branch v6, b3, b4\n\
         b3:\n  frame_refund a0\n  return\nb4:\n  return\n}\n",
    )
    .unwrap();
    c::wf::module(&input).unwrap();
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        for optimize in [false, true] {
            let options = Options {
                target,
                codegen: hirsel_core_ids::CodegenProfile::native_default(optimize),
                debug_lines: false,
            };
            if let Err(e) = emit_object(&input, &options, hirsel_core_ids::ContentHash([0; 32])) {
                panic!("{target}, optimize={optimize}: {e}");
            }
        }
    }
}

fn switch_clif(ty: &str, arms: &[u64]) -> String {
    let arms: Vec<_> = arms.iter().map(|v| format!("{v} -> b1")).collect();
    let source = format!(
        "core v1\nsig g0 = ({ty}) -> (u64)\n\
         inst n0 = test@0/switch/dispatch [] []\nfn f0 = n0 g0 {{\n\
         b0(v0: {ty}):\n  switch v0 [{}] else b2\n\
         b1:\n  v1: u64 = const 1\n  return v1\n\
         b2:\n  v2: u64 = const 2\n  return v2\n}}\n",
        arms.join(", ")
    );
    body_clif(&source, CodegenProfile::Dev)
}

/// Bug class: a dense `Switch` lowered as one compare and branch per arm, an arm read
/// as a sign-extended immediate rather than the scrutinee's bits, or an arm wider than
/// its scrutinee (wf admits it; it never matches, as in Eval) panicking the lowering.
#[test]
fn dense_switches_lower_to_a_jump_table() {
    // -2 and -1 at i32 are 0xffff_fffe and 0xffff_ffff: a run apart from 0..=2.
    let signed = switch_clif("i32", &[0xffff_fffe, 0xffff_ffff, 0, 1, 2]);
    assert_eq!(signed.matches("br_table").count(), 2, "{signed}");
    let narrow = switch_clif("u8", &[0, 1, 2, 3, 300]);
    assert_eq!(narrow.matches("br_table").count(), 1, "{narrow}");
    assert!(!narrow.contains("300"), "{narrow}");
    let sparse = switch_clif("u64", &[1, 100, 10_000, 1_000_000]);
    assert!(!sparse.contains("br_table"), "{sparse}");
}

fn body_clif(source: &str, codegen: CodegenProfile) -> String {
    fixture(source, "x86_64-unknown-linux-gnu", codegen)
        .clif
        .into_inner()
}

fn fixture(source: &str, target: &str, codegen: CodegenProfile) -> Code {
    let input = text::parse(source).unwrap();
    c::wf::module(&input).unwrap();
    let layouts = hirsel_core_layout::compute(&input.types).unwrap();
    let listing = Code::default();
    emit_object_profiled(
        &input,
        &layouts,
        &Options {
            target,
            codegen,
            debug_lines: false,
        },
        hirsel_core_ids::ContentHash([0x5d; 32]),
        &listing,
    )
    .unwrap();
    listing
}

#[test]
fn scalar_entry_checks_use_the_context_argument() {
    let source = r#"core v1
sig g0 = (u64, u64) -> (u64)
inst n0 = test@0/scalar/checked [] []
fn f0 = n0 g0 {
b0(v0: u64, v1: u64):
  step
  v2: u64 = add v0, v1
  return v2
}
"#;
    let speed = body_clif(source, hirsel_core_ids::CodegenProfile::Speed);
    assert!(speed.contains("uadd_overflow"), "{speed}");
    assert!(!speed.contains("pinned_reg"), "{speed}");
    let dev = body_clif(source, hirsel_core_ids::CodegenProfile::Dev);
    assert!(dev.contains("get_pinned_reg"), "{dev}");
}

#[test]
fn large_acyclic_bodies_keep_the_context_wrapper() {
    for (steps, wrapped) in [(512, false), (513, true)] {
        let source = format!(
            "core v1\nsig g0 = (u64) -> (u64)\n\
             inst n0 = test@0/steps/entry [] []\nfn f0 = n0 g0 {{\n\
             b0(v0: u64):\n{}  return v0\n}}\n",
            "  step\n".repeat(steps)
        );
        let clif = body_clif(&source, hirsel_core_ids::CodegenProfile::Speed);
        assert!(clif.contains("return"), "{clif}");
        assert_eq!(clif.contains("get_pinned_reg"), wrapped, "{clif}");
    }
}

#[test]
fn promoted_scalar_slots_keep_the_checked_loop_in_both_profiles() {
    let source = "core v1\n\
        sig g0 = (u64) -> (u64)\n\
        inst n0 = test@0/loops/sum [] []\n\
        fn f0 = n0 g0 {\n\
          slot s0 = u64\n\
          addr a0 = s0 : u64\n\
        b0(v0: u64):\n\
          live s0\n\
          address a0\n\
          v1: u64 = const 0\n\
          store a0, v1\n\
          jump b1(v1)\n\
        b1(v2: u64):\n\
          v3: bool = lt v2, v0\n\
          branch v3, b2, b3\n\
        b2:\n\
          step\n\
          v4: u64 = read a0\n\
          v5: u64 = wrapping_add v4, v2\n\
          store a0, v5\n\
          v6: u64 = const 1\n\
          v7: u64 = wrapping_add v2, v6\n\
          jump b1(v7)\n\
        b3:\n\
          v8: u64 = read a0\n\
          dead s0\n\
          return v8\n\
        }\n";
    let speed = body_clif(source, hirsel_core_ids::CodegenProfile::Speed);
    assert!(
        !speed.contains("set_pinned_reg"),
        "loop context must be saved and restored in the wrapper:\n{speed}"
    );
    assert!(
        !speed.contains("ss0"),
        "scalar slot must be promoted:\n{speed}"
    );
    assert!(
        !speed.contains("0x0001_0000") && speed.contains("brif"),
        "speed loop must use a single checked body:\n{speed}"
    );
    let dev = body_clif(source, hirsel_core_ids::CodegenProfile::Dev);
    assert!(
        !dev.contains("ss0"),
        "scalar slot must be promoted in dev:\n{dev}"
    );
    assert!(
        !dev.contains("0x0001_0000"),
        "dev loop must use a single checked body:\n{dev}"
    );
}

#[test]
fn inline_map_hash_caches_state_words_across_consecutive_adds() {
    let source = "core v1\n\
        type t0 = scoped \"PlacementState\" { words: array 5 u64 }\n\
        sig g0 = (borrow mut(place t0), u64, u64, u64, u64) -> ()\n\
        sig g1 = (borrow mut(place t0), u64) -> ()\n\
        inst n0 = test@0/maps/fold [] []\n\
        fn f0 = n0 g0 {\n\
        b0(v0: ptr(place t0), v1: u64, v2: u64, v3: u64, v4: u64):\n\
          call rt.map_hash_add_word g1 (v0, v1)\n\
          call rt.map_hash_add_word g1 (v0, v2)\n\
          call rt.map_hash_add_word g1 (v0, v3)\n\
          call rt.map_hash_add_word g1 (v0, v4)\n\
          return\n\
        }\n";
    let clif = body_clif(source, hirsel_core_ids::CodegenProfile::Speed);
    assert!(
        !clif.contains("hirsel_core_map_hash_add_word"),
        "map_hash_add_word must lower inline:\n{clif}"
    );
    assert_eq!(
        clif.matches("store notrap").count(),
        5,
        "4 consecutive add_word calls must flush state once (5 stores):\n{clif}"
    );
    assert_eq!(
        clif.matches("load.i64 notrap").count(),
        5,
        "4 consecutive add_word calls must load state once (5 loads):\n{clif}"
    );
}

#[test]
fn fixed_array_repeat_fill_unrolls_small_zero_loop() {
    let source = "core v1\n\
        type t0 = own \"Arr32\" { bytes: array 32 u8 }\n\
        sig g0 = (borrow mut(place t0)) -> ()\n\
        sig g1 = (u64, u64, u64) -> ()\n\
        inst n0 = test@0/fill/array32 [] []\n\
        fn f0 = n0 g0 {\n\
          addr a0 = v0 field 0 element v3 : u8\n\
        b0(v0: ptr(place t0)):\n\
          v1: u64 = const 0\n\
          v2: u64 = const 32\n\
          v5: u8 = const 0\n\
          v6: u64 = const 1\n\
          v8: u64 = const 12\n\
          call rt.work_steps g1 (v2, v8, v1)\n\
          jump b1(v1)\n\
        b1(v3: u64):\n\
          v4: bool = lt v3, v2\n\
          branch v4, b2, b3\n\
        b2:\n\
          address a0\n\
          store a0, v5\n\
          v7: u64 = wrapping_add v3, v6\n\
          jump b1(v7)\n\
        b3:\n\
          return\n\
        }\n";
    let clif = body_clif(source, hirsel_core_ids::CodegenProfile::Speed);
    assert!(
        !clif.contains("memset"),
        "32-byte zero repeat must unroll inline without memset:\n{clif}"
    );
    assert_eq!(
        clif.matches("store notrap").count(),
        4,
        "32-byte zero repeat must emit 4 i64 stores:\n{clif}"
    );
}

#[test]
fn paired_work_splits_a_dynamic_fill_at_the_cursor_end() {
    let source = r#"core v1
type t0 = own "sample@1/count/Buf" { bytes: seq u8 }
sig g0 = (&mut t0, u64, u8) -> ()
sig g1 = (u64, u64, u64) -> ()
inst n0 = sample@1/count/bytes [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 deref index v6 : u8
  addr a1 = v0 field 0 seq len : u64
b0(v0: ptr(place t0), v1: u64, v2: u8):
  v3: u64 = const 0
  v4: u64 = const 12
  v5: u64 = const 1
  address a1
  v9: u64 = read a1
  v10: bool = le v1, v9
  branch v10, b4, b3
b1(v6: u64):
  v7: bool = lt v6, v1
  branch v7, b2, b3
b2:
  address a0
  store a0, v2
  v8: u64 = wrapping_add v6, v5
  jump b1(v8)
b3:
  return
b4:
  call rt.work_steps g1 (v1, v4, v3)
  jump b1(v3)
}
"#;

    let clif = body_clif(source, hirsel_core_ids::CodegenProfile::Speed);
    let (begin, rest) = clif
        .split_once("store.i8 notrap")
        .unwrap_or_else(|| panic!("{clif}"));
    assert_eq!(begin.matches("call fn").count(), 1, "{clif}");
    let (check, settle) = rest
        .split_once("icmp ne")
        .unwrap_or_else(|| panic!("{clif}"));
    assert!(check.contains("load.i64 notrap aligned"), "{clif}");
    assert_eq!(settle.matches("call fn").count(), 1, "{clif}");
}

fn hot_path(source: &str, target: &str, codegen: CodegenProfile) -> String {
    let code = fixture(source, target, codegen).assembly.into_inner();
    code.split_once("\n  ret").unwrap().0.to_owned()
}

fn budget_checks(code: &str) -> usize {
    code.lines()
        .map(str::trim_start)
        .filter(|line| {
            line.starts_with("b.") || (line.starts_with('j') && !line.starts_with("jmp"))
        })
        .count()
}

#[test]
fn metered_packet_chain_keeps_packed_values_in_registers() {
    let source = r#"core v1
sig g0 = (v4xi32, v4xf32) -> (v4xf32)
inst n0 = test@0/packet/mix [] []
fn f0 = n0 g0 versioned {
b0(v0: v4xi32, v1: v4xf32):
  step
  v2: v4xf32 = simd from_int v0
  step
  v3: v4xf64 = simd widen v2
  step
  v4: v4xf64 = simd widen v1
  step
  v5: v4xf64 = simd mul v3, v4
  step
  v6: v4xf64 = simd_shuffle v5, v5, [3, 0, 1, 2]
  step
  v7: v4xf32 = simd narrow v6
  return v7
}
"#;
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let code = hot_path(source, target, CodegenProfile::Speed);
        assert_eq!(budget_checks(&code), 1, "{code}");
        for line in code.lines() {
            assert!(
                !(line.contains("%xmm") && line.contains("%rsp")
                    || line.contains(" q") && line.contains("[sp")),
                "{code}"
            );
        }
        let conversions = if target.starts_with("x86") {
            ["cvtdq2ps", "cvtps2pd", "cvtpd2ps"]
        } else {
            ["scvtf v", "fcvtl", "fcvtn"]
        };
        for (op, count) in conversions.into_iter().zip([1, 4, 2]) {
            assert_eq!(code.matches(op).count(), count, "{code}");
        }
    }
}

#[test]
fn straight_line_integer_intrinsics_share_a_debit() {
    let source = r#"core v1
sig g0 = (u64, u64) -> (u64)
inst n0 = test@0/steps/compute [] []
fn f0 = n0 g0 {
b0(v0: u64, v1: u64):
  step
  v2: u64 = wrapping_mul v0, v1
  step
  v3: u32 = truncate v2
  step
  v4: u64 = widen v3
  step
  v5: u64 = wrapping_add v4, v1
  return v5
}
"#;
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let code = hot_path(source, target, CodegenProfile::Speed);
        assert_eq!(budget_checks(&code), 1, "{code}");
        let size = hot_path(source, target, CodegenProfile::Size);
        assert_eq!(budget_checks(&size), 4, "{size}");
    }
}
