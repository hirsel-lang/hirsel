//! Native protected invocation over synthetic contracts. No production evidence.
hirsel_guard::install!();
use hirsel_core_net::SecretPolicy;
use hirsel_core_rt as _;
use hirsel_rt_host::{
    host_file::Files,
    os::OsProvider,
    secret::{
        Granted, MAC_PROVIDER, Made, designate, hirsel_core_secret_drop, hirsel_core_secret_share,
        protected::{Entry, hirsel_core_protected_invoke, observed},
        resolve,
    },
};
use hirsel_rt_kernel::{Context, causes, context, provider::Buffer, steps};
use std::ptr::{null, null_mut};
use zeroize::Zeroizing;
#[path = "protected/fixtures.rs"]
mod fixtures;
use fixtures::{Component, fixture, guarded, invoke_fixture, seal};

fn view(bytes: &[u8]) -> Buffer {
    Buffer {
        data: bytes.as_ptr().cast_mut(),
        len: bytes.len(),
        capacity: 0,
    }
}

fn task(files: &mut Files) -> Context {
    let mut context = context::new(1 << 20);
    context.host_files = files.handle().into();
    causes::task_start(&mut context).unwrap();
    context
}

fn changes(start: [u64; 4]) -> [u64; 4] {
    let end = observed();
    std::array::from_fn(|i| end[i] - start[i])
}

#[test]
fn flat_entries_match_two_consecutive_static_rows() {
    use std::mem::{align_of, offset_of, size_of_val};
    assert_eq!(size_of::<Entry>(), 160);
    assert_eq!(align_of::<Entry>(), 8);
    assert_eq!(offset_of!(Entry, component_length), 72);
    assert_eq!(offset_of!(Entry, entry_offset), 80);
    assert_eq!(offset_of!(Entry, reserved_zero), 88);
    assert_eq!(offset_of!(Entry, contract_id), 96);
    assert_eq!(offset_of!(Entry, implementation_id), 128);
    let rows = [seal().1, fixtures::ordinary().1];
    let mut expected = [0u8; 320];
    for (i, words) in [
        [4u64, 0, 0, 0, 32, 1, 0, 0, 2, 192, 160, 0],
        [0, 1, 0, 0, 0, 1, 0, 0, 1, 192, 160, 0],
    ]
    .into_iter()
    .enumerate()
    {
        let base = i * 160;
        for (j, word) in words.iter().enumerate() {
            let at = base + 8 * j;
            expected[at..at + 8].copy_from_slice(&word.to_le_bytes());
        }
        expected[base + 96..base + 128].copy_from_slice(&rows[i].contract_id);
        expected[base + 128..base + 160].fill(1);
    }
    // SAFETY: both repr(C) rows are fully initialized and contain no padding.
    let actual =
        unsafe { std::slice::from_raw_parts(rows.as_ptr().cast::<u8>(), size_of_val(&rows)) };
    assert_eq!(actual, expected);
}

#[test]
fn malformed_component_or_key_vector_refuses_before_access() {
    let mut files = Files::default();
    let mut ctx = task(&mut files);
    let before = ctx.available();
    let start = observed();
    let entry = seal().1;
    let source = view(&[5; 32]);
    // SAFETY: every row fails structural checks before any body or key read.
    unsafe {
        for (row, count) in [
            (
                Entry {
                    component_length: 0,
                    ..entry
                },
                0,
            ),
            (
                Entry {
                    entry_offset: 0,
                    ..entry
                },
                0,
            ),
            (
                Entry {
                    entry_offset: 192,
                    ..entry
                },
                0,
            ),
            (
                Entry {
                    entry_offset: 193,
                    ..entry
                },
                0,
            ),
            (
                Entry {
                    entry_offset: 159,
                    ..entry
                },
                0,
            ),
            (
                Entry {
                    reserved_zero: 1,
                    ..entry
                },
                0,
            ),
            (
                Entry {
                    component_length: 64 * 1024 * 1024 + 1,
                    ..entry
                },
                0,
            ),
            (
                Entry {
                    input_count: 5,
                    ..entry
                },
                5,
            ),
            (
                Entry {
                    input_count: 1,
                    ..entry
                },
                0,
            ),
            (
                Entry {
                    input_count: 1,
                    ..entry
                },
                1,
            ),
        ] {
            let refused = hirsel_core_protected_invoke(
                &mut ctx,
                &row,
                null(),
                count,
                0,
                null(),
                null(),
                0,
                null(),
                &source,
                null_mut(),
                0,
            );
            assert_eq!(
                (
                    refused.status,
                    refused.error.tag,
                    refused.value,
                    refused.written
                ),
                (0, 1, 0, 0)
            );
        }
        assert_eq!(changes(start), [0; 4]);
        assert_eq!(ctx.available(), before);
        files.close_all(&mut ctx);
    }
}

