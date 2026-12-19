# Confined libexec/hirsel helper launcher and standalone toolchain boot.
# Included from prepared-run-x86_64.s so it shares checker_stat,
# prepared_fmt_proc_fd, and .text.exec_spawn (with PREPARED_RUN fd-8 handoff).

.section .bss.libexec_helper,"aw",@nobits
.align 8
prepared_initial_envp:
    .zero 8

.section .rodata.libexec_helper,"a",@progbits
.Lboot_self_exe:
    .asciz "/proc/self/exe"
.Lboot_toolchain:
    .asciz "/toolchain"
.Llibexec_prefix:
    .ascii "libexec/hirsel/"
.Lxdg_runtime_prefix:
    .ascii "XDG_RUNTIME_DIR="
.Lhirsel_runtime_suffix:
    .asciz "/hirsel"
.Ltmp_runtime_prefix:
    .ascii "/tmp/hirsel-"

.section .text.libexec_helper,"ax",@progbits
# Called once from _start before .Lmain (non-publication launcher only):
# 1. Save initial envp pointer for XDG_RUNTIME_DIR lookup in dev-control only.
# 2. Bind sibling <exe_dir>/toolchain onto fd 3 FIRST (even if the caller passed
#    an unrelated inherited fd 3, such as an open pipe during FD collision).
#    Only when <exe_dir>/toolchain does not exist (ENOENT) do we preserve an
#    already-open verified owned directory on fd 3, or fall back to <exe_dir>
#    for managed generations whose toolchain files sit beside the binary.
# rdi = argc, rsi = argv.
.globl prepared_boot_toolchain
.hidden prepared_boot_toolchain
.type prepared_boot_toolchain,@function
prepared_boot_toolchain:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 4224
    # 1. Save envp = &argv[argc + 1].
    lea rax, [rsi + rdi * 8 + 8]
    mov [rip + prepared_initial_envp], rax
    # 2. Resolve /proc/self/exe to find sibling toolchain directory.
    lea rdi, [rip + .Lboot_self_exe]
    mov rsi, rsp
    mov edx, 4096
    mov eax, 89                          # readlink
    syscall
    test rax, rax
    jle .Lbt_done
    cmp rax, 4096
    jae .Lbt_done
    cmp byte ptr [rsp], '/'
    jne .Lbt_done
    mov r12, rax
.Lbt_find_slash:
    dec r12
    jz .Lbt_done
    cmp byte ptr [rsp + r12], '/'
    jne .Lbt_find_slash
    # 3. Try <exe_dir>/toolchain first (overriding any unrelated inherited fd 3).
    mov r13, -1
    lea rax, [r12 + 11]
    cmp rax, 4096
    ja .Lbt_check_existing_fd3
    lea rdi, [rsp + r12]
    lea rsi, [rip + .Lboot_toolchain]
    mov ecx, 11
    rep movsb
    lea rdx, [rsp + 4096]
    mov qword ptr [rdx], 0x90000         # O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x06       # RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS
    mov rdi, -100
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                         # openat2
    syscall
    test rax, rax
    jns .Lbt_opened
    cmp rax, -2                          # ENOENT
    jne .Lbt_done
.Lbt_check_existing_fd3:
    # 4. No sibling toolchain/ dir: preserve fd 3 if already a verified owned directory.
    mov edi, 3
    lea rsi, [rsp + 4120]
    call checker_stat
    test rax, rax
    jnz .Lbt_try_exe_dir
    mov eax, dword ptr [rsp + 4120 + 24]
    mov edx, eax
    and edx, 0xf000
    cmp edx, 0x4000                      # S_IFDIR
    jne .Lbt_try_exe_dir
    test eax, 0022                       # no group/other write
    jnz .Lbt_try_exe_dir
    mov rax, [rsp + 4120 + 32]
    cmp rax, [rsp + 4120 + 40]           # uid == euid
    je .Lbt_done
