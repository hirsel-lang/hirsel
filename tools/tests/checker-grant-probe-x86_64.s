# One empty check on a synthetic root. A successful lookup of the fixed
# test marker can only return a refusal. No record bytes are ever returned.
.intel_syntax noprefix
.section .rodata
request: .ascii "session v1\nrequest check 0\n"
.set request_len, .-request
component: .asciz "candidate"
reply: .ascii "response 65 2 0\n{}"
.set reply_len, .-reply

.text
.globl checker_body
.hidden checker_body
checker_body:
    push rbx
    sub rsp, 48
    mov [rsp + 32], rdi
    xor ebx, ebx
.Lread:
    lea rdi, [rsp + rbx]
    mov esi, offset request_len
    sub rsi, rbx
    call checker_read
    test rax, rax
    jle .Lbad
    add rbx, rax
    cmp rbx, offset request_len
    jb .Lread
    lea rsi, [rip + request]
    mov rdi, rsp
    mov ecx, offset request_len
    repe cmpsb
    jne .Lbad
    mov rdi, [rsp + 32]
    lea rsi, [rip + component]
    call checker_grant_open
    test rax, rax
    js .Lbad
    mov rdi, rax
    xor eax, eax
    mov rsi, rsp
    mov edx, 2
    syscall
    mov rbx, rax
    mov eax, 3
    syscall
    test rax, rax
    jnz .Lbad
    cmp rbx, 1
    jne .Lbad
    cmp byte ptr [rsp], 'X'
    jne .Lbad
    mov eax, 1
    mov edi, 1
    lea rsi, [rip + reply]
    mov edx, offset reply_len
    syscall
    cmp rax, offset reply_len
    jne .Lbad
    mov rdi, rsp
    mov esi, 1
    call checker_read
    test rax, rax
    jz .Ldone
.Lbad:
    mov eax, 103
.Ldone:
    add rsp, 48
    pop rbx
    ret
.section .note.GNU-stack,"",@progbits
