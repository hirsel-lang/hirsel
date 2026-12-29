// Native arguments x0..x5, results x0 and x2, status x1. x28 is the budget.
// The immutable header range ends below 4 MiB. Keep writable state on
// the next 64 KiB boundary even on kernels with smaller pages.
.arch armv8-a+crypto
.equ STATE, 0x400000
.equ ARM_HWCAP_FROM_BASE, 1016
.equ CAUSE_REQ, 2224
.equ FAIL_TEXT, 2240
.equ ROOT_LIMIT, 2248
.equ STACK_FLOOR, 2256
.equ OBSERVE, 2304
.equ ASSERTION, 3104
.equ ASSERTION_TEXT, ASSERTION+64

// Freed direct mappings kept for reuse, oldest first: the bytes used of the slots, the
// bytes they map, then (base, length) slots. A slot is at its end offset from CACHE.
.equ CACHE, 1552
.equ CACHE_FULL, 512
.equ CACHE_LIMIT, 33554432

// Whole pages inside free blocks of 8 KiB or more go back to the system once enough of them
// were freed and the heap holds four times what is charged. A free block's first word is its
// class, with the bytes it gave back above. Those bytes may read as anything afterwards.
.equ RETURN_CLASS, 144
.equ RETURN_STEP, 67108864
.equ LOOK_STEP, 4194304
// Every second allows a return of 16 MiB, so the time a program loses to fetching pages
// again stays a small share of its run, whatever it does with them. Seconds not used add up
// to CREDIT. A return waits for what is free, or for WORTH seconds when more is.
.equ PACE_SHIFT, 24
.equ CREDIT, 128
.equ WORTH, 8
// Bytes such blocks freed since the last return, and the count that looks again.
.equ FREED, 2080
.equ LOOK, 2088
// The second since which returns are allowed for, at first that of the first look.
.equ WHEN, 2096
// Bytes given back and not reused.
.equ AWAY, 2104
// Bytes of heap mappings, without the unused ends of the ones before the current.
.equ MAPPED, 2112

// Payloads through 2048 bytes have a class per 16 bytes, larger ones eight per doubling.
.equ LAST_CLASS, 184

// A list header takes 32 bytes, so its blocks wait on this class's list.
.equ HEADER_CLASS, 2
.equ HEADER_FREE, 64+8*HEADER_CLASS

// `main` of a program without tasks runs on a stack of its own, as each task does: STACK_SIZE
// bytes above a guard. Its frames may reach STACK_ALLOWANCE below the top, and cleanup after a
// refusal STACK_MARGIN further.
.equ STACK_SIZE, 16777216
.equ STACK_GUARD, 65536
.equ STACK_ALLOWANCE, 7864320
.equ STACK_MARGIN, 262144
.equ STACK_MAPPED, STACK_GUARD+STACK_SIZE

// openat2(x0, x1, x2, x3). A rename anywhere can interrupt a link's `..`
// with EAGAIN, so try again a bounded number of times.
.macro open_beneath
    sub sp, sp, #16
    mov x8, #64
    stp x0, x8, [sp]
