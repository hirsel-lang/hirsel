# Private entry only. Reuse the native child setup, pidfd, wait and group cleanup.
.set PREPARED_RUN, 1
.include "linux-x86_64.s"

.section .text.prepared_run,"ax",@progbits
.hidden checker_stat

# Borrow the fresh response from the pinned driver. Return an owned
# close-on-exec HostFile and the identity observed after sealing it.
.globl prepared_seal_run
.hidden prepared_seal_run
.type prepared_seal_run,@function
prepared_seal_run:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 64
    mov r12, rsi
    mov rdi, [rdi]
    mov r13, [rdi]
    mov r14, [rdi + 8]
    cmp r14, 64
    jb .Lseal_refuse
    cmp dword ptr [r13], 0x464c457f
    jne .Lseal_refuse
    cmp word ptr [r13 + 4], 0x102
    jne .Lseal_refuse
    cmp dword ptr [r13 + 16], 0x3e0003
    jne .Lseal_refuse
    mov dword ptr [rsp], 0x6e7572
    mov rdi, rsp
    mov esi, 19                    # MFD_EXEC | MFD_ALLOW_SEALING | MFD_CLOEXEC
    mov eax, 319
    syscall
    test rax, rax
    js .Lseal_refuse
    mov ebx, eax
    cmp eax, 3
    jb .Lseal_close
    xor r15d, r15d
.Lseal_write:
    mov edi, ebx
    lea rsi, [r13 + r15]
    mov rdx, r14
    sub rdx, r15
    mov eax, 1
    syscall
    cmp rax, -4
    je .Lseal_write
    test rax, rax
    jle .Lseal_close
    add r15, rax
    cmp r15, r14
    jb .Lseal_write
    mov edi, ebx
    mov esi, 1033                  # F_ADD_SEALS
    mov edx, 0x2f                  # EXEC | WRITE | GROW | SHRINK | SEAL
    mov eax, 72
    syscall
    test rax, rax
    jnz .Lseal_close
    mov edi, ebx
    xor esi, esi
    mov edx, 2                     # SEEK_END
    mov eax, 8
    syscall
    cmp rax, r14
    jne .Lseal_close
    xor edi, edi
    mov rsi, r14
    mov edx, 1
    mov r10d, 2
    mov r8d, ebx
    xor r9d, r9d
    mov eax, 9
    syscall
    test rax, rax
    js .Lseal_close
    mov rdi, rax
    mov rsi, r13
    mov rcx, r14
    repe cmpsb
    setne r15b
    mov rdi, rax
    mov rsi, r14
    mov eax, 11
    syscall
    test rax, rax
    jnz .Lseal_close
    test r15b, r15b
    jnz .Lseal_close
    mov edi, ebx
    mov rsi, rsp
    call checker_stat
    test rax, rax
    jnz .Lseal_close
    mov qword ptr [r12], 0
    mov [r12 + 8], rbx
    mov rax, [rsp]
    mov [r12 + 16], rax
    mov rax, [rsp + 8]
    mov [r12 + 24], rax
    jmp .Lseal_done
.Lseal_close:
    mov edi, ebx
    mov eax, 3
    syscall
.Lseal_refuse:
    mov qword ptr [r12], 1
    mov qword ptr [r12 + 8], 0
    mov qword ptr [r12 + 16], 0
    mov qword ptr [r12 + 24], 0
.Lseal_done:
    add rsp, 64
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_seal_run, .-prepared_seal_run

# Open an explicitly supplied read-only test fixture directory once without following symlinks
# or magic links, and return its owned O_PATH fd with (dev, ino) verified as S_IFDIR.
.globl prepared_open_fixture
.hidden prepared_open_fixture
.type prepared_open_fixture,@function
prepared_open_fixture:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 4192
    mov r12, rsi
    mov r13, [rdi]
    mov r14, [rdi + 8]
    test r14, r14
    jz .Lof_denied
    cmp r14, 4096
    jae .Lof_nametoolong
    xor ecx, ecx
.Lof_copy:
    movzx eax, byte ptr [r13 + rcx]
    test eax, eax
    jz .Lof_denied
    mov byte ptr [rsp + rcx], al
    inc rcx
    cmp rcx, r14
    jb .Lof_copy
    mov byte ptr [rsp + r14], 0
    lea rdx, [rsp + 4096]
    mov qword ptr [rdx], 0x2b0000     # O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x06    # RESOLVE_NO_MAGICLINKS | RESOLVE_NO_SYMLINKS
    mov rdi, -100                     # AT_FDCWD
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                      # openat2
    syscall
    test rax, rax
    js .Lof_err
    mov rbx, rax
    cmp rax, 3
    jb .Lof_close_denied
    mov edi, ebx
    lea rsi, [rsp + 4120]
    call checker_stat
    test rax, rax
    jnz .Lof_close_denied
    mov eax, dword ptr [rsp + 4120 + 24]
    and eax, 0xf000
    cmp eax, 0x4000                   # S_IFDIR
    jne .Lof_close_notdir
    mov qword ptr [r12], 0
    mov [r12 + 8], rbx
    mov rax, [rsp + 4120]
    mov [r12 + 16], rax
    mov rax, [rsp + 4120 + 8]
    mov [r12 + 24], rax
    jmp .Lof_done
.Lof_close_notdir:
    mov edi, ebx
    mov eax, 3
    syscall
    mov rax, -20
    jmp .Lof_err
.Lof_close_denied:
    mov edi, ebx
    mov eax, 3
    syscall
.Lof_denied:
    mov rax, -13
    jmp .Lof_err
.Lof_nametoolong:
    mov rax, -36
.Lof_err:
    neg rax
    mov qword ptr [r12], 1
    mov qword ptr [r12 + 16], 0
    mov qword ptr [r12 + 24], 0
    cmp rax, 2
    je .Lof_not_found
    cmp rax, 1
    je .Lof_err_denied
    cmp rax, 13
    je .Lof_err_denied
    cmp rax, 18
    je .Lof_err_denied
    cmp rax, 20
    je .Lof_err_denied
    cmp rax, 40
    je .Lof_err_denied
    cmp rax, 17
    je .Lof_err_exists
    cmp rax, 9
    je .Lof_err_closed
    cmp rax, 32
    je .Lof_err_closed
    cmp rax, 28
    je .Lof_err_nospace
    mov qword ptr [r12 + 8], 4
    mov [r12 + 16], rax
    jmp .Lof_done
.Lof_not_found:
    mov qword ptr [r12 + 8], 0
    jmp .Lof_done
.Lof_err_denied:
    mov qword ptr [r12 + 8], 1
    jmp .Lof_done
.Lof_err_exists:
    mov qword ptr [r12 + 8], 2
    jmp .Lof_done
.Lof_err_closed:
    mov qword ptr [r12 + 8], 3
    jmp .Lof_done
.Lof_err_nospace:
    mov qword ptr [r12 + 8], 5
.Lof_done:
    add rsp, 4192
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_open_fixture, .-prepared_open_fixture

# Take the file. The directory and terminated argument vector are borrowed
# from the same Prepared. Nothing in the environment is forwarded.
.globl prepared_issue_run
.hidden prepared_issue_run
.type prepared_issue_run,@function
prepared_issue_run:
    xor edx, edx
    jmp .Lissue
