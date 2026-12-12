use crate::{
    fiber::stock::{PoolStacks, StackStock, Stock},
    retention::Budget,
};

struct Standalone;

impl PoolStacks for Standalone {
    fn memory() -> Option<std::sync::Arc<dyn StackStock>> {
        None
    }
}

#[test]
fn busy_stack_stock_bounds_mappings_and_dirty_pages() {
    const CHILD: &str = "HIRSEL_TEST_STACK_STOCK_PSS";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "host::stack_tests::busy_stack_stock_bounds_mappings_and_dirty_pages",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        return;
    }

    static BUDGET: Budget = Budget::with_headroom(0);
    const BURST: usize = 256;
    const LIMIT: usize = 64;

    let mut stocks: [Stock<Standalone>; 2] = std::array::from_fn(|_| Stock::with_budget(&BUDGET));
    let stacks: Vec<_> = (0..BURST).map(|_| stocks[0].take()).collect();
    let mut tops = std::collections::BTreeSet::new();
    for (i, stack) in stacks.into_iter().enumerate() {
        let top = stack.top();
        let commit = crate::fiber::commit_for_page(stack.guard_bytes());
        tops.insert(top);
        // SAFETY: this idle stack owns a writable commit band. Leave
        // its header intact and fault in every page below it.
        unsafe {
            std::ptr::with_exposed_provenance_mut::<u8>(top - commit).write_bytes(1, commit - 16);
        }
        stocks[i % 2].recycle(stack);
    }
    let smaps = std::fs::read_to_string("/proc/self/smaps").unwrap();
    let mut in_stack = false;
    let mut mappings = 0;
    let mut pss_kib = 0;
    for line in smaps.lines() {
        if let Some((range, "rw-p")) = line
            .split_whitespace()
            .next()
            .zip(line.split_whitespace().nth(1))
            && let Some((_, end)) = range.split_once('-')
        {
            in_stack = usize::from_str_radix(end, 16).is_ok_and(|top| tops.contains(&top));
            mappings += usize::from(in_stack);
        } else if in_stack && let Some(value) = line.strip_prefix("Pss:") {
            pss_kib += value
                .split_whitespace()
                .next()
                .unwrap()
                .parse::<usize>()
                .unwrap();
            in_stack = false;
        }
    }
    eprintln!("retained writable VMAs {mappings}, PSS {pss_kib} KiB");
    let commit_kib = crate::fiber::commit_for_page(crate::extent::page_bytes()) / 1024;
    assert_eq!(mappings, LIMIT);
    assert!(pss_kib <= LIMIT * commit_kib);
    for stock in &mut stocks {
        stock.release();
    }
    assert!(!crate::fiber::stock::surplus());
}

#[test]
fn short_wakes_release_cold_parked_stack_pages() {
    use crate::{Context, Joined, host::park, task_heap::RELEASE_DELAY_MS, tasks};
    use std::{ptr, time::Duration};

    #[inline(never)]
    fn dirty_stack_pages(page: usize) -> usize {
        let mut scratch = [0u8; 32 << 10];
        std::hint::black_box(&mut scratch);
        scratch.as_ptr().addr().next_multiple_of(page)
    }

    unsafe extern "C" fn body(_: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
        let page = crate::extent::page_bytes();
        let probe = dirty_stack_pages(page);
        // SAFETY: the fixture pins the result and the dead scratch page belongs to
        // the current stack, below the frames that will park.
        unsafe {
            let result = &mut **input.cast::<*mut [usize; 2]>();
            result[0] = super::resident_pages(probe, page);
            let deadline = tasks::clock::monotonic_ns() + RELEASE_DELAY_MS as u64 * 3_000_000;
            let mut queue = tasks::Waiters::default();
            tasks::park_channel(
                &raw mut queue,
                0,
                tasks::ChannelDeadline::Host(deadline),
                false,
            );
            result[1] = super::resident_pages(probe, page);
        }
        0
    }

    if crate::extent::page_bytes() >= 32 << 10 {
        return;
    }
    let parker = park::current();
    let wakes = std::thread::spawn(move || {
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(RELEASE_DELAY_MS as u64 / 10));
            parker.unpark();
        }
    });
    let mut result = [0usize; 2];
    let mut input = &raw mut result;
    let mut context = crate::context::new(1 << 20);
    crate::causes::task_start(&mut context).unwrap();
    // SAFETY: the fixture pins its context and result until the root returns.
    let outcome = unsafe {
        tasks::run_root_contained(
            &raw mut context,
            body,
            (&raw mut input).cast(),
            ptr::NonNull::dangling().as_ptr(),
            size_of::<*mut [usize; 2]>(),
            0,
            Default::default(),
        )
    };
    wakes.joined();
    assert_eq!(outcome, Ok(0));
    assert_eq!(result, [1, 0]);
}
