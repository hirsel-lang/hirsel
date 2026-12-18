# Private checker_main. The receiver calls once and owns the only close.
# A borrowed Direct resource is one pointer to a three-word list header.
# Its eight fields follow an unexposed descriptor in the same stack frame.
.intel_syntax noprefix
.section .text.checker_grant,"ax",@progbits
.globl checker_main
.hidden checker_main
.hidden checker_body
.hidden checker_matches_root
.hidden checker_stat
.hidden checker_open
checker_main:
    sub rsp, 104
    mov [rsp + 24], edi
    lea rdi, [rsp + 32]
    mov [rsp], rdi
    mov qword ptr [rsp + 8], 8
    mov qword ptr [rsp + 16], 8
    mov ecx, 8
    rep movsq
    mov rdi, rsp
    call .Lmatches
    test eax, eax
    jz .Lrefuse
    mov rdi, rsp
    call checker_body
    jmp .Ldone
.Lrefuse:
    mov eax, 103
.Ldone:
    add rsp, 104
    ret

# Borrow the same grant and a single, internal component. Refresh the
# observation on the held root before the confined, noncreating lookup.
.globl checker_grant_open
.hidden checker_grant_open
checker_grant_open:
    push rdi
    push rsi
    sub rsp, 8
    lea rsi, [rdi + 48]
    mov edi, [rdi + 24]
    call checker_stat
    test rax, rax
    jnz .Ldeny
    mov rdi, [rsp + 16]
    call .Lmatches
    test eax, eax
    jz .Ldeny
    add rsp, 8
    pop rsi
    pop rdi
    add rdi, 24                   # private [fd, device, inode]
    jmp checker_open
.Ldeny:
    add rsp, 24
    mov rax, -13
    ret

# Direct may clobber SysV callee-saved registers. Either a nonzero
# Direct status or anything but true refuses the borrowed grant.
.Lmatches:
    push rbx
    push r12
    push r13
    push r14
    push r15
    call checker_matches_root
    cmp rax, 1
    sete al
    test rdx, rdx
    sete dl
    and al, dl
    movzx eax, al
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    ret
.section .note.GNU-stack,"",@progbits