.globl prepared_issue_test
.hidden prepared_issue_test
prepared_issue_test:
    mov edx, 1
    jmp .Lissue
.globl prepared_issue_test_fixture
.hidden prepared_issue_test_fixture
prepared_issue_test_fixture:
    mov edx, 2
    jmp .Lissue
.globl prepared_issue_piped
.hidden prepared_issue_piped
prepared_issue_piped:
    mov edx, 3
.Lissue:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 208
    mov qword ptr [rsp + 192], -1
    mov r15, rdx
    mov r12, rdi
    mov r13, rsi
    mov qword ptr [r13], 1
    mov qword ptr [r13 + 8], 0
    mov qword ptr [r13 + 16], 0
    mov qword ptr [r13 + 24], 0
    mov r14, [r12]
    cmp r14, 3
    jb .Lissue_done
    mov edi, r14d
    mov rsi, rsp
    call checker_stat
    test rax, rax
    jnz .Lissue_close
    mov rax, [rsp]
    cmp rax, [r12 + 8]
    jne .Lissue_close
    mov rax, [rsp + 8]
    cmp rax, [r12 + 16]
    jne .Lissue_close
    cmp qword ptr [rsp + 16], 0
    jne .Lissue_close
    mov rax, [rsp + 32]
    cmp rax, [rsp + 40]
    jne .Lissue_close
    mov edi, r14d
    mov esi, 1034                  # F_GET_SEALS
    mov eax, 72
    syscall
    test rax, rax
    js .Lissue_close
    and eax, 0x2f
    cmp eax, 0x2f
    jne .Lissue_close
    xor ebx, ebx
    cmp r15, 3
    je .Lissue_make_stdin
    cmp r15, 2
    jne .Lissue_spawn
    mov rbx, [r12 + 40]
    cmp rbx, 3
    jb .Lissue_close
    mov edi, ebx
    mov rsi, rsp
    call checker_stat
    test rax, rax
    jnz .Lissue_close
    mov rax, [rsp]
    cmp rax, [r12 + 48]
    jne .Lissue_close
    mov rax, [rsp + 8]
    cmp rax, [r12 + 56]
    jne .Lissue_close
    mov eax, dword ptr [rsp + 24]
    and eax, 0xf000
    cmp eax, 0x4000                # S_IFDIR
    jne .Lissue_close
    jmp .Lissue_spawn
.Lissue_make_stdin:
    mov dword ptr [rsp], 0x00006e69 # "in\0\0"
    mov rdi, rsp
    mov esi, 9                     # MFD_CLOEXEC | MFD_NOEXEC_SEAL
    mov eax, 319
    syscall
    test rax, rax
    js .Lissue_close
    cmp rax, 3
    jb .Lissue_close_stdin_bad
    mov [rsp + 192], rax
    mov rcx, [r12 + 48]            # stdin_len
    test rcx, rcx
    jz .Lissue_stdin_seek
    xor r8d, r8d                   # offset
.Lissue_stdin_write:
    mov edi, [rsp + 192]
    mov rsi, [r12 + 40]
    add rsi, r8
    mov rdx, [r12 + 48]
    sub rdx, r8
    mov eax, 1                     # write
    syscall
    cmp rax, -4                    # EINTR
    je .Lissue_stdin_write
    test rax, rax
    jle .Lissue_close
    add r8, rax
    cmp r8, [r12 + 48]
    jb .Lissue_stdin_write
.Lissue_stdin_seek:
    mov edi, [rsp + 192]
    xor esi, esi
    xor edx, edx                   # SEEK_SET
    mov eax, 8                     # lseek
    syscall
    test rax, rax
    js .Lissue_close
    jmp .Lissue_spawn
.Lissue_close_stdin_bad:
    mov edi, eax
    mov eax, 3
    syscall
    jmp .Lissue_close
.Lissue_spawn:
    mov rdi, rsp
    xor eax, eax
    mov ecx, 24
    rep stosq
    mov rax, [rsp + 192]
    test rax, rax
    js .Lissue_no_stdin_fd
    mov [rsp + 32], rax
.Lissue_no_stdin_fd:
    test r15, r15
    setne al
    movzx eax, al
    mov [rsp + 40], rax
    mov [rsp + 48], rax
    mov [rsp], r14
    mov eax, [r12 + 24]
    mov [rsp + 8], rax
    mov rax, [r12 + 32]
    mov [rsp + 16], rax
    lea rax, [rsp + 64]
    mov [rsp + 24], rax
    mov [rsp + 56], rbx
    mov rdi, rsp
    lea rsi, [rsp + 96]
    call .text.exec_spawn
    cmp qword ptr [rsp + 96], 0
    jne .Lissue_error
    mov qword ptr [r13], 0
    mov rax, [rsp + 112]
    mov [r13 + 8], rax
    cmp qword ptr [rsp + 48], 0
    je .Lissue_close
    mov rcx, 0x100000000
    mov rax, [rsp + 144]
    or rax, rcx
    mov [r13 + 16], rax
    mov rax, [rsp + 160]
    or rax, rcx
    mov [r13 + 24], rax
    jmp .Lissue_close
.Lissue_error:
    mov rax, [rsp + 104]
    mov [r13 + 8], rax
    mov rax, [rsp + 112]
    mov [r13 + 16], rax
.Lissue_close:
    mov rax, [rsp + 192]
    test rax, rax
    js .Lissue_close_img
    mov edi, eax
    mov eax, 3
    syscall
.Lissue_close_img:
    mov edi, r14d
    mov eax, 3
    syscall
.Lissue_done:
    add rsp, 208
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_issue_run, .-prepared_issue_run

# Internal: copy strict relative path rdi[0..rsi) into rdx[0..4096) with NUL terminator.
# Rejects empty, >= 4096, NUL, leading/trailing/empty '/', '.' and '..' components.
# Returns rax = 0 ok, -13 denied, -36 nametoolong.
prepared_copy_relpath:
    test rsi, rsi
    jz .Lpr_rp_denied
    cmp rsi, 4096
    jae .Lpr_rp_long
    xor r10d, r10d
.Lpr_rp_loop:
    test rsi, rsi
    jz .Lpr_rp_end
    movzx eax, byte ptr [rdi]
    test eax, eax
    jz .Lpr_rp_denied
    mov byte ptr [rdx], al
    inc rdi
    inc rdx
    dec rsi
    cmp eax, 47
    je .Lpr_rp_slash
    cmp eax, 46
    jne .Lpr_rp_ord
    cmp r10d, 3
    je .Lpr_rp_loop
    inc r10d
    jmp .Lpr_rp_loop
.Lpr_rp_ord:
    mov r10d, 3
    jmp .Lpr_rp_loop
.Lpr_rp_slash:
    cmp r10d, 3
    jb .Lpr_rp_denied
    xor r10d, r10d
    jmp .Lpr_rp_loop
.Lpr_rp_end:
    cmp r10d, 3
    jb .Lpr_rp_denied
    mov byte ptr [rdx], 0
    xor eax, eax
    ret
