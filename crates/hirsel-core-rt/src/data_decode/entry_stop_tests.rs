//! A witness or plan the linked component refuses, a plan carrier the
//! compiler never writes, and a fault inside the component stop the run by
//! name; none panics or aborts.
use super::boundary::{PlanFault, Settled};
use super::witness::Refusal;
use crate::process::*;
use hirsel_rt_kernel::Context;
use hirsel_rt_kernel::process::*;
use hirsel_rt_kernel::provider::Buffer;

fn buffer(bytes: &'static [u8]) -> Buffer {
    Buffer {
        data: bytes.as_ptr().cast_mut(),
        len: bytes.len(),
        capacity: bytes.len(),
    }
}

/// The real entry with a plan the compiler never writes (F4: garbage,
/// truncated, empty) and no rules.
unsafe fn decode(context: *mut Context, plan: &'static [u8]) -> u8 {
    let witness = [buffer(plan), buffer(b"")];
    let input = buffer(b"x");
    let mut out = [0u64; 4];
    // SAFETY: both headers and the destination outlive the call.
    unsafe {
        super::hirsel_core_data_decode(
            context,
            witness.as_ptr(),
            &input,
            1 << 10,
            64,
            1 << 10,
            1 << 10,
            1 << 16,
            1 << 16,
            16,
            1 << 10,
            1 << 12,
            out.as_mut_ptr().cast(),
            0,
        )
    }
}

unsafe extern "C" fn entry(context: *mut Context, _: *const Config, _: *mut MainResult) -> u8 {
    let mode = std::env::var("HIRSEL_DATA_WITNESS").unwrap_or_default();
    let carrier: Option<&'static [u8]> = match mode.as_str() {
        "garbage" => Some(b"not a compiler plan"),
        "truncated" => Some(b"64\nhirsel"),
        "empty" => Some(b""),
        _ => None,
    };
    if let Some(plan) = carrier {
        // SAFETY: the run's entry owns its context.
        let status = unsafe { decode(context, plan) };
        // SAFETY: static diagnostic; a refused witness never returns here.
        unsafe { libc::write(2, b"RETURNED\n".as_ptr().cast(), 9) };
        return status;
    }
    let refused = match mode.as_str() {
        "plan" => Settled::Plan(PlanFault::Offset(1)),
        // A component's `WITNESS` status, as `native::Native` reports it.
        "component" => Settled::Witness(Refusal::Rejected),
        // A component's `FAULT` or unknown status.
        "fault" => Settled::Fault,
        _ => Settled::Witness(Refusal::Digest),
    };
    // SAFETY: the run's entry owns its context.
    let status = super::status(unsafe { &mut *context }, refused, 0);
    // SAFETY: static diagnostic; a refused witness never returns here.
    unsafe { libc::write(2, b"RETURNED\n".as_ptr().cast(), 9) };
    status
}

unsafe extern "C" fn diagnostic(_: *mut u8, p: *const u8, n: usize) {
    // SAFETY: diagnostic borrows its complete initialized byte range.
    unsafe {
        libc::write(2, p.cast(), n);
    }
}

#[test]
#[ignore = "data witness stop child, invoked by the named parent"]
fn refused_witness_child() {
    let config = Config {
        launch: std::ptr::null(),
        describe_output: None,
        root_limit: 1 << 16,
        args: std::ptr::null(),
        args_len: 0,
        grants: std::ptr::null(),
        grants_len: 0,
        provider: std::ptr::null(),
        state: std::ptr::null_mut(),
        diagnostic,
        describe: None,
        scheduler: hirsel_rt_kernel::tasks::SchedulerProvider::default(),
        stop_fd: 2,
        capabilities: std::ptr::null(),
        capabilities_len: 0,
        close_grants: None,
    };
    // SAFETY: the config outlives the run; the entry never returns on a stop.
    let status = unsafe { hirsel_core_run(&config, entry) };
    panic!("data witness stop returned {status}");
}

#[test]
fn every_bad_witness_stops_as_data_witness_and_a_component_fault_as_code() {
    for (refusal, stop) in [
        ("witness", "DataWitness"),
        ("plan", "DataWitness"),
        ("component", "DataWitness"),
        ("garbage", "DataWitness"),
        ("truncated", "DataWitness"),
        ("empty", "DataWitness"),
        ("fault", "Code"),
    ] {
        let result = hirsel_test_platform::process::command()
            .args([
                "--ignored",
                "--exact",
                "data_decode::entry_stop_tests::refused_witness_child",
                "--test-threads=1",
            ])
            .env("HIRSEL_DATA_WITNESS", refusal)
            .output()
            .unwrap();
        assert_eq!(
            result.status.code(),
            Some(102),
            "{refusal}: {}\n{}",
            result.status,
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&result.stderr),
            format!("run stop: {stop}\n"),
            "{refusal}"
        );
    }
}
