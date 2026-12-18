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
.Lissue:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 160
    mov r15, rdx
    mov r12, rdi
    mov r13, rsi
    mov qword ptr [r13], 1
    mov qword ptr [r13 + 8], 0
    mov qword ptr [r13 + 16], 0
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
    mov rdi, rsp
    xor eax, eax
    mov ecx, 20
    rep stosq
    mov [rsp + 40], r15
    mov [rsp + 48], r15
    mov [rsp], r14
    mov eax, [r12 + 24]
    mov [rsp + 8], rax
    mov rax, [r12 + 32]
    mov [rsp + 16], rax
    lea rax, [rsp + 56]
    mov [rsp + 24], rax
    mov rdi, rsp
    lea rsi, [rsp + 80]
    call .text.exec_spawn
    cmp qword ptr [rsp + 80], 0
    jne .Lissue_error
    mov qword ptr [r13], 0
    mov rax, [rsp + 96]
    mov [r13 + 8], rax
    cmp qword ptr [rsp + 48], 0
    je .Lissue_close
    mov rcx, 0x100000000
    mov rax, [rsp + 128]
    or rax, rcx
    mov [r13 + 16], rax
    mov rax, [rsp + 144]
    or rax, rcx
    mov [r13 + 24], rax
    jmp .Lissue_close
.Lissue_error:
    mov rax, [rsp + 88]
    mov [r13 + 8], rax
    mov rax, [rsp + 96]
    mov [r13 + 16], rax
.Lissue_close:
    mov edi, r14d
    mov eax, 3
    syscall
.Lissue_done:
    add rsp, 160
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