.Lpr_rp_long:
    mov rax, -36
    ret
.Lpr_rp_denied:
    mov rax, -13
    ret

# Internal: format "/proc/self/fd/<edi>\0" into rsi (at least 40 bytes).
# Clobbers rax, rcx, rdx, r8, r9, rdi, rsi.
prepared_fmt_proc_fd:
    mov eax, edi
    mov r8, rsi
    mov r9, 0x65732f636f72702f     # "/proc/se"
    mov [r8], r9
    mov dword ptr [r8 + 8], 0x662f666c   # "lf/f"
    mov word ptr [r8 + 12], 0x2f64       # "d/"
    add r8, 14
    lea r9, [r8 + 16]
    xor ecx, ecx
.Lpr_fd_digits:
    xor edx, edx
    mov edi, 10
    div edi
    add dl, '0'
    dec r9
    mov byte ptr [r9], dl
    inc ecx
    test eax, eax
    jnz .Lpr_fd_digits
.Lpr_fd_copy:
    mov al, byte ptr [r9]
    mov byte ptr [r8], al
    inc r9
    inc r8
    dec ecx
    jnz .Lpr_fd_copy
    mov byte ptr [r8], 0
    ret

# Open an installed regular file beneath base Dir without following symlinks or magic links.
# Enforce S_IFREG | expected_mode, uid == euid, nlink == 1, and fd >= 3 with bit 32 (read) set.
# rdi = sret, rsi = base Dir, rdx = path Bytes, rcx = expected_mode (0..0777).
.globl prepared_open_installed_file
.hidden prepared_open_installed_file
.type prepared_open_installed_file,@function
prepared_open_installed_file:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 4192
    mov r12, rdi
    mov ebx, esi
    mov r15, rcx
    cmp r15, 0777
    ja .Loif_denied
    mov rdi, [rdx]
    mov rsi, [rdx + 8]
    mov rdx, rsp
    call prepared_copy_relpath
    test rax, rax
    js .Loif_err
    lea rdx, [rsp + 4096]
    mov qword ptr [rdx], 0xa0800         # O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x0e       # RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS
    mov edi, ebx
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                         # openat2
    syscall
    test rax, rax
    js .Loif_err
    mov r13, rax
    cmp r13, 3
    jae .Loif_stat
    mov edi, r13d
    mov esi, 1030                        # F_DUPFD_CLOEXEC
    mov edx, 3
    mov eax, 72
    syscall
    mov r14, rax
    mov edi, r13d
    mov eax, 3
    syscall
    test r14, r14
    js .Loif_dup_fail
    mov r13, r14
.Loif_stat:
    mov edi, r13d
    lea rsi, [rsp + 4120]
    call checker_stat
    test rax, rax
    jnz .Loif_close_denied
    mov rax, [rsp + 4120 + 32]           # st_uid
    cmp rax, [rsp + 4120 + 40]           # euid
    jne .Loif_close_denied
    cmp qword ptr [rsp + 4120 + 16], 1   # st_nlink == 1
    jne .Loif_close_denied
    mov eax, dword ptr [rsp + 4120 + 24] # st_mode
    and eax, 0xffff
    mov rdx, r15
    or rdx, 0x8000                       # S_IFREG | expected_mode
    cmp rax, rdx
    jne .Loif_close_denied
    mov qword ptr [r12], 0
    mov rcx, 0x100000000
    or r13, rcx
    mov [r12 + 8], r13
    mov rax, [rsp + 4120]
    mov [r12 + 16], rax
    mov rax, [rsp + 4120 + 8]
    mov [r12 + 24], rax
    jmp .Loif_done
.Loif_dup_fail:
    mov rax, r14
    jmp .Loif_err
.Loif_close_denied:
    mov edi, r13d
    mov eax, 3
    syscall
.Loif_denied:
    mov rax, -13
.Loif_err:
    neg rax
    mov qword ptr [r12], 1
    mov qword ptr [r12 + 16], 0
    mov qword ptr [r12 + 24], 0
    cmp rax, 2
    je .Loif_not_found
    cmp rax, 1
    je .Loif_err_denied
    cmp rax, 13
    je .Loif_err_denied
    cmp rax, 18
    je .Loif_err_denied
    cmp rax, 20
    je .Loif_err_denied
    cmp rax, 40
    je .Loif_err_denied
    mov qword ptr [r12 + 8], 4
    mov [r12 + 16], rax
    jmp .Loif_done
.Loif_not_found:
    mov qword ptr [r12 + 8], 0
    jmp .Loif_done
.Loif_err_denied:
    mov qword ptr [r12 + 8], 1
.Loif_done:
    add rsp, 4192
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_open_installed_file, .-prepared_open_installed_file

# Verify an installed directory beneath base Dir without symlinks, resolve its live
# canonical absolute path via /proc/self/fd/<fd>, re-verify that path with RESOLVE_NO_SYMLINKS,
# write the path into `out` and (dev, ino) into `ids`, and return byte length.
# The compiler passes `mut` params first after sret:
# rdi = sret, rsi = &mut out Bytes, rdx = &mut ids List[u64], rcx = base Dir, r8 = path Bytes.
.globl prepared_installed_dir_path
.hidden prepared_installed_dir_path
.type prepared_installed_dir_path,@function
prepared_installed_dir_path:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 8352
    mov r12, rdi
    mov r14, [rsi]
    mov r15, [rdx]
    mov ebx, ecx
    cmp qword ptr [r14 + 8], 4096
    jb .Lidp_denied
    cmp qword ptr [r15 + 8], 2
    jb .Lidp_denied
    mov rdi, [r8]
    mov rsi, [r8 + 8]
    mov rdx, rsp
    call prepared_copy_relpath
    test rax, rax
    js .Lidp_err
    lea rdx, [rsp + 8192]
    mov qword ptr [rdx], 0x2b0000        # O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x0e       # RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS
    mov edi, ebx
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                         # openat2
    syscall
    test rax, rax
    js .Lidp_err
    mov ebx, eax                         # dir_fd
    mov edi, ebx
    lea rsi, [rsp + 8216]                # stat1
    call checker_stat
    test rax, rax
    jnz .Lidp_close_denied
    mov eax, dword ptr [rsp + 8216 + 24]
    mov edx, eax
    and edx, 0xf000
    cmp edx, 0x4000                      # S_IFDIR
    jne .Lidp_close_denied
    test eax, 0022                       # no group/world write
    jnz .Lidp_close_denied
    mov rax, [rsp + 8216 + 32]           # st_uid
    cmp rax, [rsp + 8216 + 40]           # euid
    jne .Lidp_close_denied
    mov edi, ebx
    lea rsi, [rsp + 8312]                # proc_fd_str
    call prepared_fmt_proc_fd
    mov rdi, -100                        # AT_FDCWD
    lea rsi, [rsp + 8312]
    lea rdx, [rsp + 4096]                # link_buf
    mov r10d, 4096
    mov eax, 267                         # readlinkat
    syscall
    test rax, rax
    jle .Lidp_close_denied
    cmp rax, 4096
    jae .Lidp_close_denied
    mov r13, rax                         # path_len
    cmp byte ptr [rsp + 4096], '/'
    jne .Lidp_close_denied
    mov byte ptr [rsp + 4096 + r13], 0
    xor ecx, ecx