#[test]
fn unguarded_stack_refuses_before_charges_or_loans() {
    let mut files = Files::default();
    let mut ctx = task(&mut files);
    let before = ctx.available();
    let (inventory, row) = seal();
    let source = view(&[5; 32]);
    let mut bound = steps::Slot::new();
    let start = observed();
    assert_eq!(hirsel_rt_kernel::fiber::current_low_water(), 0);
    // SAFETY: the complete fixture and source remain pinned for the call.
    unsafe {
        assert!(steps::hirsel_core_step_enter(&mut ctx, bound.get(), 10));
        let result = invoke_fixture(
            &inventory,
            |_| panic!("unguarded kernel entry"),
            &mut ctx,
            &Entry { steps: 3, ..row },
            &[],
            0,
            null(),
            null(),
            0,
            null(),
            &source,
            null_mut(),
            0,
        );
        assert_eq!(result.error.tag, 1);
        assert_eq!(changes(start), [0; 4]);
        assert_eq!(steps::remaining(&ctx), Some(10));
        assert_eq!(ctx.available(), before);
        steps::hirsel_core_step_leave(&mut ctx);
        files.close_all(&mut ctx);
    }
}

#[test]
fn digest_is_checked_at_the_live_address_on_every_call() {
    guarded(digest_checks);
}

fn digest_checks() {
    let mut files = Files::default();
    let mut ctx = task(&mut files);
    let before = ctx.available();
    let (inventory, row) = seal();
    let mut unit = Component(Entry { steps: 3, ..row }, [9; 32]);
    let receipt = unit.receipt(&inventory);
    let source = view(&[5; 32]);
    let mut bound = steps::Slot::new();
    // SAFETY: each complete component and source stay fixed throughout the call.
    unsafe {
        assert!(steps::hirsel_core_step_enter(&mut ctx, bound.get(), 10));
        let run = |ctx: &mut Context, c: &Component, proof: &str| {
            hirsel_rt_host::secret::protected::invoke_fixture(
                &inventory,
                proof,
                |views| {
                    views[5].data.write_bytes(1, 32);
                    0
                },
                ctx,
                std::ptr::from_ref(c).cast(),
                &[],
                0,
                null(),
                null(),
                0,
                null(),
                &source,
                null_mut(),
                0,
            )
        };
        let child = run(&mut ctx, &unit, &receipt);
        assert_eq!((child.status, child.error.tag), (0, 0));
        hirsel_core_secret_drop(&mut ctx, child.value);
        let start = observed();
        let tuple = receipt
            .split(' ')
            .skip(2)
            .take(4)
            .collect::<Vec<_>>()
            .join(" ");
        for bad in [
            String::new(),
            receipt.repeat(2),
            receipt.replace(&tuple, "eval coreir portable interpreted"),
            receipt.replace(" llvm ", " bogus "),
            receipt.replace(" dev ", " invalid "),
            receipt.replace(
                &hirsel_core_ids::hex::encode(&inventory.sha256()),
                &"b".repeat(64),
            ),
        ] {
            assert_eq!(run(&mut ctx, &unit, &bad).error.tag, 1);
        }
        let mut copy = unit;
        copy.1[0] ^= 1;
        assert_eq!(run(&mut ctx, &copy, &receipt).error.tag, 1);
        unit.1[31] ^= 1;
        assert_eq!(run(&mut ctx, &unit, &receipt).error.tag, 1);
        let mut redirect = copy;
        redirect.1[0] ^= 1;
        redirect.0.entry_offset += 1;
        assert_eq!(run(&mut ctx, &redirect, &receipt).error.tag, 1);
        redirect.0.entry_offset -= 1;
        redirect.0.implementation_id = [2; 32];
        assert_eq!(run(&mut ctx, &redirect, &receipt).error.tag, 1);
        assert_eq!(changes(start), [0; 4]);
        assert_eq!(steps::remaining(&ctx), Some(8));
        assert_eq!(ctx.available(), before);
        steps::hirsel_core_step_leave(&mut ctx);
        files.close_all(&mut ctx);
    }
}

