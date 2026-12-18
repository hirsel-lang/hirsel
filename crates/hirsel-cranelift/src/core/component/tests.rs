use super::*;
use cranelift_frontend::FunctionBuilderContext;

fn access(offset: i32, width: ir::Type, store: bool) -> ir::Function {
    let mut func = ir::Function::new();
    let mut context = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut func, &mut context);
    let entry = b.create_block();
    b.switch_to_block(entry);
    let f = b.ins().get_pinned_reg(types::I64);
    let flags = MemFlagsData::trusted();
    if store {
        let value = b.ins().iconst(width, 1);
        b.ins().store(flags, value, f, offset);
    } else {
        b.ins().load(width, flags, f, offset);
    }
    b.ins().return_(&[]);
    b.seal_all_blocks();
    drop(b);
    func
}

#[test]
fn bodies_cannot_address_the_step_window_or_runtime_limit_table() {
    for store in [false, true] {
        let window = access(z::WINDOW as i32, types::I64, store);
        assert!(frame_only(&window, "validator").is_err());
        for offset in [
            frame::STATE,
            frame::STATUS,
            z::RESERVE,
            memory_layout::CONTEXT_LIMIT_FAST as u64,
        ] {
            assert!(frame_only(&access(offset as i32, types::I64, store), "codec").is_err());
        }
        assert!(frame_only(&access(z::WINDOW as i32, types::I32, store), "codec").is_err());
    }
    assert!(
        frame_only(
            &access(frame::STACK_LIMIT as i32, types::I64, true),
            "codec"
        )
        .is_err()
    );
}

#[test]
fn release_entry_refuses_a_substitute_root_or_target_before_codegen() {
    let input=text::parse("core v1\nsig g0 = (u64) -> (u64)\ninst n0 = tests@0/component/wrong [] []\nfn f0 = n0 g0 {\nb0(v0: u64):\n  step\n  return v0\n}\n").unwrap();
    for (target, reason) in [
        (Target::X86_64Linux, "signature"),
        (Target::Aarch64Ios, "target"),
    ] {
        let err = emit_component(
            input.clone(),
            &[],
            &Options {
                target: target.triple(),
                codegen: hirsel_core_ids::CodegenProfile::Speed,
                debug_lines: false,
            },
            Component {
                root: FuncId(0),
                entry: ZSTD,
                protected: false,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains(reason), "{err}");
    }
}
