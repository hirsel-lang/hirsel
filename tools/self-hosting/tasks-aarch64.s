// The placer replaces the trap with adrp x16 and patches the next low
// twelve bits only after it has authenticated the shell and its imports.
.equ STATE, 0x400000
.equ ARM_HWCAP_FROM_BASE, 1016
.macro IMPORT
    brk #1
    ldr x16, [x16]
    blr x16
.endm

// The compiler may use every AAPCS64 nonvolatile integer register except x28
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

// Keep AT_HWCAP for routines that choose by CPU feature, before its page is sealed. The
// auxiliary vector follows the environment on the entry stack.
.macro HWCAP stack
    ldr x9, [\stack]
    add x9, \stack, x9, lsl #3
    add x9, x9, #16
.Lhwenv\@:
    ldr x10, [x9], #8
    cbnz x10, .Lhwenv\@
.Lhwaux\@:
    ldp x10, x11, [x9], #16
    cbz x10, .Lhwdone\@
    cmp x10, #16                    // AT_HWCAP
    b.ne .Lhwaux\@
    mov x10, #STATE
    sub x10, x10, #ARM_HWCAP_FROM_BASE // native.ARM_HWCAP
    str x11, [x10]
.Lhwdone\@:
.endm

.macro FINISH
    mov w0, wzr
    and w9, w1, #255
    cbz w9, .Ldone\@
    ubfx x2, x1, #8, #55
    cmp w9, #255
    b.eq .Lrecorded\@
    mov x10, x1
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
    tbz x10, #63, .Lappend\@
    orr w1, w1, #128
.Lappend\@:
    mov x0, x28
    IMPORT
    b .Lfailed\@