.Lidp_nul_scan:
    cmp byte ptr [rsp + 4096 + rcx], 0
    je .Lidp_close_denied
    inc rcx
    cmp rcx, r13
    jb .Lidp_nul_scan
    lea rdx, [rsp + 8192]
    mov qword ptr [rdx], 0x2b0000        # O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x06       # RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS
    mov rdi, -100
    lea rsi, [rsp + 4096]
    mov r10d, 24
    mov eax, 437                         # openat2
    syscall
    test rax, rax
    js .Lidp_close_denied
    mov rdi, rax
    push rax
    lea rsi, [rsp + 8 + 8264]            # stat2
    call checker_stat
    pop rdi
    push rax
    mov eax, 3
    syscall
    pop rax
    test rax, rax
    jnz .Lidp_close_denied
    mov rax, [rsp + 8264]
    cmp rax, [rsp + 8216]                # dev match
    jne .Lidp_close_denied
    mov rax, [rsp + 8264 + 8]
    cmp rax, [rsp + 8216 + 8]            # ino match
    jne .Lidp_close_denied
    mov edi, ebx
    mov eax, 3
    syscall
    mov rdi, [r14]
    lea rsi, [rsp + 4096]
    mov rcx, r13
    rep movsb
    mov rdx, [r15]
    mov rax, [rsp + 8216]
    mov [rdx], rax
    mov rax, [rsp + 8216 + 8]
    mov [rdx + 8], rax
    mov qword ptr [r12], 0
    mov [r12 + 8], r13
    mov qword ptr [r12 + 16], 0
    jmp .Lidp_done
.Lidp_close_denied:
    mov edi, ebx
    mov eax, 3
    syscall
.Lidp_denied:
    mov rax, -13
.Lidp_err:
    neg rax
    mov qword ptr [r12], 1
    mov qword ptr [r12 + 16], 0
    cmp rax, 2
    je .Lidp_not_found
    cmp rax, 1
    je .Lidp_err_denied
    cmp rax, 13
    je .Lidp_err_denied
    cmp rax, 18
    je .Lidp_err_denied
    cmp rax, 20
    je .Lidp_err_denied
    cmp rax, 40
    je .Lidp_err_denied
    mov qword ptr [r12 + 8], 4
    mov [r12 + 16], rax
    jmp .Lidp_done
.Lidp_not_found:
    mov qword ptr [r12 + 8], 0
    jmp .Lidp_done
.Lidp_err_denied:
    mov qword ptr [r12 + 8], 1
.Lidp_done:
    add rsp, 8352
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_installed_dir_path, .-prepared_installed_dir_path

.section .rodata.prepared_lsp,"a",@progbits
.Llsp_rel:
    .asciz "lsp/hirsel-lsp"
.Llsp_name:
    .ascii "hirsel-lsp"
.Llsp_std_suffix:
    .asciz "/std@1/src"

.section .text.prepared_run,"ax",@progbits
# Re-verify an already-hashed installed lsp/hirsel-lsp fd against base Dir, /proc/self/fd,
# and argv[1] == <exe_parent>/std@1/src with matching (dev, ino), then spawn via .text.exec_spawn
# using execveat(exe_fd, "", argv, empty_env, AT_EMPTY_PATH).
# rdi = params[72]: [0]=exe_fd, [8]=base_dir, [16]=workspace_dir, [24]=argv,
#                   [32]=exe_dev, [40]=exe_ino, [48]=exe_size, [56]=src_dev, [64]=src_ino.
# rsi = sret (Result[Proc, ExecError]).
.globl prepared_issue_installed
.hidden prepared_issue_installed
.type prepared_issue_installed,@function
prepared_issue_installed:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 4496
    mov r12, rdi
    mov r13, rsi
    mov qword ptr [r13], 1
    mov qword ptr [r13 + 8], 0
    mov qword ptr [r13 + 16], 0
    mov r14, [r12]
    cmp r14, 3
    jb .Lii_done
    # 1. Re-stat exe_fd: dev, ino, nlink==1, uid==euid, mode==S_IFREG|0500, exact size.
    mov edi, r14d
    lea rsi, [rsp + 192]                 # stat1
    call checker_stat
    test rax, rax
    jnz .Lii_close
    mov rax, [rsp + 192]
    cmp rax, [r12 + 32]
    jne .Lii_close
    mov rax, [rsp + 192 + 8]
    cmp rax, [r12 + 40]
    jne .Lii_close
    cmp qword ptr [rsp + 192 + 16], 1
    jne .Lii_close
    mov rax, [rsp + 192 + 32]
    cmp rax, [rsp + 192 + 40]
    jne .Lii_close
    mov eax, dword ptr [rsp + 192 + 24]
    and eax, 0xffff
    cmp eax, 0x8140                      # S_IFREG | 0500
    jne .Lii_close
    mov edi, r14d
    xor esi, esi
    mov edx, 2                           # SEEK_END
    mov eax, 8                           # lseek
    syscall
    cmp rax, [r12 + 48]
    jne .Lii_close
    # 2. Re-open base/"lsp/hirsel-lsp" with RESOLVE_BENEATH|NO_SYMLINKS|NO_MAGICLINKS -> same dev/ino.
    lea rdx, [rsp + 288]
    mov qword ptr [rdx], 0x2a0000        # O_PATH | O_NOFOLLOW | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x0e
    mov edi, [r12 + 8]
    lea rsi, [rip + .Llsp_rel]
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Lii_close
    mov rbx, rax
    mov edi, ebx
    lea rsi, [rsp + 240]                 # stat2
    call checker_stat
    mov edi, ebx
    mov rbx, rax
    mov eax, 3
    syscall
    test rbx, rbx
    jnz .Lii_close
    mov rax, [rsp + 240]
    cmp rax, [r12 + 32]
    jne .Lii_close
    mov rax, [rsp + 240 + 8]
    cmp rax, [r12 + 40]
    jne .Lii_close
    # 3. Resolve /proc/self/fd/<exe_fd> and verify live non-symlink path -> same dev/ino.
    mov edi, r14d
    lea rsi, [rsp + 312]
    call prepared_fmt_proc_fd
    mov rdi, -100
    lea rsi, [rsp + 312]
    lea rdx, [rsp + 352]                 # link_buf
    mov r10d, 4096
    mov eax, 267
    syscall
    test rax, rax
    jle .Lii_close
    cmp rax, 4096
    jae .Lii_close
    mov r15, rax                         # link_len
    cmp byte ptr [rsp + 352], '/'
    jne .Lii_close
    mov byte ptr [rsp + 352 + r15], 0
    lea rdx, [rsp + 288]
    mov qword ptr [rdx], 0x2a0000
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x06       # RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS
    mov rdi, -100
    lea rsi, [rsp + 352]
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Lii_close
    mov rbx, rax
    mov edi, ebx
    lea rsi, [rsp + 240]
    call checker_stat
    mov edi, ebx
    mov rbx, rax
    mov eax, 3
    syscall
    test rbx, rbx
    jnz .Lii_close
    mov rax, [rsp + 240]
    cmp rax, [r12 + 32]
    jne .Lii_close
    mov rax, [rsp + 240 + 8]
    cmp rax, [r12 + 40]
    jne .Lii_close
    # 4. Verify link_buf ends with "/hirsel-lsp" and argv[1] == "<parent>/std@1/src\0" matching (src_dev, src_ino).
    cmp r15, 12
    jb .Lii_close
    lea rbx, [r15 - 11]                  # parent_len
    cmp byte ptr [rsp + 352 + rbx], '/'
    jne .Lii_close
    lea rdi, [rsp + 352 + rbx + 1]
    lea rsi, [rip + .Llsp_name]
    mov ecx, 10
    repe cmpsb
    jne .Lii_close
    mov rax, [r12 + 24]                  # argv: *List[Bytes]
    cmp qword ptr [rax + 8], 2
    jne .Lii_close
    mov rax, [rax]                       # argv.data
    mov rax, [rax + 8]                   # argv[1]: *Bytes
    mov rdx, [rax]                       # argv1_ptr
    mov rcx, [rax + 8]                   # argv1_len (includes trailing NUL)
    lea rax, [rbx + 11]
    cmp rcx, rax
    jne .Lii_close
    mov rdi, rdx
    lea rsi, [rsp + 352]
    mov rcx, rbx
    repe cmpsb
    jne .Lii_close
    lea rsi, [rip + .Llsp_std_suffix]
    mov ecx, 11                          # "/std@1/src\0"
    repe cmpsb
    jne .Lii_close
    # Re-open argv[1] (non-symlink dir) and confirm (src_dev, src_ino).
    mov rax, [r12 + 24]
    mov rax, [rax]
    mov rax, [rax + 8]
    mov rsi, [rax]                       # argv1_ptr (NUL-terminated)
    lea rdx, [rsp + 288]
    mov qword ptr [rdx], 0x2b0000        # O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x06
    mov rdi, -100
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Lii_close
    mov rbx, rax
    mov edi, ebx
    lea rsi, [rsp + 240]
    call checker_stat
    mov edi, ebx
    mov rbx, rax
    mov eax, 3
    syscall
    test rbx, rbx
    jnz .Lii_close
    mov rax, [rsp + 240]
    cmp rax, [r12 + 56]
    jne .Lii_close
    mov rax, [rsp + 240 + 8]
    cmp rax, [r12 + 64]
    jne .Lii_close
    # 5. Spawn via .text.exec_spawn (inheriting 0/1/2, close_range(3..), execveat(r14, "", argv, {}, AT_EMPTY_PATH)).
    mov rdi, rsp
    xor eax, eax
    mov ecx, 24
    rep stosq
    mov [rsp], r14
    mov eax, [r12 + 16]
    mov [rsp + 8], rax
    mov rax, [r12 + 24]
    mov [rsp + 16], rax
    lea rax, [rsp + 64]
    mov [rsp + 24], rax
    mov rdi, rsp
    lea rsi, [rsp + 96]
    call .text.exec_spawn
    cmp qword ptr [rsp + 96], 0
    jne .Lii_error
    mov qword ptr [r13], 0
    mov rax, [rsp + 112]
    mov [r13 + 8], rax
    jmp .Lii_close
