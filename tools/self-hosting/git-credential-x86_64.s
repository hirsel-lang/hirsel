.intel_syntax noprefix
.section .text.git_credential_metadata,"ax",@progbits
.hidden checker_stat

# Private Linux adapter for the Git intake's scoped borrow of mut HostFile.
# rdi is the held read-only Direct handle. rsi receives two Direct words
# (owned_by_caller, mode) only on success. Return zero or negative errno.
# The host supplies rdx from the pinned run, never from a guest argument.
# 0 = unavailable, 1 = live, 2 = recording, 3 = replay. Unknown runs refuse.
.globl git_credential_metadata
.hidden git_credential_metadata
.type git_credential_metadata,@function
git_credential_metadata:
    cmp rdx, 1
    jne .Ldenied
    mov rax, rdi
    shr rax, 32
    cmp eax, 1
    jne .Ldenied
    push rbx
    sub rsp, 48
    mov rbx, rsi
    mov edi, edi
    mov rsi, rsp
    call checker_stat
    test rax, rax
    jnz .Ldone
    mov edx, [rsp + 24]
    mov ecx, edx
    and ecx, 0xf000
    cmp ecx, 0x8000              # S_IFREG
    jne .Lwrong_kind
    and edx, 0xfff               # permissions and special bits only
    mov rcx, [rsp + 32]
    cmp rcx, [rsp + 40]
    sete cl
    movzx ecx, cl
    mov [rbx], rcx
    mov [rbx + 8], rdx
.Ldone:
    add rsp, 48
    pop rbx
    ret
.Lwrong_kind:
    mov rax, -13
    jmp .Ldone
.Ldenied:
    mov rax, -13
    ret
.size git_credential_metadata, .-git_credential_metadata
.section .note.GNU-stack,"",@progbits
