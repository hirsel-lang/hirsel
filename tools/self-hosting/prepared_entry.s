.intel_syntax noprefix
.section .text.start,"ax",@progbits
.globl _start
_start:
    mov rdi, [rsp]
    lea rsi, [rsp + 8]
    call .Lmain
    ud2
.Lmain:
    lea rbx, [rip + .Lpool]
    sub rsp, 8
    mov edi, edi
    mov r12, rsi
.include "program.s"

.ifdef PUBLICATION
.include "dir-view-x86_64.s"
.include "prepared_proof.s"
.else
.section .text.seal,"ax",@progbits
.Lseal:
    push rsi
    mov rsi, rdi
    mov rdi, rsp
    call prepared_seal_run
    add rsp, 8
    ret

.section .text.issue,"ax",@progbits
.Lissue:
    xor eax, eax
    jmp .Lstart_child
.Ltest:
    mov eax, 1
.Lstart_child:
    sub rsp, 40
    mov [rsp], rax
    mov [rsp + 8], rdx
    mov [rsp + 16], rcx
    mov [rsp + 24], r8
    mov [rsp + 32], r9
    mov r8, rdi
    mov rdi, rsi
    mov esi, 1030
    mov edx, 3
    mov eax, 72
    syscall
    test rax, rax
    js .Ldup_error
    cmp qword ptr [rsp], 0
    mov [rsp], rax
    mov rsi, r8
    mov rdi, rsp
    jne .Ltest_child
    call prepared_issue_run
    jmp .Lissued
.Ltest_child:
    call prepared_issue_test
.Lissued:
    add rsp, 40
    ret
.Ldup_error:
    neg rax
    mov qword ptr [r8], 1
    mov qword ptr [r8 + 8], 3
    mov [r8 + 16], rax
    xor edx, edx
    add rsp, 40
    ret

.section .note.GNU-stack,"",@progbits

.section .rodata,"a",@progbits
.Lworkspace:
    .asciz "."
.section .text.output,"ax",@progbits
.Loutput:
    push rdi
    mov r8, rdi
    add r8, 8
    lea rdi, [rip + .Lworkspace]
    mov esi, 1
    xor edx, edx
    mov ecx, 4
    call dir_view_grant
    pop rdi
    mov qword ptr [rdi + 16], 0
    test rax, rax
    jnz .Lview_error
    mov qword ptr [rdi], 0
    xor edx, edx
    ret
.Lview_error:
    mov qword ptr [rdi], 1
    mov qword ptr [rdi + 8], 1
    xor edx, edx
    ret
.Lcreate:
    push rdi
    sub rsp, 16
    mov rcx, rsp
    lea r8, [rsp + 8]
    mov rdi, rsi
    mov rsi, [rdx]
    mov rdx, [rdx + 8]
    call dir_view_create_executable
    pop rcx
    pop r8
    pop rdi
    mov qword ptr [rdi + 16], 0
    mov qword ptr [rdi + 24], 0
    test rax, rax
    jnz .Lcreate_error
    mov qword ptr [rdi], 0
    mov [rdi + 8], rcx
    xor edx, edx
    ret
.Lcreate_error:
    neg rax
    mov qword ptr [rdi], 1
    mov [rdi + 8], r8
    cmp rax, 17
    je .Lcreate_exists
    mov qword ptr [rdi + 16], 4
    mov [rdi + 24], rax
    xor edx, edx
    ret
.Lcreate_exists:
    mov qword ptr [rdi + 16], 2
    xor edx, edx
    ret

.section .text.directory,"ax",@progbits
.Ldescend:
    push rdi
    lea rcx, [rdi + 8]
    mov rdi, rsi
    mov rsi, [rdx]
    mov rdx, [rdx + 8]
    call dir_view_descend
    jmp .Ldirectory_result
.Lrestrict:
    push rdi
    mov rax, rdx
    lea rdx, [rdi + 8]
    mov rdi, rsi
    mov rsi, rax
    call dir_view_restrict
    jmp .Ldirectory_result
.Lreplace:
    push rdi
    mov r9, rcx
    mov rdi, rsi
    mov rsi, [rdx]
    mov rdx, [rdx + 8]
    mov rcx, [r9]
    mov r8, [r9 + 8]
    call dir_view_replace_executable
.Ldirectory_result:
    pop rdi
    mov qword ptr [rdi + 16], 0
    test rax, rax
    jnz .Lview_error
    mov qword ptr [rdi], 0
    xor edx, edx
    ret
.endif