.Lii_error:
    mov rax, [rsp + 104]
    mov [r13 + 8], rax
    mov rax, [rsp + 112]
    mov [r13 + 16], rax
.Lii_close:
    mov edi, r14d
    mov eax, 3
    syscall
.Lii_done:
    add rsp, 4496
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_issue_installed, .-prepared_issue_installed
.globl prepared_time
.hidden prepared_time
.set prepared_time, .text.mono_ns
.include "libexec-helper-x86_64.s"

.section .text,"ax",@progbits
# Return the number of CPUs in the current process affinity mask, clamped to [1, 32].
.globl prepared_parallelism
.hidden prepared_parallelism
.type prepared_parallelism,@function
prepared_parallelism:
    sub rsp, 128
    xor eax, eax
    mov ecx, 16
    mov rdi, rsp
    rep stosq
    xor edi, edi                     # pid = 0 (self)
    mov esi, 128
    mov rdx, rsp
    mov eax, 204                     # sched_getaffinity
    syscall
    cmp rax, 0
    jle .Lpar_one
    cmp rax, 128
    jbe .Lpar_count
    mov eax, 128
.Lpar_count:
    mov rcx, rax
    xor eax, eax
    xor r8d, r8d
.Lpar_byte:
    movzx edx, byte ptr [rsp + r8]
.Lpar_bit:
    test edx, edx
    jz .Lpar_next
    mov r9d, edx
    and r9d, 1
    add eax, r9d
    shr edx, 1
    jmp .Lpar_bit
.Lpar_next:
    inc r8
    cmp r8, rcx
    jb .Lpar_byte
    test eax, eax
    jz .Lpar_one
    cmp eax, 32
    jbe .Lpar_done
    mov eax, 32
    jmp .Lpar_done
.Lpar_one:
    mov eax, 1
.Lpar_done:
    add rsp, 128
    finish
.size prepared_parallelism, .-prepared_parallelism

# Poll up to 256 active Proc pidfds (packed in the high 32 bits of each Proc word).
# Native ABI: rdi = sret Result[u64, ExecError], rsi = &List[Proc], rdx = timeout_ms (i64).
# Returns Ok(index) for the first ready slot, Ok(n) on timeout/timed-EINTR, or Error(Other(errno)).
# When List[Proc] is empty and timeout_ms >= 0, installs stop-signal handlers (SIGHUP/SIGINT/SIGQUIT/SIGTERM)
# once, sleeps via poll(NULL, 0, timeout_ms), and returns Error(Other(4)) (EINTR) if a stop signal fired.
.globl prepared_poll_ready
.hidden prepared_poll_ready
.type prepared_poll_ready,@function
prepared_poll_ready:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 2048
    mov r12, rdi
    mov r13, [rsi]
    mov r14, [rsi + 8]
    mov qword ptr [r12], 1
    mov qword ptr [r12 + 8], 3
    mov qword ptr [r12 + 16], 22
    test r14, r14
    jz .Lpr_empty
    cmp r14, 256
    jbe .Lpr_clamp_to
    mov r14, 256
.Lpr_clamp_to:
    test rdx, rdx
    js .Lpr_inf
    mov rax, 2147483647
    cmp rdx, rax
    cmova rdx, rax
    mov r15d, edx
    jmp .Lpr_fill
.Lpr_inf:
    mov r15d, -1
.Lpr_fill:
    xor ecx, ecx
.Lpr_fill_loop:
    mov eax, dword ptr [r13 + rcx * 8 + 4]
    mov dword ptr [rsp + rcx * 8], eax
    mov word ptr [rsp + rcx * 8 + 4], 1
    mov word ptr [rsp + rcx * 8 + 6], 0
    inc rcx
    cmp rcx, r14
    jb .Lpr_fill_loop
.Lpr_poll:
    mov rdi, rsp
    mov rsi, r14
    mov edx, r15d
    mov eax, 7                       # poll
    syscall
    cmp rax, -4                      # EINTR
    jne .Lpr_after_eintr
    test r15d, r15d
    js .Lpr_poll
    jmp .Lpr_timeout
