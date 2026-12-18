// The placer replaces the trap with adrp x16 and patches the next low
// twelve bits only after it has authenticated the shell and its imports.
.macro IMPORT
    brk #1
    ldr x16, [x16]
    blr x16
.endm

// Direct may use every AAPCS64 nonvolatile integer register except x28
// (the running fiber's Context) and x29 (the frame pointer).
.macro ENTER_TASK
    stp x29, x30, [sp, #-96]!
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    mov x28, x0
.endm
.macro LEAVE_TASK
    ldp x27, x28, [sp, #80]
    ldp x25, x26, [sp, #64]
    ldp x23, x24, [sp, #48]
    ldp x21, x22, [sp, #32]
    ldp x19, x20, [sp, #16]
    ldp x29, x30, [sp], #96
    ret
.endm

.macro FINISH
    mov w0, wzr
    cbz x1, .Ldone\@
    lsr x2, x1, #8
    and w9, w1, #255
    cmp w9, #255
    b.eq .Lfailed\@
    mov w1, #0
    cmp w9, #1
    b.eq .Lraise\@
    mov w1, #2
    cmp w9, #8
    b.eq .Lraise\@
    mov w1, #1
    cmp w9, #3
    b.eq .Lraise\@
    mov w1, #3
.Lraise\@:
    mov x0, x28
    IMPORT
.Lfailed\@:
    mov w0, #1
.Ldone\@:
.endm

.section .text.task_start
    brk #2
    add x16, x16, #0
    mov x19, x16
    ldr x9, [x1, #-8]
    cmp x9, w0, uxtw
    b.ne .Lrefused
    // Descend from STATE by the static header size. Map full 64 KiB
    // pages so this works with all Linux arm64 base page sizes.
    ldr x9, [x19], #8
    mov x20, #0x400000
    sub x20, x20, #4096
    sub x21, x20, x9
    and x22, x21, #-65536
    mov x23, #0x400000
    sub x23, x23, x22
    mov x0, x22
    mov x1, x23
    mov x2, #3
    mov x3, #34
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    cmp x0, x22
    b.ne .Lrefused
.Lheaders:
    cmp x20, x21
    b.eq .Lprotect
    ldp w9, w10, [x19], #8
    stp x9, x10, [x20, #-16]!
    str x19, [x20, #-8]!
    add x19, x19, x9
    add x19, x19, #7
    and x19, x19, #-8
    b .Lheaders
.Lprotect:
    mov x0, x22
    mov x1, x23
    mov x2, #1
    mov x8, #226
    svc #0
    cbnz x0, .Lrefused
    sub sp, sp, #384
    mov x9, sp
    mov x10, #24
.Lzero:
    stp xzr, xzr, [x9], #16
    subs x10, x10, #1
    b.ne .Lzero
    mov x9, #67108864
    str x9, [sp]
    mov x9, #512
    str x9, [sp, #40]
    mov x9, #1
    mov w10, #2
    stp w9, w10, [sp, #48]
    add x10, sp, #320
    stp x10, x9, [sp, #56]
    mov x9, #9
    str x9, [sp, #320]
    ldr x9, [x19], #8
    stp x19, x9, [sp, #352]
    mov x0, sp
    add x1, sp, #336
    add x2, sp, #352
    adr x3, .Lroot
    IMPORT
    and w0, w0, #255
    b .Lexit
.Lrefused:
    mov w0, #103
.Lexit:
    mov x8, #94
    svc #0
    brk #0
.Lroot:
    ENTER_TASK
    ldr x0, [x1, #24]
    ldr x0, [x0]
    str x2, [sp, #-16]!
    bl .
    ldr x9, [sp], #16
    cbnz x1, .Lend
    cbz x0, .Lend
    mov w10, #2
    strb w10, [x9]
    strb w2, [x9, #1]
.Lend:
    FINISH
    LEAVE_TASK

.section .text.task_callback
    adr x0, .Lchild
    mov x1, xzr
    b .Lskip
.Lchild:
    ENTER_TASK
    mov x0, x1
    mov x1, x2
    bl .
    bl .
    LEAVE_TASK
.Lskip:

.section .text.task_status
    str x30, [sp, #-16]!
    FINISH
    ldr x30, [sp], #16
    ret

.macro CALL
    str x30, [sp, #-16]!
    IMPORT
    ldr x30, [sp], #16
.endm
.macro RETURN
    mov x1, xzr
    ret
.endm
.macro CONTEXT
    mov x1, x0
    mov x0, x28
.endm
.macro THREE
    mov x3, x2
    mov x2, x1
    CONTEXT
.endm
.macro STATUS
    and w1, w1, #255
    cbz w1, .Lok\@
    mov w1, #255
.Lok\@:
    ret
.endm

.section .text.task_spawn
    // x8 points to the indirect result. The layout is the caller's
    // temporary copy of the 64-byte by-value aggregate.
    str x30, [sp, #-32]!
    add x8, sp, #8
    mov x6, x5
    mov x5, x4
    mov x4, x3
    THREE
    IMPORT
    ldp x0, x2, [sp, #8]
    ldrb w1, [sp, #24]
    ldr x30, [sp], #32
    STATUS

.section .text.task_join
    str x30, [sp, #-32]!
    add x8, sp, #8
    THREE
    IMPORT
    ldrb w0, [sp, #8]
    ldr x2, [sp, #16]
    ldrb w1, [sp, #24]
    ldr x30, [sp], #32
    STATUS

.section .text.task_try_join
    mov x2, x1
    CONTEXT
    CALL
    and w0, w0, #255
    mov x2, x1
    RETURN

.section .text.task_cancel
    CONTEXT
    CALL
    RETURN

.section .text.task_causes_drop
    CALL
    RETURN

.section .text.task_limit_exit
    mov x0, x28
    CALL
    RETURN

.section .text.task_limit_enter
    str x30, [sp, #-32]!
    add x8, sp, #8
    CONTEXT
    IMPORT
    ldr x0, [sp, #8]
    ldr x2, [sp, #24]
    ldr x30, [sp], #32
    RETURN

.macro CHECK
    CONTEXT
    CALL
    mov w1, w0
    STATUS
.endm

.section .text.task_tick
    ldr x9, [x28, #16]
    subs x9, x9, #1
    str x9, [x28, #16]
    b.gt .Lpaid
    CHECK
.Lpaid:
    RETURN

.section .text.task_check_cancel
    CHECK

.section .text.task_drop
    cbz x0, .Lempty
    CHECK
.Lempty:
    RETURN

.section .text.task_raise_capacity
    THREE
    CALL
    mov w1, #255
    ret

.section .text.task_raise_string
    cbz x0, .Lassert
    ldp x2, x3, [x0]
    b .Lmessage
.Lassert:
    adr x2, .Ltext
    mov x3, #6
.Lmessage:
    mov x4, xzr
    mov x0, x28
    CALL
    mov w1, #255
    ret
.Ltext:
    .ascii "assert"
    .short 0

.section .text.task_step_enter
    THREE
    CALL
    and w0, w0, #255
    RETURN

.section .text.task_step_clamped
    mov x2, x1
    CONTEXT
    CALL
    RETURN

.section .text.task_step_leave
    mov x0, x28
    CALL
    RETURN

.section .text.task_step_catch
    mov x0, x28
    CALL
    and w0, w0, #255
    mov x2, x1
    RETURN
