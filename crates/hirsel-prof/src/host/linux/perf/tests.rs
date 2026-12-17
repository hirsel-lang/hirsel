use super::*;

pub(crate) fn deny_perf() {
    // The child blocks one syscall and leaves the host's perf policy intact.
    let mut instructions = [
        libc::sock_filter {
            code: 0x20,
            jt: 0,
            jf: 0,
            k: 0,
        }, // seccomp_data.nr
        libc::sock_filter {
            code: 0x15,
            jt: 0,
            jf: 1,
            k: libc::SYS_perf_event_open as u32,
        },
        libc::sock_filter {
            code: 0x06,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ERRNO | libc::EACCES as u32,
        },
        libc::sock_filter {
            code: 0x06,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ALLOW,
        },
    ];
    let program = libc::sock_fprog {
        len: instructions.len() as u16,
        filter: instructions.as_mut_ptr(),
    };
    // SAFETY: the filter points to initialized instructions. The changes
    // apply to this isolated test thread and its descendants.
    unsafe {
        assert_eq!(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0), 0);
        assert_eq!(
            libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program),
            0
        );
    }
}

#[test]
fn decodes_the_probe_register_and_the_following_stack_bytes() {
    #[cfg(target_arch = "x86_64")]
    let regs = [0x8000, 0x7000, 0x2000, 0x6000];
    #[cfg(target_arch = "aarch64")]
    let regs = [0x6000, 0x8000, 0x3000, 0x7000, 0x2000];
    let pid_tid = (1u64 << 32) | 1;
    let payload: Vec<u8> = [0x2000, pid_tid, 1, 0, 17, 0, 2]
        .into_iter()
        .chain(regs)
        .chain([8, 0xaaff, 8])
        .flat_map(u64::to_ne_bytes)
        .collect();
    let Kind::Sample(sample) = decode(9, 2, &payload, CPU_CLOCK).unwrap().unwrap().kind else {
        panic!("expected a CPU sample");
    };
    let registers = sample.registers.unwrap();
    assert_eq!(
        (registers.pc, registers.sp, registers.fp, registers.probe),
        (0x2000, 0x7000, Some(0x8000), Some(0x6000))
    );
    #[cfg(target_arch = "x86_64")]
    assert_eq!(registers.link, Some(0x2000));
    #[cfg(target_arch = "aarch64")]
    assert_eq!(registers.link, Some(0x3000));
    assert_eq!(sample.stack, 0xaaffu64.to_ne_bytes());
}