.Lpr_after_eintr:
    test rax, rax
    js .Lpr_err
    jz .Lpr_timeout
    xor ecx, ecx
.Lpr_scan:
    movzx eax, word ptr [rsp + rcx * 8 + 6]
    test eax, eax
    jnz .Lpr_ready
    inc rcx
    cmp rcx, r14
    jb .Lpr_scan
.Lpr_timeout:
    mov qword ptr [r12], 0
    mov [r12 + 8], r14
    mov qword ptr [r12 + 16], 0
    jmp .Lpr_done
.Lpr_ready:
    mov qword ptr [r12], 0
    mov [r12 + 8], rcx
    mov qword ptr [r12 + 16], 0
    jmp .Lpr_done
.Lpr_empty:
    test rdx, rdx
    js .Lpr_done
    mov rax, 2147483647
    cmp rdx, rax
    cmova rdx, rax
    mov r15d, edx
    cmp byte ptr [rip + .Lwatch_installed], 0
    jne .Lpr_empty_check
    lea rax, [rip + .Lwatch_sig_handler]
    mov [rsp], rax
    mov qword ptr [rsp + 8], 0x04000000
    lea rax, [rip + .Lwatch_sig_restorer]
    mov [rsp + 16], rax
    mov qword ptr [rsp + 24], 0
    mov edi, 1                       # SIGHUP
    mov rsi, rsp
    xor edx, edx
    mov r10d, 8
    mov eax, 13                      # rt_sigaction
    syscall
    mov edi, 2                       # SIGINT
    mov rsi, rsp
    xor edx, edx
    mov r10d, 8
    mov eax, 13
    syscall
    mov edi, 3                       # SIGQUIT
    mov rsi, rsp
    xor edx, edx
    mov r10d, 8
    mov eax, 13
    syscall
    mov edi, 15                      # SIGTERM
    mov rsi, rsp
    xor edx, edx
    mov r10d, 8
    mov eax, 13
    syscall
    mov byte ptr [rip + .Lwatch_installed], 1
.Lpr_empty_check:
    cmp byte ptr [rip + .Lwatch_stopped], 0
    jne .Lpr_eintr
    test r15d, r15d
    jz .Lpr_timeout
    xor edi, edi
    xor esi, esi
    mov edx, r15d
    mov eax, 7                       # poll(NULL, 0, timeout_ms)
    syscall
    cmp byte ptr [rip + .Lwatch_stopped], 0
    jne .Lpr_eintr
    cmp rax, -4                      # EINTR
    je .Lpr_eintr
    test rax, rax
    js .Lpr_err
    jmp .Lpr_timeout
.Lpr_eintr:
    mov qword ptr [r12], 1
    mov qword ptr [r12 + 8], 3
    mov qword ptr [r12 + 16], 4
    jmp .Lpr_done
.Lpr_err:
    neg rax
    mov qword ptr [r12], 1
    mov qword ptr [r12 + 8], 3
    mov [r12 + 16], rax
.Lpr_done:
    add rsp, 2048
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_poll_ready, .-prepared_poll_ready

.Lwatch_sig_handler:
    mov byte ptr [rip + .Lwatch_stopped], 1
    ret

.Lwatch_sig_restorer:
    mov eax, 15                      # rt_sigreturn
    syscall

.section .bss
.Lwatch_installed:
    .byte 0
.Lwatch_stopped:
    .byte 0

.section .rodata.prepared_store,"a",@progbits
.Lcache_dir_prefix:
    .ascii "HIRSEL_CACHE_DIR="
.Lxdg_cache_prefix:
    .ascii "XDG_CACHE_HOME="
.Lhome_prefix:
    .ascii "HOME="
.Lhirsel_suffix:
    .asciz "/hirsel"
.Ldotcache_suffix:
    .asciz "/.cache/hirsel"
.Lno_suffix:
    .byte 0

.section .text.prepared_store,"ax",@progbits
# Helper: write IoError into 24-byte or 32-byte sret [r12] from negative errno in rax.
# Writes [r12]=1, [r12+8]=tag, [r12+16]=errno_or_0. Caller clears [r12+24] if 32-byte sret.
.Lps_write_io_err:
    neg rax
    mov qword ptr [r12], 1
    mov qword ptr [r12 + 16], 0
    cmp rax, 2
    je .Lps_err_not_found
    cmp rax, 1
    je .Lps_err_denied
    cmp rax, 13
    je .Lps_err_denied
    cmp rax, 18
    je .Lps_err_denied
    cmp rax, 20
    je .Lps_err_denied
    cmp rax, 40
    je .Lps_err_denied
    cmp rax, 17
    je .Lps_err_exists
    cmp rax, 9
    je .Lps_err_closed
    cmp rax, 32
    je .Lps_err_closed
    cmp rax, 28
    je .Lps_err_nospace
    mov qword ptr [r12 + 8], 4
    mov [r12 + 16], rax
    ret
.Lps_err_not_found:
    mov qword ptr [r12 + 8], 0
    ret
.Lps_err_denied:
    mov qword ptr [r12 + 8], 1
    ret
.Lps_err_exists:
    mov qword ptr [r12 + 8], 2
    ret
.Lps_err_closed:
    mov qword ptr [r12 + 8], 3
    ret
.Lps_err_nospace:
    mov qword ptr [r12 + 8], 5
    ret

# Open an existing directory read-only (O_PATH | O_DIRECTORY | O_CLOEXEC, READ_ONLY_DIR bit)
# and return (Dir, st_dev, st_ino). rdi = *Bytes, rsi = sret.
.globl prepared_open_readonly_dir
.hidden prepared_open_readonly_dir
.type prepared_open_readonly_dir,@function
prepared_open_readonly_dir:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 4192
    mov r12, rsi
    mov r13, [rdi]
    mov r14, [rdi + 8]
    test r14, r14
    jz .Lord_denied
    cmp r14, 4096
    jae .Lord_nametoolong
    xor ecx, ecx
.Lord_copy:
    movzx eax, byte ptr [r13 + rcx]
    test eax, eax
    jz .Lord_denied
    mov byte ptr [rsp + rcx], al
    inc rcx
    cmp rcx, r14
    jb .Lord_copy
    mov byte ptr [rsp + r14], 0
    lea rdx, [rsp + 4096]
    mov qword ptr [rdx], 0x290000     # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0
    mov rdi, -100                     # AT_FDCWD
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                      # openat2
    syscall
    test rax, rax
    js .Lord_err
    mov rbx, rax
    cmp rax, 3
    jb .Lord_close_denied
    mov edi, ebx
    lea rsi, [rsp + 4120]
    call checker_stat
    test rax, rax
    jnz .Lord_close_denied
    mov eax, dword ptr [rsp + 4120 + 24]
    and eax, 0xf000
    cmp eax, 0x4000                   # S_IFDIR
    jne .Lord_close_notdir
    bts rbx, 32                       # READ_ONLY_DIR
    mov qword ptr [r12], 0
    mov [r12 + 8], rbx
    mov rax, [rsp + 4120]
    mov [r12 + 16], rax
    mov rax, [rsp + 4120 + 8]
    mov [r12 + 24], rax
    jmp .Lord_done