#[test]
fn private_seal_prepays_wipes_and_only_publishes_success() {
    guarded(seal_checks);
}

fn seal_checks() {
    let mut files = Files::default();
    let mut ctx = task(&mut files);
    let before = ctx.available();
    let (table, row) = seal();
    let entry = Entry {
        steps: 4,
        scratch: 16,
        ..row
    };
    let source = view(&[5; 32]);
    // SAFETY: checked view lengths and pinned input through synchronous invocation.
    unsafe {
        for (budget, status) in [(3, 0), (4, 1), (4, 0)] {
            let start = observed();
            let mut bound = steps::Slot::new();
            assert!(steps::hirsel_core_step_enter(&mut ctx, bound.get(), budget));
            assert!(steps::take_many(&mut ctx, 1, 0));
            let result = invoke_fixture(
                &table,
                |v| {
                    let low = hirsel_rt_kernel::fiber::current_low_water();
                    let marker = std::hint::black_box(0u8);
                    let here = std::hint::black_box(&marker as *const u8).addr();
                    assert_ne!(low, 0);
                    assert!(here - low >= hirsel_core_layout::component::STACK_ROOM as usize);
                    assert_eq!(v.len(), 6);
                    assert_eq!(v[0].data, source.data);
                    assert_eq!(v[0].capacity, 0);
                    assert_eq!(
                        [v[0].len, v[1].len, v[2].len, v[3].len, v[4].len, v[5].len],
                        [32, 0, 0, 0, 16, 32]
                    );
                    for b in &v[4..] {
                        assert!(hirsel_rt_host::tls::bytes(b).iter().all(|&x| x == 0));
                        b.data.write_bytes(0xad, b.len);
                    }
                    status
                },
                &mut ctx,
                &entry,
                &[],
                0,
                null(),
                null(),
                0,
                null(),
                &source,
                null_mut(),
                9,
            );
            if budget == 3 {
                assert_ne!(result.status, 0);
                assert_eq!(changes(start), [0; 4]);
                let caught = steps::hirsel_core_step_catch(&mut ctx);
                assert!(caught.caught);
                assert_eq!(caught.site, 9);
            } else {
                assert_eq!(steps::remaining(&ctx), Some(0));
                steps::hirsel_core_step_leave(&mut ctx);
                if status != 0 {
                    assert_ne!(result.status, 0);
                    assert_eq!(changes(start), [1, 0, 0, 1]);
                } else {
                    assert_eq!((result.status, result.error.tag), (0, 0));
                    assert_eq!(changes(start), [1, 0, 1, 1]);
                    assert!(matches!(
                        resolve(&ctx, result.value).origin.made,
                        Made::KemShared(_)
                    ));
                    assert!(resolve(&ctx, result.value).origin.opaque());
                    assert_eq!(resolve(&ctx, result.value).policy.text(), "kdf");
                    let other = hirsel_core_secret_share(&mut ctx, result.value);
                    hirsel_core_secret_drop(&mut ctx, result.value);
                    assert_eq!(ctx.available(), before - 64);
                    hirsel_core_secret_drop(&mut ctx, other);
                }
            }
            assert_eq!(ctx.available(), before);
        }
        let start = observed();
        let context = &raw mut ctx;
        let cancelled = invoke_fixture(
            &table,
            |v| {
                v[5].data.write_bytes(0xad, 32);
                (*context)
                    .cancel_requested
                    .store(true, std::sync::atomic::Ordering::Release);
                0
            },
            context,
            &row,
            &[],
            0,
            null(),
            null(),
            0,
            null(),
            &source,
            null_mut(),
            9,
        );
        assert_ne!(cancelled.status, 0);
        assert_eq!(changes(start), [1, 0, 0, 1]);
        assert_eq!(ctx.available(), before);
        files.close_all(&mut ctx);
    }
}

