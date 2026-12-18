.intel_syntax noprefix
.text

# Direct resolver_lookup_rows(meter, name, mut state). The exclusive address
# precedes the two scalars. The enclosing run_lookup owns the meter.
.globl hirsel_direct_lookup_launcher
.hidden hirsel_direct_lookup_launcher
.type hirsel_direct_lookup_launcher,@function
hirsel_direct_lookup_launcher:
    sub rsp, 24
    mov [rsp], rdi
    mov qword ptr [rsp + 8], 0
    mov [rsp + 16], r14
    mov rdi, [rdx]
    mov rsi, [rdx + 8]
    mov rdx, rsp
    call hirsel_kernel_resolve_launcher
    movsxd rax, eax
    mov rdx, [rsp + 8]
    mov r14, [rsp + 16]
    add rsp, 24
    ret
.size hirsel_direct_lookup_launcher, .-hirsel_direct_lookup_launcher

# SysV callback. The borrowed Bytes header dies before the walker advances.
.globl hirsel_resolver_row_launcher
.hidden hirsel_resolver_row_launcher
.type hirsel_resolver_row_launcher,@function
hirsel_resolver_row_launcher:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 32
    mov [rsp], rdx
    mov [rsp + 8], rcx
    mov [rsp + 16], rcx
    mov [rsp + 24], rdi
    mov r14, [rdi + 16]
    mov rdi, [rdi]
    movsxd rsi, esi
    mov rdx, rsp
    call hirsel_direct_consume_launcher
    mov rcx, [rsp + 24]
    mov [rcx + 16], r14
    mov [rcx + 8], rdx
    test rdx, rdx
    jz .Ldone
    xor eax, eax
.Ldone:
    add rsp, 32
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    ret
.size hirsel_resolver_row_launcher, .-hirsel_resolver_row_launcher
.section .note.GNU-stack,"",@progbits
