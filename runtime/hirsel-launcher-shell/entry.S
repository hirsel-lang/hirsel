// The symbols that the launcher tests link in place of the shell's entry.
.text
pool_address:
    .quad 0
entry_address:
    .quad 0

.globl hirsel_sigreturn
hirsel_sigreturn:
#ifdef __x86_64__
    mov $15, %eax
    syscall
#else
    mov x8, #139
    svc #0
.globl hirsel_affinity
hirsel_affinity:
    mov x2, x0
    mov x1, #128
    mov x0, #0
    mov x8, #123
    svc #0
    ret
#endif
.section .note.GNU-stack,"",@progbits

.section .rodata,"a",@progbits
.p2align 3
.ascii "HIRSEL-REL-TAG\0\1"
release_record_bytes:
    .zero 128
compiler_identity:
    .zero 32
.globl hirsel_launcher_abi
hirsel_launcher_abi:
    .ascii "HIRSEL_LSH_ABI03"
    .quad 1, 37, pool_address, entry_address, compiler_identity
    .quad hirsel_core_seal_run
    .quad hirsel_core_issue_run
    .quad hirsel_core_issue_test
    .quad hirsel_core_sample_time
    .quad hirsel_core_output_root
    .quad hirsel_core_open_fixture
    .quad hirsel_core_issue_test_fixture
    .quad hirsel_core_open_installed_file
    .quad hirsel_core_installed_dir_path
    .quad hirsel_core_issue_installed
    .quad hirsel_core_issue_libexec
    .quad hirsel_core_test_parallelism
    .quad hirsel_core_poll_ready
    .quad hirsel_core_open_readonly_dir
    .quad hirsel_core_stat_dir
    .quad hirsel_core_open_cache_root
    .quad hirsel_core_issue_piped
    .quad hirsel_core_write_staged_file
    .quad hirsel_core_registry_io
    .quad hirsel_core_release_file
    .quad hirsel_core_release_probe
    .quad hirsel_core_hybrid_share
    .quad hirsel_core_dir_view_create_executable
    .quad hirsel_core_dir_view_restrict
    .quad hirsel_core_dir_view_descend
    .quad hirsel_core_dir_view_replace_executable
    .quad hirsel_core_startup_image
    .quad hirsel_core_startup_named
    .quad hirsel_core_startup_slot
    .quad hirsel_core_startup_compiler
    .quad hirsel_core_startup_home
    .quad hirsel_core_startup_open
    .quad hirsel_core_startup_dir_metadata
    .quad hirsel_core_startup_file_metadata
    .quad hirsel_core_startup_inherit
    .quad hirsel_core_issue_test_rights
    .quad hirsel_core_open_test_space