#[test]
fn all_roles_and_output_are_checked_before_the_first_loan() {
    guarded(role_checks);
}

fn role_checks() {
    let (table, row) = fixture(
        "0 0 32 0 - exact_uses:3:32..32 2 left consume operator-provisioned 16 right mix operator-provisioned 16",
    );
    let (other, changed) = fixture(
        "0 0 32 0 - exact_uses:131:32..32 2 left consume operator-provisioned 16 right mix operator-provisioned 16",
    );
    let entry = Entry {
        steps: 3,
        scratch: 32,
        ..row
    };
    let mut files = Files::default();
    let mut ctx = task(&mut files);
    let base = ctx.available();
    let mut bound = steps::Slot::new();
    let text = |role: &str| {
        format!(
            "{}:{role}",
            hirsel_core_ids::hex::encode(&entry.contract_id)
        )
    };
    let grant = |role: &str| SecretPolicy::Protected(table.parse_rights(&text(role)).unwrap());
    // SAFETY: all operands are live run designations through their last call.
    unsafe {
        let mut install = |policy, byte| {
            let grant =
                Granted::embedded_material(policy, 0, Zeroizing::new(vec![byte; 16])).unwrap();
            let key = designate(&mut ctx, grant.secret);
            assert_eq!(key.error.tag, 0);
            key.value
        };
        let left = install(grant("left:consume"), 1);
        let both = format!("{} {}", text("left:consume"), text("right:mix"));
        let right = install(
            SecretPolicy::Protected(table.parse_rights(&both).unwrap()),
            2,
        );
        let wrong = install(SecretPolicy::parse("mac").unwrap(), 3);
        let mut restricted = resolve(&ctx, right);
        restricted.policy = restricted.policy.intersect(&grant("left:consume")).unwrap();
        let narrowed = designate(&mut ctx, restricted).value;
        let before = ctx.available();
        let start = observed();
        assert!(steps::hirsel_core_step_enter(&mut ctx, bound.get(), 20));
        let run = |ctx: &mut Context,
                   t: &hirsel_core_net::protected::Inventory,
                   e: &Entry,
                   keys: &[u64],
                   uses: &[u8]| {
            invoke_fixture(
                t,
                |v| {
                    assert_eq!(v.len(), 7);
                    assert_eq!(
                        [
                            v[0].len, v[1].len, v[2].len, v[3].len, v[4].len, v[5].len, v[6].len
                        ],
                        [16, 16, 0, 1, 2, 32, 32]
                    );
                    assert_eq!((*v[0].data, *v[1].data), (1, 2));
                    v[5].data.write_bytes(0xaa, 32);
                    v[6].data.write_bytes(0xbb, 32);
                    0
                },
                ctx,
                e,
                keys,
                0,
                &view(b"a"),
                &view(b"bb"),
                32,
                &view(uses),
                null(),
                null_mut(),
                0,
            )
        };
        for keys in [
            [wrong, right],
            [left, wrong],
            [left, left],
            [right, left],
            [left, narrowed],
        ] {
            assert_eq!(run(&mut ctx, &table, &entry, &keys, b"mac").error.tag, 1);
        }
        assert_eq!(
            run(&mut ctx, &table, &entry, &[left, right], b"mac kdf")
                .error
                .tag,
            1
        );
        assert_eq!(
            run(&mut ctx, &other, &changed, &[left, right], b"mac kdf")
                .error
                .tag,
            1
        );
        assert_eq!(changes(start), [0; 4]);
        assert_eq!(ctx.available(), before);
        assert_eq!(steps::remaining(&ctx), Some(20));
        for implementation_id in [[1; 32], [2; 32]] {
            let result = run(
                &mut ctx,
                &table,
                &Entry {
                    implementation_id,
                    ..entry
                },
                &[left, right],
                b"mac",
            );
            assert_eq!((result.status, result.error.tag), (0, 0));
            assert_eq!(resolve(&ctx, result.value).policy.text(), "mac");
            assert_eq!(ctx.available(), before - 64);
            hirsel_core_secret_drop(&mut ctx, result.value);
        }
        assert_eq!(steps::remaining(&ctx), Some(16));
        assert_eq!(changes(start), [4, 0, 2, 2]);
        steps::hirsel_core_step_leave(&mut ctx);
        for key in [left, right, wrong, narrowed] {
            hirsel_core_secret_drop(&mut ctx, key);
        }
        assert_eq!(ctx.available(), base);
        files.close_all(&mut ctx);
    }
}

