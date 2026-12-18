/* Linux x86-64: leave the 96-byte frame on the stack, byte at +92,
   owned fd in ebx. .Ldrop must close it, .Lrefuse owns nothing.
   The checker uses stdin. Other callers preserve the channel across stosq. */
    .macro receive_right channel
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
    .ifb \channel
    xor edi, edi
    .else
    mov edi, \channel
    .endif
    mov rsi, rsp
    mov edx, 0x40000000            # MSG_CMSG_CLOEXEC
    syscall
    /* Own the delivered right before testing truncation or zero-byte packets.
       Linux discards overflowing rights. */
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
    .endm