.Lord_close_notdir:
    mov edi, ebx
    mov eax, 3
    syscall
    mov rax, -20
    jmp .Lord_err
.Lord_close_denied:
    mov edi, ebx
    mov eax, 3
    syscall
.Lord_denied:
    mov rax, -13
    jmp .Lord_err
.Lord_nametoolong:
    mov rax, -36
.Lord_err:
    mov qword ptr [r12 + 24], 0
    call .Lps_write_io_err
.Lord_done:
    add rsp, 4192
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_open_readonly_dir, .-prepared_open_readonly_dir

# Stat a directory beneath base Dir (or "." for base itself) and return (st_dev, st_ino)
# without retaining any new fd. rdi = sret, rsi = base Dir, rdx = *Bytes.
.globl prepared_stat_dir
.hidden prepared_stat_dir
.type prepared_stat_dir,@function
prepared_stat_dir:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 4192
    mov r12, rdi
    mov r15d, esi
    cmp r15d, 3
    jb .Lsd_denied
    mov r13, [rdx]
    mov r14, [rdx + 8]
    cmp r14, 1
    jne .Lsd_sub
    cmp byte ptr [r13], '.'
    jne .Lsd_sub
    mov edi, r15d
    lea rsi, [rsp + 4120]
    call checker_stat
    test rax, rax
    jnz .Lsd_denied
    mov eax, dword ptr [rsp + 4120 + 24]
    and eax, 0xf000
    cmp eax, 0x4000                   # S_IFDIR
    jne .Lsd_notdir
    mov qword ptr [r12], 0
    mov rax, [rsp + 4120]
    mov [r12 + 8], rax
    mov rax, [rsp + 4120 + 8]
    mov [r12 + 16], rax
    jmp .Lsd_done
.Lsd_sub:
    test r14, r14
    jz .Lsd_denied
    cmp r14, 4096
    jae .Lsd_nametoolong
    xor ecx, ecx
.Lsd_copy:
    movzx eax, byte ptr [r13 + rcx]
    test eax, eax
    jz .Lsd_denied
    mov byte ptr [rsp + rcx], al
    inc rcx
    cmp rcx, r14
    jb .Lsd_copy
    mov byte ptr [rsp + r14], 0
    lea rdx, [rsp + 4096]
    mov qword ptr [rdx], 0x290000     # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0x08    # RESOLVE_BENEATH
    mov edi, r15d
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                      # openat2
    syscall
    test rax, rax
    js .Lsd_err
    mov rbx, rax
    mov edi, ebx
    lea rsi, [rsp + 4120]
    call checker_stat
    mov r14, rax
    mov edi, ebx
    mov eax, 3
    syscall
    test r14, r14
    jnz .Lsd_denied
    mov eax, dword ptr [rsp + 4120 + 24]
    and eax, 0xf000
    cmp eax, 0x4000                   # S_IFDIR
    jne .Lsd_notdir
    mov qword ptr [r12], 0
    mov rax, [rsp + 4120]
    mov [r12 + 8], rax
    mov rax, [rsp + 4120 + 8]
    mov [r12 + 16], rax
    jmp .Lsd_done
.Lsd_notdir:
    mov rax, -20
    jmp .Lsd_err
.Lsd_denied:
    mov rax, -13
    jmp .Lsd_err
.Lsd_nametoolong:
    mov rax, -36
.Lsd_err:
    call .Lps_write_io_err
.Lsd_done:
    add rsp, 4192
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_stat_dir, .-prepared_stat_dir

# rsi = prefix, rdx = its length. Returns rax = the first absolute value of at
# most 3800 bytes or 0, rcx = its length, r8 = 1 when any entry has the prefix.
.Lcache_root_scan:
    xor r8d, r8d
    mov r9, [rip + prepared_initial_envp]
    test r9, r9
    jz .Lcache_root_scan_none
.Lcache_root_scan_loop:
    mov rdi, [r9]
    test rdi, rdi
    jz .Lcache_root_scan_none
    add r9, 8
    mov r10, rsi
    mov rcx, rdx
    repe cmpsb
    mov rsi, r10
    jne .Lcache_root_scan_loop
    mov r8d, 1
    cmp byte ptr [rdi], '/'
    jne .Lcache_root_scan_loop
    xor ecx, ecx
.Lcache_root_scan_len:
    cmp byte ptr [rdi + rcx], 0
    je .Lcache_root_scan_found
    inc rcx
    cmp rcx, 3800
    ja .Lcache_root_scan_loop
    jmp .Lcache_root_scan_len
.Lcache_root_scan_found:
    mov rax, rdi
    ret
.Lcache_root_scan_none:
    xor eax, eax
    ret

# Open the user cache root: absolute $HIRSEL_CACHE_DIR, else
# $XDG_CACHE_HOME/hirsel, else $HOME/.cache/hirsel, creating missing
# directories with mode 0700. Returns a writable Dir, or Error(Other(22)) when
# HIRSEL_CACHE_DIR is not absolute or no root is available. rdi = sret.
.globl prepared_open_cache_root
.hidden prepared_open_cache_root
.type prepared_open_cache_root,@function
prepared_open_cache_root:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 4192
    mov r12, rdi
    lea rsi, [rip + .Lcache_dir_prefix]
    mov edx, 17
    call .Lcache_root_scan
    test r8, r8
    jz .Lcache_root_xdg
    test rax, rax
    jz .Lcache_root_invalid
    lea r13, [rip + .Lno_suffix]
    mov r14d, 1
    jmp .Lcache_root_copy
.Lcache_root_xdg:
    lea rsi, [rip + .Lxdg_cache_prefix]
    mov edx, 15
    call .Lcache_root_scan
    test rax, rax
    jz .Lcache_root_home
    lea r13, [rip + .Lhirsel_suffix]
    mov r14d, 8
    jmp .Lcache_root_copy
.Lcache_root_home:
    lea rsi, [rip + .Lhome_prefix]
    mov edx, 5
    call .Lcache_root_scan
    test rax, rax
    jz .Lcache_root_invalid
    lea r13, [rip + .Ldotcache_suffix]
    mov r14d, 15
.Lcache_root_copy:
    mov rsi, rax
    mov rdi, rsp
    rep movsb
    mov rsi, r13
    mov rcx, r14
    rep movsb
    mov ebx, 1
.Lcache_root_mkdir_loop:
    movzx eax, byte ptr [rsp + rbx]
    test al, al
    jz .Lcache_root_mkdir_leaf
    cmp al, '/'
    jne .Lcache_root_mkdir_next
    mov byte ptr [rsp + rbx], 0
    mov rdi, -100
    mov rsi, rsp
    mov edx, 448
    mov eax, 258                      # mkdirat
    syscall
    mov byte ptr [rsp + rbx], '/'
.Lcache_root_mkdir_next:
    inc rbx
    jmp .Lcache_root_mkdir_loop