#[test]
fn perf_permission_errors_include_host_settings_for_a_blocked_syscall() {
    const CASE: &str = "host::linux::perf::tests::perf_permission_errors_include_host_settings_for_a_blocked_syscall";
    const CHILD: &str = "HIRSEL_PROF_TEST_PERF_DENIED";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([CASE, "--exact", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        // Verify the child executed this body rather than reporting an empty filter.
        assert!(String::from_utf8_lossy(&output.stdout).contains("checked perf refusal"));
        return;
    }

    deny_perf();
    let mut group = PerfGroup::new();
    let failure = group
        .open(
            0,
            -1,
            CPU_CLOCK,
            PerfSettings {
                freq: 997,
                stack_bytes: 32768,
                kernel: false,
                sideband: false,
                enable_on_exec: false,
            },
        )
        .unwrap_err();
    assert_eq!(failure.raw_os_error(), Some(libc::EACCES));
    let diagnostic = open_error(failure, CPU_CLOCK);
    assert!(diagnostic.contains("perf_event_paranoid="), "{diagnostic}");
    assert!(
        diagnostic.contains("seccomp filter is active"),
        "{diagnostic}"
    );
    assert!(diagnostic.contains("CAP_PERFMON"), "{diagnostic}");
    println!("checked perf refusal");
}

fn loss_ring(cpu: i32, event: Event, lost: &[u64]) -> (Ring, i32) {
    use std::os::unix::fs::FileExt;
    let page = page_size().unwrap();
    let data = page * BASE_PAGES;
    let file = tempfile::tempfile().unwrap();
    file.set_len((page + data) as u64).unwrap();
    let tail = u64::MAX - 15;
    let mut head = tail;
    for &count in lost {
        let bytes: Vec<_> = 2u32
            .to_ne_bytes()
            .into_iter()
            .chain(0u16.to_ne_bytes())
            .chain(48u16.to_ne_bytes())
            .chain([42, count, 3, 10, 7].into_iter().flat_map(u64::to_ne_bytes))
            .collect();
        let pos = head as usize % data;
        let split = bytes.len().min(data - pos);
        file.write_all_at(&bytes[..split], (page + pos) as u64)
            .unwrap();
        file.write_all_at(&bytes[split..], page as u64).unwrap();
        head = head.wrapping_add(bytes.len() as u64);
    }
    for (field, value) in [
        (HEAD, head),
        (TAIL, tail),
        (OFFSET, page as u64),
        (SIZE, data as u64),
    ] {
        file.write_all_at(&value.to_ne_bytes(), field as u64)
            .unwrap();
    }
    let mut ring = Ring::map(3, file.into(), event, BASE_PAGES).unwrap();
    ring.tail = tail;
    (ring, cpu)
}

#[test]
fn wrapped_loss_records_reach_summary_by_ring_even_after_thread_exit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lost.hprof");
    let writer = crate::ProfileWriter::create(&path).unwrap();
    let mut group = PerfGroup::new();
    let cycles = events("cycles").unwrap()[0];
    {
        let mut rings = lock(&group.rings);
        rings.live = vec![
            loss_ring(2, cycles, &[3, 4]),
            loss_ring(2, CPU_CLOCK, &[9]),
            loss_ring(-1, CPU_CLOCK, &[5]),
            loss_ring(4, cycles, &[1]),
        ];
        rings.live[0].0.tid = 4;
        rings.peak_rings = rings.live.len();
    }
    group.remove_tid(4).unwrap();
    let records = group.collect(true).unwrap();
    let total = records
        .iter()
        .map(|record| match record.kind {
            Kind::Lost(n) => n,
            _ => panic!("expected lost"),
        })
        .sum::<u64>();
    assert_eq!(total, 22);
    assert!(
        group
            .store_buffers(writer.connection(), None, total + 1)
            .is_err()
    );
    group
        .store_buffers(writer.connection(), None, total)
        .unwrap();
    writer
        .finish(&crate::RunMeta {
            capture_mode: crate::CaptureMode::Attach,
            target: crate::host::TARGET,
            cmdline: "[]",
            build_id: "",
            image_digest: "",
            symbol_tier: "offsets_only",
            clock: crate::host::CLOCK,
            primary_event: "cycles",
            primary_unit: "cycles",
            freq_hz: 997,
            fallback_reason: "",
            start_ns: 0,
            duration_ns: 11,
            samples_lost: total,
        })
        .unwrap();
    let quality = crate::query(&path, crate::Query::Summary, 1)
        .unwrap()
        .quality;
    assert_eq!(quality["samples_lost"], 22);
    assert_eq!(quality["lost_fraction"], 1.0);
    assert_eq!(quality["verdict"], "degraded");
    assert_eq!(quality["warnings"], serde_json::json!(["lost_samples"]));
    assert!(
        quality["perf_loss_advice"]
            .as_str()
            .unwrap()
            .contains("truncate stacks")
    );
    let buffers = &quality["perf_buffers"];
    assert_eq!(buffers["peak_pending_bytes"], 96);
    assert_eq!(
        buffers["peak_mapped_bytes"],
        4 * Ring::mapped_bytes(false).unwrap()
    );
    assert_eq!(
        buffers["losses"],
        serde_json::json!([
            {"cpu":null,"event":"cpu-clock","lost":5},
            {"cpu":2,"event":"cpu-clock","lost":9},
            {"cpu":2,"event":"cycles","lost":7},
            {"cpu":4,"event":"cycles","lost":1}
        ])
    );
}

#[test]
fn refuses_corrupt_ring_and_overflowing_loss_counts() {
    let (mut ring, cpu) = loss_ring(0, CPU_CLOCK, &[u64::MAX, 1]);
    let mut pressure = Pressure::default();
    let error = ring.read(cpu, &mut pressure, &mut vec![]).unwrap_err();
    assert_eq!(error.to_string(), "perf ring loss exceeds u64");
    ring.tail = ring.tail.wrapping_sub(ring.data_size as u64 + 1);
    let error = ring.read(cpu, &mut pressure, &mut vec![]).unwrap_err();
    assert_eq!(error.to_string(), "invalid kernel perf ring head");
    assert_eq!(
        decode(2, 0, &[0; 39], CPU_CLOCK).err().unwrap().to_string(),
        "short kernel perf record"
    );
}
