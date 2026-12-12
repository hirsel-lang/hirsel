use hirsel_core_ids::launch::GrantKind;
use hirsel_rt_host::entry::*;
use hirsel_rt_kernel::{Context, entry::*, process::*};
use std::{os::fd::AsRawFd, ptr};

#[test]
fn cores_settings_validate_before_entry_and_bypass_zero() {
    const TEST: &str = "entry_cores_tests::cores_settings_validate_before_entry_and_bypass_zero";
    const KEY: &str = "HIRSEL_CORES_SETTINGS";
    if let Some(path) = std::env::var_os("HIRSEL_TEST_CHILD_CORES") {
        let config = OsConfig {
            cores: 2,
            workers: 1,
            stderr_fd: 2,
            ..OsConfig::default()
        };
        let mut dedicated = config.dedicated_config();
        let plan = config.core_placement(&mut dedicated).unwrap().unwrap();
        assert_eq!(dedicated.spin_us, 0);
        assert_eq!(plan.dedicated_cpus, [Some(2)]);
        assert_eq!(plan.pool_cpus, [3, 7]);
        for invalid in [
            "0\n2\n2",
            "50\n1",
            "50\n1\n2\nextra",
            "50\n-1\n2",
            "-1\n1\n2",
        ] {
            std::fs::write(&path, invalid).unwrap();
            assert_eq!(
                config.launch_units(dedicated, &|| panic!("invalid placement ran")),
                NOT_STARTED
            );
            assert_eq!(config.core_placement(&mut Default::default()), Ok(None));
        }
        return;
    }
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), "0\n2 \n3 7 ").unwrap();
    let result = hirsel_test_platform::process::command()
        .args(["--exact", TEST])
        .env(KEY, file.path())
        .env("HIRSEL_TEST_CHILD_CORES", file.path())
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    assert!(
        String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
}

#[test]
fn cores_zero_starts_with_an_empty_handle_and_missing_grant_refuses() {
    use hirsel_rt_kernel::{units::dedicated_shard_count, units_lang::hirsel_core_cores_available};

    unsafe extern "C" fn entry(_: *mut Context, cfg: *const Config, _: *mut MainResult) -> u8 {
        // SAFETY: startup pins one live Cores operand through this entry.
        unsafe {
            assert_eq!((*cfg).grants_len, 1);
            assert_eq!(hirsel_core_cores_available((*(*cfg).grants) as *const _), 0);
        }
        assert_eq!(dedicated_shard_count(), 0);
        0
    }

    let sink = tempfile::NamedTempFile::new().unwrap();
    let req = Requirement {
        kind: GrantKind::Cores as u8,
        index: 0,
    };
    let name = View {
        data: b"c".as_ptr(),
        len: 1,
    };
    let config = OsConfig {
        root_limit: 1 << 20,
        stderr_fd: sink.as_raw_fd(),
        parameters: &req,
        parameters_len: 1,
        workers: 1,
        ..OsConfig::default()
    };
    let zero = OsConfig { cores: 1, ..config };
    // SAFETY: both configurations use the same pinned requirement and name.
    unsafe {
        assert_eq!(
            hirsel_core_os_run_with_units(&config, &name, ptr::null(), entry, true),
            NOT_STARTED
        );
        assert_eq!(
            hirsel_core_os_run_with_units(&zero, &name, ptr::null(), entry, true),
            0
        );
    }
    let stderr = std::fs::read_to_string(sink.path()).unwrap();
    assert!(
        stderr.contains("Cores") && stderr.contains("--grant Cores=N"),
        "{stderr}"
    );
}
