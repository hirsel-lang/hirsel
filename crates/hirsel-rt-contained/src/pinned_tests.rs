use super::*;
use crate::imports::Row;
use hirsel_core_contained::admission::Allocator;

#[test]
fn pinned_static_descriptor_fast_path_reuses_canonical_image_without_rehashing() {
    let code = counter(1);
    let first = published(&code, v4::MODE_OWNED);
    let second = published(&code, v4::MODE_OWNED);
    let with_policy_a = published(&code, v4::MODE_OWNED);
    let with_policy_b = published(&code, v4::MODE_OWNED);
    assert!(!ptr::eq(first, second));

    let ticks_code = compile(TICKS);
    let make_ticks = |requesting: u8| -> &'static ModuleV4 {
        let rows: &'static [Row; 1] = Box::leak(Box::new([Row {
            namespace: b"env".as_ptr(),
            namespace_len: 3,
            field: b"tick".as_ptr(),
            field_len: 4,
            lanes: [v4::LANE_I32].as_ptr(),
            param_count: 1,
            result: v4::LANE_I32,
            requesting,
            reserved: [0; 6],
            invoke: tick,
        }]));
        // SAFETY: the leaked reservation is never unmapped.
        let artifact = unsafe { publish(Slab::new().leak(), &ticks_code) };
        Box::leak(Box::new(ModuleV4 {
            base: Module {
                artifact,
                len: ticks_code.len(),
                loan_area: b"area".as_ptr(),
                loan_area_len: 4,
                operations: &hirsel_core_contained_ops_named_v4,
            },
            imports: rows.as_ptr(),
            import_count: 1,
            mode: v4::MODE_OWNED,
            reserved: [0; 7],
            memory: b"memory".as_ptr(),
            memory_len: 6,
            initialize: b"_initialize".as_ptr(),
            initialize_len: 11,
        }))
    };
    let with_req = make_ticks(1);
    let without_req = make_ticks(0);

    let policy_a = Allocator {
        heap_base: "base",
        start: 128,
        end: 65536,
        alignment: 8,
        state_bytes: 8,
        slot: 0,
        place_inputs: false,
        grow: true,
    };
    let policy_b = Allocator {
        end: 131072,
        ..policy_a
    };

    with_run(|ctx, _, _| unsafe {
        let runtime = RunEngine::of(ctx);
        assert_eq!(runtime.semantic_lookups(), 0);

        let a1 = runtime.pinned(first, None).unwrap();
        assert_eq!(runtime.semantic_lookups(), 1);
        for _ in 0..8 {
            let hit = runtime.pinned(first, None).unwrap();
            assert!(ptr::eq(a1, hit));
            assert_eq!(a1.generation(), hit.generation());
        }
        assert_eq!(runtime.semantic_lookups(), 1);

        // Distinct static descriptor with identical semantics shares the canonical image.
        let b1 = runtime.pinned(second, None).unwrap();
        assert_eq!(runtime.semantic_lookups(), 2);
        assert!(ptr::eq(a1, b1));
        assert_eq!(a1.generation(), b1.generation());
        assert!(ptr::eq(a1, runtime.pinned(second, None).unwrap()));
        assert_eq!(runtime.semantic_lookups(), 2);

        // Distinct allocator policies on identical artifact bytes never alias,
        // including when queried under the same descriptor address.
        let p1 = runtime.pinned(with_policy_a, Some(policy_a)).unwrap();
        assert_eq!(runtime.semantic_lookups(), 3);
        assert!(!ptr::eq(a1, p1));
        assert_ne!(a1.generation(), p1.generation());
        assert_eq!(p1.allocator, Some(policy_a));
        assert!(ptr::eq(
            p1,
            runtime.pinned(with_policy_a, Some(policy_a)).unwrap()
        ));
        assert_eq!(runtime.semantic_lookups(), 3);

        let p1_same_desc = runtime.pinned(first, Some(policy_a)).unwrap();
        assert_eq!(runtime.semantic_lookups(), 4);
        assert!(ptr::eq(p1, p1_same_desc));
        assert!(ptr::eq(p1, runtime.pinned(first, Some(policy_a)).unwrap()));
        assert!(ptr::eq(a1, runtime.pinned(first, None).unwrap()));
        assert_eq!(runtime.semantic_lookups(), 4);

        let p2 = runtime.pinned(with_policy_b, Some(policy_b)).unwrap();
        assert_eq!(runtime.semantic_lookups(), 5);
        assert!(!ptr::eq(p1, p2));
        assert_ne!(p1.generation(), p2.generation());
        assert_eq!(p2.allocator, Some(policy_b));
        assert!(ptr::eq(
            p2,
            runtime.pinned(with_policy_b, Some(policy_b)).unwrap()
        ));
        assert!(ptr::eq(a1, runtime.pinned(first, None).unwrap()));
        assert_eq!(runtime.semantic_lookups(), 5);

        // Distinct import bindings on identical artifact bytes never alias.
        let imp1 = runtime.pinned(with_req, None).unwrap();
        let imp2 = runtime.pinned(without_req, None).unwrap();
        assert_eq!(runtime.semantic_lookups(), 7);
        assert!(!ptr::eq(imp1, imp2));
        assert_ne!(imp1.generation(), imp2.generation());
        assert!(ptr::eq(imp1, runtime.pinned(with_req, None).unwrap()));
        assert!(ptr::eq(imp2, runtime.pinned(without_req, None).unwrap()));
        assert_eq!(runtime.semantic_lookups(), 7);
    });
}