#[test]
fn draw_requires_os_exact_capacity_and_successful_kernel() {
    guarded(draw_checks);
}

fn draw_checks() {
    let mut os = OsProvider::from_streams(None, None);
    let mut files = Files::default();
    let mut ctx = task(&mut files);
    let before = ctx.available();
    let start = observed();
    let random = files.registry.grant(os.provider(), 0);
    let other = files.registry.grant(MAC_PROVIDER, 0);
    let mut bytes = [0x55; 32];
    let mut out = Buffer {
        data: bytes.as_mut_ptr(),
        len: 0,
        capacity: 31,
    };
    let (table, entry) = fixture("3 32 32 0 - - 0");
    // SAFETY: providers and output remain live and exclusive throughout each call.
    unsafe {
        let call = |ctx: &mut Context, random, out: &mut Buffer, status| {
            invoke_fixture(
                &table,
                |v| {
                    assert_eq!([v[0].len, v[1].len, v[5].len], [0, 32, 32]);
                    v[5].data.write_bytes(0x33, 32);
                    status
                },
                ctx,
                &entry,
                &[],
                random,
                null(),
                null(),
                0,
                null(),
                null(),
                out,
                0,
            )
        };
        assert_eq!(call(&mut ctx, random, &mut out, 0).error.tag, 2);
        out.capacity = 32;
        assert_eq!(call(&mut ctx, other, &mut out, 0).error.tag, 1);
        assert_eq!(changes(start), [0; 4]);
        assert_ne!(call(&mut ctx, random, &mut out, 1).status, 0);
        assert_eq!((out.len, bytes), (0, [0x55; 32]));
        assert_eq!(changes(start), [0, 1, 0, 1]);
        let result = call(&mut ctx, random, &mut out, 0);
        assert_eq!(
            (result.error.tag, result.value, out.len, bytes),
            (0, 32, 32, [0x33; 32])
        );
        assert_eq!(changes(start), [0, 2, 1, 2]);
        assert_eq!(ctx.available(), before);
        files.close_all(&mut ctx);
    }
}

#[test]
fn combined_child_and_disclosure_commit_together() {
    guarded(pair_checks);
}

