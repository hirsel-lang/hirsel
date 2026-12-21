#ifdef __APPLE__
#define SYM(name) _##name
#define DATA_SECTION .section __DATA,__const
#else
#define SYM(name) name
#define DATA_SECTION .section .rodata,"a",@progbits
#endif
.text
#ifndef HARNESS
#ifdef HIRSEL_ARM64_MAIN
.globl main
main:
    stp x0, x1, [sp, #-16]!
    mov x0, x2
#elif defined(HIRSEL_ARCHIVE)
.globl main
main:
    push %rdi
    push %rsi
    sub $8, %rsp
    mov %rdx, %rdi
#else
.globl SYM(_start)
SYM(_start):
#ifdef __x86_64__
    mov (%rsp), %rdi
    lea 16(%rsp,%rdi,8), %rdi
#endif
#endif
#ifdef __x86_64__
    lea release_record_bytes(%rip), %rsi
    lea compiler_identity(%rip), %rdx
#ifdef HIRSEL_ARCHIVE
    cmpq $0, worker_mode(%rip)
    je .Lboot
    xor %esi, %esi
.Lboot:
#endif
    call hirsel_core_boot
#ifdef HIRSEL_ARCHIVE
    mov 16(%rsp), %edi
    mov 8(%rsp), %rsi
#else
    mov (%rsp), %edi
    lea 8(%rsp), %rsi
    sub $16, %rsp
#endif
    mov %rsi, %r12
    .byte 0x48, 0xbb
pool_address:
    .quad 0
    .byte 0xe9
entry_address:
    .long 0
    ud2
#else
#ifdef __APPLE__
    adrp x1, release_record_bytes@PAGE
    add x1, x1, release_record_bytes@PAGEOFF
    adrp x2, compiler_identity@PAGE
    add x2, x2, compiler_identity@PAGEOFF
#else
    adrp x1, release_record_bytes
    add x1, x1, :lo12:release_record_bytes
    adrp x2, compiler_identity
    add x2, x2, :lo12:compiler_identity
#endif
#ifndef HIRSEL_ARM64_MAIN
    ldr x0, [sp]
    add x0, sp, x0, lsl #3
    add x0, x0, #16
#endif
    bl SYM(hirsel_core_boot)
#ifdef HIRSEL_ARM64_MAIN
    ldp x0, x1, [sp], #16
#else
    ldr x0, [sp]
    add x1, sp, #8
#endif
    ldr x19, pool_address
    ldr x16, entry_address
    br x16
    .p2align 3
pool_address:
    .quad 0
entry_address:
    .quad 0
#endif
#else
pool_address:
    .quad 0
entry_address:
    .quad 0
#endif

#ifndef __APPLE__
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
#endif

DATA_SECTION
.p2align 3
#if defined(__x86_64__) && defined(HIRSEL_ARCHIVE)
    .ascii "HIRSEL_R1BUILD01"
worker_mode:
    .quad 0
#endif
.ascii "HIRSEL-REL-TAG\0\1"
release_record_bytes:
    .zero 128
compiler_identity:
    .zero 32
.globl SYM(hirsel_launcher_abi)
SYM(hirsel_launcher_abi):
    .ascii "HIRSEL_LSH_ABI03"
    .quad 1, 36, pool_address, entry_address, compiler_identity
    .quad SYM(hirsel_core_seal_run)
    .quad SYM(hirsel_core_issue_run)
    .quad SYM(hirsel_core_issue_test)
    .quad SYM(hirsel_core_sample_time)
    .quad SYM(hirsel_core_output_root)
    .quad SYM(hirsel_core_open_fixture)
    .quad SYM(hirsel_core_issue_test_fixture)
    .quad SYM(hirsel_core_open_installed_file)
    .quad SYM(hirsel_core_installed_dir_path)
    .quad SYM(hirsel_core_issue_installed)
    .quad SYM(hirsel_core_issue_libexec)
    .quad SYM(hirsel_core_test_parallelism)
    .quad SYM(hirsel_core_poll_ready)
    .quad SYM(hirsel_core_open_readonly_dir)
    .quad SYM(hirsel_core_stat_dir)
    .quad SYM(hirsel_core_open_cache_root)
    .quad SYM(hirsel_core_issue_piped)
    .quad SYM(hirsel_core_write_staged_file)
    .quad SYM(hirsel_core_registry_io)
    .quad SYM(hirsel_core_release_file)
    .quad SYM(hirsel_core_release_probe)
    .quad SYM(hirsel_core_hybrid_share)
    .quad SYM(hirsel_core_dir_view_create_executable)
    .quad SYM(hirsel_core_dir_view_restrict)
    .quad SYM(hirsel_core_dir_view_descend)
    .quad SYM(hirsel_core_dir_view_replace_executable)
    .quad SYM(hirsel_core_startup_image)
    .quad SYM(hirsel_core_startup_named)
    .quad SYM(hirsel_core_startup_slot)
    .quad SYM(hirsel_core_startup_compiler)
    .quad SYM(hirsel_core_startup_home)
    .quad SYM(hirsel_core_startup_open)
    .quad SYM(hirsel_core_startup_dir_metadata)
    .quad SYM(hirsel_core_startup_file_metadata)
    .quad SYM(hirsel_core_startup_inherit)
    .quad SYM(hirsel_core_issue_test_rights)