#[test]
fn pinned_fast_path_preserves_owned_isolation_charging_and_replaceable_separation() {
    let one = counter(1);
    let seven = counter(7);
    let module = published(&one, v4::MODE_OWNED);
    let slab = Slab::new();

    with_run(|ctx, _, _| unsafe {
        let runtime = RunEngine::of(ctx);
        let before = (*ctx).available();
        let next = &descriptor(module, b"next");
        let step = |key| enter(ctx, next, Some(&key), 0);

        let ((s1, k1), (s2, k2), (s3, k3)) =
            (make(ctx, module), make(ctx, module), make(ctx, module));
        assert_eq!((s1, s2, s3), (0, 0, 0));
        assert_eq!(runtime.semantic_lookups(), 1);
        assert_eq!(k1.generation, k2.generation);
        assert_eq!(k2.generation, k3.generation);
        assert_ne!(k1.id, k2.id);
        assert_ne!(k2.id, k3.id);
        assert_ne!(k1.id, k3.id);
        assert_eq!(before - (*ctx).available(), 3 * 65536);
        assert_eq!(
            [step(k1), step(k1), step(k2), step(k3)],
            [(0, 1), (0, 2), (0, 1), (0, 1)]
        );

        // Replaceable images bypass the static cache and reload cleanly at the same slab address.
        let rep1 = slab.install(runtime, module, &one);
        assert_ne!(rep1.generation(), k1.generation);
        assert_eq!(runtime.semantic_lookups(), 1);
        assert_eq!(invoke(ctx, next, Target::Fresh(&rep1), 0), (0, 1));
        assert_eq!(before - (*ctx).available(), 3 * 65536);
        let rep1_gen = rep1.generation();
        drop(rep1);

        let rep2 = slab.install(runtime, module, &seven);
        assert_ne!(rep2.generation(), rep1_gen);
        assert_ne!(rep2.generation(), k1.generation);
        assert_eq!(invoke(ctx, next, Target::Fresh(&rep2), 0), (0, 7));
        assert_eq!(runtime.semantic_lookups(), 1);
        drop(rep2);

        // Static owned fast path remains intact and unaffected by replaceable reloads.
        let (s4, k4) = make(ctx, module);
        assert_eq!(s4, 0);
        assert_eq!(k4.generation, k1.generation);
        assert_eq!(runtime.semantic_lookups(), 1);
        assert_eq!(step(k4), (0, 1));
        assert_eq!(before - (*ctx).available(), 4 * 65536);

        for key in [k1, k2, k3, k4] {
            assert_eq!(close(ctx, module, key), 0);
        }
        assert_eq!((*ctx).available(), before);
        assert!((*ctx).causes.is_empty());
    });
}