fn pair_checks() {
    let (table, combine, update) = fixtures::pair();
    let mut files = Files::default();
    let mut ctx = task(&mut files);
    let initial = ctx.available();
    let operation = hirsel_core_ids::hex::encode(&combine.contract_id);
    let mut public = [0x55; 4];
    let mut out = Buffer {
        data: public.as_mut_ptr(),
        len: 1,
        capacity: 4,
    };
    // SAFETY: synthetic, synchronous kernels borrow the verified frame and pinned carriers.
    unsafe {
        let mut grant = |name, bytes: Vec<u8>| {
            let rights = table
                .parse_rights(&format!("{operation}:{name}:mix"))
                .unwrap();
            let g = Granted::embedded_material(
                SecretPolicy::Protected(rights),
                0,
                Zeroizing::new(bytes),
            )
            .unwrap();
            designate(&mut ctx, g.secret).value
        };
        let left = grant("left", vec![7]);
        let right = grant("right", vec![9, 11]);
        let before = ctx.available();
        let create = |ctx: &mut Context, keys: &[u64], out: &mut Buffer, status| {
            invoke_fixture(
                &table,
                |v| {
                    let result = v[6].data;
                    result.write(*v[0].data);
                    result.add(1).copy_from_nonoverlapping(v[1].data, 2);
                    result.add(3).write(*v[3].data ^ *v[4].data);
                    status
                },
                ctx,
                &combine,
                keys,
                0,
                &view(b"A"),
                &view(b"c"),
                0,
                null(),
                null(),
                out,
                9,
            )
        };
        let start = observed();
        for keys in [[right, left], [left, left], [right, right]] {
            let refusal = create(&mut ctx, &keys, &mut out, 0);
            assert_ne!(refusal.error.tag, 0);
        }
        out.capacity = 1;
        assert_eq!(create(&mut ctx, &[left, right], &mut out, 0).error.tag, 4);
        assert_eq!(changes(start), [0; 4]);
        out.capacity = 4;
        // The 40-byte seal and the entire four-byte staging buffer must coexist.
        ctx.current.admit(Some(before - 43)).unwrap();
        let short = create(&mut ctx, &[left, right], &mut out, 0);
        assert_eq!((short.error.tag, short.value, short.written), (4, 44, 43));
        assert_eq!(
            (changes(start), ctx.available(), out.len, public),
            ([0; 4], 43, 1, [0x55; 4])
        );
        ctx.current.refund(before - 43);
        assert_ne!(create(&mut ctx, &[left, right], &mut out, 1).status, 0);
        assert_eq!(changes(start), [2, 0, 0, 1]);
        assert_eq!((out.len, public, ctx.available()), (1, [0x55; 4], before));
        ctx.current.admit(Some(before - 44)).unwrap();
        let result = create(&mut ctx, &[left, right], &mut out, 0);
        assert_eq!(ctx.available(), 4);
        ctx.current.refund(before - 44);
        assert_eq!((result.status, result.error.tag), (0, 0));
        assert_eq!((out.len, public), (2, [0x55, 0x22, 0x55, 0x55]));
        assert_eq!(ctx.available(), before - 40);
        let pair = result.value;
        let change = |ctx: &mut Context, out: &mut Buffer, status| {
            invoke_fixture(
                &table,
                |v| {
                    for i in 0..3 {
                        v[5].data.add(i).write(*v[0].data.add(i) ^ *v[2].data);
                    }
                    v[5].data.add(3).write(*v[3].data);
                    status
                },
                ctx,
                &update,
                &[pair],
                0,
                &view(&[3]),
                &view(b"!"),
                0,
                null(),
                null(),
                out,
                9,
            )
        };
        let start = observed();
        let share = hirsel_core_secret_share(&mut ctx, pair);
        assert_eq!(change(&mut ctx, &mut out, 0).error.tag, 1);
        hirsel_core_secret_drop(&mut ctx, share);
        let alias = resolve(&ctx, pair);
        assert!(!alias.policy.grantable());
        let other = designate(&mut ctx, alias).value;
        assert_eq!(change(&mut ctx, &mut out, 0).error.tag, 1);
        hirsel_core_secret_drop(&mut ctx, other);
        assert_eq!(changes(start), [0; 4]);
        assert_ne!(change(&mut ctx, &mut out, 1).status, 0);
        assert_eq!(resolve(&ctx, pair).bytes.unwrap().as_slice(), &[7, 9, 11]);
        assert_eq!(change(&mut ctx, &mut out, 0).value, 1);
        assert_eq!(resolve(&ctx, pair).bytes.unwrap().as_slice(), &[4, 10, 8]);
        assert_eq!((out.len, public), (3, [0x55, 0x22, 0x21, 0x55]));
        assert_eq!(changes(start), [2, 0, 1, 2]);
        for key in [pair, right, left] {
            hirsel_core_secret_drop(&mut ctx, key);
        }
        assert_eq!(ctx.available(), initial);
        files.close_all(&mut ctx);
    }
}

#[test]
fn publication_requires_both_roles_and_the_current_issuer_binding() {
    guarded(issuer_checks);
}

