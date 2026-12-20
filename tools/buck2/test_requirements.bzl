"""Semantic CPU requirements of the surviving test harnesses."""

# These laws run the bare driver as a subprocess, whose context trust walk reaches `/` as a
# real operator's does, so they need an operator-owned fixture root and loopback isolation.
# In-process laws need neither: their walk stops at their own scratch root
# (crates/hirsel-cli-launcher/src/operator_cli/test_root.rs), so they run on the pool.
LAUNCHER_OPERATOR_ROOT_TEST_CASES = [
    "launcher::cli::tests::operator_quota_survives_catalog_restart",
    "launcher::spawn::tests::socket_activation_works_without_operator_listen_and_refuses_unlistened",
    "sealed_laws::secret_status_manifest_reconciliation",
]

OPERATOR_ROOT_TEST_CASES = LAUNCHER_OPERATOR_ROOT_TEST_CASES

HOST_TEST_BINARIES = []

# Split ordinary compiled test names. Dedicated cases keep their owners.
PARALLEL_TEST_SHARDS = {}

# File ring laws, and the shared-receive laws that compare io_uring with
# epoll, need native io_uring. The runtime laws also require a filesystem
# that supports durable O_DIRECT.
FILE_RING_TEST_CASES = {
    "hirsel-rt-reactor-unittest": [
        "reactor::uring::file::tests::idle_file_ring_drive_reports_blocked_cq_overflow",
        "reactor::uring::file::tests::idle_file_ring_drop_flushes_cq_overflow",
    ] + ["reactor::tests::shared_tests::" + case + "_on_each_backend" for case in [
        "a_busy_socket_does_not_starve_a_quiet_one",
        "a_lent_half_reports_its_progress_and_one_wake",
        "a_removed_socket_returns_its_buffers",
        "an_exhausted_buffer_ring_loses_and_reorders_nothing",
        "bounded_short_read_before_eof_delivers_end",
        "shared_detach_done_or_eof_returns_terminal_and_preserves_residual",
        "shared_detach_under_load_preserves_every_byte_and_rejoins",
    ]] + ["reactor::tests::shared_select_tests::" + case for case in [
        "a_selected_end_is_delivered_once_on_each_backend",
        "a_selected_take_reads_only_its_member_on_each_backend",
        "hints_are_complete_distinct_and_nonconsuming_on_each_backend",
        "hints_refuse_a_set_whose_ring_receive_runs_ahead",
        "post_scope_reclamation_and_reuse_at_256_idle_members_on_each_backend",
    ]],
    "hirsel-core-rt-unittest": [
        "host::host::linux::file_tests::file_issuer_writes_and_reaps",
        "host::host::linux::file_tests::tied_write_close_releases_flock_immediately",
    ],
}

# These laws create delegated systemd user scopes or measure their io.pressure.
USER_SCOPE_TEST_CASES = {
    "hirsel-compiler-unittest": [
        "tests::check_library_reply::a_new_revision_needs_its_own_root_and_authority_card",
        "tests::check_library_reply::check_library_worker_reply_matches_strict_reader",
        "tests::dependencies::offline_plan_matches_add_and_rejects_missing_warm_pin",
        "tests::dependencies::plan_dependencies_loads_std_from_kit_capture_and_dir_fallback",
        "tests::g22_check_library_boundary",
        "tests::pinned_worker::a_pinned_read_source_worker_over_its_memory_cap_is_a_memory_limit",
        "tests::pinned_worker::a_pinned_read_source_worker_serves_reads_confined",
        "tests::staged_input::cancelling_a_seated_library_check_disconnects_the_producer_and_releases_the_seat",
        "tests::staged_input::staged_receiver_checks_real_worker_facts_and_terminal_framing",
        "tests::worker_result_tests::dependency_proposal_from_hirsel",
        "tests::worker_result_tests::guest_producer_keeps_custody_and_output_cap",
        "tests::worker_result_tests::guest_compiles_against_the_pinned_export",
        "tests::worker_result_tests::guest_evaluate_worker_is_confined_to_its_inputs",
        "tests::worker_result_tests::framed_child_runs_with_designated_resources",
        "tests::worker_result_tests::prepare_app_from_hirsel",
    ],
    "hirsel-core-rt-test-compiler_input": ["library_input_queue_custody_and_hcl2"],
    "hirsel-rt-reactor-unittest": ["reactor::tests::iowait_tests::an_idle_reactor_blocked_in_a_cq_wait_is_not_iowait"],
}

