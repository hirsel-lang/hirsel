.text
.globl hs_valgrind_request
.hidden hs_valgrind_request
.type hs_valgrind_request, @function
hs_valgrind_request:
    .cfi_startproc
    mov rdx, rdi
    mov rax, rsi
    rol rdi, 3
    rol rdi, 13
    rol rdi, 61
    rol rdi, 51
    xchg rbx, rbx
    mov rax, rdx
    ret
    .cfi_endproc
.size hs_valgrind_request, .-hs_valgrind_request
