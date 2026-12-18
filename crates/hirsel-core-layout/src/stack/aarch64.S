.text
.p2align 2

.macro entry name, root=1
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
    .if \root
    .cfi_def_cfa sp, 0
    .cfi_undefined x30
    .endif
.endm

.macro end name
    .cfi_endproc
#ifndef __APPLE__
.size \name, .-\name
#endif
.endm

entry hs_switch
    sub sp, sp, #176
    stp x19, x20, [sp, #0]
    stp x21, x22, [sp, #16]
    stp x23, x24, [sp, #32]
    stp x25, x26, [sp, #48]
    stp x27, x28, [sp, #64]
    stp x29, x30, [sp, #80]
    stp d8, d9, [sp, #96]
    stp d10, d11, [sp, #112]
    stp d12, d13, [sp, #128]
    stp d14, d15, [sp, #144]
    mrs x2, fpcr
    str x2, [sp, #160]
    mov x2, sp
    str x2, [x0]
    mov sp, x1
Lrestore:
    ldp x19, x20, [sp, #0]
    ldp x21, x22, [sp, #16]
    ldp x23, x24, [sp, #32]
    ldp x25, x26, [sp, #48]
    ldp x27, x28, [sp, #64]
    ldp x29, x30, [sp, #80]
    ldp d8, d9, [sp, #96]
    ldp d10, d11, [sp, #112]
    ldp d12, d13, [sp, #128]
    ldp d14, d15, [sp, #144]
    ldr x2, [sp, #160]
    msr fpcr, x2
    isb
    add sp, sp, #176
    ret
end hs_switch

entry hs_switch_abandon
    mov sp, x0
    b Lrestore
end hs_switch_abandon

entry hs_resume_saved
    b Lrestore
end hs_resume_saved

entry hs_fiber_start
    mov x0, x19
    mov x1, x20
    blr x21
    brk #0
end hs_fiber_start

#ifndef __APPLE__
.section .text.hs_fp_reset,"ax",%progbits
#endif
entry hs_fp_reset, 0
    msr fpcr, xzr
    msr fpsr, xzr
    isb
    ret
end hs_fp_reset

#ifndef __APPLE__
.section .text.hs_ct_barrier,"ax",%progbits
#endif
entry hs_ct_barrier, 0
    ret
end hs_ct_barrier

#ifdef __linux__
.section .text.hs_pidfd_open,"ax",%progbits
entry hs_pidfd_open, 0
    mov x8, #434
    mov x1, xzr
    svc #0
    ret
end hs_pidfd_open

.section .text.hs_pidfd_send_signal,"ax",%progbits
entry hs_pidfd_send_signal, 0
    mov x8, #424
    mov x2, xzr
    mov x3, xzr
    svc #0
    ret
end hs_pidfd_send_signal

.section .text.hs_syscall6,"ax",%progbits
entry hs_syscall6, 0
    lsr x9, x0, #16
    cbnz x9, 2f
    adr x9, .Lsyscalls
    mov w10, #13
0:
    ldrh w11, [x9], #2
    cmp w0, w11
    b.eq 1f
    subs w10, w10, #1
    b.ne 0b
2:
    mov x0, #-38
    ret
1:
    mov x8, x0
    mov x0, x1
    mov x1, x2
    mov x2, x3
    mov x3, x4
    mov x4, x5
    mov x5, x6
    svc #0
    ret
.Lsyscalls:
    // capget, futex, rt_sigaction, rt_sigprocmask, gettid, renameat2,
    // io_uring_setup/enter/register, clone3, close_range, openat2, epoll_pwait2.
    .short 90, 98, 134, 135, 178, 276, 425, 426, 427, 435, 436, 437, 441
end hs_syscall6
#endif

#ifndef __APPLE__
.section .note.GNU-stack,"",%progbits
#endif