.Lbt_try_exe_dir:
    # 5. Fallback for managed generations where toolchain files live beside the binary.
    mov byte ptr [rsp + r12], 0
    lea rdx, [rsp + 4096]
    mov qword ptr [rdx], 0x90000
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x06
    mov rdi, -100
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Lbt_done
.Lbt_opened:
    mov r13, rax
    mov edi, r13d
    lea rsi, [rsp + 4120]
    call checker_stat
    test rax, rax
    jnz .Lbt_close
    mov eax, dword ptr [rsp + 4120 + 24]
    mov edx, eax
    and edx, 0xf000
    cmp edx, 0x4000                      # S_IFDIR
    jne .Lbt_close
    test eax, 0022                       # no group/other write
    jnz .Lbt_close
    mov rax, [rsp + 4120 + 32]
    cmp rax, [rsp + 4120 + 40]           # uid == euid
    jne .Lbt_close
    cmp r13, 3
    je .Lbt_clear_cloexec
    mov edi, r13d
    mov esi, 3
    mov eax, 33                          # dup2 (clears FD_CLOEXEC on fd 3)
    syscall
    jmp .Lbt_close
.Lbt_clear_cloexec:
    mov edi, 3
    mov esi, 2                           # F_SETFD
    xor edx, edx
    mov eax, 72
    syscall
    jmp .Lbt_done
.Lbt_close:
    mov edi, r13d
    mov eax, 3
    syscall
.Lbt_done:
    add rsp, 4224
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    ret
.size prepared_boot_toolchain, .-prepared_boot_toolchain

# Re-verify a hashed libexec/hirsel/<name> helper fd beneath base Dir and launch
# it via .text.exec_spawn with empty_env.
# rdi = params[64]: [0]=exe_fd, [8]=base_dir, [16]=workspace_dir, [24]=specs,
#                   [32]=exe_dev, [40]=exe_ino, [48]=exe_size, [56]=flags.
#   specs: List[Bytes] = [rel, target_dir, argv0, argv1, ...] (NUL-terminated).
#   flags: 0 = plain confined helper (e.g. place-starter),
#          1 = dev-control (optional target_dir chdir + verified runtime dir on fd 8),
#          2 = plain helper whose stdout is captured and discarded (e.g. con-leche).
# rsi = sret (Result[Proc, ExecError]).
.globl prepared_issue_libexec
.hidden prepared_issue_libexec
.type prepared_issue_libexec,@function
prepared_issue_libexec:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 8704
    mov r12, rdi
    mov r13, rsi
    mov qword ptr [r13], 1
    mov qword ptr [r13 + 8], 0
    mov qword ptr [r13 + 16], 0
    mov qword ptr [rsp + 168], -1        # owned chdir_fd (-1 = none)
    mov qword ptr [rsp + 176], 0         # owned runtime_fd (0 = none)
    mov r14, [r12]                       # exe_fd
    cmp r14, 3
    jb .Lil_done
    mov rax, [r12 + 56]                  # flags
    cmp rax, 2
    ja .Lil_cleanup
    # 1. Validate specs: len >= 3, specs[0] == "libexec/hirsel/<[a-z0-9_-]+>\0".
    mov rax, [r12 + 24]                  # specs: *List[Bytes]
    cmp qword ptr [rax + 8], 3
    jb .Lil_cleanup
    mov rbx, [rax]                       # specs.data
    mov rax, [rbx]                       # specs[0]: *Bytes
    mov rdx, [rax]                       # rel_ptr
    mov rcx, [rax + 8]                   # rel_len (includes trailing NUL)
    cmp rcx, 17
    jb .Lil_cleanup
    cmp rcx, 80
    ja .Lil_cleanup
    cmp byte ptr [rdx + rcx - 1], 0
    jne .Lil_cleanup
    mov [rsp + 184], rdx                 # save rel_ptr
    mov rdi, rdx
    lea rsi, [rip + .Llibexec_prefix]
    mov r8, rcx
    mov ecx, 15
    repe cmpsb
    jne .Lil_cleanup
    sub r8, 16                           # name bytes (excluding prefix and NUL)
    xor ecx, ecx
