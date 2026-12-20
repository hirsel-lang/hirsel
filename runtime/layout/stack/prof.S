.text
.p2align 2
.macro entry name
#ifdef __APPLE__
.private_extern _\name
_\name:
#else
.globl \name
.hidden \name
.type \name, %function
\name:
#endif
    .cfi_startproc
.endm

.macro end name
    .cfi_endproc
#ifndef __APPLE__
.size \name, .-\name
#endif
.endm

entry hs_cycles
#ifdef __x86_64__
    rdtsc
    shlq $32, %rdx
    orq %rdx, %rax
#else
    mrs x0, cntvct_el0
#endif
    ret
end hs_cycles

entry hs_capture_regs
#ifdef __x86_64__
    movq (%rsp), %rax
    leaq 8(%rsp), %rcx
    movq %rax, (%rdi)
    movq %rcx, 8(%rdi)
    movq %rbp, 16(%rdi)
    movq $0, 24(%rdi)
#else
    mov x1, sp
    stp x30, x1, [x0]
    stp x29, x30, [x0, #16]
#endif
    ret
end hs_capture_regs

#ifndef __APPLE__
.section .note.GNU-stack,"",%progbits
#endif
