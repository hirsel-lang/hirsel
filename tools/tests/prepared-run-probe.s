.include "prepared-run-x86_64.s"
.section .text.probe,"ax",@progbits
.macro wrap name, routine
.globl \name
\name:
    push rbx
    push r15
    sub rsp, 8
    call \routine
    add rsp, 8
    pop r15
    pop rbx
    ret
.endm
wrap probe_wait, .text.exec_wait
wrap probe_drop, .text.exec_drop