.Lil_check_name:
    movzx eax, byte ptr [rdi + rcx]
    cmp al, 'a'
    jb .Lil_check_digit
    cmp al, 'z'
    jbe .Lil_name_ok
.Lil_check_digit:
    cmp al, '0'
    jb .Lil_check_dash
    cmp al, '9'
    jbe .Lil_name_ok
.Lil_check_dash:
    cmp al, '-'
    je .Lil_name_ok
    cmp al, '_'
    jne .Lil_cleanup
.Lil_name_ok:
    inc rcx
    cmp rcx, r8
    jb .Lil_check_name
    # 2. Re-stat exe_fd: dev, ino, nlink==1, uid==euid, S_IFREG, mode 05xx & ~0022, exact size.
    mov edi, r14d
    lea rsi, [rsp + 192]
    call checker_stat
    test rax, rax
    jnz .Lil_cleanup
    mov rax, [rsp + 192]
    cmp rax, [r12 + 32]
    jne .Lil_cleanup
    mov rax, [rsp + 192 + 8]
    cmp rax, [r12 + 40]
    jne .Lil_cleanup
    cmp qword ptr [rsp + 192 + 16], 1
    jne .Lil_cleanup
    mov rax, [rsp + 192 + 32]
    cmp rax, [rsp + 192 + 40]
    jne .Lil_cleanup
    mov eax, dword ptr [rsp + 192 + 24]
    mov edx, eax
    and edx, 0xf000
    cmp edx, 0x8000                      # S_IFREG
    jne .Lil_cleanup
    test eax, 0022                       # no group/other write
    jnz .Lil_cleanup
    and eax, 0500
    cmp eax, 0500                        # owner r-x
    jne .Lil_cleanup
    mov edi, r14d
    xor esi, esi
    mov edx, 2                           # SEEK_END
    mov eax, 8                           # lseek
    syscall
    cmp rax, [r12 + 48]
    jne .Lil_cleanup
    # 3. Re-open base/<rel> with RESOLVE_BENEATH|NO_SYMLINKS|NO_MAGICLINKS -> same dev/ino.
    lea rdx, [rsp + 288]
    mov qword ptr [rdx], 0x2a0000        # O_PATH | O_NOFOLLOW | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x0e
    mov edi, [r12 + 8]
    mov rsi, [rsp + 184]
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Lil_cleanup
    mov rbx, rax
    mov edi, ebx
    lea rsi, [rsp + 240]
    call checker_stat
    mov edi, ebx
    mov rbx, rax
    mov eax, 3
    syscall
    test rbx, rbx
    jnz .Lil_cleanup
    mov rax, [rsp + 240]
    cmp rax, [r12 + 32]
    jne .Lil_cleanup
    mov rax, [rsp + 240 + 8]
    cmp rax, [r12 + 40]
    jne .Lil_cleanup
    # 4. Resolve /proc/self/fd/<exe_fd> and confirm live non-symlink path -> same dev/ino.
    mov edi, r14d
    lea rsi, [rsp + 312]
    call prepared_fmt_proc_fd
    mov rdi, -100
    lea rsi, [rsp + 312]
    lea rdx, [rsp + 352]
    mov r10d, 4096
    mov eax, 267                         # readlinkat
    syscall
    test rax, rax
    jle .Lil_cleanup
    cmp rax, 4096
    jae .Lil_cleanup
    mov r15, rax
    cmp byte ptr [rsp + 352], '/'
    jne .Lil_cleanup
    mov byte ptr [rsp + 352 + r15], 0
    lea rdx, [rsp + 288]
    mov qword ptr [rdx], 0x2a0000
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x06
    mov rdi, -100
    lea rsi, [rsp + 352]
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Lil_cleanup
    mov rbx, rax
    mov edi, ebx
    lea rsi, [rsp + 240]
    call checker_stat
    mov edi, ebx
    mov rbx, rax
    mov eax, 3
    syscall
    test rbx, rbx
    jnz .Lil_cleanup
    mov rax, [rsp + 240]
    cmp rax, [r12 + 32]
    jne .Lil_cleanup
    mov rax, [rsp + 240 + 8]
    cmp rax, [r12 + 40]
    jne .Lil_cleanup
    # 5. Resolve target chdir fd (specs[1]). Non-empty allowed only for flags == 1.
    mov rax, [r12 + 24]
    mov rbx, [rax]
    mov rax, [rbx + 8]                   # specs[1]: *Bytes
    mov rsi, [rax]                       # target_dir ptr
    mov rcx, [rax + 8]                   # target_dir len (includes NUL)
    test rcx, rcx
    jz .Lil_cleanup
    cmp byte ptr [rsi + rcx - 1], 0
    jne .Lil_cleanup
    cmp rcx, 1
    je .Lil_after_chdir
    cmp qword ptr [r12 + 56], 1
    jne .Lil_cleanup
    mov edi, [r12 + 16]                  # workspace_dir
    mov edx, 0x90000                     # O_RDONLY | O_DIRECTORY | O_CLOEXEC
    xor r10d, r10d
    mov eax, 257                         # openat
    syscall
    test rax, rax
    js .Lil_errno
    mov [rsp + 168], rax