# Cases a script gate runs with inputs the suite does not carry, by the gate
# that owns them. Ordinary shards exclude them; the gate script runs each by
# its exact name (tools/check_test_runners.py checks it names the case).
GATE_TEST_CASES = {}

# Only the listed laws need an installed compiler.
PLACE_INSTALL_CASES = {}

# Give these laws their own action on the pool.
POOL_TEST_CASES = {
    "hirsel-cli-launcher-unittest": [
        "launcher::pack_host::open_place_law::packed_open_place_serves_with_llvm_partitioned_module",
        "launcher::pack_host::open_place_law::packed_open_place_serves_with_store_authority_only",
        "launcher::pack_host::retirement_law::packed_retirement_reserves_headroom_before_runner_stage",
        "launcher::s1_assembly_laws::s1_launcher_single_executor_and_assembly_cache_law",
        "launcher::source_laws::publish_bounds_laws::cold_fleet_place_assembles_under_two_gib",
        "launcher::source_laws::publish_bounds_laws::dedicated_image_laws::cold_query_place_fits_64_mib_image",
        "launcher::source_laws::publish_bounds_laws::dedicated_image_laws::cold_web_place_fits_64_mib_image",
        "launcher::source_laws::publish_bounds_laws::dedicated_image_laws::cold_dedicated_image_over_limit_refuses_before_retention",
    ],
    "hirsel-core-rt-unittest": ["units::check::tests::" + case for case in [
        "busy_slot_deadline",
        "conn_flat_slot_reuse",
        "conn_helper_forward",
        "conn_release_race",
        "conn_seal_in_flight",
        "conn_slot_reuse",
        "conn_wait_serve",
        "connection_spin_yields_to_work",
        "injector_starved",
        "nobody_in_poller",
        "outside_end_wakes_waiter",
        "park_waits",
        "requeue_without_notification",
        "returnable_receive",
        "returnable_stack_reuse",
        "returnable_transfer",
        "stale_sleep_bound",
    ]],
}

PERF_TEST_CASES = {}

NAMESPACE_TEST_CASES = {}

# These laws exercise native Exec child spawning, subreaping, and dumpability
# checks on the host without bwrap loopback isolation.
NATIVE_EXEC_TEST_CASES = [
    "provider_tests::exec_supervisor_preserves_inputs_and_only_reaps_its_children",
    "provider_tests::exec_helper_releases_groups_on_caller_death",
    "provider_tests::exec_provider_tests::exec_provider_runs_in_place_and_uses_directional_pipes",
    "provider_tests::exec_provider_tests::exec_provider_refuses_post_launch_modification_replacement_and_symlink_swap",
    "provider_tests::exec_provider_tests::exec_provider_runs_system_shells_and_origin_tools",
    "provider_tests::exec_provider_tests::exec_install_tests::exec_installed_helper_runs_after_the_installation_moves",
] + [
    # `hirsel-native` runs each App composition from a sealed memfd, which bwrap's AppArmor profile refuses.
    "operator_cli::config::lower_law::" + case
    for case in [
        "desired_state_excludes_the_host_environment",
        "dev_class_lines_are_the_release_lines",
        "manifest_only_ceiling_uses_the_revalidated_bytes",
        "release_preserves_reviewed_files_and_empty_asset_roots",
        "settings_name_declared_places_and_the_host_target",
    ]
]

def host_case_target(suite, requirement, case):
    """A host-routed case's leaf: `<suite>-<requirement>.<case path with :: as .>`.

    Named by its case, not its list position, so a label (and a known-reds entry) keeps
    naming the same body when cases are added ahead of it.
    """
    return "{}-{}.{}".format(suite, requirement, case.replace("::", "."))

