#ifdef __x86_64__
#include <asm/errno.h>
#include <asm/unistd.h>
.intel_syntax noprefix
#include "receive_right.inc"
.text
.globl hs_receive_right
.hidden hs_receive_right
.type hs_receive_right,@function
hs_receive_right:
    push rbx
    mov r8d, edi
    mov r9, rsi
    receive_right r8d
    mov al, [rsp + 92]
    mov [r9], al
    mov eax, ebx
    jmp .Ldone
.Lrefuse:
    test rax, rax
    js .Ldone
    jnz .Linvalid
    cmp qword ptr [rsp + 40], 0
    jne .Linvalid
    test dword ptr [rsp + 48], 0x28
    jnz .Linvalid
    mov eax, -EIO
    jmp .Ldone
.Ldrop:
    mov edi, ebx
    mov eax, __NR_close
    syscall
.Linvalid:
    mov eax, -EPROTO
.Ldone:
    add rsp, 96
    pop rbx
    ret
.size hs_receive_right, .-hs_receive_right
#endif
.section .note.GNU-stack,"",%progbits