.Lil_after_chdir:
    # 6. If flags == 1 (dev-control), open & verify runtime socket directory for fd 8.
    cmp qword ptr [r12 + 56], 1
    jne .Lil_spawn
    mov rbx, [rip + prepared_initial_envp]
    test rbx, rbx
    jz .Lil_fallback_runtime
.Lil_env_loop:
    mov rdx, [rbx]
    test rdx, rdx
    jz .Lil_fallback_runtime
    add rbx, 8
    mov rdi, rdx
    lea rsi, [rip + .Lxdg_runtime_prefix]
    mov ecx, 16
    repe cmpsb
    jne .Lil_env_loop
    # Found XDG_RUNTIME_DIR=<rdi>; must be absolute, 1..3800 bytes, no control chars.
    cmp byte ptr [rdi], '/'
    jne .Lil_fallback_runtime
    xor ecx, ecx
.Lil_xdg_len:
    movzx eax, byte ptr [rdi + rcx]
    test al, al
    jz .Lil_xdg_checked
    cmp al, 0x20
    jb .Lil_fallback_runtime
    cmp al, 0x7f
    je .Lil_fallback_runtime
    inc rcx
    cmp rcx, 3800
    ja .Lil_fallback_runtime
    jmp .Lil_xdg_len
.Lil_xdg_checked:
    test rcx, rcx
    jz .Lil_fallback_runtime
    mov rsi, rdi
    lea rdi, [rsp + 4448]
    rep movsb
    lea rsi, [rip + .Lhirsel_runtime_suffix]
    mov ecx, 8                           # "/hirsel\0"
    rep movsb
    jmp .Lil_open_runtime
.Lil_fallback_runtime:
    lea rdi, [rsp + 4448]
    lea rsi, [rip + .Ltmp_runtime_prefix]
    mov ecx, 12                          # "/tmp/hirsel-"
    rep movsb
    mov r15, rdi
    mov eax, 107                         # geteuid
    syscall
    # Format unsigned rax into [rsp + 8544] reversed, then copy to r15.
    lea rcx, [rsp + 8544]
    mov r8, rcx
    mov r9d, 10
.Lil_uid_digits:
    xor edx, edx
    div r9
    add dl, '0'
    mov [rcx], dl
    inc rcx
    test rax, rax
    jnz .Lil_uid_digits
.Lil_uid_copy:
    dec rcx
    mov al, [rcx]
    mov [r15], al
    inc r15
    cmp rcx, r8
    jne .Lil_uid_copy
    mov byte ptr [r15], 0
