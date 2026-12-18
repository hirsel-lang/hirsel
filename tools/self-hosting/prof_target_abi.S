// Adapt the fixed Direct pair return convention at the two boundaries.
// The only mutable scratch is a fresh, stack-borrowed Bytes per invocation.
.text
.macro begin sym
    .globl \sym
    .hidden \sym
    .type \sym,%function
\sym:
.endm

.macro observation name
    begin hp_proc_\name
#if defined(__x86_64__)
    sub $8, %rsp
    call hp_os_\name
    add $8, %rsp
    xor %edx, %edx
#elif defined(__aarch64__)
    stp x29, x30, [sp, #-16]!
    bl hp_os_\name
    mov x1, xzr
    ldp x29, x30, [sp], #16
#else
#error unsupported profiler target
#endif
    ret
    .size hp_proc_\name, .-hp_proc_\name
.endm

.macro owner name, scratch
    begin hirsel_kernel_prof_\name
#if defined(__x86_64__)
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    .if \scratch
    sub $4096, %rsp
    movb $0, (%rsp)
    sub $4096, %rsp
    movb $0, (%rsp)
    sub $32, %rsp
    lea 8(%rsp), %rax
    mov %rax, (%rsp)
    lea 32(%rsp), %rax
    mov %rax, 8(%rsp)
    movq $0, 16(%rsp)
    movq $8192, 24(%rsp)
    mov %rsp, %rsi
    .endif
    call hp_attach_\name
    test %rdx, %rdx
    mov $-5, %rcx
    cmovne %rcx, %rax
    .if \scratch
    add $8224, %rsp
    .endif
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
#elif defined(__aarch64__)
    stp x29, x30, [sp, #-96]!
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    .if \scratch
    sub sp, sp, #4096
    str xzr, [sp]
    sub sp, sp, #4096
    str xzr, [sp]
    sub sp, sp, #32
    add x2, sp, #8
    add x3, sp, #32
    stp x2, x3, [sp]
    mov x2, #8192
    stp xzr, x2, [sp, #16]
    mov x1, sp
    .endif
    bl hp_attach_\name
    cmp x1, #0
    mov x2, #-5
    csel x0, x0, x2, eq
    .if \scratch
    add sp, sp, #8192
    add sp, sp, #32
    .endif
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x23, x24, [sp, #48]
    ldp x25, x26, [sp, #64]
    ldp x27, x28, [sp, #80]
    ldp x29, x30, [sp], #96
#endif
    ret
    .size hirsel_kernel_prof_\name, .-hirsel_kernel_prof_\name
.endm

observation dir
observation stat
observation fdinfo
observation exe
observation poll
observation close
owner open, 1
owner ready, 1
owner close, 0
.section .note.GNU-stack,"",%progbits
