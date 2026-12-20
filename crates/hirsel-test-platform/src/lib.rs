#[cfg(test)]
hirsel_guard::install!();

#[cfg(hirsel_fault_laws)]
pub mod fault;

#[path = "host/loopback.rs"]
pub mod loopback;
#[path = "host/openat2_required.rs"]
pub mod openat2_required;

#[path = "host/process.rs"]
pub mod process;
