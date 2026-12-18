# SysV harness for a Direct call. Return Direct's failure status to the law.
.intel_syntax noprefix
.text
.globl probe_git_inspect
.hidden probe_git_inspect
.type probe_git_inspect,@function
probe_git_inspect:
    push rbx
    push r12
    push r13
    push r14
    push r15
    call git_inspector_probe
    mov rax, rdx
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    ret
.size probe_git_inspect, .-probe_git_inspect
.section .note.GNU-stack,"",@progbits
