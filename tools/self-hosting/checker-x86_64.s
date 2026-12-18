# Private Linux x86-64 checker entry. No link from the ordinary Direct runtime.
# Only this entry owns the root. checker_main borrows it and the identity frame until return and must
# consume session stdin through checker_read. No descriptor argument at launch.
.intel_syntax noprefix
.section .text.checker_entry,"ax",@progbits
.globl _start
.hidden checker_main
.hidden checker_stat
_start:
    push 'R'
    mov rsi, rsp
    call .Lsignal
    pop rcx
    cmp rax, 1
    jne .Lrefuse

    # msghdr[56], iovec[16], control[20], byte, padding. Zero all fields
    # so an unsuccessful receive can never be mistaken for delivered rights.
    sub rsp, 96
    mov rdi, rsp
    xor eax, eax
    mov ecx, 12
    rep stosq
    lea rax, [rsp + 56]
    mov [rsp + 16], rax
    mov qword ptr [rsp + 24], 1
    lea rax, [rsp + 72]
    mov [rsp + 32], rax
    mov qword ptr [rsp + 40], 20   # CMSG_LEN(int), not CMSG_SPACE(int) which fits two
    lea rax, [rsp + 92]
    mov [rsp + 56], rax
    mov qword ptr [rsp + 64], 1
    mov eax, 47                    # recvmsg
    xor edi, edi
    mov rsi, rsp
    mov edx, 0x40000000            # MSG_CMSG_CLOEXEC
    syscall
    # Linux closes excess rights that did not fit. Own the delivered one
    # before checking truncation, payload or EOF, including zero-byte packets.
    cmp qword ptr [rsp + 72], 20
    jne .Lrefuse
    cmp dword ptr [rsp + 80], 1    # SOL_SOCKET
    jne .Lrefuse
    cmp dword ptr [rsp + 84], 1    # SCM_RIGHTS
    jne .Lrefuse
    mov ebx, [rsp + 88]
    cmp rax, 1
    jne .Ldrop
    cmp qword ptr [rsp + 40], 20
    jne .Ldrop
    test dword ptr [rsp + 48], 0x28  # MSG_CTRUNC | MSG_TRUNC
    jnz .Ldrop
    cmp byte ptr [rsp + 92], 'D'
    jne .Ldrop

    # Reuse the frame for the controller's identity and the independent
    # observation of the held object. No further control messages permitted.
    xor ebp, ebp
.Lidentity:
    lea rdi, [rsp + rbp]
    mov esi, 16
    sub rsi, rbp
    call checker_read
    test rax, rax
    jle .Ldrop
    add rbp, rax
    cmp rbp, 16
    jb .Lidentity
    mov edi, ebx
    lea rsi, [rsp + 16]
    call checker_stat
    test rax, rax
    jnz .Ldrop
    mov rax, [rsp]
    cmp [rsp + 16], rax            # device
    jne .Ldrop
    mov rax, [rsp + 8]
    cmp [rsp + 24], rax            # inode
    jne .Ldrop
    cmp qword ptr [rsp + 32], 0    # linked
    je .Ldrop
    cmp qword ptr [rsp + 40], 0x41c0  # S_IFDIR | 0700, no special bits
    jne .Ldrop
    mov rax, [rsp + 48]            # uid == euid
    cmp [rsp + 56], rax
    jne .Ldrop

    mov byte ptr [rsp + 64], 'A'
    lea rsi, [rsp + 64]
    call .Lsignal
    cmp rax, 1
    jne .Ldrop
    mov edi, ebx
    mov rsi, rsp                  # expected dev/ino followed by six held descriptor facts
    call checker_main
    mov ebp, eax
    jmp .Lclose
.Ldrop:
    mov ebp, 103
.Lclose:
    mov edi, ebx
    mov eax, 3                     # close, never retry
    syscall
    test rax, rax
    jnz .Lrefuse
    mov edi, ebp
    jmp .Lexit
.Lrefuse:
    mov edi, 103
.Lexit:
    mov eax, 231                   # exit_group
    syscall
    ud2

.Lsignal:
    mov eax, 44                    # sendto on connected stdin, MSG_NOSIGNAL
    xor edi, edi
    mov edx, 1
    mov r10d, 0x4000
    xor r8d, r8d
    xor r9d, r9d
    syscall
    ret

.section .text.checker_read,"ax",@progbits
.globl checker_read
.hidden checker_read
# SysV (buffer, capacity) -> byte count, zero EOF, -1 terminal refusal.
# No control buffer. Linux discards attached rights and sets MSG_CTRUNC.
checker_read:
    sub rsp, 72
    mov [rsp + 56], rdi
    mov [rsp + 64], rsi
    mov rdi, rsp
    xor eax, eax
    mov ecx, 7
    rep stosq
    mov [rsp + 16], rdi
    mov qword ptr [rsp + 24], 1
    xor edi, edi
    mov rsi, rsp
    mov edx, 0x40000000
    mov eax, 47
    syscall
    test dword ptr [rsp + 48], 0x28
    jnz .Linvalid
    test rax, rax
    jns .Ldone
.Linvalid:
    mov rax, -1
.Ldone:
    add rsp, 72
    xor edx, edx
    ret
.section .note.GNU-stack,"",@progbits
