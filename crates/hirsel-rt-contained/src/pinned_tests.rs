use super::*;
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
    let with_req = ticks(&ticks_code, v4::MODE_OWNED, 1);
    let without_req = ticks(&ticks_code, v4::MODE_OWNED, 0);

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

    with_run(|ctx, _| unsafe {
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
fn pinned_fast_path_preserves_owned_isolation_and_charging_across_images() {
    let module = published(&counter(1), v4::MODE_OWNED);
    let other = published(&counter(7), v4::MODE_OWNED);
    let fresh = published(&counter(13), v4::MODE_PER_CALL);

    with_run(|ctx, _| unsafe {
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

        let (status, y) = make(ctx, other);
        assert_eq!(status, 0);
        assert_ne!(y.generation, k1.generation);
        assert_eq!(before - (*ctx).available(), 4 * 65536);
        let other_next = &descriptor(other, b"next");
        assert_eq!(enter(ctx, other_next, Some(&y), 0), (0, 7));
        assert_eq!(step(k1), (0, 3));
        assert_eq!(close(ctx, module, k1), 0);
        assert_eq!(before - (*ctx).available(), 3 * 65536);
        for _ in 0..2 {
            assert_eq!(enter(ctx, &descriptor(fresh, b"next"), None, 0), (0, 13));
            assert_eq!(before - (*ctx).available(), 3 * 65536);
        }
        assert_eq!(enter(ctx, other_next, Some(&y), 0), (0, 14));
        assert_eq!(close(ctx, other, y), 0);
        assert_eq!(step(k2), (0, 2));
        assert_eq!(runtime.semantic_lookups(), 3);

        let (s4, k4) = make(ctx, module);
        assert_eq!(s4, 0);
        assert_eq!(k4.generation, k1.generation);
        assert_eq!(runtime.semantic_lookups(), 3);
        assert_eq!(step(k4), (0, 1));
        assert_eq!(before - (*ctx).available(), 3 * 65536);

        for key in [k2, k3, k4] {
            assert_eq!(close(ctx, module, key), 0);
        }
        assert_eq!((*ctx).available(), before);
        assert!((*ctx).causes.is_empty());
    });
}
