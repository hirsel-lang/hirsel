use super::memory_limit;
use hirsel_guard::DEFAULT_LIMIT;

const GIB: u64 = 1 << 30;

include!("packed_order_law.rs");

/// Keep room for the counted mappings and default heaps at 1,000 Store-backed Places.
#[test]
fn a_pack_host_has_room_for_its_places() {
    let host_bytes = 64 * GIB + GIB / 2;
    assert_eq!(memory_limit(None, 2008, host_bytes), 64 * GIB);
    let limit = memory_limit(None, 1000, host_bytes);
    assert_eq!(limit, 35 * GIB);
    // The 9454 Serving snapshot counted 15,455,052 KiB of writable mappings.
    let mapped_bytes = 15_455_052 << 10;
    let heap_allowance = 1000 * hirsel_config_schema::launch::PLACE_DEFAULT_BYTES;
    assert!(limit >= DEFAULT_LIMIT + mapped_bytes + heap_allowance);
    assert_eq!(memory_limit(None, 64, 0), 6 * GIB, "the default 64 Places");
    assert_eq!(memory_limit(None, 1000, 0), 35 * GIB, "an unknown host");
}

#[test]
fn a_pack_host_keeps_at_least_a_helpers_limit() {
    assert_eq!(memory_limit(None, 0, 64 * GIB), DEFAULT_LIMIT);
    assert_eq!(memory_limit(None, 1, 64 * GIB), DEFAULT_LIMIT);
    assert_eq!(memory_limit(None, 1000, 2 * GIB), DEFAULT_LIMIT);
    assert_eq!(memory_limit(None, u64::MAX, 0) % GIB, 0);
}

#[test]
fn an_operators_limit_holds() {
    assert_eq!(memory_limit(Some(2 * GIB), 1000, 64 * GIB), 2 * GIB);
    assert_eq!(memory_limit(Some(100 * GIB), 1, 64 * GIB), 100 * GIB);
    assert_eq!(memory_limit(Some(3 << 20), 0, 0), 3 << 20);
}

#[test]
fn production_pack_host_is_uncapped_while_dev_pack_host_and_helpers_cap_default_workers() {
    use super::{WorkspaceSettings, command, command_with_worker_cap};
    use crate::child_env::{HELPER_DEFAULT_MAX_WORKERS, untied_workers};
    use hirsel_rt_kernel::units::{UNTIED_WORKERS_ENV, capped_default_workers};
    use std::path::Path;

    let env_override = hirsel_rt_kernel::units::env_untied_workers();
    let expected_cap = env_override.unwrap_or_else(|| {
        capped_default_workers(
            HELPER_DEFAULT_MAX_WORKERS,
            hirsel_rt_kernel::host::sys::allowed_cpu_count(),
        )
    });

    // Production PackHost (G-33 / host run) never injects a worker cap: when HIRSEL_UNTIED
    // is unset, pack_host resolves full available_parallelism(); when set, it inherits it.
    let prod = command(Path::new("/bin/true"), WorkspaceSettings::DEFAULT, 4 * GIB);
    assert_eq!(untied_workers(&prod), env_override);
    let prod_none = command_with_worker_cap(
        Path::new("/bin/true"),
        WorkspaceSettings::DEFAULT,
        4 * GIB,
        None,
    );
    assert_eq!(untied_workers(&prod_none), env_override);

    // Dev PackHost caps default workers to <= HELPER_DEFAULT_MAX_WORKERS unless HIRSEL_UNTIED
    // was explicitly set in the environment.
    let dev = command_with_worker_cap(
        Path::new("/bin/true"),
        WorkspaceSettings::DEFAULT,
        4 * GIB,
        Some(HELPER_DEFAULT_MAX_WORKERS),
    );
    assert_eq!(untied_workers(&dev), Some(expected_cap));
    if env_override.is_none() {
        assert!(expected_cap <= HELPER_DEFAULT_MAX_WORKERS);
    }

    // Single-purpose platform/fleet helpers cap default workers identically.
    let bucket = crate::fleet_dev::local_bucket_command(Path::new("/bin/true"));
    let ctl = crate::launcher::bootstrap::command(Path::new("/bin/true"), 0);
    let ingress = crate::launcher::ingress::command(
        Path::new("/bin/true"),
        None,
        crate::launcher::ingress::WAKE_WAITERS,
    );
    let janitor = crate::launcher::journal::command(Path::new("/bin/true")).unwrap();
    let link = crate::launcher::link::command(Path::new("/bin/true")).unwrap();
    for (name, cmd) in [
        ("local_bucket", bucket),
        ("platform_main ctl", ctl),
        ("platform_main ingress", ingress),
        ("fleet_janitor", janitor),
        ("fleet_link", link),
    ] {
        assert_eq!(untied_workers(&cmd), Some(expected_cap), "{name}");
    }

    // Dev child environment preparation bounds default workers and honors explicit HIRSEL_UNTIED.
    let mut dev_default = crate::launcher::dev::plain(Path::new("/bin/true"), &[]);
    dev_default.env_remove(UNTIED_WORKERS_ENV);
    crate::launcher::dev::prepare_environment(&mut dev_default);
    assert_eq!(
        untied_workers(&dev_default),
        Some(capped_default_workers(
            HELPER_DEFAULT_MAX_WORKERS,
            hirsel_rt_kernel::host::sys::allowed_cpu_count(),
        ))
    );

    let mut dev_explicit = crate::launcher::dev::plain(Path::new("/bin/true"), &[]);
    dev_explicit.env(UNTIED_WORKERS_ENV, "12");
    crate::launcher::dev::prepare_environment(&mut dev_explicit);
    assert_eq!(untied_workers(&dev_explicit), Some(12));
}