.Lcache_root_mkdir_leaf:
    mov rdi, -100
    mov rsi, rsp
    mov edx, 448
    mov eax, 258
    syscall
    lea rdx, [rsp + 4096]
    mov qword ptr [rdx], 0x290000     # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 0
    mov rdi, -100                     # AT_FDCWD
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                      # openat2
    syscall
    test rax, rax
    js .Lcache_root_err
    mov rbx, rax
    cmp rax, 3
    jb .Lcache_root_close_denied
    mov edi, ebx
    lea rsi, [rsp + 4120]
    call checker_stat
    test rax, rax
    jnz .Lcache_root_close_denied
    mov eax, dword ptr [rsp + 4120 + 24]
    and eax, 0xf000
    cmp eax, 0x4000                   # S_IFDIR
    jne .Lcache_root_close_notdir
    mov qword ptr [r12], 0
    mov [r12 + 8], rbx
    mov qword ptr [r12 + 16], 0
    jmp .Lcache_root_done
.Lcache_root_close_notdir:
    mov edi, ebx
    mov eax, 3
    syscall
    mov rax, -20
    jmp .Lcache_root_err
.Lcache_root_close_denied:
    mov edi, ebx
    mov eax, 3
    syscall
    mov rax, -13
    jmp .Lcache_root_err
.Lcache_root_invalid:
    mov rax, -22
.Lcache_root_err:
    call .Lps_write_io_err
.Lcache_root_done:
    add rsp, 4192
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_open_cache_root, .-prepared_open_cache_root

# Atomically write a regular file under a writable Dir with exact mode 0400 or 0500.
# rdi = sret (Result[(), IoError]), rsi = dir, rdx = name Bytes*, rcx = data Bytes*, r8 = mode.
.globl prepared_write_staged
.hidden prepared_write_staged
.type prepared_write_staged,@function
prepared_write_staged:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 640
    mov r12, rdi
    mov rax, rsi
    shr rax, 32
    test rax, rax
    jnz .Lws_denied
    cmp esi, 3
    jb .Lws_denied
    mov [rsp + 560], rsi
    cmp r8, 0x100                     # 0400
    je .Lws_mode_ok
    cmp r8, 0x140                     # 0500
    jne .Lws_denied
.Lws_mode_ok:
    mov [rsp + 552], r8
    mov rax, [rcx]
    mov [rsp + 536], rax
    mov rax, [rcx + 8]
    mov [rsp + 544], rax
    mov r13, [rdx]
    mov r14, [rdx + 8]
    test r14, r14
    jz .Lws_denied
    cmp r14, 200
    ja .Lws_denied
    cmp r14, 1
    jne .Lws_chk_dotdot
    cmp byte ptr [r13], 46
    je .Lws_denied
    jmp .Lws_copy_name_init
.Lws_chk_dotdot:
    cmp r14, 2
    jne .Lws_copy_name_init
    cmp byte ptr [r13], 46
    jne .Lws_copy_name_init
    cmp byte ptr [r13 + 1], 46
    je .Lws_denied
.Lws_copy_name_init:
    mov rdi, r13
    mov rsi, rsp
    mov rcx, r14
.Lws_copy_name:
    movzx eax, byte ptr [rdi]
    test eax, eax
    jz .Lws_denied
    cmp eax, 47                       # '/'
    je .Lws_denied
    mov [rsi], al
    add rdi, 1
    add rsi, 1
    sub rcx, 1
    jnz .Lws_copy_name
    mov byte ptr [rsi], 0
    # Build ".stage.<8-hex-pid>.<name>\0" at [rsp + 256]
    mov eax, 39                       # getpid
    syscall
    mov r15d, eax
    mov byte ptr [rsp + 256], '.'
    mov byte ptr [rsp + 257], 's'
    mov byte ptr [rsp + 258], 't'
    mov byte ptr [rsp + 259], 'a'
    mov byte ptr [rsp + 260], 'g'
    mov byte ptr [rsp + 261], 'e'
    mov byte ptr [rsp + 262], '.'
    lea rdi, [rsp + 263]
    mov ecx, 8
.Lws_hex_loop:
    rol r15d, 4
    mov eax, r15d
    and eax, 15
    cmp eax, 10
    jb .Lws_hex_digit
    add eax, 87                       # 'a' - 10
    jmp .Lws_hex_store
.Lws_hex_digit:
    add eax, 48                       # '0'
.Lws_hex_store:
    mov [rdi], al
    add rdi, 1
    sub ecx, 1
    jnz .Lws_hex_loop
    mov byte ptr [rdi], '.'
    add rdi, 1
    mov rsi, rsp
    mov rcx, r14
    rep movsb
    mov byte ptr [rdi], 0
    # openat2(dir_fd, tmp_name, O_WRONLY|O_CREAT|O_EXCL|O_NOFOLLOW|O_CLOEXEC, 0600, strict)
    lea rdx, [rsp + 512]
    mov qword ptr [rdx], 0xa00c1
    mov qword ptr [rdx + 8], 0x180
    mov qword ptr [rdx + 16], 0x0e
    mov edi, dword ptr [rsp + 560]
    lea rsi, [rsp + 256]
    mov r10d, 24
    mov eax, 437                      # openat2
    syscall
    test rax, rax
    js .Lws_err
    mov ebx, eax
    mov r13, [rsp + 536]
    mov r14, [rsp + 544]
.Lws_write_loop:
    test r14, r14
    jz .Lws_written
    mov edi, ebx
    mov rsi, r13
    mov rdx, r14
    mov eax, 1                        # write
    syscall
    cmp rax, -4                       # EINTR
    je .Lws_write_loop
    test rax, rax
    js .Lws_fail_unlink
    jz .Lws_fail_io
    add r13, rax
    sub r14, rax
    jmp .Lws_write_loop
.Lws_written:
    mov edi, ebx
    mov rsi, [rsp + 552]
    mov eax, 91                       # fchmod
    syscall
    test rax, rax
    js .Lws_fail_unlink
    mov edi, ebx
    mov eax, 74                       # fsync
    syscall
    test rax, rax
    js .Lws_fail_unlink
    mov edi, ebx
    mov eax, 3                        # close
    syscall
    test rax, rax
    js .Lws_unlink_only
    mov edi, dword ptr [rsp + 560]
    lea rsi, [rsp + 256]
    mov edx, edi
    mov r10, rsp
    xor r8d, r8d
    mov eax, 316                      # renameat2
    syscall
    test rax, rax
    js .Lws_unlink_only
    mov qword ptr [r12], 0
    mov qword ptr [r12 + 8], 0
    mov qword ptr [r12 + 16], 0
    jmp .Lws_done
.Lws_fail_io:
    mov rax, -5
.Lws_fail_unlink:
    mov r15, rax
    mov edi, ebx
    mov eax, 3
    syscall
    mov rax, r15
.Lws_unlink_only:
    mov r15, rax
    mov edi, dword ptr [rsp + 560]
    lea rsi, [rsp + 256]
    xor edx, edx
    mov eax, 263                      # unlinkat
    syscall
    mov rax, r15
    jmp .Lws_err
.Lws_denied:
    mov rax, -13
.Lws_err:
    call .Lps_write_io_err
.Lws_done:
    add rsp, 640
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_write_staged, .-prepared_write_staged
.section .note.GNU-stack,"",@progbits
