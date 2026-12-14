//! A witness or plan the linked component refuses stops the run by name; it
//! never panics. The boundary has already left the destination untouched.
use super::boundary::{PlanFault, Settled};
use super::witness::Refusal;
use crate::process::*;
use hirsel_rt_kernel::Context;
use hirsel_rt_kernel::process::*;

unsafe extern "C" fn entry(context: *mut Context, _: *const Config, _: *mut MainResult) -> u8 {
    let refused = match std::env::var("HIRSEL_DATA_WITNESS").as_deref() {
        Ok("plan") => Settled::Plan(PlanFault::Offset(1)),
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
fn a_refused_witness_or_plan_stops_the_run_as_data_witness() {
    for refusal in ["witness", "plan"] {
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
        assert_eq!(result.stderr, b"run stop: DataWitness\n", "{refusal}");
    }
}
