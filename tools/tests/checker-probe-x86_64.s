# Synthetic body for the private entry. One empty check, then EOF.
.intel_syntax noprefix
.section .rodata
request: .ascii "session v1\nrequest check 0\n"
.set request_len, .-request
reply: .ascii "response 0 2 16\n{}"
.set reply_len, .-reply

.text
.globl checker_main
.hidden checker_main
checker_main:
    push rbx
    sub rsp, 80
    mov ebx, edi
    mov [rsp + 72], rsi
    mov esi, 1                  # F_GETFD
    mov eax, 72
    syscall
    cmp eax, 1                  # FD_CLOEXEC, before the first session read
    jne .Lbad
    mov edi, ebx
    mov rsi, rsp
    call checker_stat
    test rax, rax
    jnz .Lbad
    mov rsi, [rsp + 72]
    mov rdi, rsp
    mov ecx, 2
    repe cmpsq
    jne .Lbad
    mov rdi, rsp
    mov ecx, 6
    repe cmpsq
    jne .Lbad
    xor ebx, ebx
.Lread:
    lea rdi, [rsp + rbx + 48]
    mov esi, offset request_len
    sub rsi, rbx
    call checker_read
    test rax, rax
    jle .Lbad
    add rbx, rax
    cmp rbx, offset request_len
    jb .Lread
    lea rsi, [rip + request]
    lea rdi, [rsp + 48]
    mov ecx, offset request_len
    repe cmpsb
    jne .Lbad
    mov eax, 1
    mov edi, 1
    lea rsi, [rip + reply]
    mov edx, offset reply_len
    syscall
    cmp rax, offset reply_len
    jne .Lbad
    mov eax, 1
    mov rsi, rsp                # checker_stat's dev and ino
    mov edx, 16
    syscall
    cmp rax, 16
    jne .Lbad
    mov rdi, rsp
    mov esi, 1
    call checker_read
    test rax, rax
    jz .Ldone
.Lbad:
    mov eax, 103
.Ldone:
    add rsp, 80
    pop rbx
    ret
.section .note.GNU-stack,"",@progbits
