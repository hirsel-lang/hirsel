# Included only with the private publication entry and the DirView probe.
# The writable scratch parent is the single grant. Descents carry no rights
# and are read-only. The compiler uses fd words for its ordinary scratch operations.
.section .text.proof_view,"ax",@progbits
.Lproof_root:
    test rsi, rsi
    jnz .Lproof_abort
    cmp qword ptr [rip + dv_next_id], 0
    jne .Lproof_abort
    cmp qword ptr [rdi + 8], 1
    jne .Lproof_abort
    mov rdi, [rdi]
    cmp byte ptr [rdi], '.'
    jne .Lproof_abort
    push rax
    mov r8, rsp
    mov esi, 1
    xor edx, edx
    xor ecx, ecx
    call dir_view_grant
    pop rdi
    test rax, rax
    jnz .Lproof_abort
    jmp dir_view_open_fd
.Lproof_abort:
    mov edi, 103
    mov eax, 231
    syscall
    ud2

# Recover only descriptors retained by this run's scratch generation.
# Never interpret a user-supplied descriptor or the Exec work fd as a view.
# In: rsi = native word. Out: rdi = read-only designation, rax = read fd word.
.Lproof_resolve:
    mov r8, [rip + dv_next_id]
.Lproof_find:
    test r8, r8
    jz .Lproof_denied
    mov rdi, r8
    bts rdi, 63
    call dv_resolve
    jc .Lproof_denied
    cmp r9, 1
    jne .Lproof_next
    test r11, r11
    jnz .Lproof_next
    shl r10, 32
    or rax, r10
    cmp rax, rsi
    je .Lproof_found
.Lproof_next:
    dec r8
    jmp .Lproof_find
.Lproof_found:
    bts rdi, 62
    bts rax, 32
    clc
    ret
.Lproof_denied:
    mov rax, -13
    stc
    ret

.Lproof_regular:
    push rdi
    call .Lproof_resolve
    jc .Lproof_result
    mov rdi, rax
    mov rsi, rdx
    call generation_open
    jmp .Lproof_result
.Lproof_dir:
    push rdi
    call .Lproof_resolve
    jc .Lproof_result
    mov rsi, [rdx]
    mov rdx, [rdx + 8]
    sub rsp, 16
    mov rcx, rsp
    call dir_view_descend
    mov rdi, [rsp]
    add rsp, 16
    test rax, rax
    jnz .Lproof_result
    call dir_view_open_fd
.Lproof_result:
    pop rdi
    xor edx, edx
    mov [rdi + 16], rdx
    test rax, rax
    js .Lproof_error
    mov [rdi], rdx
    mov [rdi + 8], rax
    ret
.Lproof_error:
    mov qword ptr [rdi], 1
    mov qword ptr [rdi + 8], 1
    neg rax
    cmp eax, 1
    je .Lproof_return
    cmp eax, 13
    je .Lproof_return
    cmp eax, 18
    je .Lproof_return
    cmp eax, 20
    je .Lproof_return
    cmp eax, 40
    je .Lproof_return
    mov [rdi + 8], rdx
    cmp eax, 2
    je .Lproof_return
    mov qword ptr [rdi + 8], 4
    mov [rdi + 16], rax
.Lproof_return:
    ret
