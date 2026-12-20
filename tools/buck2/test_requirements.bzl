"""Semantic CPU requirements of the surviving test harnesses."""

# These laws run the bare driver as a subprocess, whose context trust walk reaches `/` as a
# real operator's does, so they need an operator-owned fixture root and loopback isolation.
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
        "tests::worker_result_tests::guest_producer_keeps_custody_and_output_cap",
        "tests::worker_result_tests::guest_evaluate_worker_is_confined_to_its_inputs",
        "tests::worker_result_tests::framed_child_runs_with_designated_resources",
    ],
    "hirsel-rt-reactor-unittest": ["reactor::tests::iowait_tests::an_idle_reactor_blocked_in_a_cq_wait_is_not_iowait"],
}

# Cases a script gate runs with inputs the suite does not carry, by the gate
# that owns them. Ordinary shards exclude them; the gate script runs each by
# its exact name (tools/check_test_runners.py checks it names the case).
GATE_TEST_CASES = {}

# Only the listed laws need an installed compiler.
PLACE_INSTALL_CASES = {}

# Give these laws their own action on the pool.
POOL_TEST_CASES = {}

PERF_TEST_CASES = {}

NAMESPACE_TEST_CASES = {}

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
    "hirsel-cli-launcher-unittest": LAUNCHER_OPERATOR_ROOT_TEST_CASES,
}