fn issuer_checks() {
    use hirsel_rt_host::secret::intake::{Published, Role};
    let (inventory, operations, rights) = fixtures::issuance();
    let mut files = Files::default();
    let mut ctx = task(&mut files);
    let initial = ctx.available();
    let rights = rights.each_ref().map(String::as_str);
    // SAFETY: all four issuances use the same pinned host and independent live slots.
    unsafe {
        let issue = |ctx: &mut Context| {
            operations.map(|entry| {
                let name = format!(
                    "{}:source:issue",
                    hirsel_core_ids::hex::encode(&entry.contract_id)
                );
                let grant = Granted::embedded_material(
                    SecretPolicy::Protected(inventory.parse_rights(&name).unwrap()),
                    0,
                    Zeroizing::new(vec![7; 32]),
                )
                .unwrap();
                let source = designate(ctx, grant.secret).value;
                let result = invoke_fixture(
                    &inventory,
                    |v| {
                        v[5].data.copy_from_nonoverlapping(v[0].data, 32);
                        0
                    },
                    ctx,
                    &entry,
                    &[source],
                    0,
                    &view(b""),
                    &view(b""),
                    32,
                    &view(b""),
                    null(),
                    null_mut(),
                    0,
                );
                hirsel_core_secret_drop(ctx, source);
                assert_eq!((result.status, result.error.tag), (0, 0));
                result.value
            })
        };
        let first = issue(&mut ctx);
        let published = Published::bind(&mut ctx, 17, 1, first, rights).unwrap();
        let other = issue(&mut ctx);
        let original = ctx.available();
        let failure = Published::bind(&mut ctx, 17, 2, [other[0], first[0]], rights)
            .err()
            .unwrap();
        assert_eq!(failure.error.tag, 1);
        assert_eq!(ctx.available(), original);
        for (role, index) in [(Role::Access, 0), (Role::Refresh, 1)] {
            assert!(published.permits(&mut ctx, 17, 1, role, first[index]));
            for (account, generation, child) in [
                (18, 1, first[index]),
                (17, 2, first[index]),
                (17, 1, first[1 - index]),
                (17, 1, other[index]),
            ] {
                assert!(!published.permits(&mut ctx, account, generation, role, child));
            }
        }
        let current = Published::bind(&mut ctx, 17, 2, other, rights).unwrap();
        assert!(!current.permits(&mut ctx, 17, 2, Role::Access, first[0]));
        assert!(current.permits(&mut ctx, 17, 2, Role::Refresh, other[1]));
        for key in first.into_iter().chain(other) {
            hirsel_core_secret_drop(&mut ctx, key);
        }
        assert_eq!(ctx.available(), initial);
        files.close_all(&mut ctx);
    }
}

#[test]
fn untaped_derivation_observes_cancellation_before_access_and_delivery() {
    guarded(|| {
        for pending in [true, false] {
            let (inventory, entry) = fixtures::ordinary();
            let mut files = Files::default();
            let mut ctx = task(&mut files);
            let initial = ctx.available();
            let parent = Granted::embedded_material(
                SecretPolicy::parse("kdf").unwrap(),
                0,
                Zeroizing::new(vec![11; 22]),
            )
            .unwrap();
            let before = observed();
            // SAFETY: the live task, grant, and views stay pinned through delivery.
            unsafe {
                let key = designate(&mut ctx, parent.secret).value;
                let context = &raw mut ctx;
                let cancel = || {
                    (*context)
                        .cancel_requested
                        .store(true, std::sync::atomic::Ordering::Release)
                };
                if pending {
                    cancel();
                }
                let result = invoke_fixture(
                    &inventory,
                    |v| {
                        v[5].data.write_bytes(0xad, 42);
                        cancel();
                        0
                    },
                    context,
                    &entry,
                    &[key],
                    0,
                    &view(b"salt"),
                    &view(b"info"),
                    42,
                    &view(b"mac"),
                    null(),
                    null_mut(),
                    9,
                );
                assert_eq!(changes(before), if pending { [0; 4] } else { [1, 0, 0, 1] });
                assert_eq!(
                    result.status,
                    hirsel_rt_kernel::provider::Outcome::CANCELLED.status
                );
                hirsel_core_secret_drop(&mut ctx, key);
                assert_eq!(ctx.available(), initial);
                files.close_all(&mut ctx);
            }
        }
    });
}

