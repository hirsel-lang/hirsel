#ifdef __linux__
#include <asm/unistd.h>
.text
.macro raw name, number
.hidden hs_child_\name
.globl hs_child_\name
.type hs_child_\name, %function
hs_child_\name:
    .cfi_startproc
#ifdef __x86_64__
    mov %rcx, %r10
    mov $\number, %eax
    syscall
#elif defined(__aarch64__)
    mov x8, #\number
    svc #0
#else
#error unsupported Linux child ABI
#endif
    ret
    .cfi_endproc
.size hs_child_\name, .-hs_child_\name
.endm

// The pinned Linux headers predate clone3 and close_range on both architectures.
raw clone3, 435
raw close_range, 436
raw fcntl, __NR_fcntl
raw dup3, __NR_dup3
raw fchdir, __NR_fchdir
raw setsid, __NR_setsid
raw action, __NR_rt_sigaction
raw mask, __NR_rt_sigprocmask
raw prctl, __NR_prctl
raw getppid, __NR_getppid
raw ioctl, __NR_ioctl
raw execve, __NR_execve
raw write, __NR_write
raw exit, __NR_exit
.section .note.GNU-stack,"",%progbits
#endif