.Lil_open_runtime:
    lea rdi, [rsp + 4448]
    mov esi, 0700
    mov eax, 83                          # mkdir (ignore EEXIST; openat2+stat enforces all invariants)
    syscall
    lea rdx, [rsp + 288]
    mov qword ptr [rdx], 0x90000         # O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x06       # RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS
    mov rdi, -100
    lea rsi, [rsp + 4448]
    mov r10d, 24
    mov eax, 437                         # openat2
    syscall
    test rax, rax
    js .Lil_errno
    cmp rax, 3
    jae .Lil_rt_fd_ok
    mov rbx, rax
    mov edi, ebx
    mov esi, 1030                        # F_DUPFD_CLOEXEC
    mov edx, 3
    mov eax, 72
    syscall
    mov edi, ebx
    mov rbx, rax
    mov eax, 3
    syscall
    mov rax, rbx
    test rax, rax
    js .Lil_errno
.Lil_rt_fd_ok:
    mov [rsp + 176], rax
    mov edi, eax
    lea rsi, [rsp + 240]
    call checker_stat
    test rax, rax
    jnz .Lil_runtime_denied
    mov eax, dword ptr [rsp + 240 + 24]
    mov edx, eax
    and edx, 0xf000
    cmp edx, 0x4000                      # S_IFDIR
    jne .Lil_runtime_denied
    test eax, 0077                       # owner-only 0700
    jnz .Lil_runtime_denied
    mov rax, [rsp + 240 + 32]
    cmp rax, [rsp + 240 + 40]            # uid == euid
    jne .Lil_runtime_denied
.Lil_spawn:
    # 7. Build child_argv = specs[2..] and invoke .text.exec_spawn.
    mov rax, [r12 + 24]                  # specs: *List[Bytes]
    mov rdx, [rax]
    add rdx, 16                          # &specs[2]
    mov rcx, [rax + 8]
    sub rcx, 2                           # specs.len - 2
    mov [rsp + 144], rdx
    mov [rsp + 152], rcx
    mov [rsp + 160], rcx
    mov rdi, rsp
    xor eax, eax
    mov ecx, 18                          # zero 0..143 (params + empty_env + result)
    rep stosq
    mov [rsp], r14                       # exe_fd
    mov rax, [rsp + 168]
    test rax, rax
    jns .Lil_use_chdir
    mov eax, [r12 + 16]                  # workspace_dir
.Lil_use_chdir:
    mov [rsp + 8], rax
    lea rax, [rsp + 144]
    mov [rsp + 16], rax                  # &child_argv
    lea rax, [rsp + 64]
    mov [rsp + 24], rax                  # &empty_env
    mov rax, [rsp + 176]
    mov [rsp + 56], rax                  # runtime_fd -> fd 8 (or 0 for none)
    cmp qword ptr [r12 + 56], 2
    jne .Lil_stdout_set
    mov qword ptr [rsp + 40], 1          # stdout mode: private memfd
.Lil_stdout_set:
    mov rdi, rsp
    lea rsi, [rsp + 96]
    call .text.exec_spawn
    cmp qword ptr [rsp + 96], 0
    jne .Lil_spawn_err
    mov qword ptr [r13], 0
    mov rax, [rsp + 112]
    mov [r13 + 8], rax
    cmp qword ptr [rsp + 136], 1         # delivered stdout memfd: discard it
    jne .Lil_cleanup
    mov edi, [rsp + 144]
    mov eax, 3
    syscall
    jmp .Lil_cleanup
.Lil_spawn_err:
    mov rax, [rsp + 104]
    mov [r13 + 8], rax
    mov rax, [rsp + 112]
    mov [r13 + 16], rax
    jmp .Lil_cleanup
.Lil_runtime_denied:
    mov rax, -13
.Lil_errno:
    neg rax
    mov qword ptr [r13], 1
    mov qword ptr [r13 + 8], 3
    mov [r13 + 16], rax
.Lil_cleanup:
    mov edi, r14d
    mov eax, 3
    syscall
    mov rax, [rsp + 168]
    test rax, rax
    js .Lil_close_rt
    mov edi, eax
    mov eax, 3
    syscall
.Lil_close_rt:
    mov rax, [rsp + 176]
    test rax, rax
    jz .Lil_done
    mov edi, eax
    mov eax, 3
    syscall
.Lil_done:
    add rsp, 8704
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_issue_libexec, .-prepared_issue_libexec
