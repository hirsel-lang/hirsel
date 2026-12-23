// Direct passes two list headers and an element stride. Return (equal, fault).
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    ldp x3, x4, [x1]
    ldp x0, x1, [x0]
    cmp x1, x4
    b.ne 1f
    mul x1, x1, x2
    mov x2, x3
    mov x3, x1
    compare
    tst w0, #255
    cset x0, eq
    b 2f
1:
    mov x0, #0
2:
    mov x1, #0
    ldp x29, x30, [sp], #16
    ret

.macro launcher_slots
    slot seal_run
    slot issue_run
    slot issue_test
    slot sample_time
    slot output_root
    slot open_fixture
    slot issue_test_fixture
    slot open_installed_file
    slot installed_dir_path
    slot issue_installed
    slot issue_libexec
    slot test_parallelism
    slot poll_ready
    slot open_readonly_dir
    slot stat_dir
    slot open_cache_root
    slot issue_piped
    slot write_staged_file
    slot registry_io
    slot release_file
    slot release_probe
    slot hybrid_share
    slot dir_view_create_executable
    slot dir_view_restrict
    slot dir_view_descend
    slot dir_view_replace_executable
    slot startup_image
    slot startup_named
    slot startup_slot
    slot startup_compiler
    slot startup_home
    slot startup_open
    slot startup_dir_metadata
    slot startup_file_metadata
    slot startup_inherit
    slot issue_test_rights
    slot open_test_space
.endm