# These bodies use the real Linux OS Dir provider. Compile on the pool, execute
# only on the invoking host; each body executes the shared fail-loud precondition.
# The key is the owning test suite.
OPENAT2_TEST_CASES = {
    "hirsel-core-rt-unittest": [
        "entry_tests::c_entry_constructor_fills_main_order_with_u64_handles_and_copies_argv",
        "host::entry::startup_host_tests::dir_views::live_grants_preserve_dir_authority_and_deny_before_delivery",
        "host::os::directory_view_tests::independent_directory_rights_survive_only_authorized_descent",
        "host::os::directory_view_tests::linux::regular_capture_never_opens_a_terminal_for_data",
        "host::os::directory_view_tests::mode_failure_preserves_created_phase_and_never_unlinks_a_replacement",
        "host::os::directory_view_tests::pinned_parent_and_opaque_links_never_redirect_or_return_a_prefix",
        "host::os::directory_view_tests::regular_capture_binds_bytes_and_classification_before_a_name_swap",
        "host_file_tests::native_host_file_exit_paths_close_once_and_open_admits_nothing",
        "host_file_tests::run_stop_skips_host_file_cleanup_and_kernel_releases_the_descriptor",
        "host_ops_tests::every_host_op_routes_to_the_host_and_records_delivery",
        "provider_tests::files_deliver_committed_prefixes_and_all_open_modes",
        "host_file_tests::slot_ring_open_stat_and_close_need_no_helper",
        "host_file_tests::slot_ring_writes_report_progress_and_preserve_positioned_cursor",
        "host_file_tests::slot_ring_reads_preserve_prefix_cursor_and_errors",
        "host_file_tests::slot_ring_rename_mkdir_and_remove_need_no_helper",
        "host_file_tests::rename_dir_enforces_all_invariants",
        "host_file_tests::slot_ring_rename_dir_needs_no_helper",
        "host_file_tests::units_on_every_slot_share_one_provider_handle_table",
        "provider_tests::rule_provider_tests::cap7_temporary_dir_never_widens_its_parent_authority",
        "provider_tests::guarded_root_routes_real_os_calls_through_the_separate_host_stack",
        "provider_tests::locks_are_exclusive_idempotent_and_end_at_close",
        "host::host::linux::file_tests::provider_drop_releases_flock_with_a_live_duplicate",
        "host::operator_listener_tests::operator_listener_is_private",
        "provider_tests::paths_cannot_escape_grants_and_tree_drop_never_follows_links",
        "provider_tests::unix_endpoints_retain_authority_and_datagrams_commit_exactly_one_packet",
        "unix_join_tests::unix_stream_halves_never_rejoin",
        "unix_race_tests::unix_connect_cannot_be_redirected_by_a_racing_rename",
        "host_ops_tests::sleep_until_cancellation_is_cancelled_at_the_native_wait_boundary",
        "host_ops_tests::live_sleep_until_waits_on_host_clock_and_advances_wall",
        "host_ops_tests::already_reached_sleep_until_returns_at_once",
        "provider_tests::temp_basename_matches_the_completed_carrier_and_invalid_prefixes_do_not_create",
        "provider_tests::temp_collisions_retry_inside_issue_and_exhaustion_preserves_the_carrier",
        "provider_tests::rename_follows_each_sentence_of_core_md",
        "provider_s0_tests::s0_os_callbacks_by_identity_match_the_pointer_calls",
        "exec_slots_tests::exec_starts_a_child_while_the_program_holds_more_than_open_max_descriptors",
        "tape::run::tests::live_directory_operations_refuse_in_recording_and_replay",
        "tape::run::tests::panic_trace::recorded_panic_names_the_replay_truncation",
        "tape::tests::sync::every_s1_kind_recorded_on_the_os_replays_with_no_host",
        "tape::tests::sync::rename_dir_records_and_replays",
        "tape::tests::filesystem_observations_survive_removing_the_recorded_directory",
        "host::host::linux::file_tests::device_reader_reports_support_and_reads_unaligned_eof",
    ] + [case for case in NATIVE_EXEC_TEST_CASES if case.startswith("provider_tests::")],
    "hirsel-cli-launcher-unittest": LAUNCHER_OPERATOR_ROOT_TEST_CASES + [
        case for case in NATIVE_EXEC_TEST_CASES if case.startswith("operator_cli::")
    ],
}
