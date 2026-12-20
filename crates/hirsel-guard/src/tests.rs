use super::*;
use std::println;
use std::process::{Command, Output};

const CHILD: &str = "HIRSEL_GUARD_TEST_CHILD";

fn child(test: &str, env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1");
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().unwrap()
}

#[test]
fn limits_parse_as_bytes_or_binary_units() {
    assert_eq!(parse_limit(b"4G"), Some(4 << 30));
    assert_eq!(parse_limit(b"512M"), Some(512 << 20));
    assert_eq!(parse_limit(b"2883584K"), Some(2883584 << 10));
    assert_eq!(parse_limit(b"1T"), Some(1 << 40));
    assert_eq!(parse_limit(b"4096"), Some(4096));
    for bad in [
        &b""[..],
        b"0",
        b"04G",
        b"4GB",
        b"4g",
        b"G",
        b"-1",
        b"4 G",
        b"99999999999T",
    ] {
        assert_eq!(parse_limit(bad), None, "{}", String::from_utf8_lossy(bad));
    }
}

#[test]
fn exhaustion_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    if std::env::var_os("HIRSEL_GUARD_TEST_OWNER").is_some() {
        let owner = admission::Owner::new(admission::OwnerKind::Ledger);
        let budget = admission::host_budget().0;
        assert!(budget.retain_owner(budget.free()));
        let _scope = owner.enter();
        let block = std::hint::black_box(vec![0u8; 4096]);
        println!("unadmitted owner published {} bytes", block.len());
        return;
    }
    let mut blocks = vec![];
    for _ in 0..64 {
        let block = vec![1u8; 4 << 20];
        blocks.push(block);
    }
    println!("allocated {} blocks", blocks.len());
}

#[test]
fn an_allocation_past_the_limit_ends_the_process_with_the_message() {
    let output = child(
        "tests::exhaustion_child",
        &[("HIRSEL_MEMORY_LIMIT", "128M")],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(EXIT_STATUS), "{stderr}");
    assert!(
        stderr.contains("hirsel: memory limit 128M reached (HIRSEL_MEMORY_LIMIT); allocating "),
        "{stderr}"
    );
    assert!(
        stderr.contains(" more bytes failed with a resident peak of "),
        "{stderr}"
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("allocated"));
}

#[test]
fn process_owner_denial_refuses_before_allocation_and_publication() {
    let output = child(
        "tests::exhaustion_child",
        &[
            ("HIRSEL_MEMORY_LIMIT", "128M"),
            ("HIRSEL_GUARD_TEST_OWNER", "full"),
        ],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(EXIT_STATUS), "{stderr}");
    assert!(
        stderr.contains("process query allowance exhausted; owner ledger backing"),
        "{stderr}"
    );
    assert!(
        stderr.contains("reserved; retained growth was refused\n"),
        "{stderr}"
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("unadmitted owner published"));
}

#[cfg(debug_assertions)]
#[test]
fn section_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let alloc = std::env::var_os("HIRSEL_GUARD_TEST_SECTION").is_some_and(|call| call == "alloc");
    let held = std::hint::black_box(vec![1u8; 64]);
    section(true);
    if alloc {
        drop(std::hint::black_box(vec![2u8; 64]));
    } else {
        drop(held);
    }
    section(false);
    println!("section call returned");
}

#[cfg(debug_assertions)]
#[test]
fn an_allocation_or_free_inside_a_section_ends_a_debug_build() {
    for call in ["alloc", "free"] {
        let output = child(
            "tests::section_child",
            &[("HIRSEL_GUARD_TEST_SECTION", call)],
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(FAULT_STATUS), "{call}: {stderr}");
        assert!(
            stderr.contains("hirsel: 64 bytes allocated or freed inside a Free recorder section"),
            "{call}: {stderr}"
        );
        assert!(!String::from_utf8_lossy(&output.stdout).contains("returned"));
    }
}

#[test]
fn a_malformed_limit_is_refused_before_any_work() {
    let output = child("tests::exhaustion_child", &[("HIRSEL_MEMORY_LIMIT", "4GB")]);
    assert_eq!(output.status.code(), Some(USAGE_STATUS));
    assert!(String::from_utf8_lossy(&output.stderr).contains("HIRSEL_MEMORY_LIMIT=4GB is not"));
}

#[test]
fn nine_mib_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    println!("starting allocation");
    std::hint::black_box(vec![1u8; 9 << 20]);
    println!("allocation returned");
}

#[test]
fn an_eight_mib_limit_cannot_allow_a_nine_mib_allocation() {
    let output = child("tests::nine_mib_child", &[("HIRSEL_MEMORY_LIMIT", "8M")]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    if host::KERNEL_LIMIT {
        assert_eq!(
            output.status.code(),
            Some(EXIT_STATUS),
            "{stdout}\n{stderr}"
        );
        assert!(
            stderr.contains(
                "memory limit 8M reached (HIRSEL_MEMORY_LIMIT); allocating 9437184 more bytes failed"
            ),
            "{stderr}"
        );
        assert!(!stdout.contains("allocation returned"), "{stdout}");
    } else {
        assert_eq!(
            output.status.code(),
            Some(USAGE_STATUS),
            "{stdout}\n{stderr}"
        );
        assert!(
            stderr.contains(
                "HIRSEL_MEMORY_LIMIT=8M must be a multiple of the allocator's 32 MiB arena block"
            ),
            "{stderr}"
        );
        assert!(!stdout.contains("starting allocation"), "{stdout}");
    }
}

#[test]
fn child_processes_inherit_the_limit_and_cannot_raise_it() {
    let output = child(
        "tests::inheritance_child",
        &[("HIRSEL_MEMORY_LIMIT", "96M")],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !host::KERNEL_LIMIT {
        assert!(stdout.contains("guarded soft 100663296\n"), "{stdout}");
        return;
    }
    assert!(stdout.contains("shell soft 98304\n"), "{stdout}");
    assert!(stdout.contains("guarded soft 100663296\n"), "{stdout}");
}

#[test]
fn inheritance_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    if !host::KERNEL_LIMIT {
        let guarded = child("tests::soft_limit_child", &[]);
        print!("{}", String::from_utf8_lossy(&guarded.stdout));
        return;
    }
    let shell = Command::new("/bin/sh")
        .args(["-c", "echo shell soft $(ulimit -S -d)"])
        .output()
        .unwrap();
    print!("{}", String::from_utf8_lossy(&shell.stdout));
    let guarded = child("tests::soft_limit_child", &[("HIRSEL_MEMORY_LIMIT", "8G")]);
    print!("{}", String::from_utf8_lossy(&guarded.stdout));
}

#[test]
fn soft_limit_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let _ = Box::new(0u8);
    println!("guarded soft {}", host::limit().unwrap_or(u64::MAX));
}