.Lbeneath_again\@:
    ldr x0, [sp]
    mov x8, #437
    svc #0
    cmn x0, #11
    b.ne .Lbeneath_done\@
    ldr x8, [sp, #8]
    sub x8, x8, #1
    str x8, [sp, #8]
    cbnz x8, .Lbeneath_again\@
.Lbeneath_done\@:
    add sp, sp, #16
.endm
.macro finish
    mov x1, #0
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

// Keep x19..x\last for the caller, as every native member does. Each return in the body
// comes back here to restore them.
.macro keep last
    stp x29, x30, [sp, #-(16 + (\last - 17) / 2 * 16)]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    .if \last > 20
    stp x21, x22, [sp, #32]
    .endif
    .if \last > 22
    stp x23, x24, [sp, #48]
    .endif
    .if \last > 24
    stp x25, x26, [sp, #64]
    .endif
    bl .Lbody\@
    .if \last > 24
    ldp x25, x26, [sp, #64]
    .endif
    .if \last > 22
    ldp x23, x24, [sp, #48]
    .endif
    .if \last > 20
    ldp x21, x22, [sp, #32]
    .endif
    ldp x19, x20, [sp, #16]
    ldp x29, x30, [sp], #(16 + (\last - 17) / 2 * 16)
    ret
.Lbody\@:
.endm

.section .text.start,"ax"
.Lstart:
    brk #2
    add x16, x16, #0
    sub x25, x1, #8
    ldr x9, [x25]
    cmp x9, w0, uxtw
    b.ne .Lrefused
    mov x19, x16
    ldr x20, .Lconfig
    lsr x9, x20, #62
    cbz x9, .Lfeatures_ok
    mrs x10, id_aa64isar0_el1
    ubfx x10, x10, #4, #4
    cmp x9, #1
    cset x11, ne
    add x11, x11, #1
    cmp x10, x11
    b.hs .Lfeatures_ok
    adr x1, .Lcpu_msgs
    sub x9, x9, #1
1:  ldrb w2, [x1], #1
    cbz x9, 2f
    add x1, x1, x2
    sub x9, x9, #1
    b 1b
2:  mov x0, #2
    mov x8, #64
    svc #0
    b .Lrefused
.Lfeatures_ok:
    mov x0, #0x100000
    mov x1, #0x310000
    mov x2, #3
    mov x3, #34
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    cmp x0, #0x100000
    b.ne .Lrefused
    mov x21, #STATE
    sub x21, x21, #4096
    ldr x22, [x19], #8
    sub x22, x21, x22
.Lheaders:
    cmp x21, x22
    b.eq .Lgrants
    ldp w9, w10, [x19], #8
    stp x9, x10, [x21, #-16]!
    str x19, [x21, #-8]!
    add x19, x19, x9
    add x19, x19, #7
    and x19, x19, #-8
    b .Lheaders
.Lgrants:
    mov x9, #0x100000
    and x10, x20, #0x1ffffffffffffff8
    cbz x10, .Lseed
1:  ldr x11, [x19], #8
    str x11, [x9], #8
    subs x10, x10, #8
    b.ne 1b
.Lseed:
    tbz x20, #1, .Lseal
    mov x0, #STATE
    sub x0, x0, #16
    mov x1, #16
    mov x2, #0
    mov x8, #278
    svc #0
    cmp x0, #16
    mov x0, #7
    b.ne .Lexit
.Lseal:
    HWCAP x25
    mov x0, #0x100000
    mov x1, #0x300000
    mov x2, #1
    mov x8, #226
    svc #0
    cbnz x0, .Lrefused
    // rt_sigaction(SIGPIPE, SIG_IGN)
    mov x0, #13
    mov x9, #1
    stp x9, xzr, [sp, #-32]!
    stp xzr, xzr, [sp, #16]
    mov x1, sp
    mov x2, #0
    mov x3, #8
    mov x8, #134
    svc #0
    add sp, sp, #32
    // Raise soft RLIMIT_NOFILE to hard limit.
    sub sp, sp, #16
    mov x0, #0
    mov x1, #7
    mov x2, #0
    mov x3, sp
    mov x8, #261
    svc #0
    cbnz x0, .Lnofile_done
    ldp x9, x10, [sp]
    cmp x9, x10
    b.hs .Lnofile_done
    str x10, [sp]
    mov x0, #0
    mov x1, #7
    mov x2, sp
    mov x3, #0
    mov x8, #261
    svc #0
.Lnofile_done:
    add sp, sp, #16
    ldr x9, .Llimit
    cbz x9, 1f
    mov x10, #STATE
    str x9, [x10, #24]
    mvn x11, x9
    add x11, x11, #288
    str x11, [x10, #ROOT_LIMIT]
1:
    // Only standalone program entry owns the process environment.
    tbz x20, #2, .Lready
    add x10, x25, #8
    ldr x11, [x25]
    add x10, x10, x11, lsl #3
    add x10, x10, #8
.Lenv:
    ldr x11, [x10], #8
    cbz x11, .Lready
    adr x12, .Lalloc_fd
.Lcompare:
    ldrb w13, [x11], #1
    ldrb w14, [x12], #1
    cmp w13, w14
    b.ne .Lenv
    cbnz w14, .Lcompare
    mov x15, #STATE
    adr x10, .Lstart
    str x10, [x15, #OBSERVE]
.Lready:
    mov x0, #0
    mov x1, #STACK_MAPPED
    mov x2, #3
    mov x3, #0x122                  // private, anonymous, grows down
    movk x3, #2, lsl #16            // MAP_STACK
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    cmn x0, #4095
    b.hs .Lno_stack
    mov x19, x0
    mov x1, #STACK_GUARD
    mov x2, #0
    mov x8, #226
    svc #0
    cbnz x0, .Lno_stack
    mov x9, #STACK_MAPPED
    add x9, x19, x9
    mov sp, x9
    sub x9, x9, #STACK_ALLOWANCE
    sub x10, x9, #STACK_MARGIN
    mov x11, #STATE
    str x9, [x11, #STACK_FLOOR]     // native.STACK_FLOOR
    str x10, [x11, #(STACK_FLOOR + 8)]
    mov x0, x25
    mov x28, #-1
    .inst 0x94000000
    cbnz x1, .Luncaught
    ldr x9, .Lconfig
    tbz x9, #0, .Lexit
    cbz x0, .Lexit
    tbnz x0, #1, .Lrefused          // lower.refuse_exec
    and x0, x2, #255
    tbnz x9, #61, .Lexit            // native.exit_config
    sub x10, x0, #101               // 0 and 101 to 103 exit 1
    cmp x10, #3
    ccmp x0, #0, #4, hs
    csinc x0, x0, xzr, ne
.Lexit:
    mov x8, #94
    svc #0
.Lrefused:
    mov x0, #103
    b .Lexit
.Lno_stack:
    mov x0, #2
    adr x1, .Lno_memory
    mov x2, #21
    mov x8, #64
    svc #0
    mov x0, #102
    b .Lexit
.Luncaught:
    lsr x9, x1, #8
    and x10, x1, #255
    cmp x10, #255
    b.eq .Lfailed
    mov x11, #0
    mov x12, #STATE
    cmp x10, #5
    b.ne 2f
    ldr x13, [x12, #FAIL_TEXT]      // native.FAIL_TEXT
    cbz x13, .Lcause
    ldp x1, x2, [x13]
    b .Lreport
2:  cmp x10, #4
    b.ne 3f
    ldr x13, [x12, #FAIL_TEXT]
    cbz x13, .Lcause
    ldp x11, x12, [x13]
    b .Lcause
3:  cmp x10, #6
    b.ne .Lcause
    add x11, x12, #ASSERTION_TEXT   // native.ASSERTION + 64
    ldr x12, [x12, #ASSERTION]
.Lcause:
    adr x1, .Lcauses
1:  ldrb w2, [x1], #1
    subs x10, x10, #1
    b.eq .Lreport
    add x1, x1, x2
    b 1b
.Lreport:
    bl .Lsay
    cbz x9, .Ldetail
    // A place holds the bytes back to its file's name, the line and the column
    // (member.put_site). Nothing here allocates.
    mov x1, x9
    bl .Luleb
    mov x13, x1
    sub x1, x9, x0
    bl .Luleb
    mov x14, x1
    mov x15, x0
    sub sp, sp, #48
    mov w5, #0x6120
    movk w5, #0x2074, lsl #16       // " at "
    str w5, [sp]
    mov x1, sp
    mov x2, #4
    bl .Lsay
    mov x1, x14
    mov x2, x15
    bl .Lsay
    mov x1, x13
    bl .Luleb
    mov x14, x0
    bl .Luleb
    // ":line:column" and a newline, written from the end of the 48 bytes.
    add x15, sp, #48
    mov x1, x15
    cbnz x11, 1f                  // the detail supplies the newline
    mov w5, #10
    strb w5, [x1, #-1]!
1:  cbz x14, 2f                    // no line: the name is the whole place
    bl .Ldecimal
    mov x0, x14
    bl .Ldecimal
2:  sub x2, x15, x1
    bl .Lsay
.Ldetail:
    cbz x11, .Lfailed
    mov x1, x11
    mov x2, x12
    bl .Lsay
    b .Lfailed
// Writes the x2 bytes at x1. x9 and x11 to x15 survive.
.Lsay:
    cbz x2, 1f
    mov x0, #2
    mov x8, #64
    svc #0
    cmn x0, #4
    b.eq .Lsay
    cmp x0, #0
    b.le .Lfailed
    add x1, x1, x0
    sub x2, x2, x0
    b .Lsay
1:  ret
// Reads the LEB128 number at x1 into x0 and moves x1 past it.
.Luleb:
    mov x0, #0
    mov x3, #0
1:  ldrb w4, [x1], #1
    and x5, x4, #127
    lsl x5, x5, x3
    orr x0, x0, x5
    add x3, x3, #7
    tbnz w4, #7, 1b
    ret
// Puts a colon and x0 in decimal before x1.
.Ldecimal:
    mov x3, #10
1:  udiv x4, x0, x3
    msub x5, x4, x3, x0
    add w5, w5, #48
    strb w5, [x1, #-1]!
    mov x0, x4
    cbnz x0, 1b
    mov w5, #58
    strb w5, [x1, #-1]!
    ret
.Lfailed:
    mov x0, #101
    b .Lexit
.Lalloc_fd:
    .asciz "HIRSEL_PROF_ALLOC_FD=198"
.Lcauses:
    .ascii "\010Overflow\011OutOfTime\006Bounds\006Unwrap\004Fail\016Fail(\"assert\")\010Capacity\010Division\005Stack"
.Lno_memory:
    .ascii "run stop: HostMemory\n"
.Lcpu_msgs:
    .ascii "\030CpuFeature: missing aes\n"
    .ascii "\032CpuFeature: missing pmull\n"
    .ascii "\037CpuFeature: missing aes, pmull\n"
    .balign 8, 0
.Lconfig:
    // Aligned grant byte count, program/seed in bits 0..1, AES/PMULL feature gate in bits 62..63.
    .quad 0
.Llimit:
    // Complement of remaining root memory credit (0 keeps the default 64 MiB).
    .quad 0

// Wire PC is relative to the native text entry, tagged in bit 63.
// The allocation class describes aligned payload traffic, not RSS.
// x11 survives, because free_list keeps its header there across a release.
.macro observe retire, kept=0
    mov x15, #STATE
    ldr x15, [x15, #OBSERVE]
    cbz x15, .Lskip\@
    sub sp, sp, #64
    // The body of a member under keep returns into the member, so its caller is in the frame.
    .if \kept
    ldr x14, [x29, #8]
    sub x14, x14, x15
    .else
    sub x14, x30, x15
    .endif
    orr x14, x14, #0x8000000000000000
.if \retire
    mov x6, #0
    mov x12, #256
.else
    cmp x6, #64, lsl #12
    mov x13, #255
    csel x12, x13, x12, hi
.endif
    stp x0, x6, [sp, #16]
    stp x12, x14, [sp, #32]
    stp x29, x30, [sp, #48]
    mov x0, #1
    mov x1, sp
    mov x8, #113
    svc #0
    cbnz w0, .Lbad\@
    ldp x9, x10, [sp]
    mov x14, #0xca00
    movk x14, #0x3b9a, lsl #16
    madd x9, x9, x14, x10
    str x9, [sp, #8]
.Lwrite\@:
    mov x0, #198
    add x1, sp, #8
    mov x2, #40
    mov x8, #64
    svc #0
    cmn x0, #4
    b.eq .Lwrite\@
    cmp x0, #40
    b.ne .Lbad\@
    ldr x0, [sp, #16]
    ldp x29, x30, [sp, #48]
    add sp, sp, #64
    b .Lskip\@
.Lbad\@:
    mov x0, #74
    mov x8, #94
    svc #0
.Lskip\@:
.endm

// x0 = payload size, x1 = logical charge for maps. x19..x27 survive.
// Rounded payloads through 2048 use 16-byte classes, larger ones eighths of a doubling.
// A reused block keeps its old bytes under zero=0, for a caller that writes every byte a
// reader can reach.
.macro allocate denied, charge=x6, zero=1, kept=0
    adds x6, x0, #15
    b.cs \denied
    and x6, x6, #-16
    mov x7, \charge
    mov x9, #STATE
    ldr x10, [x9, #24]
    adds x10, x10, x7
    b.cc .Lretry\@
    ldr x10, [x9, #24]
    mvn x10, x10
    str x7, [x9, #CAUSE_REQ]
    str x10, [x9, #(CAUSE_REQ + 8)]
    b \denied
.Lretry\@:
    cmp x6, #64, lsl #12
    b.hi .Ldirect\@
    mov x11, x6
    lsr x12, x6, #4
    cmp x6, #2048
    b.hi .Lsteps\@
    add x13, x9, x12, lsl #3
    ldr x0, [x13, #64]
    cbz x0, .Lbump\@
    ldr x14, [x0, #8]
    str x14, [x13, #64]
.Lreused\@:
    .if \zero
    add x13, x0, #16
    subs x14, x6, #64
    b.lo .Lclear_rest\@
.Lclear\@:
    stp xzr, xzr, [x13]
    stp xzr, xzr, [x13, #16]
    stp xzr, xzr, [x13, #32]
    stp xzr, xzr, [x13, #48]
    add x13, x13, #64
    subs x14, x14, #64
    b.hs .Lclear\@
.Lclear_rest\@:
    adds x14, x14, #64
    b.eq .Lcommit\@
.Lclear_block\@:
    stp xzr, xzr, [x13], #16
    subs x14, x14, #16
    b.ne .Lclear_block\@
    .endif
    b .Lcommit\@
.Lsteps\@:
    sub x13, x6, #1
    clz x14, x13
    mov x15, #60
    sub x14, x15, x14
    lsr x11, x13, x14
    add x11, x11, #1
    add x12, x11, x14, lsl #3
    add x12, x12, #56
    lsl x11, x11, x14
    // A free block of up to twice the size serves before new memory does, or blocks of
    // near sizes would each wait for an exact match.
    add x15, x12, #8
    mov x14, #LAST_CLASS
    cmp x15, x14
    csel x15, x15, x14, lo
    mov x14, x12
.Lseek_block\@:
    add x13, x9, x14, lsl #3
    ldr x0, [x13, #64]
    cbnz x0, .Ltake\@
    add x14, x14, #1
    cmp x14, x15
    b.ls .Lseek_block\@
    b .Lbump\@
.Ltake\@:
    mov x12, x14
    ldr x14, [x0, #8]
    str x14, [x13, #64]
    ldr x14, [x0]
    lsr x14, x14, #8
    cbz x14, .Lreused\@
    ldr x13, [x9, #AWAY]
    sub x13, x13, x14
    str x13, [x9, #AWAY]
    b .Lreused\@
.Lbump\@:
    ldp x0, x13, [x9]
    add x14, x11, #16
    adds x15, x14, x0
    b.cs \denied
    cmp x15, x13
    b.ls .Lfit\@
    mov x0, #0
    mov x1, #67108864
    cmp x14, x1
    csel x1, x14, x1, hi
    mov x2, #3
    mov x3, #0x4022
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    cmn x0, #4095
    b.cs .Lrefused\@
    ldp x2, x3, [x9]
    sub x2, x2, x3
    add x2, x2, x1
    ldr x3, [x9, #MAPPED]
    add x2, x2, x3
    str x2, [x9, #MAPPED]
    add x13, x0, x1
    str x13, [x9, #8]
    add x15, x0, x14
.Lfit\@:
    str x15, [x9]
    b .Lcommit\@
.Ldirect\@:
    mov x12, #255
    mov x13, #16415
    adds x1, x6, x13
    b.cs \denied
    and x1, x1, #-16384
    mov x13, #CACHE_LIMIT
    cmp x1, x13
    b.hi .Lmap\@
    // Round up in eighths of a power of two, so that near sizes share mappings.
    sub x13, x1, #1
    clz x14, x13
    mov x15, #60
    sub x14, x15, x14
    lsr x13, x13, x14
    add x13, x13, #1
    lsl x1, x13, x14
    add x13, x9, #CACHE
    ldr x14, [x13]
.Lseek\@:
    cbz x14, .Lmap\@
    add x15, x13, x14
    sub x14, x14, #16
    ldp x0, x2, [x15]
    cmp x2, x1
    b.ne .Lseek\@
    ldp x2, x3, [x13]
    add x4, x13, x2
    sub x2, x2, #16
    sub x3, x3, x1
    stp x2, x3, [x13]
.Lclose\@:
    cmp x15, x4
    b.eq .Lclosed\@
    ldp x2, x3, [x15, #16]
    stp x2, x3, [x15], #16
    b .Lclose\@
.Lclosed\@:
    add x0, x0, #16
    b .Lreused\@
    // A refusal may be for want of what the cache still maps.
.Lrefused\@:
    add x13, x9, #CACHE
    ldr x14, [x13]
    cbz x14, 99f
.Lflush\@:
    add x0, x13, x14
    ldp x0, x1, [x0]
    mov x8, #215
    svc #0
    subs x14, x14, #16
    b.ne .Lflush\@
    stp xzr, xzr, [x13]
    b .Lretry\@
.Lmap\@:
    mov x0, #0
    mov x2, #3
    mov x3, #0x4022
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    cmn x0, #4095
    b.cs .Lrefused\@
    str x1, [x0], #16
.Lcommit\@:
    ldr x13, [x9, #40]
    orr x12, x12, x13
    stp x12, x7, [x0], #16
    str x10, [x9, #24]
    observe 0, \kept
.endm

// The size of the blocks of \class, 129 or more.
.macro block_size size, class, scratch
    sub \scratch, \class, #65
    and \size, \scratch, #7
    add \size, \size, #9
    lsr \scratch, \scratch, #3
    lsl \size, \size, \scratch
.endm

// x5 is the count at FREED and x4 the state. The heap must hold 1 << \times times its charge.
// Of the scratch registers only x11 survives.
.macro give_back times=2
    mov x6, #LOOK_STEP
    add x7, x5, x6
    str x7, [x4, #LOOK]
    mov x6, #RETURN_STEP
    cmp x5, x6
    b.lo .Lgiven\@
    stp x29, x30, [sp, #-96]!
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    str x11, [sp, #64]
    mov x19, x4
    mov x0, #1
    add x1, sp, #72
    mov x8, #113
    svc #0
    ldr x21, [sp, #72]
    ldr x22, [x19, #WHEN]
    cbz x22, .Lstart\@
    // What the heap holds against the charge of the outermost bound or the root.
    ldp x8, x9, [x19]
    ldr x6, [x19, #MAPPED]
    sub x6, x6, x9
    add x6, x6, x8
    ldr x7, [x19, #AWAY]
    sub x6, x6, x7
    ldr x7, [x19, #24]
    ldr x8, [x19, #32]
.Louter\@:
    cbz x8, .Lcharge\@
    ldp x7, x8, [x8]
    b .Louter\@
.Lcharge\@:
    ldr x8, [x19, #ROOT_LIMIT]
    cbz x8, .Lcompare\@
    add x7, x7, x8
    add x7, x7, #1
.Lcompare\@:
    cmp x7, x6, lsr #\times
    b.hi .Lkept\@
    sub x6, x6, x7
    lsr x6, x6, #PACE_SHIFT
    mov x7, #WORTH
    cmp x6, x7
    csel x6, x6, x7, lo
    sub x7, x21, x22
    cmp x7, x6
    b.ls .Lkept\@
    mov x6, #CREDIT
    cmp x7, x6
    csel x7, x7, x6, lo
    sub x21, x21, x7
    str x21, [x19, #WHEN]
    lsl x7, x7, #PACE_SHIFT
    str x7, [sp, #80]
    mov x6, #RETURN_STEP
    str x6, [x19, #LOOK]
    str xzr, [x19, #FREED]
    // An empty range is refused only when its start is not on a page. Pages are 4, 16 or 64 KiB.
    mov x23, #4096
.Lpage\@:
    add x0, x19, x23
    mov x1, #0
    mov x2, #4
    mov x8, #233
    svc #0
    cbz x0, .Lpaged\@
    lsl x23, x23, #2
    cmp x23, #16, lsl #12
    b.lo .Lpage\@
.Lpaged\@:
    sub x23, x23, #1
    mov x21, #0
    mov x22, #LAST_CLASS
.Lgive_class\@:
    block_size x24, x22, x6
    add x6, x19, x22, lsl #3
    ldr x20, [x6, #64]
    b .Lgive_check\@
.Lgive\@:
    ldr x6, [x20]
    cmp x6, #255
    b.hi .Lgive_next\@
    add x0, x20, #16
    add x1, x0, x24
    add x0, x0, x23
    bic x0, x0, x23
    bic x1, x1, x23
    subs x1, x1, x0
    b.ls .Lgive_next\@
    add x6, x21, x1
    ldr x7, [sp, #80]
    cmp x6, x7
    b.hi .Lspent\@
    str x1, [sp, #88]
    mov x2, #4                      // MADV_DONTNEED
    mov x8, #233
    svc #0
    cbnz x0, .Lgive_next\@
    ldr x1, [sp, #88]
    add x21, x21, x1
    orr x6, x22, x1, lsl #8
    str x6, [x20]
.Lgive_next\@:
    ldr x20, [x20, #8]
.Lgive_check\@:
    cbnz x20, .Lgive\@
    sub x22, x22, #1
    cmp x22, #RETURN_CLASS
    b.hs .Lgive_class\@
.Lspent\@:
    ldr x6, [x19, #AWAY]
    add x6, x6, x21
    str x6, [x19, #AWAY]
    mov x6, #(1 << PACE_SHIFT) - 1
    add x6, x6, x21
    lsr x6, x6, #PACE_SHIFT
    ldr x7, [x19, #WHEN]
    add x6, x6, x7
    str x6, [x19, #WHEN]
    b .Lkept\@
.Lstart\@:
    str x21, [x19, #WHEN]
.Lkept\@:
    ldr x11, [sp, #64]
    ldp x23, x24, [sp, #48]
    ldp x21, x22, [sp, #32]
    ldp x19, x20, [sp, #16]
    ldp x29, x30, [sp], #96
.Lgiven\@:
.endm

// Refund to the nearest still-open payer at or before the block's epoch.
// Only a release with give=1 looks whether to give pages back. The others count for it.
.macro release known=0, give=0
    .if \known == 0
    cbz x0, .Ldone\@
    .endif
    observe 1
    sub x0, x0, #16
    ldp x2, x3, [x0]
    mov x4, #STATE
    cbz x3, .Lrefunded\@
    add x5, x4, #24
    ldr x6, [x4, #32]
.Lpayer\@:
    cbz x6, .Lrefund\@
    ldr x7, [x6, #16]
    cmp x2, x7
    b.hs .Lrefund\@
    mov x5, x6
    ldr x6, [x6, #8]
    b .Lpayer\@
.Lrefund\@:
    ldr x7, [x5]
    subs x7, x7, x3
    csel x7, x7, xzr, hs
    str x7, [x5]
.Lrefunded\@:
    and x2, x2, #255
    cmp x2, #RETURN_CLASS
    b.hs .Llarge\@
    add x4, x4, x2, lsl #3
    ldr x3, [x4, #64]
    stp x2, x3, [x0]
    str x0, [x4, #64]
    b .Ldone\@
.Llarge\@:
    cmp x2, #255
    b.eq .Lunmap\@
    cmp x2, #254
    b.eq .Lunmap_aligned\@
    add x5, x4, x2, lsl #3
    ldr x3, [x5, #64]
    stp x2, x3, [x0]
    str x0, [x5, #64]
    block_size x5, x2, x3
    ldr x3, [x4, #FREED]
    add x5, x5, x3
    str x5, [x4, #FREED]
    .if \give
    ldr x3, [x4, #LOOK]
    cmp x5, x3
    b.lo .Ldone\@
    give_back
    .endif
    b .Ldone\@
.Lunmap\@:
    ldr x1, [x0, #-16]!
    mov x7, #CACHE_LIMIT
    cmp x1, x7
    b.hi .Lreturn\@
    add x4, x4, #CACHE
.Lkeep\@:
    ldp x2, x3, [x4]
    add x3, x3, x1
    cmp x3, x7
    b.hi .Levict\@
    cmp x2, #CACHE_FULL
    b.eq .Levict\@
    add x2, x2, #16
    stp x2, x3, [x4]
    add x2, x2, x4
    stp x0, x1, [x2]
    b .Ldone\@
.Levict\@:
    mov x5, x0
    mov x6, x1
    ldp x0, x1, [x4, #16]
    ldp x2, x3, [x4]
    sub x2, x2, #16
    sub x3, x3, x1
    stp x2, x3, [x4]
    add x2, x2, x4
    mov x3, x4
.Lslide\@:
    cmp x3, x2
    b.eq .Lslid\@
    ldp x9, x10, [x3, #32]
    stp x9, x10, [x3, #16]!
    b .Lslide\@
.Lslid\@:
    mov x8, #215
    svc #0
    mov x0, x5
    mov x1, x6
    b .Lkeep\@
.Lunmap_aligned\@:
    ldp x0, x1, [x0, #-16]
.Lreturn\@:
    mov x8, #215
    svc #0
.Ldone\@:
.endm

.macro host_memory
99: // A refused mapping stops the process without unwinding.
    adr x1, .Lmessage\@
    mov x2, #(.Lend\@ - .Lmessage\@)
.Lwrite\@:
    mov x0, #2
    mov x8, #64
    svc #0
    cmn x0, #4
    b.eq .Lwrite\@
    cmp x0, #0
    b.le .Lstop\@
    add x1, x1, x0
    subs x2, x2, x0
    b.ne .Lwrite\@
.Lstop\@:
    mov x0, #102
    mov x8, #94
    svc #0
    brk #0
.Lmessage\@:
    .ascii "run stop: HostMemory\n"
.Lend\@:
    .balign 4, 0
.endm

.macro allocation_failure
    mov x1, #7
    ret
    host_memory
.endm

.section .text.list_new,"ax"
    // A header has a fixed class and no charge, so a returned one needs no admission.
    mov x9, #STATE
    ldr x0, [x9, #HEADER_FREE]
    cbz x0, 1f
    ldr x14, [x0, #8]
    str x14, [x9, #HEADER_FREE]
    ldr x13, [x9, #40]
    orr x12, x13, #HEADER_CLASS
    stp x12, xzr, [x0], #16
    stp xzr, xzr, [x0]
    stp xzr, xzr, [x0, #16]
    mov x6, #32
    observe 0
    finish
1:  mov x0, #24
    allocate 9f, xzr
    finish
9:  allocation_failure

.section .text.map_alloc,"ax"
    allocate 9f, x1
    finish
9:  allocation_failure

.section .text.free,"ax"
    release give=1
    mov x0, #0
    finish

.section .text.free_list,"ax"
    cbz x0, 1f
    mov x11, x0
    ldr x0, [x0]
    release give=1
    mov x0, x11
    release known=1
1:  mov x0, #0
    finish

// The size x5 that list growth was refused, and the room that was left.
.macro report_refusal
    mov x9, #STATE
    ldr x10, [x9, #24]
    mvn x10, x10
    str x5, [x9, #CAUSE_REQ]
    str x10, [x9, #(CAUSE_REQ + 8)]
.endm

.section .text.list_reserve,"ax"
    mov x10, x5
    ldp x5, x6, [x0, #8]
    adds x7, x5, x2
    b.cs 7f
    mul x9, x5, x1
    cmp x7, x6
    b.hi 1f
    str x7, [x0, #8]
    ldr x0, [x0]
    add x0, x0, x9
    finish
7:  mov x5, #-1
    report_refusal
    mov x1, #7
    ret
1:  keep 23
    mov x19, x0
    mov x20, x7
    mov x21, x9
    mov x24, x10
    adds x22, x6, x6
    csinv x22, x22, xzr, cc
    cmp x22, x20
    csel x22, x20, x22, lo
    cmp x22, x4
    csel x22, x4, x22, lo
    // Allocate by stride. Charge round8(capacity * logical width).
    umulh x5, x22, x1
    cbnz x5, 9f
    mul x0, x22, x1
    umulh x5, x22, x3
    cbnz x5, 9f
    mul x5, x22, x3
    adds x5, x5, #7
    b.cs 9f
    and x5, x5, #-8
    cmp x24, #16
    b.hi .Lres_aligned
    allocate 8f, x5, zero=0, kept=1
    b .Lres_got
.Lres_aligned:
    adds x1, x0, x24
    b.cs 9f
    mov x13, #16414
    adds x1, x1, x13
    b.cs 9f
    and x1, x1, #-16384
    mov x9, #STATE
    ldr x10, [x9, #24]
    adds x10, x10, x5
    b.cs 8f
    mov x6, x0
    mov x7, x5
    mov x12, #254
.Lres_aligned_map:
    mov x0, #0
    mov x2, #3
    mov x3, #0x4022
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    cmn x0, #4095
    b.lo .Lres_aligned_ok
    add x13, x9, #CACHE
    ldr x14, [x13]
    cbz x14, 99f
    mov x15, x1
.Lres_aligned_flush:
    add x0, x13, x14
    ldp x0, x1, [x0]
    mov x8, #215
    svc #0
    subs x14, x14, #16
    b.ne .Lres_aligned_flush
    stp xzr, xzr, [x13]
    mov x1, x15
    b .Lres_aligned_map
.Lres_aligned_ok:
    add x13, x0, #31
    add x13, x13, x24
    neg x14, x24
    and x13, x13, x14
    stp x0, x1, [x13, #-32]
    ldr x14, [x9, #40]
    orr x12, x12, x14
    stp x12, x7, [x13, #-16]
    str x10, [x9, #24]
    mov x0, x13
    observe 0, 1
.Lres_got:
    mov x23, x0
    ldr x0, [x19]
    // Copy 32 bytes, whole words, then trailing bytes. Each borrow restores the rest.
    mov x1, x0
    mov x2, x23
    subs x3, x21, #32
    b.lo 4f
1:  ldp q0, q1, [x1], #32
    stp q0, q1, [x2], #32
    subs x3, x3, #32
    b.hs 1b
4:  adds x3, x3, #32
    b 6f
5:  ldr x4, [x1], #8
    str x4, [x2], #8
6:  subs x3, x3, #8
    b.hs 5b
    adds x3, x3, #8
    b.eq 2f
7:  ldrb w4, [x1], #1
    strb w4, [x2], #1
    subs x3, x3, #1
    b.ne 7b
2:  release
    str x23, [x19]
    str x22, [x19, #16]
    str x20, [x19, #8]
    ldr x0, [x19]
    add x0, x0, x21
    finish
    // A size past 64 bits is refused as 2^64 - 1. x5 is the charge, also where the rounded
    // payload does not fit.
9:  mov x5, #-1
8:  report_refusal
    allocation_failure

.section .text.arg_text,"ax"
    // arg_text(stack=x0, skip=x1) -> unmetered List[String] header [ptr_array, n, 0]
    keep 23
    mov x19, x0
    mov x20, x1
    ldr x2, [x19]
    adds x3, x20, #1
    mov x21, #0
    b.cs 1f
    cmp x2, x3
    b.ls 1f
    sub x21, x2, x3
1:  lsl x1, x21, #5
    add x1, x1, #24
    mov x0, #0
    mov x2, #3
    mov x3, #34
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    cmn x0, #4095
    b.hs 99f
    mov x22, x0
    add x2, x22, #24
    stp x2, x21, [x22]
    str xzr, [x22, #16]
    add x3, x2, x21, lsl #3
    add x4, x19, x20, lsl #3
    add x4, x4, #16
    mov x5, #0
2:  cmp x5, x21
    b.hs 5f
    ldr x6, [x4, x5, lsl #3]
    mov x7, #0
3:  ldrb w9, [x6, x7]
    cbz w9, 4f
    add x7, x7, #1
    b 3b
4:  str x3, [x2, x5, lsl #3]
    stp x6, x7, [x3]
    str xzr, [x3, #16]
    add x3, x3, #24
    add x5, x5, #1
    b 2b
5:  mov x0, x22
    finish
    host_memory

.section .text.list_at,"ax"
    ldp x3, x4, [x0]
    cmp x1, x4
    b.hs 1f
    madd x0, x1, x2, x3
    finish
1:  mov x0, #0
    mov x1, #3
    ret

.section .text.narrow,"ax"
    cmp x0, x1
    cset x1, hi
    csel x0, xzr, x0, hi
    ret

.section .text.same_bytes,"ax"
    // Pairs of words, the last pair overlapping, then what is under 16 bytes.
    ldp x3, x4, [x0]
    ldp x5, x6, [x1]
    cmp x4, x6
    b.ne 5f
    mul x2, x4, x2
    subs x2, x2, #16
    b.lo 3f
1:  ldp x6, x7, [x3], #16
    ldp x8, x9, [x5], #16
    cmp x6, x8
    ccmp x7, x9, #0, eq
    b.ne 5f
    subs x2, x2, #16
    b.hi 1b
    add x3, x3, x2
    add x5, x5, x2
    ldp x6, x7, [x3]
    ldp x8, x9, [x5]
    cmp x6, x8
    ccmp x7, x9, #0, eq
    b.ne 5f
2:  mov x0, #1
    finish
3:  adds x2, x2, #16
    b.eq 2b
    tbz w2, #3, 4f
    ldr x6, [x3], #8
    ldr x7, [x5], #8
    cmp x6, x7
    b.ne 5f
    ands x2, x2, #7
    b.eq 2b
4:  ldrb w6, [x3], #1
    ldrb w7, [x5], #1
    cmp w6, w7
    b.ne 5f
    subs x2, x2, #1
    b.ne 4b
    b 2b
5:  mov x0, #0
    finish

.section .text.equal_bytes,"ax"
    // Pre-checked byte equality: equal_bytes(a, b, n) -> 1 when the n bytes match, else 0.
    mov x3, x0
    mov x5, x1
    cmp x0, x1
    b.eq 2f
    subs x2, x2, #16
    b.lo 3f
1:  ldp x6, x7, [x3], #16
    ldp x8, x9, [x5], #16
    cmp x6, x8
    ccmp x7, x9, #0, eq
    b.ne 5f
    subs x2, x2, #16
    b.hi 1b
    add x3, x3, x2
    add x5, x5, x2
    ldp x6, x7, [x3]
    ldp x8, x9, [x5]
    cmp x6, x8
    ccmp x7, x9, #0, eq
    b.ne 5f
2:  mov x0, #1
    finish
3:  adds x2, x2, #16
    b.eq 2b
    tbz w2, #3, 4f
    ldr x6, [x3], #8
    ldr x7, [x5], #8
    cmp x6, x7
    b.ne 5f
    ands x2, x2, #7
    b.eq 2b
4:  ldrb w6, [x3], #1
    ldrb w7, [x5], #1
    cmp w6, w7
    b.ne 5f
    subs x2, x2, #1
    b.ne 4b
    b 2b
5:  mov x0, #0
    finish

.section .text.move_bytes,"ax"
    // Up to 64 bytes are all loaded before the first store. A longer copy loads its first and
    // last 32 bytes first, then moves 32 at a time, backwards when dst is inside src.
    cmp x2, #16
    b.lo 6f
    add x3, x1, x2
    add x4, x0, x2
    cmp x2, #32
    b.hi 1f
    ldr q0, [x1]
    ldr q1, [x3, #-16]
    str q0, [x0]
    str q1, [x4, #-16]
    finish
1:  ldp q0, q1, [x1]
    ldp q2, q3, [x3, #-32]
    cmp x2, #64
    b.ls 3f
    sub x5, x0, x1
    cmp x5, x2
    b.lo 4f
    sub x2, x2, #64
    add x6, x0, #32
    add x1, x1, #32
2:  ldp q4, q5, [x1], #32
    stp q4, q5, [x6], #32
    subs x2, x2, #32
    b.hi 2b
3:  stp q0, q1, [x0]
    stp q2, q3, [x4, #-32]
    finish
4:  sub x2, x2, #64
    sub x6, x4, #32
    sub x3, x3, #32
5:  ldp q4, q5, [x3, #-32]!
    stp q4, q5, [x6, #-32]!
    subs x2, x2, #32
    b.hi 5b
    b 3b
6:  add x3, x1, x2
    add x4, x0, x2
    tbz w2, #3, 7f
    ldr x5, [x1]
    ldr x6, [x3, #-8]
    str x5, [x0]
    str x6, [x4, #-8]
    finish
7:  tbz w2, #2, 8f
    ldr w5, [x1]
    ldr w6, [x3, #-4]
    str w5, [x0]
    str w6, [x4, #-4]
    finish
8:  cbz x2, 9f
    lsr x7, x2, #1
    ldrb w5, [x1]
    ldrb w6, [x1, x7]
    ldrb w8, [x3, #-1]
    strb w5, [x0]
    strb w6, [x0, x7]
    strb w8, [x4, #-1]
9:  finish

.section .text.utf8_valid,"ax"
    ldp x1, x2, [x0]
    add x0, x1, x2
1:  cmp x2, #8
    b.lo 7f
    ldr x3, [x1]
    ands x3, x3, #0x8080808080808080
    b.ne 6f
    add x1, x1, #8
    subs x2, x2, #40
    b.lo 3f
2:  ldp x3, x4, [x1]
    ldp x5, x6, [x1, #16]
    orr x3, x3, x4
    orr x5, x5, x6
    orr x3, x3, x5
    tst x3, #0x8080808080808080
    b.ne 3f
    add x1, x1, #32
    subs x2, x2, #32
    b.hs 2b
3:  adds x2, x2, #24
    b.mi 5f
4:  ldr x3, [x1]
    ands x3, x3, #0x8080808080808080
    b.ne 6f
    add x1, x1, #8
    subs x2, x2, #8
    b.hs 4b
    // The last eight bytes, less those already seen.
5:  ldr x3, [x1, x2]
    neg x2, x2, lsl #3
    and x3, x3, #0x8080808080808080
    lsr x3, x3, x2
    cbz x3, 10f
6:  rbit x3, x3
    clz x3, x3
    add x1, x1, x3, lsr #3
    sub x2, x0, x1
    b 8f
7:  cbz x2, 10f
    tbz x2, #2, 71f
    ldr w3, [x1]
    tst w3, #0x80808080
    b.ne 71f
    add x1, x1, #4
    subs x2, x2, #4
    b.eq 10f
71: ldrb w3, [x1]
    tbnz w3, #7, 8f
    add x1, x1, #1
    subs x2, x2, #1
    b.ne 71b
    b 10f
    // A byte of 0x80 or more, with x2 bytes left.
8:  ldrb w3, [x1], #1
    sub w4, w3, #0xc2
    cmp w4, #0x1e
    b.hs 81f
    subs x2, x2, #2
    b.hs 84f
    b 11f
81: sub w4, w3, #0xe0
    cmp w4, #0x10
    b.hs 82f
    subs x2, x2, #3
    b.lo 11f
    ldrb w5, [x1], #1
    lsr w6, w5, #6
    cmp w6, #2
    b.ne 11f
    // Exclude overlong encodings and surrogates.
    bfi w5, w4, #6, #4
    lsr w5, w5, #5
    cbz w5, 11f
    cmp w5, #0x1b
    b.ne 84f
    b 11f
82: subs w4, w3, #0xf0
    b.lo 11f
    cmp w4, #5
    b.hs 11f
    subs x2, x2, #4
    b.lo 11f
    ldrb w5, [x1], #1
    lsr w6, w5, #6
    cmp w6, #2
    b.ne 11f
    // Exclude overlong encodings and values above U+10FFFF.
    bfi w5, w4, #6, #3
    sub w5, w5, #0x10
    cmp w5, #0x100
    b.hs 11f
    ldrb w5, [x1], #1
    lsr w6, w5, #6
    cmp w6, #2
    b.ne 11f
84: ldrb w5, [x1], #1
    lsr w6, w5, #6
    cmp w6, #2
    b.ne 11f
    cbz x2, 10f
    ldrb w3, [x1]
    tbnz w3, #7, 8b
    b 1b
10: mov x0, #1
    finish
11: mov x0, #0
    finish

.section .text.hex_bytes,"ax"
    cmp x2, #16
    b.lo 2f
    movi v4.16b, #15
    movi v5.16b, #48
    movi v6.16b, #39
    movi v7.16b, #9
1:  ldr q0, [x1], #16
    ushr v1.16b, v0.16b, #4
    and v0.16b, v0.16b, v4.16b
    zip1 v2.16b, v1.16b, v0.16b
    zip2 v3.16b, v1.16b, v0.16b
    cmhi v0.16b, v2.16b, v7.16b
    cmhi v1.16b, v3.16b, v7.16b
    and v0.16b, v0.16b, v6.16b
    and v1.16b, v1.16b, v6.16b
    add v2.16b, v2.16b, v5.16b
    add v3.16b, v3.16b, v5.16b
    add v2.16b, v2.16b, v0.16b
    add v3.16b, v3.16b, v1.16b
    stp q2, q3, [x0], #32
    subs x2, x2, #16
    b.eq 4f
    cmp x2, #16
    b.hs 1b
    // Repeat the last sixteen bytes to cover a short end.
    sub x3, x2, #16
    add x1, x1, x3
    add x0, x0, x3, lsl #1
    mov x2, #16
    b 1b
2:  cbz x2, 4f
3:  ldrb w3, [x1], #1
    lsr w4, w3, #4
    and w3, w3, #15
    add w5, w4, #48
    add w6, w5, #39
    cmp w4, #10
    csel w5, w5, w6, lo
    strb w5, [x0], #1
    add w5, w3, #48
    add w6, w3, #87
    cmp w3, #10
    csel w5, w5, w6, lo
    strb w5, [x0], #1
    subs x2, x2, #1
    b.ne 3b
4:  finish

.macro write_all positioned=0
    ldp x1, x2, [x1]
    mov x4, #0
    .if \positioned
        tbz x9, #35, .Lpwrite_checked
        orr x5, x1, x2
        orr x5, x5, x3
        tst x5, #4095
        b.ne .Lpwrite_invalid
.Lpwrite_checked:
    .endif
    mov x0, #0
    cbz x2, 3f
1:  .if \positioned
        tbnz x3, #63, .Lpwrite_range
        mov w0, w9
        mov x8, #68
    .else
        mov w0, w3
        mov x8, #64
    .endif
    svc #0
    cmn x0, #4
    b.eq 1b
    .if \positioned
        tbz x9, #35, .Lpwrite_result
        cmn x0, #11
        b.eq 1b
.Lpwrite_result:
    .endif
    tbnz x0, #63, 3f
    cbz x0, 2f
    add x4, x4, x0
    add x1, x1, x0
    .if \positioned
        add x3, x3, x0
        tbz x9, #35, .Lpwrite_next
        tst x0, #4095
        b.ne 2f
.Lpwrite_next:
    .endif
    subs x2, x2, x0
    b.ne 1b
    mov x0, #0
    b 3f
2:  mov x0, #-5
3:  mov x2, x4
    finish
.endm

.section .text.write_bytes,"ax"
    mov w3, w1
    mov x1, x0
    write_all

.section .text.file_write,"ax"
    tbz x0, #33, 4f
    mov w3, w0
    write_all
4:  mov x0, #-13
    mov x2, #0
    finish

.section .text.file_write_at,"ax"
    tbz x0, #33, .Lpwrite_denied
    tbnz x0, #34, .Lpwrite_denied
    mov x9, x0
    mov x3, x1
    mov x1, x2
    write_all 1
.Lpwrite_range:
    mov x0, #-27
    mov x2, x4
    finish
.Lpwrite_invalid:
    mov x0, #-22
    mov x2, #0
    finish
.Lpwrite_denied:
    mov x0, #-13
    mov x2, #0
    finish

.macro read_spare file, positioned=0
    ldp x4, x5, [x1]
    mov x6, x1
    ldr x2, [x1, #16]
    add x1, x4, x5
    subs x2, x2, x5
    b.eq 2f
1:  .if \positioned
        mov w0, w7
        mov x8, #67             // pread64, offset in x3
    .else
        mov w0, w3
        mov x8, #63
    .endif
    svc #0
    .if \file
        cmn x0, #4
        b.eq 1b
    .endif
    tbnz x0, #63, 3f
    add x5, x5, x0
    str x5, [x6, #8]
    b 3f
2:  .if \file
        mov x0, #-28
    .else
        mov x0, #0
    .endif
3:  finish
.endm

.section .text.read_stdin,"ax"
    mov x1, x0
    mov x3, #0
    read_spare 0

// ppoll([{fd: 0, events: POLLIN}], 1, {0, 0}, NULL, 8).
.section .text.stdin_ready,"ax"
    stp xzr, xzr, [sp, #-32]!
    mov x9, #0x100000000
    str x9, [sp, #16]
    add x0, sp, #16
    mov x1, #1
    mov x2, sp
    mov x3, #0
    mov x4, #8
    mov x8, #73
    svc #0
    add sp, sp, #32
    finish

.section .text.stdin_terminal,"ax"
    sub sp, sp, #64
    mov x0, #0
    mov x1, #0x5401
    mov x2, sp
    mov x8, #29
    svc #0
    add sp, sp, #64
    cmp x0, #0
    cset x0, eq
    finish

.section .text.file_read,"ax"
    tbz x0, #32, 4f
    mov w3, w0
    read_spare 1
4:  mov x0, #-13
    finish

.section .text.file_read_at,"ax"
    tbz x0, #32, 4f
    mov w7, w0
    mov x3, x1
    mov x1, x2
    read_spare 1, 1
4:  mov x0, #-13
    finish

.section .text.file_close,"ax"
    mov w0, w0
    mov x8, #57
    svc #0
    finish

.section .text.file_stat,"ax"
    mov w0, w0
    mov x9, x1
    mov x8, #80
    svc #0
    cbnz x0, 1f
    // lower.file_stat reads mode at byte 24. arm64 stat has it at 16.
    ldr w2, [x9, #16]
    str x2, [x9, #24]
1:  finish

// dir_stat(dir, path, stat) never follows a final link.
.section .text.dir_stat,"ax"
    mov x9, x2
    mov w0, w0
    ldp x4, x5, [x1]
    cmp x5, #4096
    b.hs .Lstat_long
    sub sp, sp, #32
    mov x10, #0x280000
    orr x10, x10, #0x8000           // O_PATH | O_NOFOLLOW | O_CLOEXEC
    mov x3, #10                     // RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    stp x10, xzr, [sp]
    str x3, [sp, #16]
    mov x2, sp
    sub sp, sp, #4096
    mov x1, sp
    mov x6, #0
    mov x7, #0
    mov x11, #0
1:  cmp x6, x5
    b.eq 4f
    ldrb w3, [x4, x6]
    cbz w3, 5f
    strb w3, [x1, x6]
    add x6, x6, #1
    cmp w3, #47
    b.eq 3f
    cmp w3, #46
    b.ne 2f
    add x7, x7, #1
    b 1b
2:  mov x7, #3
    b 1b
3:  cmp x7, #3
    b.lo 5f
    mov x7, #0
    mov x11, #1
    b 1b
4:  cmp x7, #3
    b.lo 5f
    strb wzr, [x1, x6]
    cbnz x11, .Lstat_nested
    mov x2, x9
    mov x3, #256                    // AT_SYMLINK_NOFOLLOW
    mov x8, #79
    svc #0
    b .Lstat_read
.Lstat_nested:
    mov x3, #24
    open_beneath
    tbnz x0, #63, .Lstat_read
    mov x10, x0
    mov x1, x9
    mov x8, #80
    svc #0
    mov x11, x0
    mov x0, x10
    mov x8, #57
    svc #0
    mov x0, x11
.Lstat_read:
    add sp, sp, #4096
    add sp, sp, #32
    cbnz x0, .Lstat_done
    // lower.file_stat reads mode at byte 24. arm64 stat has it at 16.
    ldr w2, [x9, #16]
    str x2, [x9, #24]
.Lstat_done:
    finish
5:  add sp, sp, #4096
    add sp, sp, #32
    mov x0, #-13
    finish
.Lstat_long:
    mov x0, #-36
    finish

.section .text.dir_grant,"ax"
    mov x9, x1
    ldr x1, [x0]
    mov x0, #-100
    mov x10, #0x280000
    orr x10, x10, #0x4000
    mov x2, x10
    mov x3, #0
    mov x8, #56
    svc #0
    tbz x0, #63, 2f
    cmn x0, #13
    b.ne 1f
    ldrh w10, [x1]
    cmp w10, #0x2e                  // "."
    b.ne 1f
    // Without search permission this link still opens the same directory, and each use fails.
    movz x10, #0x702f               // "/proc/self/cwd"
    movk x10, #0x6f72, lsl #16
    movk x10, #0x2f63, lsl #32
    movk x10, #0x6573, lsl #48
    movz x11, #0x666c
    movk x11, #0x632f, lsl #16
    movk x11, #0x6477, lsl #32
    stp x10, x11, [sp, #-16]!
    mov x1, sp
    mov x0, #-100
    svc #0
    add sp, sp, #16
    tbz x0, #63, 2f
    mov x0, #-13
    b 1f
2:  orr x0, x0, x9
1:  finish

.section .text.dir_open,"ax"
    mov x9, x2
    and x10, x0, #0x100000000
    mov w0, w0
    mov x11, #0x80000               // O_CLOEXEC
    orr x11, x11, #0x800            // O_NONBLOCK
    mov x12, #0
    cbz x9, .Lpath
    cmp x9, #8
    b.eq .Ldirectory
    cmp x9, #9
    b.eq .Lregular
    cmp x9, #7
    b.eq .Ldevice
    cbnz x10, .Ldenied
    cmp x9, #11
    b.eq .Lexisting
    mov x12, #438
    cmp x9, #1
    b.eq .Lwrite
    cmp x9, #2
    b.eq .Lappend
    cmp x9, #3
    b.eq .Lexclusive
    cmp x9, #4
    b.eq .Lboth
    cmp x9, #6
    b.hi .Lunsupported
    orr x11, x11, #0x1000           // O_DSYNC, including buffered fallback
.Lwrite:
    add x11, x11, #0x241
    b .Lpath
.Lappend:
    add x11, x11, #0x441
    b .Lpath
.Lexclusive:
    add x11, x11, #0xc1
    b .Lpath
.Lexisting:
    add x11, x11, #1
    b .Lpath
.Lboth:
    add x11, x11, #0x42
    b .Lpath
.Lregular:
    orr x11, x11, #0x8000           // O_NOFOLLOW
    b .Lpath
.Ldevice:
    mov x11, #0x280000              // O_PATH | O_CLOEXEC
    b .Lpath
.Ldirectory:
    mov x11, #0x80000
    orr x11, x11, #0x4000
    orr x11, x11, #0x200000
    orr x11, x11, #0x8000
.Lpath:
    ldp x4, x5, [x1]
    cmp x5, #4096
    b.hs .Llong
    sub sp, sp, #32
    stp x11, x12, [sp]
    mov x3, #10  // RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    mov x6, #12  // RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS
    cmp x9, #9
    csel x3, x6, x3, eq
    str x3, [sp, #16]
    mov x2, sp
    sub sp, sp, #4096
    mov x1, sp
    mov x6, #0
    mov x7, #0
1:  cmp x6, x5
    b.eq 4f
    ldrb w3, [x4, x6]
    cbz w3, 5f
    strb w3, [x1, x6]
    add x6, x6, #1
    cmp w3, #47
    b.eq 3f
    cmp w3, #46
    b.ne 2f
    add x7, x7, #1
    b 1b
2:  mov x7, #3
    b 1b
3:  cmp x7, #3
    b.lo 5f
    mov x7, #0
    b 1b
4:  cmp x7, #3
    b.lo 5f
    strb wzr, [x1, x6]
    mov x3, #24
    mov x13, x0
    open_beneath
    // On kernels without openat2 a validated single component can
    // be opened relative to the granted fd without following links.
    cmn x0, #38
    b.ne .Lopened
    mov x4, #0
.Lsingle:
    ldrb w6, [x1, x4]
    cmp w6, #47
    b.eq .Lopened
    add x4, x4, #1
    cbnz w6, .Lsingle
    mov x0, x13
    orr x2, x11, #0x8000
    mov x3, x12
    mov x8, #56
    svc #0
.Lopened:
    add sp, sp, #4096
    add sp, sp, #32
    tbnz x0, #63, .Ldone
    cmp x9, #8
    b.eq .Lrights
    cmp x9, #7
    b.eq .Lnamed
    cmp x9, #9
    b.eq .Lopen
    // Only the open must not wait for the peer of a named pipe.
    mov x13, x0
    mov x1, #4                      // F_SETFL
    and x2, x11, #0xfffffffffffff7ff
    mov x8, #25
    svc #0
    mov x0, x13
.Lopen:
    mov x10, #0x100000000
    cbz x9, .Lrights
    cmp x9, #9
    b.eq .Lrights
    mov x10, #0x200000000
    cmp x9, #2
    b.ne .Lnot_append
    orr x10, x10, #0x400000000
.Lnot_append:
    cmp x9, #6
    b.eq .Ldirect
    cmp x9, #4
    b.ne .Lrights
    orr x10, x10, #0x100000000
.Lrights:
    orr x0, x0, x10
.Ldone:
    finish
.Ldirect:
    // Keep the Direct tag on buffered files too. Only set O_DIRECT
    // when both statx alignment requirements divide a 4096-byte block.
    orr x10, x10, #0x800000000
    mov x13, x0
    sub sp, sp, #272
    add x1, sp, #256
    str xzr, [x1]
    mov x2, #4096                   // AT_EMPTY_PATH
    mov x3, #0x2000                 // STATX_DIOALIGN
    mov x4, sp
    mov x8, #291
    svc #0
    cbnz x0, .Lbuffered
    ldr w2, [sp]
    tbz w2, #13, .Lbuffered
    add x1, sp, #152
    mov w2, #2
.Ldirect_align:
    ldr w3, [x1], #4
    sub w4, w3, #1
    cmp w4, #4095
    b.hi .Lbuffered
    tst w3, w4
    b.ne .Lbuffered
    subs w2, w2, #1
    b.ne .Ldirect_align
    mov x0, x13
    mov x1, #3                      // F_GETFL
    mov x8, #25
    svc #0
    tbnz x0, #63, .Ldirect_error
    orr x2, x0, #0x10000            // O_DIRECT (arm64)
    mov x0, x13
    mov x1, #4                      // F_SETFL
    mov x8, #25
    svc #0
    tbz x0, #63, .Lbuffered
.Ldirect_error:
    cmn x0, #22
    b.eq .Lbuffered
    cmn x0, #95
    b.eq .Lbuffered
    add sp, sp, #272
.Lrefuse:
    mov x10, x0
    mov x0, x13
    mov x8, #57
    svc #0
    mov x0, x10
    finish
.Lbuffered:
    add sp, sp, #272
    mov x0, x13
    b .Lrights
5:  add sp, sp, #4096
    add sp, sp, #32
.Ldenied:
    mov x0, #-13
    finish
.Llong:
    mov x0, #-36
    finish
.Lnamed:
    mov x13, x0
    movn x0, #0x4000, lsl #16       // -DEVICE_READ_UNAVAILABLE
    b .Lrefuse
.Lunsupported:
    mov x0, #-95
    finish

// A SHA-1 state word occupies eight bytes in the native inline ABI.
.section .text.sha1_compress,"ax"
    cbz x2, .Lsha1_done
    sub sp, sp, #320
.Lsha1_block:
    mov x3, sp
    mov w4, #16
.Lsha1_load:
    ldr w5, [x1], #4
    rev w5, w5
    str w5, [x3], #4
    subs w4, w4, #1
    b.ne .Lsha1_load
    mov w4, #64
.Lsha1_expand:
    ldur w5, [x3, #-12]
    ldur w6, [x3, #-32]
    eor w5, w5, w6
    ldur w6, [x3, #-56]
    eor w5, w5, w6
    ldur w6, [x3, #-64]
    eor w5, w5, w6
    ror w5, w5, #31
    str w5, [x3], #4
    subs w4, w4, #1
    b.ne .Lsha1_expand
    ldr w5, [x0]
    ldr w6, [x0, #8]
    ldr w7, [x0, #16]
    ldr w8, [x0, #24]
    ldr w9, [x0, #32]
    mov x3, sp
    mov w4, #0
.Lsha1_round:
    cmp w4, #20
    b.cs .Lsha1_parity
    eor w10, w7, w8
    and w10, w10, w6
    eor w10, w10, w8
    mov w11, #0x7999
    movk w11, #0x5a82, lsl #16
    b .Lsha1_mix
.Lsha1_parity:
    cmp w4, #40
    b.cs .Lsha1_majority
    eor w10, w6, w7
    eor w10, w10, w8
    mov w11, #0xeba1
    movk w11, #0x6ed9, lsl #16
    b .Lsha1_mix
.Lsha1_majority:
    cmp w4, #60
    b.cs .Lsha1_last
    orr w10, w6, w7
    and w10, w10, w8
    and w12, w6, w7
    orr w10, w10, w12
    mov w11, #0xbcdc
    movk w11, #0x8f1b, lsl #16
    b .Lsha1_mix
.Lsha1_last:
    eor w10, w6, w7
    eor w10, w10, w8
    mov w11, #0xc1d6
    movk w11, #0xca62, lsl #16
.Lsha1_mix:
    ldr w12, [x3], #4
    ror w13, w5, #27
    add w13, w13, w10
    add w13, w13, w9
    add w13, w13, w11
    add w13, w13, w12
    mov w9, w8
    mov w8, w7
    ror w7, w6, #2
    mov w6, w5
    mov w5, w13
    add w4, w4, #1
    cmp w4, #80
    b.cc .Lsha1_round
    ldr w10, [x0]
    add w10, w10, w5
    str x10, [x0]
    ldr w10, [x0, #8]
    add w10, w10, w6
    str x10, [x0, #8]
    ldr w10, [x0, #16]
    add w10, w10, w7
    str x10, [x0, #16]
    ldr w10, [x0, #24]
    add w10, w10, w8
    str x10, [x0, #24]
    ldr w10, [x0, #32]
    add w10, w10, w9
    str x10, [x0, #32]
    subs x2, x2, #1
    b.ne .Lsha1_block
    add sp, sp, #320
.Lsha1_done:
    mov x0, #0
    finish

// A state word occupies eight bytes in the native inline ABI.
.section .text.sha256_blocks,"ax"
    sub sp, sp, #256
.Lblock:
    cbz x2, .Lcompressed
    mov x3, sp
    mov w4, #16
1:  ldr w5, [x1], #4
    rev w5, w5
    str w5, [x3], #4
    subs w4, w4, #1
    b.ne 1b
    mov w4, #48
2:  ldr w5, [x3, #-60]
    ldr w6, [x3, #-8]
    ror w7, w5, #7
    eor w7, w7, w5, ror #18
    eor w7, w7, w5, lsr #3
    ror w8, w6, #17
    eor w8, w8, w6, ror #19
    eor w8, w8, w6, lsr #10
    ldr w5, [x3, #-64]
    ldr w6, [x3, #-28]
    add w5, w5, w6
    add w7, w7, w8
    add w5, w5, w7
    str w5, [x3], #4
    subs w4, w4, #1
    b.ne 2b
    ldp x9, x10, [x0]
    ldp x11, x12, [x0, #16]
    ldp x13, x14, [x0, #32]
    ldp x15, x16, [x0, #48]
    mov x3, sp
    adr x4, .Lrounds
    mov w17, #64
3:  ror w5, w13, #6
    eor w5, w5, w13, ror #11
    eor w5, w5, w13, ror #25
    eor w6, w14, w15
    and w6, w6, w13
    eor w6, w6, w15
    add w5, w5, w6
    add w5, w5, w16
    ldr w7, [x3], #4
    ldr w8, [x4], #4
    add w7, w7, w8
    add w5, w5, w7
    ror w6, w9, #2
    eor w6, w6, w9, ror #13
    eor w6, w6, w9, ror #22
    and w7, w9, w10
    eor w8, w9, w10
    and w8, w8, w11
    orr w7, w7, w8
    add w6, w6, w7
    mov w16, w15
    mov w15, w14
    mov w14, w13
    add w13, w12, w5
    mov w12, w11
    mov w11, w10
    mov w10, w9
    add w9, w5, w6
    subs w17, w17, #1
    b.ne 3b
    .irp r,9,10,11,12,13,14,15,16
        ldr w5, [x0, #8*(\r-9)]
        add w5, w5, w\r
        str x5, [x0, #8*(\r-9)]
    .endr
    sub x2, x2, #1
    b .Lblock
.Lcompressed:
    add sp, sp, #256
    mov x0, #0
    finish
.Lrounds:
    .word 0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5
    .word 0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174
    .word 0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da
    .word 0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967
    .word 0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85
    .word 0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070
    .word 0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3
    .word 0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2

.section .text.sha512_blocks,"ax"
    cbz x2, .Lsha512_done
    sub sp, sp, #640
    adr x17, .Lsha512_constants
.Lsha512_block:
    mov x3, sp
    mov x4, #16
.Lsha512_load:
    ldr x5, [x1], #8
    rev x5, x5
    str x5, [x3], #8
    subs x4, x4, #1
    b.ne .Lsha512_load
    mov x4, #64
.Lsha512_expand:
    ldur x5, [x3, #-120]
    ror x6, x5, #1
    eor x6, x6, x5, ror #8
    eor x6, x6, x5, lsr #7
    ldur x5, [x3, #-16]
    ror x7, x5, #19
    eor x7, x7, x5, ror #61
    eor x7, x7, x5, lsr #6
    ldur x5, [x3, #-128]
    add x5, x5, x6
    ldur x6, [x3, #-56]
    add x5, x5, x6
    add x5, x5, x7
    str x5, [x3], #8
    subs x4, x4, #1
    b.ne .Lsha512_expand
    ldp x8, x9, [x0]
    ldp x10, x11, [x0, #16]
    ldp x12, x13, [x0, #32]
    ldp x14, x15, [x0, #48]
    mov x3, sp
    mov x4, x17
    mov x16, #80
.Lsha512_round:
    ror x5, x12, #14
    eor x5, x5, x12, ror #18
    eor x5, x5, x12, ror #41
    eor x6, x13, x14
    and x6, x6, x12
    eor x6, x6, x14
    add x5, x5, x6
    add x5, x5, x15
    ldr x6, [x3], #8
    ldr x7, [x4], #8
    add x5, x5, x6
    add x5, x5, x7
    add x11, x11, x5
    ror x6, x8, #28
    eor x6, x6, x8, ror #34
    eor x6, x6, x8, ror #39
    and x7, x8, x9
    orr x15, x8, x9
    and x15, x15, x10
    orr x7, x7, x15
    add x6, x6, x7
    add x5, x5, x6
    mov x15, x14
    mov x14, x13
    mov x13, x12
    mov x12, x11
    mov x11, x10
    mov x10, x9
    mov x9, x8
    mov x8, x5
    subs x16, x16, #1
    b.ne .Lsha512_round
    ldp x5, x6, [x0]
    add x8, x8, x5
    add x9, x9, x6
    stp x8, x9, [x0]
    ldp x5, x6, [x0, #16]
    add x10, x10, x5
    add x11, x11, x6
    stp x10, x11, [x0, #16]
    ldp x5, x6, [x0, #32]
    add x12, x12, x5
    add x13, x13, x6
    stp x12, x13, [x0, #32]
    ldp x5, x6, [x0, #48]
    add x14, x14, x5
    add x15, x15, x6
    stp x14, x15, [x0, #48]
    subs x2, x2, #1
    b.ne .Lsha512_block
    add sp, sp, #640
.Lsha512_done:
    mov x0, #0
    finish
.Lsha512_constants:
    .quad 0x428a2f98d728ae22,0x7137449123ef65cd,0xb5c0fbcfec4d3b2f,0xe9b5dba58189dbbc
    .quad 0x3956c25bf348b538,0x59f111f1b605d019,0x923f82a4af194f9b,0xab1c5ed5da6d8118
    .quad 0xd807aa98a3030242,0x12835b0145706fbe,0x243185be4ee4b28c,0x550c7dc3d5ffb4e2
    .quad 0x72be5d74f27b896f,0x80deb1fe3b1696b1,0x9bdc06a725c71235,0xc19bf174cf692694
    .quad 0xe49b69c19ef14ad2,0xefbe4786384f25e3,0x0fc19dc68b8cd5b5,0x240ca1cc77ac9c65
    .quad 0x2de92c6f592b0275,0x4a7484aa6ea6e483,0x5cb0a9dcbd41fbd4,0x76f988da831153b5
    .quad 0x983e5152ee66dfab,0xa831c66d2db43210,0xb00327c898fb213f,0xbf597fc7beef0ee4
    .quad 0xc6e00bf33da88fc2,0xd5a79147930aa725,0x06ca6351e003826f,0x142929670a0e6e70
    .quad 0x27b70a8546d22ffc,0x2e1b21385c26c926,0x4d2c6dfc5ac42aed,0x53380d139d95b3df
    .quad 0x650a73548baf63de,0x766a0abb3c77b2a8,0x81c2c92e47edaee6,0x92722c851482353b
    .quad 0xa2bfe8a14cf10364,0xa81a664bbc423001,0xc24b8b70d0f89791,0xc76c51a30654be30
    .quad 0xd192e819d6ef5218,0xd69906245565a910,0xf40e35855771202a,0x106aa07032bbd1b8
    .quad 0x19a4c116b8d2d0c8,0x1e376c085141ab53,0x2748774cdf8eeb99,0x34b0bcb5e19b48a8
    .quad 0x391c0cb3c5c95a63,0x4ed8aa4ae3418acb,0x5b9cca4f7763e373,0x682e6ff3d6b2b8a3
    .quad 0x748f82ee5defb2fc,0x78a5636f43172f60,0x84c87814a1f0ab72,0x8cc702081a6439ec
    .quad 0x90befffa23631e28,0xa4506cebde82bde9,0xbef9a3f7b2c67915,0xc67178f2e372532b
    .quad 0xca273eceea26619c,0xd186b8c721c0c207,0xeada7dd6cde0eb1e,0xf57d4f7fee6ed178
    .quad 0x06f067aa72176fba,0x0a637dc5a2c898a6,0x113f9804bef90dae,0x1b710b35131c471b
    .quad 0x28db77f523047d84,0x32caab7b40c72493,0x3c9ebe0a15c9bebc,0x431d67c49c100d4c
    .quad 0x4cc5d4becb3e42b6,0x597f299cfc657e2a,0x5fcb6fab3ad6faec,0x6c44198c4a475817

.section .text.sha256,"ax"
    keep 21
    sub sp, sp, #80
    str x30, [sp, #72]
    ldp x19, x20, [x0]
    adds x21, x20, #72
    b.cs 9f
    and x21, x21, #-64
    adds x0, x21, #32
    b.cs 9f
    allocate 9f, kept=1
    str x0, [sp, #64]
    mov x1, #0
    cbz x20, 2f
1:  ldrb w2, [x19, x1]
    strb w2, [x0, x1]
    add x1, x1, #1
    cmp x1, x20
    b.lo 1b
2:  mov w3, #128
    strb w3, [x0, x20]
    lsl x3, x20, #3
    rev x3, x3
    add x4, x0, x21
    str x3, [x4, #-8]
    adr x3, .Linitial
    mov x4, #0
3:  ldr w5, [x3, x4, lsl #2]
    str x5, [sp, x4, lsl #3]
    add x4, x4, #1
    cmp x4, #8
    b.lo 3b
    mov x1, x0
    mov x0, sp
    lsr x2, x21, #6
    .inst 0x94000000
    ldr x30, [sp, #72]
    mov x0, #32
    allocate 8f, zero=0, kept=1
    mov x19, x0
    mov x4, #0
4:  ldr x5, [sp, x4, lsl #3]
    rev w5, w5
    str w5, [x19, x4, lsl #2]
    add x4, x4, #1
    cmp x4, #8
    b.lo 4b
    ldr x0, [sp, #64]
    release
    mov x0, x19
    ldr x30, [sp, #72]
    add sp, sp, #80
    finish
8:  ldr x0, [sp, #64]
    release
9:  ldr x30, [sp, #72]
    add sp, sp, #80
    allocation_failure
.Linitial:
    .word 0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19

.section .text.ct_barrier,"ax"
    finish

.section .text.ct_eq_fixed,"ax"
    ldr x8, [x0, #8]
    ldr x9, [x1, #8]
    cmp x8, x9
    b.ne .Lct_eq_bounds
    ldr x0, [x0]
    ldr x1, [x1]
    mov x9, #0
.Lct_eq_loop:
    cbz x8, .Lct_eq_done
    ldrb w10, [x0]
    ldrb w11, [x1]
    eor w10, w10, w11
    orr x9, x9, x10
    add x0, x0, #1
    add x1, x1, #1
    sub x8, x8, #1
    b .Lct_eq_loop
.Lct_eq_done:
    neg x10, x9
    orr x0, x9, x10
    mov x10, #63
    lsr x0, x0, x10
    sub x0, x0, #1
    finish
.Lct_eq_bounds:
    mov x0, #0
    mov x1, #3
    ret

.section .text.aes_round,"ax"
    fmov d0, x0
    ins v0.d[1], x1
    fmov d1, x2
    ins v1.d[1], x3
    movi v2.16b, #0
    aese v0.16b, v2.16b
    cbnz x4, 1f
    aesmc v0.16b, v0.16b
1:  eor v0.16b, v0.16b, v1.16b
    umov x0, v0.d[0]
    umov x2, v0.d[1]
    finish

.section .text.clmul,"ax"
    fmov d0, x0
    fmov d1, x1
    pmull v0.1q, v0.1d, v1.1d
    umov x0, v0.d[0]
    umov x2, v0.d[1]
    finish

// Nanoseconds into x0 using 16 bytes at [sp], leaving 1e9 in x12.
.macro clock_nanos clock, error
    mov x0, #\clock
    mov x1, sp
    mov x8, #113
    svc #0
    tbnz x0, #63, \error
    ldp x0, x1, [sp]
    movz x12, #0xca00
    movk x12, #0x3b9a, lsl #16
    madd x0, x0, x12, x1
.endm

// x20 points to the request; w0 holds the fd; [sp, #0..#23] holds timespec + pollfd.
.macro await_fd offset, events, timeout, error
    str w0, [sp, #16]
    mov w9, #\events
    str w9, [sp, #20]
.Lpoll_again\@:
    ldr x9, [x20, #\offset]
    mov x2, #0
    cbz x9, .Lpoll\@
    clock_nanos 1, \error
    ldr x10, [x20, #(\offset + 16)]
    subs x10, x10, x0
    b.ls \timeout
    udiv x9, x10, x12
    msub x11, x9, x12, x10
    stp x9, x11, [sp]
    mov x2, sp
.Lpoll\@:
    add x0, sp, #16
    mov x1, #1
    mov x3, #0
    mov x4, #8
    mov x8, #73
    svc #0
    cmn x0, #4
    b.eq .Lpoll_again\@
    tbnz x0, #63, \error
    cbz x0, \timeout
.endm

// stdin_wait(&Until) returns readiness, zero on expiry or negative errno.
.section .text.stdin_wait,"ax"
    keep 20
    sub sp, sp, #32
    mov x20, x0
    mov w0, #0
    await_fd 0, 1, .Lstdin_timeout, .Lstdin_done
    b .Lstdin_done
.Lstdin_timeout:
    mov x0, #0
.Lstdin_done:
    add sp, sp, #32
    finish

.macro pipe_error frame
    mov x9, #1
    str x9, [x19]
    cmn x0, #32
    b.eq .Lreset\@
    cmn x0, #104
    b.eq .Lreset\@
    cmn x0, #107
    b.ne .Lother\@
.Lreset\@:
    mov x9, #4
    str x9, [x19, #8]
    add sp, sp, #\frame
    finish
.Lother\@:
    mov x9, #7
    str x9, [x19, #8]
    neg x10, x0
    str x10, [x19, #16]
    add sp, sp, #\frame
    finish
.endm

.macro pipe_timeout frame
    mov x9, #1
    str x9, [x19]
    mov x9, #5
    str x9, [x19, #8]
    add sp, sp, #\frame
    finish
.endm

.section .text.private_umask,"ax"
    // umask(077)
    mov x0, #63
    mov x8, #166
    svc #0
    finish

.macro clock_member clock
    sub sp, sp, #16
    clock_nanos \clock, 1f
    add sp, sp, #16
    finish
1:  add sp, sp, #16
    mov x0, #0
    mov x1, #5
    ret
.endm

.section .text.boot_ns,"ax"
    clock_member 7                 // CLOCK_BOOTTIME

.section .text.thread_cpu_ns,"ax"
    clock_member 3                 // CLOCK_THREAD_CPUTIME_ID

.section .text.wall_ms,"ax"
    // CLOCK_REALTIME in milliseconds.
    sub sp, sp, #16
    mov x0, #0
    mov x1, sp
    mov x8, #113
    svc #0
    tbnz x0, #63, 1f
    ldp x0, x1, [sp]
    mov x12, #0x4240
    movk x12, #15, lsl #16
    udiv x1, x1, x12
    mov x12, #1000
    madd x0, x0, x12, x1
    add sp, sp, #16
    finish
1:  add sp, sp, #16
    mov x0, #0
    mov x1, #5
    ret

.section .text.mono_ns,"ax"
    clock_member 1                 // CLOCK_MONOTONIC

.section .text.wait_until,"ax"
    sub sp, sp, #16
    movz x12, #0xca00
    movk x12, #0x3b9a, lsl #16
    udiv x9, x0, x12
    msub x10, x9, x12, x0
    stp x9, x10, [sp]
.Lsleep:
    mov x0, #1
    mov x1, #1
    mov x2, sp
    mov x3, #0
    mov x8, #115
    svc #0
    cmn x0, #4
    b.eq .Lsleep
    add sp, sp, #16
    cbnz x0, .Lsleep_error
    finish
.Lsleep_error:
    mov x0, #0
    mov x1, #5
    ret

.section .text.pipe_send,"ax"
    keep 20
    sub sp, sp, #64
    mov x20, x0
    mov x19, x1
    ldr x9, [x20, #8]
    ldp x10, x11, [x9]
    stp x10, x11, [sp, #32]
    ldr x9, [x20, #16]
    ldp x12, x13, [x9]
    stp x12, x13, [sp, #48]
    orr x14, x11, x13
    mov x0, #0
    cbz x14, .Lsent
.Lsend:
    ldr w0, [x20]
    await_fd 24, 4, .Lsend_timeout, .Lsend_error
    ldr w0, [x20]
    add x1, sp, #32
    mov x2, #2
    mov x8, #66
    svc #0
    cmn x0, #4
    b.eq .Lsend
    cmn x0, #11
    b.eq .Lsend
    tbnz x0, #63, .Lsend_error
.Lsent:
    str x0, [x19, #8]
    add sp, sp, #64
    finish
.Lsend_timeout:
    pipe_timeout 64
.Lsend_error:
    pipe_error 64

.section .text.pipe_recv,"ax"
    keep 23
    sub sp, sp, #32
    mov x20, x0
    mov x19, x1
    ldr x21, [x20, #8]
    ldr x10, [x20, #16]
    cbz x10, .Lno_space
    ldp x11, x12, [x21]
    ldr x13, [x21, #16]
    sub x13, x13, x12
    cbz x13, .Lno_space
    add x22, x11, x12
    cmp x13, x10
    csel x23, x10, x13, hi
.Lrecv:
    ldr w0, [x20]
    await_fd 24, 1, .Lrecv_timeout, .Lrecv_error
    ldr w0, [x20]
    mov x1, x22
    mov x2, x23
    mov x8, #63
    svc #0
    cmn x0, #4
    b.eq .Lrecv
    cmn x0, #11
    b.eq .Lrecv
    tbnz x0, #63, .Lrecv_error
    ldr x9, [x21, #8]
    add x9, x9, x0
    str x9, [x21, #8]
    str x0, [x19, #8]
    add sp, sp, #32
    finish
.Lno_space:
    mov x9, #1
    str x9, [x19]
    mov x9, #12
    str x9, [x19, #8]
    add sp, sp, #32
    finish
.Lrecv_timeout:
    pipe_timeout 32
.Lrecv_error:
    pipe_error 32

.section .text.unix_connect,"ax"
    keep 22
    sub sp, sp, #192
    mov x20, x0
    mov x19, x1
    mov x21, #-1
    ldr x9, [x20, #8]
    ldp x10, x11, [x9]
    cbz x11, .Luc_denied
    cmp x11, #80
    b.hi .Luc_denied
    ldrb w12, [x10]
    cmp w12, #46
    b.ne .Luc_scan_init
    cmp x11, #1
    b.eq .Luc_denied
    cmp x11, #2
    b.ne .Luc_scan_init
    ldrb w12, [x10, #1]
    cmp w12, #46
    b.eq .Luc_denied
.Luc_scan_init:
    mov x12, x10
    mov x13, x11
.Luc_scan:
    ldrb w14, [x12], #1
    cbz w14, .Luc_denied
    cmp w14, #47
    b.eq .Luc_denied
    subs x13, x13, #1
    b.ne .Luc_scan
    mov w12, #1
    strh w12, [sp, #64]
    movz x12, #0x702f
    movk x12, #0x6f72, lsl #16
    movk x12, #0x2f63, lsl #32
    movk x12, #0x6573, lsl #48
    stur x12, [sp, #66]
    movz x12, #0x666c
    movk x12, #0x662f, lsl #16
    movk x12, #0x2f64, lsl #32
    stur x12, [sp, #74]
    ldr w12, [x20]
    add x13, sp, #48
    mov x14, #10
.Luc_digits:
    udiv x15, x12, x14
    msub x16, x15, x14, x12
    add w16, w16, #48
    strb w16, [x13], #1
    mov x12, x15
    cbnz x12, .Luc_digits
    add x14, sp, #80
    add x15, sp, #48
.Luc_copy_fd:
    ldrb w16, [x13, #-1]!
    strb w16, [x14], #1
    cmp x13, x15
    b.ne .Luc_copy_fd
    mov w16, #47
    strb w16, [x14], #1
    mov x12, x10
    mov x13, x11
.Luc_copy_name:
    ldrb w16, [x12], #1
    strb w16, [x14], #1
    subs x13, x13, #1
    b.ne .Luc_copy_name
    strb wzr, [x14], #1
    add x15, sp, #64
    sub x22, x14, x15
    mov x0, #1
    movz x1, #0x0801
    movk x1, #0x0008, lsl #16
    mov x2, #0
    mov x8, #198
    svc #0
    tbnz x0, #63, .Luc_errno
    mov x21, x0
.Luc_connect:
    mov x0, x21
    add x1, sp, #64
    mov x2, x22
    mov x8, #203
    svc #0
    cmn x0, #4
    b.eq .Luc_connect
    cbz x0, .Luc_connected
    cmn x0, #115
    b.eq .Luc_wait
    cmn x0, #11
    b.ne .Luc_errno
.Luc_wait:
    mov w0, w21
    await_fd 16, 4, .Luc_timeout, .Luc_errno
    mov w9, #4
    str w9, [sp, #24]
    str wzr, [sp, #28]
    mov x0, x21
    mov x1, #1
    mov x2, #4
    add x3, sp, #28
    add x4, sp, #24
    mov x8, #209
    svc #0
    tbnz x0, #63, .Luc_errno
    ldr w9, [sp, #28]
    cbz w9, .Luc_connected
    neg x0, x9
    b .Luc_errno
.Luc_connected:
    mov w9, #12
    str w9, [sp, #24]
    mov x0, x21
    mov x1, #1
    mov x2, #17
    add x3, sp, #32
    add x4, sp, #24
    mov x8, #209
    svc #0
    tbnz x0, #63, .Luc_denied
    ldr w9, [sp, #24]
    cmp w9, #12
    b.ne .Luc_denied
    mov x8, #175
    svc #0
    ldr w9, [sp, #36]
    cmp w0, w9
    b.ne .Luc_denied
    mov x0, x21
    mov x1, #1030
    mov x2, #0
    mov x8, #25
    svc #0
    tbnz x0, #63, .Luc_errno
    mov x9, #0x100000000
    orr x10, x21, x9
    orr x11, x0, x9
    str x10, [x19, #8]
    str x11, [x19, #16]
    add sp, sp, #192
    finish
.Luc_denied:
    mov x0, #-13
    b .Luc_errno
.Luc_timeout:
    mov x0, #-110
.Luc_errno:
    mov x22, x0
    tbnz x21, #63, .Luc_closed
    mov x0, x21
    mov x8, #57
    svc #0
.Luc_closed:
    mov x9, #1
    str x9, [x19]
    cmn x22, #13
    b.eq .Luc_e_denied
    cmn x22, #1
    b.eq .Luc_e_denied
    cmn x22, #2
    b.eq .Luc_e_refused
    cmn x22, #111
    b.eq .Luc_e_refused
    cmn x22, #104
    b.eq .Luc_e_reset
    cmn x22, #32
    b.eq .Luc_e_reset
    cmn x22, #107
    b.eq .Luc_e_reset
    cmn x22, #110
    b.eq .Luc_e_timeout
    mov x9, #7
    str x9, [x19, #8]
    neg x10, x22
    str x10, [x19, #16]
    add sp, sp, #192
    finish
.Luc_e_denied:
    str xzr, [x19, #8]
    add sp, sp, #192
    finish
.Luc_e_refused:
    mov x9, #1
    str x9, [x19, #8]
    add sp, sp, #192
    finish
.Luc_e_reset:
    mov x9, #4
    str x9, [x19, #8]
    add sp, sp, #192
    finish
.Luc_e_timeout:
    mov x9, #5
    str x9, [x19, #8]
    add sp, sp, #192
    finish

.section .text.unix_shutdown_write,"ax"
    keep 21
    mov x19, x1
    ldr w20, [x0]
    mov w0, w20
    mov x1, #1
    mov x8, #210
    svc #0
    mov x21, x0
    mov w0, w20
    mov x8, #57
    svc #0
    cbz x21, .Lusw_ok
    mov x9, #1
    str x9, [x19]
    cmn x21, #107
    b.eq .Lusw_reset
    cmn x21, #32
    b.eq .Lusw_reset
    cmn x21, #104
    b.eq .Lusw_reset
    mov x9, #7
    str x9, [x19, #8]
    neg x10, x21
    str x10, [x19, #16]
    finish
.Lusw_reset:
    mov x9, #4
    str x9, [x19, #8]
.Lusw_ok:
    finish

// Private test entry only. The launcher installs its held directory at 8.
// Restore close-on-exec before any test code can run, then check the pin.
.section .text.fixture_dir,"ax"
    mov x9, x0
    mov x10, x1
    mov x0, #8
    mov x1, #2                      // F_SETFD
    mov x2, #1                      // FD_CLOEXEC
    mov x8, #25                     // fcntl
    svc #0
    cbnz x0, .Lfixture_refuse
    sub sp, sp, #128
    mov x0, #8
    mov x1, sp
    mov x8, #80                     // fstat
    svc #0
    cbnz x0, .Lfixture_refuse
    ldp x11, x12, [sp]              // st_dev, st_ino
    cmp x11, x9
    b.ne .Lfixture_refuse
    cmp x12, x10
    b.ne .Lfixture_refuse
    ldp w11, w12, [sp, #16]         // st_mode, st_nlink
    cbz w12, .Lfixture_refuse
    and w11, w11, #0xf000
    cmp w11, #0x4000
    b.ne .Lfixture_refuse
    add sp, sp, #128
    mov x0, #8
    finish
.Lfixture_refuse:
    mov x0, #103
    mov x8, #94                     // exit_group
    svc #0

.section .text.host_random,"ax"
    keep 22
    mov x19, x0
    ldr x20, [x19]
    ldr x21, [x19, #16]
    mov x22, #0
.Lrand_loop:
    add x0, x20, x22
    sub x1, x21, x22
    mov x2, #0
    mov x8, #278                     // getrandom
    svc #0
    cmn x0, #4                       // EINTR
    b.eq .Lrand_loop
    cmp x0, #0
    b.le .Lrand_err
    add x22, x22, x0
    cmp x22, x21
    b.lo .Lrand_loop
    str x21, [x19, #8]
    mov x0, #0
    finish
.Lrand_err:
    mov x0, #0
    mov x1, #5
    ret

.section .text.dir_windows_backed,"ax"
    keep 23
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #4096
    sub sp, sp, #704
    cbz x2, .Lwsl_stat
    // readlinkat(AT_FDCWD, "/run/wsl/virtiofs/<tag>", out_buf, 4096)
    mov x20, x1
    ldp x9, x10, [x2]
    cbz x10, .Lwsl_zero
    cmp x10, #128
    b.hi .Lwsl_zero
    add x11, sp, #64
    movz x12, #0x722f
    movk x12, #0x6e75, lsl #16
    movk x12, #0x772f, lsl #32
    movk x12, #0x6c73, lsl #48
    str x12, [x11]
    movz x12, #0x762f
    movk x12, #0x7269, lsl #16
    movk x12, #0x6974, lsl #32
    movk x12, #0x666f, lsl #48
    str x12, [x11, #8]
    movz w12, #0x2f73
    strh w12, [x11, #16]
    add x13, x11, #18
    mov x14, x9
    mov x15, x10
.Lwsl_tag_copy:
    ldrb w16, [x14], #1
    cbz w16, .Lwsl_zero
    cmp w16, #47
    b.eq .Lwsl_zero
    strb w16, [x13], #1
    subs x15, x15, #1
    b.ne .Lwsl_tag_copy
    strb wzr, [x13]
    mov x0, #-100
    mov x1, x11
    mov x2, x20
    mov x3, #4096
    mov x8, #78                      // readlinkat
    svc #0
    cmp x0, #0
    b.le .Lwsl_zero
    b .Lwsl_ret
.Lwsl_stat:
    mov w19, w0
    mov x20, x1
    mov w0, w19
    add x1, sp, #256
    mov x8, #44                      // fstatfs
    svc #0
    tbnz x0, #63, .Lwsl_ret
    ldr x9, [sp, #256]
    movz x10, #0xef53
    cmp x9, x10
    b.eq .Lwsl_zero
    movz x10, #0x5342
    movk x10, #0x5846, lsl #16
    cmp x9, x10
    b.eq .Lwsl_zero
    movz x10, #0x1994
    movk x10, #0x0102, lsl #16
    cmp x9, x10
    b.eq .Lwsl_zero
    // Open /proc/self/fdinfo/<fd>
    add x11, sp, #64
    movz x12, #0x702f
    movk x12, #0x6f72, lsl #16
    movk x12, #0x2f63, lsl #32
    movk x12, #0x6573, lsl #48
    str x12, [x11]
    movz x12, #0x666c
    movk x12, #0x662f, lsl #16
    movk x12, #0x6964, lsl #32
    movk x12, #0x666e, lsl #48
    str x12, [x11, #8]
    movz w12, #0x2f6f
    strh w12, [x11, #16]
    mov w12, w19
    add x13, sp, #32
    mov x14, #10
.Lwsl_digits:
    udiv x15, x12, x14
    msub x16, x15, x14, x12
    add w16, w16, #48
    strb w16, [x13], #1
    mov x12, x15
    cbnz x12, .Lwsl_digits
    add x14, x11, #18
    add x15, sp, #32
.Lwsl_copy_fd:
    ldrb w16, [x13, #-1]!
    strb w16, [x14], #1
    cmp x13, x15
    b.ne .Lwsl_copy_fd
    strb wzr, [x14]
    mov x0, #-100
    mov x1, x11
    mov x2, #0x80000
    mov x3, #0
    mov x8, #56                      // openat
    svc #0
    tbnz x0, #63, .Lwsl_zero
    mov x19, x0
    mov x0, x19
    add x1, sp, #384
    mov x2, #319
    mov x8, #63                      // read
    svc #0
    mov x21, x0
    mov x0, x19
    mov x8, #57                      // close
    svc #0
    cmp x21, #0
    b.le .Lwsl_zero
    add x9, sp, #384
    add x10, x9, x21
.Lwsl_fdi_line:
    sub x11, x10, x9
    cmp x11, #7
    b.lo .Lwsl_zero
    ldr w12, [x9]
    movz w13, #0x6e6d
    movk w13, #0x5f74, lsl #16
    cmp w12, w13
    b.ne .Lwsl_fdi_skip
    ldrb w12, [x9, #4]
    cmp w12, #105
    b.ne .Lwsl_fdi_skip
    ldrb w12, [x9, #5]
    cmp w12, #100
    b.ne .Lwsl_fdi_skip
    ldrb w12, [x9, #6]
    cmp w12, #58
    b.eq .Lwsl_fdi_found
.Lwsl_fdi_skip:
    cmp x9, x10
    b.hs .Lwsl_zero
    ldrb w12, [x9], #1
    cmp w12, #10
    b.ne .Lwsl_fdi_skip
    b .Lwsl_fdi_line
.Lwsl_fdi_found:
    add x9, x9, #7
.Lwsl_fdi_ws:
    cmp x9, x10
    b.hs .Lwsl_zero
    ldrb w12, [x9]
    cmp w12, #32
    b.eq .Lwsl_fdi_ws_next
    cmp w12, #9
    b.ne .Lwsl_fdi_id
.Lwsl_fdi_ws_next:
    add x9, x9, #1
    b .Lwsl_fdi_ws
.Lwsl_fdi_id:
    mov x21, x9                      // id_ptr
.Lwsl_fdi_id_end:
    cmp x9, x10
    b.hs .Lwsl_fdi_id_done
    ldrb w12, [x9]
    cmp w12, #32
    b.ls .Lwsl_fdi_id_done
    add x9, x9, #1
    b .Lwsl_fdi_id_end
.Lwsl_fdi_id_done:
    sub x22, x9, x21                 // id_len
    cbz x22, .Lwsl_zero
    // Open /proc/self/mountinfo
    add x11, sp, #64
    movz x12, #0x702f
    movk x12, #0x6f72, lsl #16
    movk x12, #0x2f63, lsl #32
    movk x12, #0x6573, lsl #48
    str x12, [x11]
    movz x12, #0x666c
    movk x12, #0x6d2f, lsl #16
    movk x12, #0x756f, lsl #32
    movk x12, #0x746e, lsl #48
    str x12, [x11, #8]
    movz x12, #0x6e69
    movk x12, #0x6f66, lsl #16
    str x12, [x11, #16]
    mov x0, #-100
    mov x1, x11
    mov x2, #0x80000
    mov x3, #0
    mov x8, #56
    svc #0
    tbnz x0, #63, .Lwsl_zero
    mov x19, x0
    mov x23, #0
.Lwsl_mi_read:
    mov x0, x19
    add x1, sp, #704
    mov x2, #4096
    mov x8, #63
    svc #0
    tbnz x0, #63, .Lwsl_mi_close_zero
    cbz x0, .Lwsl_mi_eof
    add x9, sp, #704
    add x10, x9, x0
.Lwsl_mi_byte:
    cmp x9, x10
    b.hs .Lwsl_mi_read
    ldrb w12, [x9], #1
    cmp w12, #10
    b.eq .Lwsl_mi_check
    cmp x23, #4096
    b.hs .Lwsl_mi_byte
    strb w12, [x20, x23]
    add x23, x23, #1
    b .Lwsl_mi_byte
.Lwsl_mi_check:
    cmp x23, x22
    b.ls .Lwsl_mi_reset
    ldrb w12, [x20, x22]
    cmp w12, #32
    b.ne .Lwsl_mi_reset
    mov x13, #0
.Lwsl_mi_cmp:
    cmp x13, x22
    b.hs .Lwsl_mi_match
    ldrb w14, [x20, x13]
    ldrb w15, [x21, x13]
    cmp w14, w15
    b.ne .Lwsl_mi_reset
    add x13, x13, #1
    b .Lwsl_mi_cmp
.Lwsl_mi_reset:
    mov x23, #0
    b .Lwsl_mi_byte
.Lwsl_mi_eof:
    cmp x23, x22
    b.ls .Lwsl_mi_close_zero
    ldrb w12, [x20, x22]
    cmp w12, #32
    b.ne .Lwsl_mi_close_zero
    mov x13, #0
.Lwsl_mi_eof_cmp:
    cmp x13, x22
    b.hs .Lwsl_mi_match
    ldrb w14, [x20, x13]
    ldrb w15, [x21, x13]
    cmp w14, w15
    b.ne .Lwsl_mi_close_zero
    add x13, x13, #1
    b .Lwsl_mi_eof_cmp
.Lwsl_mi_match:
    mov x0, x19
    mov x8, #57
    svc #0
    mov x0, x23
    b .Lwsl_ret
.Lwsl_mi_close_zero:
    mov x0, x19
    mov x8, #57
    svc #0
.Lwsl_zero:
    mov x0, #0
.Lwsl_ret:
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish

// installed_dir_grant(path_string, rights) opens a read-only InstalledDir grant
// beneath the running executable's verified installation root (launch.md:218-247).
// Never consults cwd, argv, or env; refuses with stderr + exit 103 before main.
.section .text.installed_dir_grant,"ax"
    keep 25
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #20480
    // Stack layout from sp:
    //   [sp + 0..127]       st1 (128 B: st_dev @ +0, st_ino @ +8)
    //   [sp + 128..255]     st2 (128 B: st_dev @ +128, st_ino @ +136)
    //   [sp + 256..279]     open_how (24 B: flags @ +256, mode @ +264, resolve @ +272)
    //   [sp + 288..4383]    exe_buf (4096 B)
    //   [sp + 4384..8479]   path_buf (4096 B)
    //   [sp + 8480..20479]  err_buf (12000 B)
    ldp x19, x20, [x0]               // x19 = path_ptr, x20 = path_len
    mov x21, x1                      // x21 = rights (READ_ONLY_DIR)
    mov x22, #0                      // x22 = root_len (0 if unavailable)
    mov x23, #-1                     // x23 = root_fd (-1 if not open)

    // Validate path: "." or /-separated non-empty components, none "." or "..", not absolute, no NUL.
    cbz x20, .Lidg_bad_path
    cmp x20, #4096
    b.hs .Lidg_bad_path
    add x11, sp, #4096
    add x11, x11, #288               // path_buf = sp + 4384
    cmp x20, #1
    b.ne .Lidg_val_multi
    ldrb w9, [x19]
    cmp w9, #46
    b.ne .Lidg_val_multi
    strb w9, [x11]
    strb wzr, [x11, #1]
    b .Lidg_resolve_exe

.Lidg_val_multi:
    ldrb w9, [x19]
    cmp w9, #47
    b.eq .Lidg_bad_path
    mov x12, #0                      // i
    mov x13, #0                      // start of current component
.Lidg_val_loop:
    cmp x12, x20
    b.hs .Lidg_val_end
    ldrb w9, [x19, x12]
    cbz w9, .Lidg_bad_path
    strb w9, [x11, x12]
    cmp w9, #47
    b.ne .Lidg_val_next
    sub x14, x12, x13
    cbz x14, .Lidg_bad_path
    cmp x14, #1
    b.ne .Lidg_val_chk2
    ldrb w10, [x19, x13]
    cmp w10, #46
    b.eq .Lidg_bad_path
    b .Lidg_val_sep_ok
.Lidg_val_chk2:
    cmp x14, #2
    b.ne .Lidg_val_sep_ok
    ldrb w10, [x19, x13]
    cmp w10, #46
    b.ne .Lidg_val_sep_ok
    add x15, x13, #1
    ldrb w10, [x19, x15]
    cmp w10, #46
    b.eq .Lidg_bad_path
.Lidg_val_sep_ok:
    add x13, x12, #1
.Lidg_val_next:
    add x12, x12, #1
    b .Lidg_val_loop

.Lidg_val_end:
    sub x14, x20, x13
    cbz x14, .Lidg_bad_path
    cmp x14, #1
    b.ne .Lidg_val_end2
    ldrb w10, [x19, x13]
    cmp w10, #46
    b.eq .Lidg_bad_path
    b .Lidg_val_done
.Lidg_val_end2:
    cmp x14, #2
    b.ne .Lidg_val_done
    ldrb w10, [x19, x13]
    cmp w10, #46
    b.ne .Lidg_val_done
    add x15, x13, #1
    ldrb w10, [x19, x15]
    cmp w10, #46
    b.eq .Lidg_bad_path
.Lidg_val_done:
    strb wzr, [x11, x20]

.Lidg_resolve_exe:
    // newfstatat(AT_FDCWD, "/proc/self/exe", &st1, 0)
    mov x0, #-100
    adr x1, .Lidg_proc_exe
    mov x2, sp
    mov x3, #0
    mov x8, #79
    svc #0
    tbnz x0, #63, .Lidg_no_root

    // readlinkat(AT_FDCWD, "/proc/self/exe", exe_buf, 4096)
    mov x0, #-100
    adr x1, .Lidg_proc_exe
    add x2, sp, #288
    mov x3, #4096
    mov x8, #78
    svc #0
    cmp x0, #0
    b.le .Lidg_no_root
    cmp x0, #4096
    b.hs .Lidg_no_root
    mov x12, x0                      // exe_len
    add x11, sp, #288                // exe_buf
    ldrb w9, [x11]
    cmp w9, #47
    b.ne .Lidg_no_root
    strb wzr, [x11, x12]

    // Scan backwards for last '/'.
    sub x13, x12, #1
.Lidg_slash_loop:
    ldrb w9, [x11, x13]
    cmp w9, #47
    b.eq .Lidg_slash_found
    cbz x13, .Lidg_no_root
    sub x13, x13, #1
    b .Lidg_slash_loop

.Lidg_slash_found:
    add x14, x13, #1
    cmp x14, x12
    b.hs .Lidg_no_root
    add x24, x11, x14                // x24 = exe_name
    cbnz x13, .Lidg_root_subdir
    mov x22, #1
    adr x1, .Lidg_root_slash
    b .Lidg_open_root

.Lidg_root_subdir:
    mov x22, x13
    strb wzr, [x11, x13]
    mov x1, x11

.Lidg_open_root:
    movz x9, #0x4000
    movk x9, #0x28, lsl #16          // O_PATH | O_DIRECTORY | O_CLOEXEC = 0x284000
    str x9, [sp, #256]
    str xzr, [sp, #264]
    mov x9, #4                       // RESOLVE_NO_SYMLINKS
    str x9, [sp, #272]
    mov x0, #-100
    add x2, sp, #256
    mov x3, #24
    mov x8, #437                     // openat2
    svc #0
    tbnz x0, #63, .Lidg_no_root
    mov x23, x0                      // root_fd

    // Verify root_fd still holds the exact running executable (st_dev, st_ino), AT_SYMLINK_NOFOLLOW.
    mov x0, x23
    mov x1, x24
    add x2, sp, #128                 // &st2
    mov x3, #256                     // AT_SYMLINK_NOFOLLOW
    mov x8, #79
    svc #0
    cbnz x0, .Lidg_no_root
    ldp x9, x10, [sp]                // st1.st_dev, st1.st_ino
    ldp x11, x12, [sp, #128]         // st2.st_dev, st2.st_ino
    cmp x9, x11
    b.ne .Lidg_no_root
    cmp x10, x12
    b.ne .Lidg_no_root

    // Open target beneath root_fd with RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS.
    movz x9, #0x4000
    movk x9, #0x28, lsl #16
    str x9, [sp, #256]
    str xzr, [sp, #264]
    mov x9, #12                      // RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS
    str x9, [sp, #272]
    mov x0, x23
    add x1, sp, #4096
    add x1, x1, #288                 // path_buf
    add x2, sp, #256
    mov x3, #24
    mov x8, #437
    svc #0
    mov x24, x0                      // save openat2 result

    mov x0, x23
    mov x8, #57                      // close(root_fd)
    svc #0
    mov x23, #-1

    tbnz x24, #63, .Lidg_open_err
    orr x0, x24, x21
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish

.Lidg_bad_path:
    mov x22, #0
    mov x24, #0
    b .Lidg_refuse

.Lidg_no_root:
    mov x22, #0
    mov x24, #1
    b .Lidg_refuse

.Lidg_open_err:
    cmn x24, #2                      // -ENOENT
    b.eq .Lidg_err_enoent
    cmn x24, #40                     // -ELOOP
    b.eq .Lidg_err_symlink
    cmn x24, #18                     // -EXDEV
    b.eq .Lidg_err_symlink
    cmn x24, #20                     // -ENOTDIR
    b.eq .Lidg_err_enotdir
    mov x24, #5
    b .Lidg_refuse
.Lidg_err_enoent:
    mov x24, #2
    b .Lidg_refuse
.Lidg_err_symlink:
    mov x24, #3
    b .Lidg_refuse
.Lidg_err_enotdir:
    mov x24, #4

.Lidg_refuse:
    tbnz x23, #63, .Lidg_fmt
    mov x0, x23
    mov x8, #57
    svc #0
    mov x23, #-1

.Lidg_fmt:
    add x25, sp, #8192
    add x25, x25, #288               // err_buf = sp + 8480
    mov x11, x25                     // cursor

    // Prefix: "not started: installed directory grant `" (40 B)
    adr x12, .Lidg_prefix
    mov x13, #40
1:  ldrb w9, [x12], #1
    strb w9, [x11], #1
    subs x13, x13, #1
    b.ne 1b

    // Path (clamped to 4096)
    mov x12, x19
    mov x13, x20
    cmp x13, #4096
    b.ls 2f
    mov x13, #4096
2:  cbz x13, 3f
    ldrb w9, [x12], #1
    strb w9, [x11], #1
    subs x13, x13, #1
    b.ne 2b
3:
    mov w9, #96                      // '`'
    strb w9, [x11], #1
    mov w9, #32                      // ' '
    strb w9, [x11], #1
    mov w9, #40                      // '('
    strb w9, [x11], #1

    cbnz x22, .Lidg_fmt_has_root
    mov w9, #47                      // '/'
    strb w9, [x11], #1
    b .Lidg_fmt_join

.Lidg_fmt_has_root:
    add x12, sp, #288
    mov x13, x22
4:  ldrb w9, [x12], #1
    strb w9, [x11], #1
    subs x13, x13, #1
    b.ne 4b

.Lidg_fmt_join:
    cbz x20, .Lidg_fmt_close
    cmp x20, #1
    b.ne .Lidg_fmt_append_path
    ldrb w9, [x19]
    cmp w9, #46
    b.eq .Lidg_fmt_close
.Lidg_fmt_append_path:
    mov x12, x19
    mov x13, x20
    cmp x22, #1
    b.ls .Lidg_fmt_no_sep
    mov w9, #47
    strb w9, [x11], #1
    b .Lidg_fmt_copy_path2
.Lidg_fmt_no_sep:
    ldrb w9, [x12]
    cmp w9, #47
    b.ne .Lidg_fmt_copy_path2
    add x12, x12, #1
    sub x13, x13, #1
.Lidg_fmt_copy_path2:
    cmp x13, #4096
    b.ls 5f
    mov x13, #4096
5:  cbz x13, .Lidg_fmt_close
    ldrb w9, [x12], #1
    strb w9, [x11], #1
    subs x13, x13, #1
    b.ne 5b

.Lidg_fmt_close:
    mov w9, #41                      // ')'
    strb w9, [x11], #1
    mov w9, #58                      // ':'
    strb w9, [x11], #1
    mov w9, #32                      // ' '
    strb w9, [x11], #1

    adr x12, .Lidg_reasons
    mov x14, x24
.Lidg_reason_seek:
    ldrb w13, [x12], #1
    cbz x14, .Lidg_reason_copy
    add x12, x12, x13
    sub x14, x14, #1
    b .Lidg_reason_seek
.Lidg_reason_copy:
    ldrb w9, [x12], #1
    strb w9, [x11], #1
    subs x13, x13, #1
    b.ne .Lidg_reason_copy
    mov w9, #10                      // '\n'
    strb w9, [x11], #1

    mov x19, x25
    sub x20, x11, x25
.Lidg_write_loop:
    cbz x20, .Lidg_exit
    mov x0, #2
    mov x1, x19
    mov x2, x20
    mov x8, #64                      // write
    svc #0
    cmn x0, #4                       // -EINTR
    b.eq .Lidg_write_loop
    cmp x0, #0
    b.le .Lidg_exit
    add x19, x19, x0
    sub x20, x20, x0
    b .Lidg_write_loop
.Lidg_exit:
    mov x0, #103
    mov x8, #94                      // exit_group
    svc #0
    brk #0

.Lidg_proc_exe:
    .asciz "/proc/self/exe"
.Lidg_root_slash:
    .asciz "/"
.Lidg_prefix:
    .ascii "not started: installed directory grant `"
.Lidg_reasons:
    .byte 48
    .ascii "an installed directory grant names no valid path"
    .byte 90
    .ascii "the installation root is unavailable: the running image no longer lies in its installation"
    .byte 54
    .ascii "directory does not exist beneath the installation root"
    .byte 47
    .ascii "leaves the installation through a symbolic link"
    .byte 56
    .ascii "is not a directory beneath the installation as installed"
    .byte 51
    .ascii "cannot open directory beneath the installation root"
    .balign 4, 0

// dir_entries(dir, some, path) opens a listing cursor block (8192 B).
.section .text.dir_entries,"ax"
    keep 21
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #4096
    sub sp, sp, #32
    mov w19, w0                      // dir fd
    cbnz x1, .Lde_path
    mov w9, #46                      // '.'
    strb w9, [sp]
    strb wzr, [sp, #1]
    b .Lde_open
.Lde_path:
    ldp x4, x5, [x2]
    cmp x5, #4096
    b.hs .Lde_long
    mov x6, #0
    mov x7, #0
1:  cmp x6, x5
    b.eq 4f
    ldrb w3, [x4, x6]
    cbz w3, .Lde_denied
    strb w3, [sp, x6]
    add x6, x6, #1
    cmp w3, #47
    b.eq 3f
    cmp w3, #46
    b.ne 2f
    add x7, x7, #1
    b 1b
2:  mov x7, #3
    b 1b
3:  cmp x7, #3
    b.lo .Lde_denied
    mov x7, #0
    b 1b
4:  cmp x7, #3
    b.lo .Lde_denied
    strb wzr, [sp, x6]
.Lde_open:
    add x2, sp, #4096                // open_how (24 B)
    movz x9, #0xc000
    movk x9, #0x8, lsl #16           // O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC = 0x8c000
    str x9, [x2]
    str xzr, [x2, #8]
    mov x9, #10                      // RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    str x9, [x2, #16]
    mov w0, w19
    mov x1, sp
    mov x3, #24
    open_beneath
    cmn x0, #20                      // -ENOTDIR -> -EACCES
    b.eq .Lde_denied
    tbnz x0, #63, .Lde_done
    mov x20, x0                      // opened dir fd
    mov x0, #0
    mov x1, #8192
    mov x2, #3                       // PROT_READ | PROT_WRITE
    mov x3, #0x22                    // MAP_PRIVATE | MAP_ANONYMOUS
    mov x4, #-1
    mov x5, #0
    mov x8, #222                     // mmap
    svc #0
    tbnz x0, #63, .Lde_unmapped
    str x20, [x0]
    b .Lde_done
.Lde_unmapped:
    mov x21, x0
    mov x0, x20
    mov x8, #57                      // close
    svc #0
    mov x0, x21
    b .Lde_done
.Lde_long:
    mov x0, #-36
    b .Lde_done
.Lde_denied:
    mov x0, #-13
.Lde_done:
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish

// entries_next(listing, buf) appends (kind: u8, len: u16 LE, name) records while spare holds them.
.section .text.entries_next,"ax"
    keep 25
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #144                 // 128 B struct stat at [sp]
    mov x19, x0                      // listing
    mov x20, x1                      // buf
    mov x21, #0                      // appended count
.Len_loop:
    ldp x9, x10, [x20, #8]           // buf.len, buf.cap
    sub x10, x10, x9
    cmp x10, #4
    b.lo .Len_end
    ldr x0, [x19, #32]               // pending error
    cbz x0, .Len_ready
    cbnz x21, .Len_end
    str xzr, [x19, #32]
    b .Len_done
.Len_ready:
    ldp x9, x10, [x19, #16]          // pos, end
    cmp x10, x9
    b.hi .Len_entry
    ldr x9, [x19, #8]                // eof
    cbnz x9, .Len_end
    ldr w0, [x19]                    // fd
    add x1, x19, #64
    mov x2, #4096
    mov x8, #61                      // getdents64
    svc #0
    tbnz x0, #63, .Len_failed
    cbz x0, .Len_exhausted
    str x0, [x19, #24]
    str xzr, [x19, #16]
    b .Len_loop
.Len_exhausted:
    mov x9, #1
    str x9, [x19, #8]
    b .Len_end
.Len_failed:
    cbz x21, .Len_done
    str x0, [x19, #32]
    b .Len_end
.Len_entry:
    add x22, x19, #64
    add x22, x22, x9                 // x22 = dirent64*
    ldrh w23, [x22, #16]             // x23 = d_reclen
    add x24, x22, #19                // x24 = d_name
    mov x25, #0
1:  ldrb w9, [x24, x25]
    cbz w9, 2f
    add x25, x25, #1
    b 1b
2:  cmp x25, #2
    b.hi .Len_named
    ldrb w9, [x24]
    cmp w9, #46
    b.ne .Len_named
    cmp x25, #1
    b.eq .Len_skip
    ldrb w9, [x24, #1]
    cmp w9, #46
    b.eq .Len_skip
.Len_named:
    ldrb w9, [x22, #18]              // d_type
    cbnz w9, .Len_typed
    ldr w0, [x19]
    mov x1, x24
    mov x2, sp
    mov x3, #256                     // AT_SYMLINK_NOFOLLOW
    mov x8, #79                      // newfstatat
    svc #0
    cmn x0, #2                       // -ENOENT -> skip vanished entry
    b.eq .Len_skip
    tbnz x0, #63, .Len_stat_failed
    ldr w10, [sp, #16]               // st_mode
    and w10, w10, #0xf000
    mov w9, #1
    cmp w10, #0x8000
    mov w11, #8
    csel w9, w11, w9, eq
    cmp w10, #0x4000
    mov w11, #4
    csel w9, w11, w9, eq
    cmp w10, #0xa000
    mov w11, #10
    csel w9, w11, w9, eq
    strb w9, [x22, #18]
.Len_typed:
    mov w10, #3                      // Other
    cmp w9, #8
    csel w10, wzr, w10, eq           // File = 0
    cmp w9, #4
    mov w11, #1
    csel w10, w11, w10, eq           // Dir = 1
    cmp w9, #10
    mov w11, #2
    csel w10, w11, w10, eq           // Symlink = 2
    add x12, x25, #3                 // record bytes
    ldp x13, x14, [x20]              // buf.data, buf.len
    ldr x15, [x20, #16]              // buf.cap
    sub x15, x15, x14
    cmp x15, x12
    b.lo .Len_end
    add x13, x13, x14
    strb w10, [x13], #1
    strb w25, [x13], #1
    lsr x15, x25, #8
    strb w15, [x13], #1
    mov x15, #0
3:  cmp x15, x25
    b.hs 4f
    ldrb w9, [x24, x15]
    strb w9, [x13, x15]
    add x15, x15, #1
    b 3b
4:  add x14, x14, x12
    str x14, [x20, #8]
    add x21, x21, #1
.Len_skip:
    ldr x9, [x19, #16]
    add x9, x9, x23
    str x9, [x19, #16]
    b .Len_loop
.Len_stat_failed:
    ldr x9, [x19, #16]
    add x9, x9, x23
    str x9, [x19, #16]
    b .Len_failed
.Len_end:
    mov x0, x21
.Len_done:
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish

// entries_close(listing) closes the directory fd and unmaps the 8192 B cursor block.
.section .text.entries_close,"ax"
    keep 19
    mov x19, x0
    ldr w0, [x19]
    mov x8, #57                      // close
    svc #0
    mov x0, x19
    mov x1, #8192
    mov x8, #215                     // munmap
    svc #0
    finish

// dir_create_readonly(dir, path) atomically creates a read-only (0444, subject to
// umask) write-only handle beneath a writable Dir. O_EXCL never follows a final link.
.macro create_beneath mode
    tbnz x0, #32, .Ldenied\@
    mov w0, w0
    ldp x4, x5, [x1]
    cmp x5, #4096
    b.hs .Llong\@
    sub sp, sp, #32
    movz x11, #0x00c1                // O_WRONLY | O_CREAT | O_EXCL
    movk x11, #0x0008, lsl #16       // | O_CLOEXEC (0x80000)
    mov x12, #\mode                  // subject to umask
    stp x11, x12, [sp]
    mov x3, #10                      // RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    str x3, [sp, #16]
    mov x2, sp
    sub sp, sp, #4096
    mov x1, sp
    mov x6, #0
    mov x7, #0
1:  cmp x6, x5
    b.eq 4f
    ldrb w3, [x4, x6]
    cbz w3, 5f
    strb w3, [x1, x6]
    add x6, x6, #1
    cmp w3, #47
    b.eq 3f
    cmp w3, #46
    b.ne 2f
    add x7, x7, #1
    b 1b
2:  mov x7, #3
    b 1b
3:  cmp x7, #3
    b.lo 5f
    mov x7, #0
    b 1b
4:  cmp x7, #3
    b.lo 5f
    strb wzr, [x1, x6]
    mov x3, #24
    open_beneath
    add sp, sp, #4096
    add sp, sp, #32
    tbnz x0, #63, .Ldone\@
    mov x10, #0x200000000
    orr x0, x0, x10
.Ldone\@:
    finish
5:  add sp, sp, #4096
    add sp, sp, #32
.Ldenied\@:
    mov x0, #-13
    finish
.Llong\@:
    mov x0, #-36
    finish
.endm

.section .text.dir_create_readonly,"ax"
    create_beneath 292               // 0444

.section .text.dir_create_private,"ax"
    create_beneath 384               // 0600

// name_check(bytes, out): host.component's rules in its order. out[0] is the NameError
// tag plus one (Empty, Dot, Separator, Nul, TooLong) or zero, out[1] the offending index.
.section .text.name_check,"ax"
    ldp x4, x5, [x0]
    mov x2, #1
    cbz x5, .Lname_done
    mov x2, #5
    cmp x5, #1023
    b.hi .Lname_done
    mov x2, #2
    cmp x5, #2
    b.hi .Lname_scan
    ldrb w3, [x4]
    cmp w3, #46
    b.ne .Lname_scan
    cmp x5, #1
    b.eq .Lname_done
    ldrb w3, [x4, #1]
    cmp w3, #46
    b.eq .Lname_done
.Lname_scan:
    mov x6, #0
.Lname_byte:
    ldrb w3, [x4, x6]
    mov x2, #3
    cmp w3, #47
    b.eq .Lname_found
    mov x2, #4
    cbz w3, .Lname_found
    add x6, x6, #1
    cmp x6, x5
    b.lo .Lname_byte
    mov x2, #0
    b .Lname_done
.Lname_found:
    str x6, [x1, #8]
.Lname_done:
    str x2, [x1]
    finish

.macro enter_frame bytes
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #\bytes
.endm
.macro leave_frame
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish
.endm

// Copies the String at x1 to \buffer as a terminated path without empty, "." or ".."
// components. x6 ends at the terminator. x3..x7 are scratch.
.macro beneath_path buffer, denied, long
    ldp x4, x5, [x1]
    cmp x5, #4096
    b.hs \long
    mov x6, \buffer
    mov x7, #0
.Lpath_copy\@:
    cbz x5, .Lpath_last\@
    ldrb w3, [x4], #1
    cbz w3, \denied
    strb w3, [x6], #1
    sub x5, x5, #1
    cmp w3, #47
    b.eq .Lpath_separator\@
    cmp w3, #46
    b.ne .Lpath_ordinary\@
    add x7, x7, #1
    b .Lpath_copy\@
.Lpath_ordinary\@:
    mov x7, #3
    b .Lpath_copy\@
.Lpath_separator\@:
    cmp x7, #3
    b.lo \denied
    mov x7, #0
    b .Lpath_copy\@
.Lpath_last\@:
    cmp x7, #3
    b.lo \denied
    strb wzr, [x6]
.endm

// Splits the path at \buffer before its last component, moving \end back from its
// terminator. \parent opens beneath the Dir in x9, or stays x9 for a single component.
// [sp, #0..#23] holds the open_how.
.macro parent_open end, buffer, leaf, parent, resolve, fail
    mov \leaf, \buffer
.Lparent_back\@:
    cmp \end, \buffer
    b.eq .Lparent_kept\@
    ldrb w3, [\end, #-1]!
    cmp w3, #47
    b.ne .Lparent_back\@
    strb wzr, [\end]
    add \leaf, \end, #1
    mov x3, #0x4000                  // O_DIRECTORY
    movk x3, #0x0028, lsl #16        // | O_PATH | O_CLOEXEC
    mov x4, #\resolve
    stp x3, xzr, [sp]
    str x4, [sp, #16]
    mov x0, x9
    mov x1, \buffer
    mov x2, sp
    mov x3, #24
    open_beneath
    tbnz x0, #63, \fail
    mov \parent, x0
.Lparent_kept\@:
.endm
.macro parent_close parent
    cmp \parent, x9
    b.eq .Lparent_closed\@
    mov x3, x0
    mov x0, \parent
    mov x8, #57
    svc #0
    mov x0, x3
.Lparent_closed\@:
.endm

// dir_mkdir(dir, path) makes a directory in a writable Dir, with mode 0777 less the umask.
// The parent prefix opens beneath the Dir, and the leaf is created there without following
// anything.
.section .text.dir_mkdir,"ax"
    enter_frame 4096
    sub sp, sp, #32
    mov w9, w0
    mov x12, x9
    tbnz x0, #32, .Lmkdir_denied
    add x10, sp, #32
    beneath_path x10, .Lmkdir_denied, .Lmkdir_long
    parent_open x6, x10, x11, x12, 10, .Lmkdir_done
    mov x0, x12
    mov x1, x11
    mov x2, #511
    mov x8, #34
    svc #0
    b .Lmkdir_done
.Lmkdir_long:
    mov x0, #-36
    b .Lmkdir_done
.Lmkdir_denied:
    mov x0, #-13
.Lmkdir_done:
    parent_close x12
    leave_frame

// The lowest hex digits of a word, at least one, written at x6.
.macro hex_word reg
    clz x3, \reg
    mov x4, #15
    subs x3, x4, x3, lsr #2
    csel x3, x3, xzr, hs
    lsl x3, x3, #2
.Lhex_digit\@:
    lsr x4, \reg, x3
    and w4, w4, #15
    add w5, w4, #48
    cmp w4, #10
    add w4, w4, #87
    csel w4, w5, w4, lo
    strb w4, [x6], #1
    subs x3, x3, #4
    b.pl .Lhex_digit\@
.endm

// dir_mktemp(dir, name, file) makes a 0700 directory, or with file a 0600 write-only file,
// named the prefix plus h{pid}x{n} in a writable Dir and appends that suffix to the name. n
// starts at the monotonic clock and moves past every taken name, at most 128 times. The name
// is one component, so opening it without following a link stays beneath the Dir.
.section .text.dir_mktemp,"ax"
    enter_frame 4096
    sub sp, sp, #32
    tbnz x0, #32, .Ltemp_denied
    mov w9, w0
    mov x10, x1
    mov x11, x2
    ldp x4, x5, [x1]
    cmp x5, #4064
    b.hs .Ltemp_long
    add x7, sp, #16
    mov x12, x7
    cbz x5, .Ltemp_prefixed
.Ltemp_byte:
    ldrb w3, [x4], #1
    cbz w3, .Ltemp_denied
    cmp w3, #47
    b.eq .Ltemp_denied
    strb w3, [x12], #1
    subs x5, x5, #1
    b.ne .Ltemp_byte
.Ltemp_prefixed:
    mov x8, #172
    svc #0
    mov x13, x0
    mov x0, #1
    mov x1, sp
    mov x8, #113
    svc #0
    ldp x3, x4, [sp]
    movz x5, #0xca00
    movk x5, #0x3b9a, lsl #16
    madd x14, x3, x5, x4
    mov x15, #128
.Ltemp_attempt:
    mov x6, x12
    mov w3, #104
    strb w3, [x6], #1
    hex_word x13
    mov w3, #120
    strb w3, [x6], #1
    hex_word x14
    strb wzr, [x6]
    mov x0, x9
    mov x1, x7
    cbnz x11, .Ltemp_file
    mov x2, #448
    mov x8, #34
    svc #0
    b .Ltemp_tried
.Ltemp_file:
    mov x2, #0x00c1                  // O_WRONLY | O_CREAT | O_EXCL
    movk x2, #0x0008, lsl #16        // | O_CLOEXEC
    mov x3, #384
    mov x8, #56
    svc #0
.Ltemp_tried:
    add x14, x14, #1
    cmn x0, #17
    b.ne .Ltemp_made
    subs x15, x15, #1
    b.ne .Ltemp_attempt
    mov x0, #-11
    b .Ltemp_done
.Ltemp_made:
    tbnz x0, #63, .Ltemp_done
    cbnz x11, .Ltemp_tag
    mov x0, x9
    mov x1, x7
    mov x2, #0xc000                  // O_DIRECTORY | O_NOFOLLOW
    movk x2, #0x0008, lsl #16        // | O_CLOEXEC
    mov x3, #0
    mov x8, #56
    svc #0
    tbz x0, #63, .Ltemp_opened
    mov x13, x0
    mov x0, x9
    mov x1, x7
    mov x2, #0x200                   // AT_REMOVEDIR
    mov x8, #35
    svc #0
    mov x0, x13
    b .Ltemp_done
.Ltemp_tag:
    orr x0, x0, #0x200000000
.Ltemp_opened:
    ldp x4, x5, [x10]
    add x4, x4, x5
.Ltemp_copy:
    ldrb w3, [x12], #1
    strb w3, [x4], #1
    add x5, x5, #1
    cmp x12, x6
    b.ne .Ltemp_copy
    str x5, [x10, #8]
    b .Ltemp_done
.Ltemp_long:
    mov x0, #-36
    b .Ltemp_done
.Ltemp_denied:
    mov x0, #-13
.Ltemp_done:
    leave_frame

// dir_rename(dir, from, to) moves a directory to a free name in a writable Dir. Neither
// parent prefix crosses a link, and a target beneath the source is refused.
.section .text.dir_rename,"ax"
    enter_frame 4096
    sub sp, sp, #4096
    sub sp, sp, #160
    mov w9, w0
    mov x12, x9
    mov x16, x9
    tbnz x0, #32, .Lrename_denied
    mov x14, x1
    mov x15, x2
    add x10, sp, #160
    add x11, x10, #4096
    beneath_path x10, .Lrename_denied, .Lrename_long
    mov x17, x6
    mov x1, x15
    beneath_path x11, .Lrename_denied, .Lrename_long
    parent_open x17, x10, x13, x12, 12, .Lrename_done
    mov x0, x12
    mov x1, x13
    add x2, sp, #32
    mov x3, #0x100                   // AT_SYMLINK_NOFOLLOW
    mov x8, #79
    svc #0
    cbnz x0, .Lrename_done
    ldr w3, [sp, #48]
    and w3, w3, #0xf000
    cmp w3, #0x4000
    b.ne .Lrename_denied
    ldp x4, x5, [x14]
    ldp x1, x7, [x15]
    cmp x7, x5
    b.ls .Lrename_target
.Lrename_prefix:
    ldrb w3, [x4], #1
    ldrb w8, [x1], #1
    cmp w3, w8
    b.ne .Lrename_target
    subs x5, x5, #1
    b.ne .Lrename_prefix
    ldrb w3, [x1]
    cmp w3, #47
    b.eq .Lrename_denied
.Lrename_target:
    parent_open x6, x11, x17, x16, 12, .Lrename_done
    mov x0, x16
    mov x1, x17
    add x2, sp, #32
    mov x3, #0x100
    mov x8, #79
    svc #0
    cmn x0, #2
    b.eq .Lrename_move
    cbnz x0, .Lrename_done
    ldr w3, [sp, #48]
    and w3, w3, #0xf000
    cmp w3, #0xa000
    b.eq .Lrename_denied
    mov x0, #-17
    b .Lrename_done
.Lrename_move:
    mov x0, x12
    mov x1, x13
    mov x2, x16
    mov x3, x17
    mov x4, #1                       // RENAME_NOREPLACE
    mov x8, #276
    svc #0
    cmn x0, #22
    b.ne .Lrename_done
    b .Lrename_denied
.Lrename_long:
    mov x0, #-36
    b .Lrename_done
.Lrename_denied:
    mov x0, #-13
.Lrename_done:
    parent_close x12
    parent_close x16
    leave_frame

// Return the length in a 4096-byte buffer, zero for no name, or negative errno.
.section .text.args_executable,"ax"
    sub sp, sp, #256
    mov x10, x0
    mov x0, #-100
    adr x1, .Lpath_exe
    mov x2, x10
    mov x3, #4096
    mov x8, #78                      // readlinkat
    svc #0
    tbnz x0, #63, .Lpath_error
    cbz x0, .Lpath_none
    cmp x0, #4096
    b.hs .Lpath_long
    mov x11, x0
    ldrb w9, [x10]
    cmp w9, #47
    b.ne .Lpath_none
    strb wzr, [x10, x11]
    mov x0, #-100
    adr x1, .Lpath_exe
    mov x2, sp
    mov x3, #0
    mov x8, #79                      // newfstatat, following /proc/self/exe
    svc #0
    tbnz x0, #63, .Lpath_error
    mov x0, #-100
    mov x1, x10
    add x2, sp, #128
    mov x3, #256                     // AT_SYMLINK_NOFOLLOW
    mov x8, #79
    svc #0
    cmn x0, #36                      // deleted suffix past NAME_MAX
    b.eq .Lpath_none
    tbnz x0, #63, .Lpath_error
    ldp x2, x3, [sp]
    ldp x4, x5, [sp, #128]
    cmp x2, x4
    b.ne .Lpath_none
    cmp x3, x5
    b.ne .Lpath_none
    mov x0, x11
    b .Lpath_done
.Lpath_long:
    mov x0, #-36
    b .Lpath_done
.Lpath_error:
    cmn x0, #2
    b.eq .Lpath_none
    cmn x0, #20
    b.ne .Lpath_done
.Lpath_none:
    mov x0, #0
.Lpath_done:
    add sp, sp, #256
    finish
.Lpath_exe:
    .asciz "/proc/self/exe"
    .balign 4, 0

.section .text.env_raw,"ax"
    ldr x9, [x0]
    add x9, x0, x9, lsl #3
    add x9, x9, #16
    mov x10, #0
1:  ldr x11, [x9, x10, lsl #3]
    cbz x11, 2f
    add x10, x10, #1
    b 1b
2:  lsl x1, x10, #5
    add x1, x1, #24
    mov x0, #0
    mov x2, #3
    mov x3, #34
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    tbnz x0, #63, 6f
    add x11, x0, #24
    stp x11, x10, [x0]
    add x12, x11, x10, lsl #3
3:  cbz x10, 5f
    str x12, [x11], #8
    ldr x13, [x9], #8
    mov x14, x13
4:  ldrb w15, [x14], #1
    cbnz w15, 4b
    sub x14, x14, x13
    sub x14, x14, #1
    stp x13, x14, [x12], #24
    sub x10, x10, #1
    b 3b
5:  finish
6:  mov x1, #7
    ret

.section .text.env_release_raw,"ax"
    ldr x1, [x0, #8]
    lsl x1, x1, #5
    add x1, x1, #24
    mov x8, #215
    svc #0
    finish

.section .text.exec_resize,"ax"
    mov x9, #1
    mov x10, #3
    stp x9, x10, [x1]
    mov x9, #25
    str x9, [x1, #16]
    finish

.section .text.zero_extension,"ax"
    sub sp, sp, #144
    mov w9, w0
    mov x10, x1
    mov w0, w9
    mov x1, sp
    mov x8, #44
    svc #0
    tbnz x0, #63, .Lze_done
    ldr x11, [sp]
    mov x0, #1
    mov x12, #0x1994
    movk x12, #0x0102, lsl #16
    cmp x11, x12
    b.eq .Lze_done
    mov x0, #0
    mov x12, #0xef53
    cmp x11, x12
    b.ne .Lze_done
    mov w0, w9
    mov x8, #80
    svc #0
    tbnz x0, #63, .Lze_done
    ldr x9, [sp]
    mov x11, #0x702f
    movk x11, #0x6f72, lsl #16
    movk x11, #0x63, lsl #32
    str x11, [sp]
    mov x0, #-100
    mov x2, #0x290000
    mov x3, #0
    mov x8, #56
    svc #0
    tbnz x0, #63, .Lze_unavailable
    stp x0, x9, [x10]
    mov x0, #2
    b .Lze_done
.Lze_unavailable:
    mov x0, #0
.Lze_done:
    add sp, sp, #144
    finish

.section .text.file_zero_at,"ax"
    tbz x0, #33, .Lzero_denied
    tbnz x0, #34, .Lzero_denied
    tbz x0, #35, .Lzero_checked
    orr x9, x1, x2
    tst x9, #4095
    b.ne .Lzero_invalid
.Lzero_checked:
    adds x9, x1, x2
    b.cs .Lzero_range
    b.mi .Lzero_range
    mov x9, x0
    mov x0, #0
    cbz x2, .Lzero_done
    mov x3, x1
    mov x10, x2
    sub sp, sp, #8192
    add x1, sp, #4095
    and x1, x1, #-4096
    mov x11, #256
.Lzero_fill:
    stp xzr, xzr, [x1], #16
    subs x11, x11, #1
    b.ne .Lzero_fill
    sub x1, x1, #4096
    mov x11, #4096
.Lzero_more:
    mov w0, w9
    cmp x10, x11
    csel x2, x10, x11, lo
    mov x8, #68
    svc #0
    cmn x0, #4
    b.eq .Lzero_more
    tbz x9, #35, .Lzero_result
    cmn x0, #11
    b.eq .Lzero_more
    tbnz x0, #63, .Lzero_release
    cmp x0, x2
    b.ne .Lzero_short
.Lzero_result:
    tbnz x0, #63, .Lzero_release
    cbz x0, .Lzero_short
    add x3, x3, x0
    subs x10, x10, x0
    b.ne .Lzero_more
    mov x0, #0
.Lzero_release:
    add sp, sp, #8192
.Lzero_done:
    finish
.Lzero_invalid:
    mov x0, #-22
    finish
.Lzero_short:
    mov x0, #-5
    b .Lzero_release
.Lzero_range:
    mov x0, #-27
    finish
.Lzero_denied:
    mov x0, #-13
    finish

// file_write_behind(handle, at, len) starts writing [at, at + len) to the device, then waits for
// [0, at). It skips an empty range, since a zero length means the rest of the file. ENOSYS is
// ignored only if a call that cannot report a file's error also returns it.
.section .text.file_write_behind,"ax"
    tbz x0, #33, .Lbehind_denied
    adds x9, x1, x2
    b.cs .Lbehind_range
    b.mi .Lbehind_range
    mov w9, w0
    mov x10, x1
    mov x8, #84
    cbz x2, .Lbehind_wait
    mov w0, w9
    mov x3, #2 // SYNC_FILE_RANGE_WRITE
    svc #0
    tbnz x0, #63, .Lbehind_error
.Lbehind_wait:
    mov x0, #0
    cbz x10, .Lbehind_done
    mov w0, w9
    mov x1, #0
    mov x2, x10
    mov x3, #7 // SYNC_FILE_RANGE_WAIT_BEFORE | WRITE | WAIT_AFTER
    svc #0
    tbnz x0, #63, .Lbehind_error
.Lbehind_done:
    finish
.Lbehind_error:
    cmn x0, #38
    b.ne .Lbehind_done
    mov w0, w9
    mov x1, #0
    mov x2, #1
    mov x3, #0
    svc #0
    cmn x0, #38
    mov x9, #-38
    csel x0, xzr, x9, eq
    finish
.Lbehind_range:
    mov x0, #-27
    finish
.Lbehind_denied:
    mov x0, #-13
    finish

// openat(x0, x1) for a directory descriptor: O_PATH | O_DIRECTORY | O_CLOEXEC and \extra.
.macro create_open extra=0
    mov x2, #0x280000
    mov x9, #0x4000 + \extra
    orr x2, x2, x9
    mov x3, #0
    mov x8, #56
    svc #0
.endm

// dir_create(path) creates the missing end of a writable grant and opens it. The nearest
// existing ancestor opens as named. Below it each component is made with mode 0700 and opened
// relative to its parent, so none may be a symlink or "..". A failure returns its errno.
.section .text.dir_create,"ax"
    keep 25
    enter_frame 4096
    sub sp, sp, #16
    ldp x9, x10, [x0]
    cmp x10, #4096
    b.hs .Lcreate_long
    mov x19, sp
    add x20, x19, x10                 // end of the path
    mov x11, x19
.Lcreate_copy:
    cbz x10, .Lcreate_copied
    ldrb w12, [x9], #1
    strb w12, [x11], #1
    sub x10, x10, #1
    b .Lcreate_copy
.Lcreate_copied:
    strb wzr, [x20]
    mov x21, x20                      // start of the missing part
.Lcreate_back:
    cmp x21, x19
    b.eq .Lcreate_here
    ldrb w9, [x21, #-1]
    cmp w9, #47
    b.ne .Lcreate_name
    sub x21, x21, #1
    b .Lcreate_back
.Lcreate_name:
    cmp x21, x19
    b.eq .Lcreate_here
    ldrb w9, [x21, #-1]
    cmp w9, #47
    b.eq .Lcreate_ancestor
    sub x21, x21, #1
    b .Lcreate_name
.Lcreate_ancestor:
    ldrb w23, [x21]
    strb wzr, [x21]
    mov x0, #-100
    mov x1, x19
    create_open
    strb w23, [x21]
    cmn x0, #2
    b.eq .Lcreate_back
    b .Lcreate_opened
.Lcreate_here:
    mov w9, #46
    str x9, [sp, #4096]
    mov x0, #-100
    add x1, sp, #4096
    create_open
.Lcreate_opened:
    tbnz x0, #63, .Lcreate_done
    mov x22, x0
.Lcreate_walk:
    cmp x21, x20
    b.eq .Lcreate_last
    ldrb w9, [x21]
    cmp w9, #47
    b.ne .Lcreate_component
    add x21, x21, #1
    b .Lcreate_walk
.Lcreate_component:
    mov x24, x21
.Lcreate_scan:
    cmp x24, x20
    b.eq .Lcreate_scanned
    ldrb w9, [x24]
    cmp w9, #47
    b.eq .Lcreate_scanned
    add x24, x24, #1
    b .Lcreate_scan
.Lcreate_scanned:
    ldrb w23, [x24]                   // the separator to restore
    strb wzr, [x24]
    ldrb w9, [x21]
    cmp w9, #46
    b.ne .Lcreate_make
    ldrb w9, [x21, #1]
    cbz w9, .Lcreate_next
    cmp w9, #46
    b.ne .Lcreate_make
    ldrb w9, [x21, #2]
    cbnz w9, .Lcreate_make
    mov x25, #-22
    b .Lcreate_close
.Lcreate_make:
    mov x0, x22
    mov x1, x21
    mov x2, #448
    mov x8, #34
    svc #0
    mov x25, x0
    cbz x0, .Lcreate_enter
    cmn x0, #17
    b.ne .Lcreate_close
.Lcreate_enter:
    mov x0, x22
    mov x1, x21
    create_open 0x8000                // O_NOFOLLOW
    mov x25, x0
.Lcreate_close:
    mov x0, x22
    mov x8, #57
    svc #0
    tbnz x25, #63, .Lcreate_failed
    mov x22, x25
.Lcreate_next:
    strb w23, [x24]
    mov x21, x24
    b .Lcreate_walk
.Lcreate_last:
    mov x0, x22
    b .Lcreate_done
.Lcreate_failed:
    mov x0, x25
    b .Lcreate_done
.Lcreate_long:
    mov x0, #-36
.Lcreate_done:
    leave_frame

// Memory points of a run started with HIRSEL_MEMORY_REPORT=FILE. POINTS holds the page
// mapped for them, or zero. The page starts with the record in the layout that
// core/hosts/prof_image/memory_points.hirsel reads as version 2.
.equ POINTS, 2272
.equ POINT_SEQUENCE, 32
.equ POINT_COUNT, 48
.equ POINT_COUNTER, 56
.equ POINT_LIMIT, 64
.equ POINT_FREE, 72
.equ POINT_REST, 88
.equ POINT_KEPT, 96
.equ POINT_KEPT_LIMIT, 104
.equ POINT_REFUSED, 120
.equ POINT_CACHES, 128
.equ POINT_NAME, 136
.equ POINT_RESIDENT, 208
.equ POINT_ROWS, 280
.equ POINT_FD, 2048

// The start code calls this in place of the entry, which it then calls. x0 and x28 reach
// the entry unchanged.
.section .text.points_open,"ax"
    stp x29, x30, [sp, #-32]!
    mov x29, sp
    str x0, [sp, #16]
    ldr x9, [x0]
    add x9, x0, x9, lsl #3
    add x9, x9, #16
    mov x10, x9
    mov x11, #0
.Lpoints_env:
    ldr x12, [x9], #8
    cbz x12, .Lpoints_rest
    adr x13, .Lpoints_variable
    mov x14, x12
1:  ldrb w15, [x13], #1
    cmp w15, #34
    b.eq 2f
    ldrb w16, [x14], #1
    cmp w15, w16
    b.eq 1b
    str x12, [x10], #8
    b .Lpoints_env
2:  cbnz x11, .Lpoints_env
    mov x11, x14
    b .Lpoints_env
.Lpoints_rest:
    cbz x11, .Lpoints_enter
    // The auxiliary vector follows the null, so it moves down with the environment.
    str xzr, [x10], #8
    mov x17, #0
    mov x7, #4096
.Lpoints_aux:
    ldp x12, x13, [x9], #16
    stp x12, x13, [x10], #16
    cmp x12, #23                    // AT_SECURE
    csel x17, x13, x17, eq
    cmp x12, #6                     // AT_PAGESZ
    csel x7, x13, x7, eq
    cbnz x12, .Lpoints_aux
    cbnz x17, .Lpoints_enter
    mov x0, #-100
    mov x1, x11
    mov x2, #0x8441
    movk x2, #8, lsl #16            // O_WRONLY | O_CREAT | O_APPEND | O_NOFOLLOW | O_CLOEXEC
    mov x3, #384
    mov x8, #56
    svc #0
    adr x12, .Lpoints_open
    cmp x0, #3
    b.lt .Lpoints_refuse
    mov x13, x0
    mov x0, #0
    mov x1, #4096
    mov x2, #3
    mov x3, #34
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    adr x12, .Lpoints_map
    tbnz x0, #63, .Lpoints_refuse
    adr x1, .Lpoints_record
    ldp x2, x3, [x1]
    str x2, [x0]
    stp x3, x7, [x0, #16]
    str x13, [x0, #POINT_FD]
    mov x1, #CACHE_LIMIT
    str x1, [x0, #POINT_KEPT_LIMIT]
    mov x1, #STATE
    str x0, [x1, #POINTS]
.Lpoints_enter:
    ldr x0, [sp, #16]
    .inst 0x94000000
    ldp x29, x30, [sp], #32
    ret
    // A path byte outside printable ASCII shows as a question mark.
.Lpoints_refuse:
    mov x9, x11
    mov w10, #63
1:  ldrb w13, [x9]
    cbz w13, 2f
    sub w13, w13, #32
    cmp w13, #95
    b.lo 3f
    strb w10, [x9]
3:  add x9, x9, #1
    b 1b
2:  sub x9, x9, x11
    sub sp, sp, #48
    adr x13, .Lpoints_before
    mov x14, #35
    stp x13, x14, [sp]
    stp x11, x9, [sp, #16]
    mov x14, #19
    stp x12, x14, [sp, #32]
    mov x0, #2
    mov x1, sp
    mov x2, #3
    mov x8, #66
    svc #0
    mov x0, #103
    mov x8, #94
    svc #0
    .balign 8, 0
.Lpoints_record:
    .quad 0x504d4c4553524948, 0x200000002
.Lpoints_before:
    .ascii "not started: "
.Lpoints_variable:
    .ascii "HIRSEL_MEMORY_REPORT=\""
.Lpoints_open:
    .ascii "\" cannot be opened\n"
.Lpoints_map:
    .ascii "\" cannot be mapped\n"
    .balign 4, 0

// idle_return(): a program with nothing to do gives back what it holds past its charge,
// within the same allowance.
.section .text.idle_return,"ax"
    mov x4, #STATE
    ldr x5, [x4, #FREED]
    give_back times=0
    mov x0, #0
    finish

// memory_point(words): the name's bytes and length, then the count.
.section .text.memory_point,"ax"
    mov x9, #STATE
    ldr x10, [x9, #POINTS]
    cbz x10, .Lpoint_done
    ldp x1, x2, [x0]
    ldr x3, [x0, #16]
    str x3, [x10, #POINT_COUNT]
    add x3, x10, #(POINT_NAME + 8)
    stp xzr, xzr, [x3]
    stp xzr, xzr, [x3, #16]
    stp xzr, xzr, [x3, #32]
    stp xzr, xzr, [x3, #48]
    mov x4, #64
    cmp x2, x4
    csel x2, x2, x4, lo
    str x2, [x10, #POINT_NAME]
1:  cbz x2, 2f
    sub x2, x2, #1
    ldrb w4, [x1, x2]
    strb w4, [x3, x2]
    b 1b
    // The outermost open bound holds the root's own counter.
2:  ldp x1, x2, [x9, #24]
3:  cbz x2, 4f
    ldp x1, x2, [x2]
    b 3b
4:  ldr x2, [x9, #ROOT_LIMIT]
    stp x1, x2, [x10, #POINT_COUNTER]
    ldp x1, x2, [x9]
    sub x1, x2, x1
    ldr x2, [x9, #(CACHE + 8)]
    stp x1, x2, [x10, #POINT_REST]
    mov x1, #0
    mov x2, #0
    mov x3, #1
.Lpoint_class:
    lsl x4, x3, #4
    cmp x3, #128
    b.ls 5f
    sub x5, x3, #65
    and x4, x5, #7
    add x4, x4, #9
    lsr x5, x5, #3
    lsl x4, x4, x5
5:  add x4, x4, #16
    add x5, x9, x3, lsl #3
    ldr x5, [x5, #64]
6:  cbz x5, 7f
    add x1, x1, #1
    add x2, x2, x4
    ldr x5, [x5, #8]
    b 6b
7:  add x3, x3, #1
    cmp x3, #LAST_CLASS
    b.ls .Lpoint_class
    ldr x3, [x9, #AWAY]
    sub x2, x2, x3
    stp x1, x2, [x10, #POINT_FREE]
    // The first 64 bytes of the kernel's totals, whose second word counts resident pages.
    mov x0, #-100
    adr x1, .Lpoint_totals
    mov x2, #0x80000
    mov x3, #0
    mov x8, #56
    svc #0
    tbnz x0, #63, .Lpoint_resident
    mov x11, x0
    add x1, x10, #(POINT_RESIDENT + 8)
    mov x2, #64
    mov x8, #63
    svc #0
    mov x12, x0
    mov x0, x11
    mov x8, #57
    svc #0
    mov x0, x12
.Lpoint_resident:
    str x0, [x10, #POINT_RESIDENT]
    ldr x3, [x10, #POINT_CACHES]
    lsl x3, x3, #6
    add x2, x3, #(POINT_ROWS + 8)
    str x2, [x10, #8]
    ldr x4, [x10]
    add x3, x10, x3
    str x4, [x3, #POINT_ROWS]
    // A failed write leaves a gap in the sequence, which the reader names.
    mov x1, x10
8:  ldr x0, [x10, #POINT_FD]
    mov x8, #64
    svc #0
    cmn x0, #4
    b.eq 8b
    cmp x0, #0
    b.le 9f
    add x1, x1, x0
    subs x2, x2, x0
    b.ne 8b
9:  ldr x1, [x10, #POINT_SEQUENCE]
    add x1, x1, #1
    str x1, [x10, #POINT_SEQUENCE]
.Lpoint_done:
    mov x0, #0
    mov x2, #0
    finish
    .balign 4, 0
.Lpoint_totals:
    .asciz "/proc/self/statm"
    .balign 4, 0

// dir_overlaps(dir, root, up) compares two open directories, the second one climbed `up`
// levels first. It returns 1 when one is the other or lies above it, 0 when neither does, or an
// errno. Each step up is found by identity, so no link or name decides.
.macro up_stat fd, count
    mov x9, \count
    cmp x9, #1365
    b.hs .Loverlap_deep
    add x1, sp, #256
    mov x10, x1
    mov w11, #46
    strb w11, [x10], #1
    mov w11, #0x2e2f                 // "/.."
    movk w11, #0x2e, lsl #16
.Lup\@:
    cbz x9, .Lup_end\@
    str w11, [x10], #3
    sub x9, x9, #1
    b .Lup\@
.Lup_end\@:
    strb wzr, [x10]
    mov x0, \fd
    mov w2, #0x800                   // AT_NO_AUTOMOUNT
    mov w3, #0x1100                  // STATX_INO | STATX_MNT_ID
    mov x4, sp
    mov x8, #291
    svc #0
    tbnz x0, #63, .Loverlap_done
    ldr w9, [sp]
    mov w10, #0x1100
    and w9, w9, w10
    cmp w9, w10
    b.ne .Loverlap_unknown
.endm
.section .text.dir_overlaps,"ax"
    keep 25
    enter_frame 4096
    sub sp, sp, #288
    mov x19, x0
    mov x20, x1
    mov x21, x2
    mov x22, #0
    mov x23, #0
.Loverlap_pass:
    up_stat x20, x21
    ldr x24, [sp, #136]              // device
    ldr x25, [sp, #32]               // inode
    mov x9, #-1
    str x9, [sp, #4352]
.Loverlap_step:
    up_stat x19, x22
    ldr x9, [sp, #136]
    ldr x10, [sp, #32]
    ldr x11, [sp, #144]              // mount
    cmp x9, x24
    ccmp x10, x25, #0, eq
    b.eq .Loverlap_found
    ldr x12, [sp, #4352]
    ldr x13, [sp, #4360]
    ldr x14, [sp, #4368]
    cmp x9, x12
    ccmp x10, x13, #0, eq
    ccmp x11, x14, #0, eq
    b.eq .Loverlap_top
    str x9, [sp, #4352]
    str x10, [sp, #4360]
    str x11, [sp, #4368]
    add x22, x22, #1
    b .Loverlap_step
.Loverlap_top:
    cbnz x23, .Loverlap_clear
    mov x23, #1
    mov x9, x19
    mov x19, x20
    mov x20, x9
    mov x22, x21
    mov x21, #0
    b .Loverlap_pass
.Loverlap_clear:
    mov x0, #0
    b .Loverlap_done
.Loverlap_found:
    mov x0, #1
    b .Loverlap_done
.Loverlap_deep:
    mov x0, #-36
    b .Loverlap_done
.Loverlap_unknown:
    mov x0, #-95
.Loverlap_done:
    leave_frame

// memory_cache(words): the name's bytes and length, the bytes held, whether there is a cap
// and the cap. A row is the first 32 bytes of the name, their length and those three words.
.section .text.memory_cache,"ax"
    mov x9, #STATE
    ldr x10, [x9, #POINTS]
    cbz x10, .Lcache_done
    stp xzr, xzr, [sp, #-32]!
    stp xzr, xzr, [sp, #16]
    ldp x1, x2, [x0]
    mov x3, #32
    cmp x2, x3
    csel x2, x2, x3, lo
    mov x3, x2
1:  cbz x3, 2f
    sub x3, x3, #1
    ldrb w4, [x1, x3]
    strb w4, [sp, x3]
    b 1b
2:  ldp x4, x5, [sp]
    ldp x6, x7, [sp, #16]
    add sp, sp, #32
    ldr x3, [x10, #POINT_CACHES]
    add x1, x10, #POINT_ROWS
    add x11, x1, x3, lsl #6
3:  cmp x1, x11
    b.eq 5f
    ldp x12, x13, [x1]
    ldp x14, x15, [x1, #16]
    ldr x16, [x1, #32]
    cmp x12, x4
    ccmp x13, x5, #0, eq
    ccmp x14, x6, #0, eq
    ccmp x15, x7, #0, eq
    ccmp x16, x2, #0, eq
    b.eq 6f
    add x1, x1, #64
    b 3b
5:  cmp x3, #16
    b.eq 7f
    add x3, x3, #1
    str x3, [x10, #POINT_CACHES]
    stp x4, x5, [x1]
    stp x6, x7, [x1, #16]
    str x2, [x1, #32]
6:  ldp x4, x5, [x0, #16]
    ldr x6, [x0, #32]
    stp x4, x5, [x1, #40]
    str x6, [x1, #56]
    b .Lcache_done
7:  mov x3, #1
    str x3, [x10, #POINT_REFUSED]
.Lcache_done:
    mov x0, #0
    mov x2, #0
    finish