.Lrecorded\@:
    cbz x2, .Lfailed\@
    ldr x10, [x28, #200]
    cbz x10, .Lfailed\@
    tbnz x1, #63, .Lset_site\@
    // The kernel keeps a link of the chain in ctx + 632 (causes.hirsel). A cause's own link is
    // its fifth word.
    ldr x11, [x28, #632]
    cbz x11, .Ltail_site\@
    sub x10, x11, #32
.Ltail_site\@:
    ldr x11, [x10, #32]
    cbz x11, .Lset_site\@
    mov x10, x11
    b .Ltail_site\@
.Lset_site\@:
    ldr x11, [x10, #24]
    cbnz x11, .Lfailed\@
    str x2, [x10, #24]
.Lfailed\@:
    mov w0, #1
.Ldone\@:
.endm

.section .text.task_callback
    adr x0, .Lchild
    mov x1, xzr
    b .Lskip
.Lchild:
    ENTER_TASK
    mov x0, x1
    mov x1, x2
    mov x2, x3
    mov x3, x4
    mov x4, x5
    mov x5, x6
    bl .
    bl .
    LEAVE_TASK
.Lskip:

.section .text.task_status
    cbz x1, .Lstatus_ok
    str x30, [sp, #-16]!
    FINISH
    ldr x30, [sp], #16
.Lstatus_ok:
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

// The check a waiting operation makes before anything else. Without a visible request it
// makes no call, so an observed run counts only explicit checks.
.section .text.task_poll_cancel
    ldrb w9, [x28, #176]
    cbz w9, .Lunrequested
    ldr x9, [x28, #184]
    cbnz x9, .Lunrequested
    CHECK
.Lunrequested:
    RETURN

// Context.task points to the scheduler's Task, whose input starts with
// the spawn grant. The root has no Task and reads Config.root_limit.
.section .text.task_root_limit
    ldr x0, [x28, #232]
    cbz x0, .Lroot_config
    ldr x0, [x0, #64]
    b .Lread_limit
.Lroot_config:
    ldr x0, [x28, #160]
.Lread_limit:
    ldr x0, [x0]
    RETURN

.section .text.task_work_steps
    mov x9, xzr
    cbz x0, .Lwork_add_weight
    sub x9, x0, #1
    lsr x9, x9, x1
    add x9, x9, #1
.Lwork_add_weight:
    adds x9, x9, x2
    b.cs .Lwork_slow
    ldr x10, [x28, #16]
    cmp x9, x10
    b.hs .Lwork_slow
    sub x10, x10, x9
    str x10, [x28, #16]
    RETURN
.Lwork_slow:
    mov x4, x3
    mov x3, x2
    mov x2, x1
    CHECK

.section .text.task_foreign_call
    mov x4, x3
    mov x3, x2
    mov x2, x1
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

.section .text.task_test_start
    brk #2
    add x16, x16, #0
    mov x19, x16
    ldr x9, [x1, #-8]
    cmp x9, w0, uxtw
    b.ne .Ltrefused
    sub x24, x1, #8
    ldr x9, [x19], #8
    mov x20, #STATE
    sub x20, x20, #4096
    sub x21, x20, x9
    mov x22, #0x100000
    mov x23, #0x300000
    mov x0, x22
    mov x1, x23
    mov x2, #3
    mov x3, #34
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    cmp x0, x22
    b.ne .Ltrefused
.Ltheaders:
    cmp x20, x21
    b.eq .Ltprotect
    ldp w9, w10, [x19], #8
    stp x9, x10, [x20, #-16]!
    str x19, [x20, #-8]!
    add x19, x19, x9
    add x19, x19, #7
    and x19, x19, #-8
    b .Ltheaders
.Ltprotect:
    ldr x10, .Ltpool
    mov x11, x22
    cbz x10, 2f
1:  ldr x9, [x19], #8
    str x9, [x11], #8
    subs x10, x10, #8
    b.ne 1b
2:  mov x9, #STATE
    sub x9, x9, #4096
    str x24, [x9]
    HWCAP x24
    mov x0, x22
    mov x1, x23
    mov x2, #1
    mov x8, #226
    svc #0
    cbnz x0, .Ltrefused
    ldr x25, .Ltlimit
    sub sp, sp, #384
    mov x9, sp
    mov x10, #24
.Ltzero:
    stp xzr, xzr, [x9], #16
    subs x10, x10, #1
    b.ne .Ltzero
    cbz x25, .Ltscoped
    str x25, [sp]
    // Grant Tasks, and with bit 58 say that the process exits after the run.
    mov x9, #512
    movk x9, #0x400, lsl #48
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
    adr x3, .Ltroot
    b .Ltrun
.Ltscoped:
    mov x0, x22
    add x1, x22, #320
    adr x2, .Ltroot
.Ltrun:
    IMPORT
    and w0, w0, #255
    b .Ltexit
.Ltrefused:
    mov w0, #103
.Ltexit:
    mov x8, #94
    svc #0
    brk #0
.Ltroot:
    ENTER_TASK
    ldr x9, .Ltlimit
    cbz x9, 1f
    ldr x10, [x1, #24]
    ldr x1, [x10]
1:  mov x9, #STATE
    sub x9, x9, #4096
    ldr x0, [x9]
    str x2, [sp, #-16]!
    bl .
    ldr x9, [sp], #16
    cbnz x1, .Ltend
    cbz x0, .Ltend
    mov w10, #2
    strb w10, [x9]
    strb w2, [x9, #1]
.Ltend:
    FINISH
    LEAVE_TASK

.Ltpool: .quad 0
.Ltlimit: .quad 0

.section .text.task_stack_check
    mov x9, sp
    ldr x10, [x28, #24]
    cmp x9, x10
    b.lo .Lstack_out
    RETURN
.Lstack_out:
    CHECK

.section .text.task_isolate_enter
    mov x1, x0
    mov x0, x28
    CALL
    and w0, w0, #255
    mov x2, x1
    RETURN

.section .text.task_isolate_leave
    mov x0, x28
    CALL
    RETURN

.section .text.task_isolate_catch
    str x30, [sp, #-16]!
    mov x1, x0
    FINISH
    mov x0, x28
    IMPORT
    ldr x30, [sp], #16
    STATUS

.section .text.task_reserve_pair
    CONTEXT
    CALL
    mov x2, x1
    RETURN

.section .text.task_reserve_catch
    stp x30, x1, [sp, #-16]!
    mov x1, x0
    FINISH
    ldr x1, [sp, #8]
    mov x0, x28
    IMPORT
    ldr x30, [sp], #16
    STATUS

.section .text.task_fail_causes
    CHECK

.section .text.task_clean_fail
    stp x30, x19, [sp, #-16]!
    mov x19, x1
    mov x1, x0
    FINISH
    cbz w0, .Lcf_done
    ldrb w9, [x19, #40]
    orr w9, w9, #1
    strb w9, [x19, #40]
.Lcf_done:
    ldp x30, x19, [sp], #16
    RETURN

.section .text.task_client_drop
    cbz x0, .Lclient_empty
    CONTEXT
    CALL
.Lclient_empty:
    RETURN

.section .text.task_conn_new
    stp x30, x0, [sp, #-16]!
    mov x8, x0
    mov x0, x28
    IMPORT
    ldp x30, x9, [sp], #16
    ldrb w1, [x9, #24]
    STATUS

.section .text.task_conn_send
    mov x4, x3
    THREE
    CALL
    lsr w1, w0, #8
    and w0, w0, #255
    STATUS

.section .text.task_conn_receive
    mov x4, x3
    THREE
    CALL
    mov x2, x1
    lsr x1, x0, #8
    STATUS

.section .text.task_conn_receive_until
    ldp x1, x2, [x0]
    ldp x3, x4, [x0, #16]
    ldp x5, x6, [x0, #32]
    mov x0, x28
    CALL
    mov x2, x1
    lsr x1, x0, #8
    STATUS

.section .text.task_channel_new
    stp x30, x19, [sp, #-48]!
    mov x19, x3
    add x8, sp, #16
    THREE
    IMPORT
    ldr x9, [sp, #16]
    str x9, [x19]
    ldr x9, [sp, #24]
    str x9, [x19, #8]
    ldr x9, [sp, #32]
    str x9, [x19, #16]
    ldrb w1, [sp, #40]
    ldp x30, x19, [sp], #48
    STATUS

.section .text.task_channel_send
    THREE
    CALL
    lsr w1, w0, #8
    and w0, w0, #255
    STATUS

.section .text.task_channel_try_send
    CALL
    and w0, w0, #255
    RETURN

.section .text.task_channel_receive
    THREE
    CALL
    lsr w1, w0, #8
    and w0, w0, #255
    STATUS

.section .text.task_channel_try_receive
    CALL
    and w0, w0, #255
    RETURN

.section .text.task_sender_drop
    cbz x0, .Lsd_empty
    CALL
.Lsd_empty:
    RETURN

.section .text.task_receiver_drop
    cbz x0, .Lrd_empty
    CHECK
.Lrd_empty:
    RETURN

.section .text.task_list_new
    str x30, [sp, #-48]!
    mov x0, x28
    mov x1, #32
    mov x2, xzr
    IMPORT
    cbnz x0, .Ltln_got
    add x8, sp, #16
    mov x0, x28
    mov x1, xzr
    mov x2, #32
    mov x3, #8
    mov x4, xzr
    mov x5, xzr
    mov x6, xzr
    IMPORT
    ldr x0, [sp, #16]
    cbz x0, .Ltln_oom
.Ltln_got:
    ldr x30, [sp], #48
    RETURN
.Ltln_oom:
    mov x0, x28
    mov x1, xzr
    ldr x2, [sp, #24]
    ldr x3, [sp, #32]
    IMPORT
    ldr x30, [sp], #48
    mov w1, #255
    ret

.section .text.task_map_alloc
    stp x30, x20, [sp, #-48]!
    mov x20, x1
    adds x1, x0, #16
    b.cs .Ltma_ovf
    str x1, [sp, #40]
    mov x0, x28
    mov x2, x20
    IMPORT
    cbnz x0, .Ltma_got
    ldr x2, [sp, #40]
    add x8, sp, #16
    mov x0, x28
    mov x1, xzr
    mov x3, #16
    mov x4, x20
    mov x5, xzr
    mov x6, xzr
    IMPORT
    ldr x0, [sp, #16]
    cbz x0, .Ltma_oom
.Ltma_got:
    str x20, [x0], #16
    ldp x30, x20, [sp], #48
    RETURN
.Ltma_ovf:
    mov x2, #-1
    mov x3, xzr
    b .Ltma_raise
.Ltma_oom:
    ldr x2, [sp, #24]
    ldr x3, [sp, #32]
.Ltma_raise:
    mov x0, x28
    mov x1, xzr
    IMPORT
    ldp x30, x20, [sp], #48
    mov w1, #255
    ret

.section .text.task_free
    cbz x0, .Ltf_empty
    stp x30, x19, [sp, #-16]!
    sub x19, x0, #16
    ldr x2, [x19]
    mov x1, x19
    mov x0, x28
    IMPORT
    tbnz w0, #0, .Ltf_done
    ldr x2, [x19]
    mov x1, x19
    mov x0, x28
    IMPORT
.Ltf_done:
    ldp x30, x19, [sp], #16
.Ltf_empty:
    RETURN

.section .text.task_free_list
    cbz x0, .Ltfl_empty
    stp x30, x19, [sp, #-16]!
    mov x19, x0
    ldr x1, [x19]
    cbz x1, .Ltfl_hdr
    ldr x2, [x19, #24]
    mov x0, x28
    IMPORT
    tbz w0, #0, .Ltfl_data
.Ltfl_hdr:
    mov x0, x28
    mov x1, x19
    mov x2, xzr
    IMPORT
    tbz w0, #0, .Ltfl_header
    ldp x30, x19, [sp], #16
.Ltfl_empty:
    RETURN
.Ltfl_data:
    ldr x1, [x19]
    ldr x2, [x19, #24]
    mov x0, x28
    IMPORT
    b .Ltfl_hdr
.Ltfl_header:
    mov x0, x28
    mov x1, x19
    mov x2, xzr
    IMPORT
    ldp x30, x19, [sp], #16
    RETURN

.section .text.task_list_reserve
    stp x30, x19, [sp, #-112]!
    stp x20, x21, [sp, #16]
    stp x22, x23, [sp, #32]
    stp x24, x25, [sp, #48]
    mov x19, x0
    mov x20, x1
    mov x21, x3
    ldr x9, [x19, #8]
    ldr x10, [x19, #16]
    adds x22, x9, x2
    b.cs .Ltlr_ovf
    cmp x22, x10
    b.hi .Ltlr_grow
    str x22, [x19, #8]
    mul x9, x9, x20
    ldr x0, [x19]
    add x0, x0, x9
    b .Ltlr_ret
.Ltlr_grow:
    adds x23, x10, x10
    csinv x23, x23, xzr, cc
    cmp x23, x22
    csel x23, x23, x22, hs
    cmp x23, x4
    csel x23, x23, x4, hs
    mul x24, x23, x20
    umulh x9, x23, x20
    cbnz x9, .Ltlr_ovf
    mov x2, x24
    cbnz x2, .Ltlr_phys_ok
    mov x2, #8
.Ltlr_phys_ok:
    mov x3, x5  // backing alignment, independent of logical charge
    mov x5, xzr
    mul x25, x23, x21
    umulh x9, x23, x21
    cbnz x9, .Ltlr_chg_ovf
    adds x25, x25, #7
    b.cs .Ltlr_chg_ovf
    and x25, x25, #-8
    cmp x3, #32
    b.hi .Ltlr_chg_done
    stp x2, x3, [sp, #96]
    mov x0, x28
    mov x1, x2
    mov x2, x25
    IMPORT
    str x0, [sp, #64]
    mov x11, x0
    cbnz x0, .Ltlr_got
    ldp x2, x3, [sp, #96]
    mov x5, xzr
    b .Ltlr_chg_done
.Ltlr_ovf:
    // The allocator refuses an overflow with the room its budget has.
    mov x2, #8
    mov x3, x5
.Ltlr_chg_ovf:
    mov x5, #1
    mov x25, #-1
.Ltlr_chg_done:
    add x8, sp, #64
    mov x0, x28
    mov x1, xzr
    mov x4, x25
    mov x6, xzr
    IMPORT
    ldr x11, [sp, #64]
    cbz x11, .Ltlr_oom
.Ltlr_got:
    ldr x12, [x19]
    ldr x13, [x19, #8]
    mul x13, x13, x20
    mov x9, x11
    mov x10, x13
.Ltlr_cp8:
    cmp x10, #8
    b.lo .Ltlr_cp1
    ldr x14, [x12], #8
    str x14, [x9], #8
    sub x10, x10, #8
    b .Ltlr_cp8
.Ltlr_cp1:
    cbz x10, .Ltlr_free_old
    ldrb w14, [x12], #1
    strb w14, [x9], #1
    sub x10, x10, #1
    b .Ltlr_cp1
.Ltlr_free_old:
    ldr x1, [x19]
    cbz x1, .Ltlr_commit
    ldr x2, [x19, #24]
    mov x0, x28
    IMPORT
    tbnz w0, #0, .Ltlr_commit
    ldr x1, [x19]
    ldr x2, [x19, #24]
    mov x0, x28
    IMPORT
.Ltlr_commit:
    ldr x11, [sp, #64]
    ldr x13, [x19, #8]
    mul x13, x13, x20
    str x11, [x19]
    str x22, [x19, #8]
    str x23, [x19, #16]
    str x25, [x19, #24]
    add x0, x11, x13
.Ltlr_ret:
    ldp x24, x25, [sp, #48]
    ldp x22, x23, [sp, #32]
    ldp x20, x21, [sp, #16]
    ldp x30, x19, [sp], #112
    RETURN
.Ltlr_oom:
    ldr x2, [sp, #72]
    ldr x3, [sp, #80]
    mov x0, x28
    mov x1, xzr
    IMPORT
    ldp x24, x25, [sp, #48]
    ldp x22, x23, [sp, #32]
    ldp x20, x21, [sp, #16]
    ldp x30, x19, [sp], #112
    mov w1, #255
    ret

.section .text.task_sha256
    stp x30, x19, [sp, #-160]!
    stp x20, x21, [sp, #16]
    stp x22, x23, [sp, #32]
    ldr x19, [x0]
    ldr x20, [x0, #8]
    adds x21, x20, #72
    b.cs .Ltsh_ovf
    and x21, x21, #-64
    add x8, sp, #48
    mov x0, x28
    mov x1, xzr
    mov x2, x21
    mov x3, #8
    mov x4, xzr
    mov x5, xzr
    mov x6, xzr
    IMPORT
    ldr x22, [sp, #48]
    cbz x22, .Ltsh_oom
    mov x9, x22
    mov x10, x19
    mov x11, x20
.Ltsh_c1:
    cbz x11, .Ltsh_pad
    ldrb w12, [x10], #1
    strb w12, [x9], #1
    sub x11, x11, #1
    b .Ltsh_c1
.Ltsh_pad:
    mov w12, #0x80
    strb w12, [x9]
    lsl x12, x20, #3
    rev x12, x12
    sub x13, x21, #8
    str x12, [x22, x13]
    add x9, sp, #80
    ldr w10, .Ltsh_iv0
    str x10, [x9]
    ldr w10, .Ltsh_iv1
    str x10, [x9, #8]
    ldr w10, .Ltsh_iv2
    str x10, [x9, #16]
    ldr w10, .Ltsh_iv3
    str x10, [x9, #24]
    ldr w10, .Ltsh_iv4
    str x10, [x9, #32]
    ldr w10, .Ltsh_iv5
    str x10, [x9, #40]
    ldr w10, .Ltsh_iv6
    str x10, [x9, #48]
    ldr w10, .Ltsh_iv7
    str x10, [x9, #56]
    mov x0, x9
    mov x1, x22
    lsr x2, x21, #6
    bl .
    mov x0, x28
    mov x1, x22
    mov x2, xzr
    IMPORT
    add x8, sp, #48
    mov x0, x28
    mov x1, xzr
    mov x2, #48
    mov x3, #16
    mov x4, xzr
    mov x5, xzr
    mov x6, xzr
    IMPORT
    ldr x0, [sp, #48]
    cbz x0, .Ltsh_oom
    add x0, x0, #16
    add x9, sp, #80
    mov x10, xzr
.Ltsh_out:
    cmp x10, #8
    b.hs .Ltsh_done
    ldr x11, [x9, x10, lsl #3]
    rev w11, w11
    str w11, [x0, x10, lsl #2]
    add x10, x10, #1
    b .Ltsh_out
.Ltsh_done:
    ldp x22, x23, [sp, #32]
    ldp x20, x21, [sp, #16]
    ldp x30, x19, [sp], #160
    RETURN
.Ltsh_ovf:
    mov x2, #-1
    mov x3, xzr
    b .Ltsh_raise
.Ltsh_oom:
    ldr x2, [sp, #56]
    ldr x3, [sp, #64]
.Ltsh_raise:
    mov x0, x28
    mov x1, xzr
    IMPORT
    ldp x22, x23, [sp, #32]
    ldp x20, x21, [sp, #16]
    ldp x30, x19, [sp], #160
    mov w1, #255
    ret
.Ltsh_iv0:
    .word 0x6a09e667
.Ltsh_iv1:
    .word 0xbb67ae85
.Ltsh_iv2:
    .word 0x3c6ef372
.Ltsh_iv3:
    .word 0xa54ff53a
.Ltsh_iv4:
    .word 0x510e527f
.Ltsh_iv5:
    .word 0x9b05688c
.Ltsh_iv6:
    .word 0x1f83d9ab
.Ltsh_iv7:
    .word 0x5be0cd19

.section .text.task_list_try_reserve
    # Native (l=x0, stride=x1, count=x2, logical=x3, minimum=x4, out_cap=x5) -> 0 ok, 1 refused.
    stp x30, x19, [sp, #-112]!
    stp x20, x21, [sp, #16]
    stp x22, x23, [sp, #32]
    stp x24, x25, [sp, #48]
    mov x19, x0
    mov x20, x1
    mov x21, x3
    mov x22, x5
    ldr x9, [x19, #8]
    ldr x10, [x19, #16]
    adds x11, x9, x2
    b.cs .Ltltr_ovf
    cmp x11, x10
    b.hi .Ltltr_grow
    mov x0, xzr
    b .Ltltr_ret
.Ltltr_grow:
    adds x23, x10, x10
    csinv x23, x23, xzr, cc
    cmp x23, x11
    csel x23, x23, x11, hs
    cmp x23, x4
    csel x23, x23, x4, hs
    mul x24, x23, x20
    umulh x9, x23, x20
    cbnz x9, .Ltltr_ovf
    mov x2, x24
    cbnz x2, .Ltltr_phys_ok
    mov x2, #8
.Ltltr_phys_ok:
    mov x5, xzr
    mul x25, x23, x21
    umulh x9, x23, x21
    cbnz x9, .Ltltr_chg_ovf
    adds x25, x25, #7
    b.cs .Ltltr_chg_ovf
    and x25, x25, #-8
    b .Ltltr_alloc
.Ltltr_ovf:
    mov x2, #8
.Ltltr_chg_ovf:
    mov x5, #1
    mov x25, #-1
.Ltltr_alloc:
    add x8, sp, #64
    mov x0, x28
    mov x1, xzr
    mov x3, #8
    mov x4, x25
    mov x6, xzr
    IMPORT
    ldr x11, [sp, #64]
    cbz x11, .Ltltr_oom
    ldr x12, [x19]
    ldr x13, [x19, #8]
    mul x13, x13, x20
    mov x9, x11
    mov x10, x13
.Ltltr_cp8:
    cmp x10, #8
    b.lo .Ltltr_cp1
    ldr x14, [x12], #8
    str x14, [x9], #8
    sub x10, x10, #8
    b .Ltltr_cp8
.Ltltr_cp1:
    cbz x10, .Ltltr_free_old
    ldrb w14, [x12], #1
    strb w14, [x9], #1
    sub x10, x10, #1
    b .Ltltr_cp1
.Ltltr_free_old:
    ldr x1, [x19]
    cbz x1, .Ltltr_commit
    ldr x2, [x19, #24]
    mov x0, x28
    IMPORT
.Ltltr_commit:
    ldr x11, [sp, #64]
    str x11, [x19]
    str x23, [x19, #16]
    str x25, [x19, #24]
    mov x0, xzr
.Ltltr_ret:
    ldp x24, x25, [sp, #48]
    ldp x22, x23, [sp, #32]
    ldp x20, x21, [sp, #16]
    ldp x30, x19, [sp], #112
    RETURN
.Ltltr_oom:
    ldr x9, [sp, #72]
    ldr x10, [sp, #80]
    stp x9, x10, [x22]
    mov x0, #1
    b .Ltltr_ret

.section .text.task_map_try_alloc
    # Native (physical=x0, charge=x1, overflow=x2, out_cap=x3) -> ptr+16 or 0.
    stp x30, x20, [sp, #-64]!
    str x21, [sp, #16]
    mov x20, x1
    mov x21, x3
    cbnz x2, .Ltmta_ovf
    adds x2, x0, #16
    b.cs .Ltmta_ovf
    mov x4, x1
    mov x5, xzr
    b .Ltmta_alloc
.Ltmta_ovf:
    mov x2, #16
    mov x4, #-1
    mov x5, #1
.Ltmta_alloc:
    add x8, sp, #32
    mov x0, x28
    mov x1, xzr
    mov x3, #16
    mov x6, xzr
    IMPORT
    ldr x0, [sp, #32]
    cbz x0, .Ltmta_oom
    str x20, [x0], #16
.Ltmta_ret:
    ldr x21, [sp, #16]
    ldp x30, x20, [sp], #64
    RETURN
.Ltmta_oom:
    ldr x9, [sp, #40]
    ldr x10, [sp, #48]
    stp x9, x10, [x21]
    mov x0, xzr
    b .Ltmta_ret

.section .text.scoped_start
    brk #2
    add x16, x16, #0
    mov x19, x16
    ldr x9, [x1, #-8]
    cmp x9, w0, uxtw
    b.ne .Lsrefused
    sub x24, x1, #8
    mov x22, #0x100000
    mov x23, #0x300000
    mov x0, x22
    mov x1, x23
    mov x2, #3
    mov x3, #34
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    cmp x0, x22
    b.ne .Lsrefused
    add x20, x22, x23
    sub x20, x20, #4096
    str x24, [x20]
    ldr x9, [x19], #8
    sub x21, x20, x9
.Lsheaders:
    cmp x20, x21
    b.eq .Lsgrants
    ldp w9, w10, [x19], #8
    stp x9, x10, [x20, #-16]!
    str x19, [x20, #-8]!
    add x19, x19, x9
    add x19, x19, #7
    and x19, x19, #-8
    b .Lsheaders
.Lsgrants:
    ldr x10, .Lssize
    mov x11, x22
.Lscopy:
    ldr x9, [x19], #8
    str x9, [x11], #8
    subs x10, x10, #8
    b.ne .Lscopy
    ldr x9, [x22, #16]
    cbz x9, .Largs_done
    ldr x10, [x24]
    add x11, x24, #8
    cbz x10, .Largs_empty
    sub x10, x10, #1
.Largs_empty:
    str x10, [x22, #16]
.Largs_next:
    cbz x10, .Largs_ready
    ldr x12, [x11, x10, lsl #3]
    mov x13, #0
.Largs_length:
    ldrb w14, [x12, x13]
    cbz w14, .Largs_push
    add x13, x13, #1
    b .Largs_length
.Largs_push:
    stp x12, x13, [sp, #-16]!
    sub x10, x10, #1
    b .Largs_next
.Largs_ready:
    mov x9, sp
    str x9, [x22, #8]
.Largs_done:
    HWCAP x24
    str x19, [x22, #144] // OsConfig.sources
    mov x0, x22
    sub x1, x23, #4096
    mov x2, #1
    mov x8, #226
    svc #0
    cbnz x0, .Lsrefused
    mov x0, x22
    add x1, x22, #320
    adr x2, .Lsroot
    IMPORT
    and w0, w0, #255
    b .Lsexit
.Lsrefused:
    mov w0, #103
.Lsexit:
    mov x8, #94
    svc #0
    brk #0
.Lsroot:
    ENTER_TASK
    mov x9, #STATE
    sub x9, x9, #4096
    ldr x0, [x9]
    str x2, [sp, #-16]!
    bl .
    ldr x9, [sp], #16
    cbnz x1, .Lsend
    cbz x0, .Lsend
    mov w10, #2
    strb w10, [x9]
    strb w2, [x9, #1]
.Lsend:
    FINISH
    LEAVE_TASK
.Lssize:
    .quad 0