#[test]
fn launcher_accepts_only_operator_roles_of_the_declared_size() {
    use hirsel_core_net::secret_rights::{
        ENTRY_CRED, ENTRY_SECRET, SecretRight, encode, label, pipe,
    };
    use hirsel_rt_host::secret::rights::EntryRights;
    use std::{fs::File, io::Write};
    let (_, combine, update) = fixtures::pair();
    let role = |entry: &Entry, right: &str| {
        format!(
            "{}:{right}",
            hirsel_core_ids::hex::encode(&entry.contract_id)
        )
    };
    let left = role(&combine, "left:mix");
    let right = role(&combine, "right:mix");
    let child = role(&update, "pair:replace");
    let deliver = |kind, policy: &str, len| {
        let (reader, writer) = pipe().unwrap();
        let rights = [SecretRight {
            label: label(kind, 0),
            policy: policy.to_owned(),
            material: Zeroizing::new(vec![19; len]),
        }];
        File::from(writer)
            .write_all(&encode(&rights).unwrap())
            .unwrap();
        EntryRights::receive(reader, false)
    };
    for (policy, len) in [(&left, 1), (&right, 2)] {
        assert!(SecretPolicy::parse(policy).unwrap().grantable());
        assert!(deliver(ENTRY_SECRET, policy, len).is_ok());
        for (kind, size) in [(ENTRY_CRED, len), (ENTRY_SECRET, 3 - len)] {
            assert_eq!(
                deliver(kind, policy, size).err().unwrap().kind(),
                std::io::ErrorKind::PermissionDenied
            );
        }
    }
    assert_eq!(
        deliver(ENTRY_SECRET, &child, 3).err().unwrap().kind(),
        std::io::ErrorKind::PermissionDenied
    );
}

#[cfg(feature = "record")]
#[test]
fn recorded_or_cancelled_intake_leaves_the_issuer_unspent() {
    use hirsel_core_net::CredGrant;
    use hirsel_rt_host::{cred, secret::sink::MacTape};
    use std::sync::atomic::Ordering;
    let mut files = Files::default();
    let mut ctx = task(&mut files);
    let mut os = OsProvider::from_streams(None, None);
    let grant = cred::Granted::bound(CredGrant::parse("Cred:c=synthetic-v1").unwrap(), 0, 0);
    let c = files
        .registry
        .grant(os.provider(), std::ptr::from_ref(&grant) as u64);
    let mut sentinel = [0x55; 104];
    let mut expected = Buffer {
        data: sentinel.as_mut_ptr(),
        len: 0,
        capacity: 104,
    };
    // SAFETY: the live issuer, unrelated key and empty output remain pinned.
    unsafe {
        let key = Granted::embedded_material(
            SecretPolicy::parse("mac").unwrap(),
            0,
            Zeroizing::new(vec![7; 32]),
        )
        .unwrap();
        let other = designate(&mut ctx, key.secret).value;
        let before = ctx.available();
        for taped in [true, false] {
            files.secret_mac_tape = taped.then(|| MacTape::new(MAC_PROVIDER, 0));
            ctx.cancel_requested.store(!taped, Ordering::Release);
            let result =
                cred::hirsel_core_cred_begin(&mut ctx, c, 0, 0, &mut expected, 0, 0, 0, 11);
            if taped {
                assert_eq!((result.status, result.error.tag), (0, 1));
            } else {
                assert_eq!(
                    result.status,
                    hirsel_rt_kernel::provider::Outcome::CANCELLED.status
                );
            }
            assert_eq!((result.value, result.written), (0, 0));
            assert_eq!((expected.len, sentinel), (0, [0x55; 104]));
            assert_eq!(ctx.available(), before);
            files.secret_mac_tape = None;
            ctx.cancel_requested.store(false, Ordering::Release);
            // A consumed or pending registration would return Uncertain (2).
            let probe = cred::hirsel_core_cred_reference(&mut ctx, c, other, 1, 1, 0, 0, 0, 12);
            assert_eq!((probe.status, probe.error.tag, probe.value), (0, 1, 0));
        }
        hirsel_core_secret_drop(&mut ctx, other);
        files.close_all(&mut ctx);
    }
}
