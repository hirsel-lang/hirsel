.intel_syntax noprefix
.section .text.checker_stat,"ax",@progbits
.globl checker_stat
.hidden checker_stat
.type checker_stat,@function
# Borrow edi. On success write six u64s to rsi: dev, ino, nlink, mode, uid, euid.
checker_stat:
    sub rsp, 144
    mov r8, rsi
    mov rsi, rsp
    mov eax, 5                  # fstat
    syscall
    test rax, rax
    jnz .Ldone
    mov eax, 107                # geteuid
    syscall
    test rax, rax
    js .Ldone
    mov rdi, r8
    mov ecx, 3
    rep movsq
    mov edx, [rsi]              # st_mode and st_uid share a word
    mov [rdi], rdx
    mov edx, [rsi + 4]
    mov [rdi + 8], rdx
    mov [rdi + 16], rax
    xor eax, eax
.Ldone:
    add rsp, 144
    xor edx, edx
    ret
.size checker_stat, .-checker_stat
.section .note.GNU-stack,"",@progbits
