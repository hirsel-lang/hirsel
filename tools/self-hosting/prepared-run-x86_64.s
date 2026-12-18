# Private entry only. Reuse the Direct child setup, pidfd, wait and group cleanup.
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
.Lissue:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 192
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
.Lissue_spawn:
    mov rdi, rsp
    xor eax, eax
    mov ecx, 24
    rep stosq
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
    mov edi, r14d
    mov eax, 3
    syscall
.Lissue_done:
    add rsp, 192
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    finish
.size prepared_issue_run, .-prepared_issue_run
.globl prepared_time
.hidden prepared_time
.set prepared_time, .text.mono_ns
.section .note.GNU-stack,"",@progbits
