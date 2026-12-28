// AArch64 macOS 26 runtime members using checked libSystem imports only.
// Native arguments x0..x5, results x0 and x2, status x1. x28 is the budget.
// Never emit raw svc instructions or touch x18 (Darwin platform register).
// Static headers and grants live in the image-relative 16 KiB-aligned __DATA,__bss
// zerofill region __hirsel_region[0..0x300000) (sealed PROT_READ before entry), and
// writable runtime state lives at __hirsel_region[0x300000..0x310000).
.arch armv8-a+crypto
.equ CAUSE_REQ, 2224
.equ FAIL_TEXT, 2240
.equ ROOT_LIMIT, 2248
.equ STACK_FLOOR, 2256
.equ OBSERVE, 2304
.equ ASSERTION, 3104
.equ ASSERTION_TEXT, ASSERTION+64

.macro load_static reg
    adrp \reg, __hirsel_region
    add \reg, \reg, :lo12:__hirsel_region
.endm

.macro load_state reg
    load_static \reg
    add \reg, \reg, #0x300, lsl #12
.endm

// Freed direct mappings kept for reuse, oldest first: the bytes used of the slots, the
// bytes they map, then (base, length) slots. A slot is at its end offset from CACHE.
.equ CACHE, 1552
.equ CACHE_FULL, 512
.equ CACHE_LIMIT, 33554432

// Whole pages inside free blocks of 32 KiB or more go back to the system once enough of them
// were freed and the heap holds four times what is charged. A free block's first word is its
// class, with the bytes it gave back above. Those bytes may read as anything afterwards.
.equ RETURN_CLASS, 160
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

.macro finish
    mov x1, #0
    ret
.endm

.macro host_memory
99: // A refused mapping stops the process without unwinding.
    adr x19, .Lmessage\@
    mov x20, #(.Lend\@ - .Lmessage\@)
.Lwrite\@:
    mov w0, #2
    mov x1, x19
    mov x2, x20
    bl write
    tbnz x0, #63, .Lerror\@
    cbz x0, .Lstop\@
    add x19, x19, x0
    subs x20, x20, x0
    b.ne .Lwrite\@
    b .Lstop\@
.Lerror\@:
    bl __error
    ldr w9, [x0]
    cmp w9, #4
    b.eq .Lwrite\@
.Lstop\@:
    mov w0, #102
    bl _exit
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

// Normalize Darwin positive errno in w0 to the Linux errno expected by lower_host.
.macro normalize_errno
    cmp w0, #62                     // ELOOP -> 40
    mov w9, #40
    csel w0, w9, w0, eq
    cmp w0, #63                     // ENAMETOOLONG -> 36
    mov w9, #36
    csel w0, w9, w0, eq
    cmp w0, #70                     // ESTALE -> 116
    mov w9, #116
    csel w0, w9, w0, eq
    cmp w0, #45                     // ENOTSUP -> 95
    mov w9, #95
    csel w0, w9, w0, eq
    cmp w0, #102                    // EOPNOTSUPP -> 95
    csel w0, w9, w0, eq
    cmp w0, #35                     // EAGAIN -> 11
    mov w9, #11
    csel w0, w9, w0, eq
    cmp w0, #107                    // ENOTCAPABLE -> 18 (EXDEV)
    mov w9, #18
    csel w0, w9, w0, eq
.endm

// After a failed call that follows links beneath a directory, leaves errno in w0 or goes back
// to repeat the call. macOS 26 fails a lookup with EINVAL while a rename replaces a link on
// the path, so try again a bounded number of times.
.macro retry_replaced_link again, left
    bl __error
    ldr w0, [x0]
    cmp w0, #22                     // EINVAL
    b.ne .Lreplaced_done\@
    subs \left, \left, #1
    b.hs \again
.Lreplaced_done\@:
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
    tbnz w0, #31, .Lrefused
    cbz x1, .Lrefused
    mov w0, w0
    stp x0, x1, [sp, #-16]!
    mov x25, sp
    mov x19, x16
    ldr x20, .Lconfig
    load_state x21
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
    load_static x9
    mov x11, x9
    and x10, x20, #0x1ffffffffffffff8
    add x12, x9, x10
    cbz x10, .Lseed
1:  ldr x13, [x19], #8
    str x13, [x11], #8
    subs x10, x10, #8
    b.ne 1b
    // Relocate only the pointer fields recorded by the grant encoder.
    ldr x10, [x19], #8
    cbz x10, .Lseed
2:  ldr x11, [x19], #8
    ldr x13, [x9, x11]
    add x13, x13, x9
    str x13, [x9, x11]
    subs x10, x10, #1
    b.ne 2b
.Lseed:
    tbz x20, #1, .Lseal
    load_state x0
    sub x0, x0, #16
    mov x1, #16
    bl getentropy
    cbz w0, .Lseal
    mov w0, #7
    b .Lexit
.Lseal:
    load_static x0
    mov x1, #0x300000
    mov w2, #1                      // PROT_READ
    bl mprotect
    cbnz w0, .Lrefused
    mov w0, #13                     // SIGPIPE
    mov x1, #1                      // SIG_IGN
    bl signal
    // Raise soft RLIMIT_NOFILE up to min(hard, OPEN_MAX=10240).
    sub sp, sp, #16
    mov w0, #8
    mov x1, sp
    bl getrlimit
    cbnz w0, .Lnofile_done
    ldp x9, x10, [sp]
    mov x11, #10240
    cmp x10, x11
    csel x10, x10, x11, lo
    cmp x9, x10
    b.hs .Lnofile_done
    str x10, [sp]
    mov w0, #8
    mov x1, sp
    bl setrlimit
.Lnofile_done:
    add sp, sp, #16
    ldr x9, .Llimit
    cbz x9, 1f
    load_state x10
    str x9, [x10, #24]
    mvn x11, x9
    add x11, x11, #288
    str x11, [x10, #ROOT_LIMIT]
1:
    // Only standalone program entry owns the process environment.
    tbz x20, #2, .Lready
    ldr x10, [x25, #8]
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
    load_state x15
    adr x10, .Lstart
    str x10, [x15, #OBSERVE]
.Lready:
    mov x0, #0
    mov x1, #STACK_MAPPED
    mov w2, #3
    mov w3, #0x1002                 // private, anonymous
    mov w4, #-1
    mov x5, #0
    bl mmap
    cmn x0, #1
    b.eq .Lno_stack
    mov x19, x0
    mov x1, #STACK_GUARD
    mov w2, #0
    bl mprotect
    cbnz w0, .Lno_stack
    mov x9, #STACK_MAPPED
    add x9, x19, x9
    mov sp, x9
    sub x9, x9, #STACK_ALLOWANCE
    sub x10, x9, #STACK_MARGIN
    load_state x11
    str x9, [x11, #STACK_FLOOR]     // native.STACK_FLOOR
    str x10, [x11, #(STACK_FLOOR + 8)]
    mov x0, x25
    mov x28, #-1
    bl __hirsel_entry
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
    bl _exit
    brk #0
.Lrefused:
    mov w0, #103
    b .Lexit
.Lno_stack:
    mov w0, #2
    adr x1, .Lno_memory
    mov x2, #21
    bl write
    mov w0, #102
    b .Lexit
.Luncaught:
    lsr x21, x1, #8
    and x10, x1, #255
    cmp x10, #255
    b.eq .Lfailed
    mov x22, #0
    load_state x12
    cmp x10, #5
    b.ne 2f
    ldr x13, [x12, #FAIL_TEXT]      // native.FAIL_TEXT
    cbz x13, .Lcause
    ldp x23, x24, [x13]
    b .Lnamed
2:  cmp x10, #4
    b.ne 3f
    ldr x13, [x12, #FAIL_TEXT]
    cbz x13, .Lcause
    ldp x22, x25, [x13]
    b .Lcause
3:  cmp x10, #6
    b.ne .Lcause
    add x22, x12, #ASSERTION_TEXT   // native.ASSERTION + 64
    ldr x25, [x12, #ASSERTION]
.Lcause:
    adr x23, .Lcauses
1:  ldrb w24, [x23], #1
    subs x10, x10, #1
    b.eq .Lnamed
    add x23, x23, x24
    b 1b
.Lnamed:
    mov x1, x23
    mov x2, x24
    bl .Lsay
    cbz x21, .Ldetail
    // A place holds the bytes back to its file's name, the line and the column
    // (member.put_site). Nothing here allocates.
    mov x1, x21
    bl .Luleb
    mov x26, x1
    sub x1, x21, x0
    bl .Luleb
    mov x27, x1
    mov x28, x0
    sub sp, sp, #48
    mov w5, #0x6120
    movk w5, #0x2074, lsl #16       // " at "
    str w5, [sp]
    mov x1, sp
    mov x2, #4
    bl .Lsay
    mov x1, x27
    mov x2, x28
    bl .Lsay
    mov x1, x26
    bl .Luleb
    mov x27, x0
    bl .Luleb
    // ":line:column" and a newline, written from the end of the 48 bytes.
    add x28, sp, #48
    mov x1, x28
    cbnz x22, 1f                  // the detail supplies the newline
    mov w5, #10
    strb w5, [x1, #-1]!
1:  cbz x27, 2f                    // no line: the name is the whole place
    bl .Ldecimal
    mov x0, x27
    bl .Ldecimal
2:  sub x2, x28, x1
    bl .Lsay
.Ldetail:
    cbz x22, .Lfailed
    mov x1, x22
    mov x2, x25
    bl .Lsay
    b .Lfailed
// Writes the x2 bytes at x1. x21, x22 and x25 to x28 survive.
.Lsay:
    mov x19, x30
    mov x23, x1
    mov x24, x2
.Lreport:
    cbz x24, 1f
    mov w0, #2
    mov x1, x23
    mov x2, x24
    bl write
    tbnz x0, #63, .Lreport_err
    cbz x0, .Lfailed
    add x23, x23, x0
    sub x24, x24, x0
    b .Lreport
.Lreport_err:
    bl __error
    ldr w9, [x0]
    cmp w9, #4                      // EINTR
    b.eq .Lreport
    b .Lfailed
1:  ret x19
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
    mov w0, #101
    b .Lexit
.Lalloc_fd:
    .asciz "HIRSEL_PROF_ALLOC_FD=198"
.Lcauses:
    .ascii "\010Overflow\011OutOfTime\006Bounds\006Unwrap\004Fail\016Fail(\"assert\")\010Capacity\010Division\005Stack"
.Lno_memory:
    .ascii "run stop: HostMemory\n"
    .balign 8, 0
.Lconfig:
    // Aligned grant byte count, program/seed in bits 0..1.
    .quad 0
.Llimit:
    // Complement of remaining root memory credit (0 keeps the default 64 MiB).
    .quad 0

// Wire PC is relative to the native text entry, tagged in bit 63.
// The allocation class describes aligned payload traffic, not RSS.
.macro observe retire, kept=0
    load_state x15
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
    mov w0, #6
    mov x1, sp
    bl clock_gettime
    cbnz w0, .Lbad\@
    ldp x9, x10, [sp]
    mov x11, #0xca00
    movk x11, #0x3b9a, lsl #16
    madd x9, x9, x11, x10
    str x9, [sp, #8]
.Lwrite\@:
    mov x0, #198
    add x1, sp, #8
    mov x2, #40
    bl write
    cmn x0, #1
    b.ne .Lcount\@
    bl __error
    ldr w9, [x0]
    cmp w9, #4
    b.eq .Lwrite\@
    b .Lbad\@
.Lcount\@:
    cmp x0, #40
    b.ne .Lbad\@
    ldr x0, [sp, #16]
    ldp x29, x30, [sp, #48]
    add sp, sp, #64
    b .Lskip\@
.Lbad\@:
    mov x0, #74
    bl _exit
.Lskip\@:
.endm

// x0 = payload size, x1 = logical charge for maps. x19..x27 and x29/x30 survive.
// A reused block keeps its old bytes under zero=0, for a caller that writes every byte a
// reader can reach.
.macro allocate denied, charge=x6, zero=1, kept=0
    adds x6, x0, #15
    b.cs \denied
    and x6, x6, #-16
    mov x7, \charge
    load_state x9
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
    // Round mapping length up to 16 KiB Apple Silicon page boundary.
    mov x0, #16383
    adds x1, x14, x0
    b.cs \denied
    and x1, x1, #-16384
    mov x0, #67108864
    cmp x1, x0
    csel x1, x1, x0, hi
    stp x29, x30, [sp, #-80]!
    stp x7, x9, [sp, #16]
    stp x10, x11, [sp, #32]
    stp x12, x14, [sp, #48]
    stp x1, x6, [sp, #64]           // mmap may clobber the observed payload size
    mov x0, #0
    mov w2, #3                      // PROT_READ | PROT_WRITE
    mov w3, #0x1002                 // MAP_PRIVATE | MAP_ANON
    mov x4, #-1
    mov x5, #0
    bl mmap
    ldp x1, x6, [sp, #64]
    ldp x12, x14, [sp, #48]
    ldp x10, x11, [sp, #32]
    ldp x7, x9, [sp, #16]
    ldp x29, x30, [sp], #80
    cmn x0, #1                      // MAP_FAILED
    b.eq .Lrefused\@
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
    stp x29, x30, [sp, #-64]!
    stp x7, x9, [sp, #16]
    stp x10, x6, [sp, #32]
    stp x13, x14, [sp, #48]
    bl munmap
    ldp x7, x9, [sp, #16]
    ldp x10, x6, [sp, #32]
    ldp x13, x14, [sp, #48]
    ldp x29, x30, [sp], #64
    subs x14, x14, #16
    b.ne .Lflush\@
    stp xzr, xzr, [x13]
    b .Lretry\@
.Lmap\@:
    stp x29, x30, [sp, #-64]!
    stp x7, x9, [sp, #16]
    stp x10, x6, [sp, #32]
    stp x1, x12, [sp, #48]
    mov x0, #0
    mov w2, #3
    mov w3, #0x1002
    mov w4, #-1
    mov x5, #0
    bl mmap
    ldp x1, x12, [sp, #48]
    ldp x10, x6, [sp, #32]
    ldp x7, x9, [sp, #16]
    ldp x29, x30, [sp], #64
    cmn x0, #1
    b.eq .Lrefused\@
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
    mov w0, #6                      // CLOCK_MONOTONIC
    add x1, sp, #72
    bl clock_gettime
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
    mov x23, #16383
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
    mov w2, #3                      // PROT_READ | PROT_WRITE
    mov w3, #0x1012                 // MAP_PRIVATE | MAP_ANON | MAP_FIXED
    mov w4, #-1
    mov x5, #0
    bl mmap                         // no madvise lowers the resident size here
    cmn x0, #1                      // MAP_FAILED
    b.eq .Lgive_next\@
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
    load_state x4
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
    stp x29, x30, [sp, #-48]!
    stp x4, x5, [sp, #16]
    stp x6, x7, [sp, #32]
    bl munmap
    ldp x4, x5, [sp, #16]
    ldp x6, x7, [sp, #32]
    ldp x29, x30, [sp], #48
    mov x0, x5
    mov x1, x6
    b .Lkeep\@
.Lunmap_aligned\@:
    ldp x0, x1, [x0, #-16]
.Lreturn\@:
    stp x29, x30, [sp, #-16]!
    bl munmap
    ldp x29, x30, [sp], #16
.Ldone\@:
.endm

.section .text.list_new,"ax"
    // A header has a fixed class and no charge, so a returned one needs no admission.
    load_state x9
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
    keep 19
    cbz x0, 1f
    mov x19, x0
    ldr x0, [x0]
    release give=1
    mov x0, x19
    release known=1
1:  mov x0, #0
    finish

// The size x5 that list growth was refused, and the room that was left.
.macro report_refusal
    load_state x9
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
    load_state x9
    ldr x10, [x9, #24]
    adds x10, x10, x5
    b.cs 8f
    mov x6, x0
    mov x7, x5
    mov x12, #254
.Lres_aligned_map:
    stp x29, x30, [sp, #-64]!
    stp x7, x9, [sp, #16]
    stp x10, x6, [sp, #32]
    stp x1, x12, [sp, #48]
    mov x0, #0
    mov w2, #3
    mov w3, #0x1002
    mov w4, #-1
    mov x5, #0
    bl mmap
    ldp x1, x12, [sp, #48]
    ldp x10, x6, [sp, #32]
    ldp x7, x9, [sp, #16]
    ldp x29, x30, [sp], #64
    cmn x0, #1
    b.ne .Lres_aligned_ok
    add x13, x9, #CACHE
    ldr x14, [x13]
    cbz x14, 99f
.Lres_aligned_flush:
    add x0, x13, x14
    ldp x0, x1, [x0]
    stp x29, x30, [sp, #-80]!
    stp x7, x9, [sp, #16]
    stp x10, x6, [sp, #32]
    stp x13, x14, [sp, #48]
    str x12, [sp, #64]
    bl munmap
    ldr x12, [sp, #64]
    ldp x13, x14, [sp, #48]
    ldp x10, x6, [sp, #32]
    ldp x7, x9, [sp, #16]
    ldp x29, x30, [sp], #80
    subs x14, x14, #16
    b.ne .Lres_aligned_flush
    stp xzr, xzr, [x13]
    // Reload map_len = (size + alignment + 16414) & -16384.
    add x1, x6, x24
    mov x13, #16414
    add x1, x1, x13
    and x1, x1, #-16384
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
    // x0 points to [argc, argv] saved by Darwin start.
    keep 23
    stp x29, x30, [sp, #-16]!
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
    mov w2, #3                      // PROT_READ | PROT_WRITE
    mov w3, #0x1002                 // MAP_PRIVATE | MAP_ANON
    mov w4, #-1
    mov x5, #0
    bl mmap
    cmn x0, #1
    b.eq 99f
    mov x22, x0
    add x2, x22, #24
    stp x2, x21, [x22]
    str xzr, [x22, #16]
    add x3, x2, x21, lsl #3
    ldr x4, [x19, #8]
    add x4, x4, x20, lsl #3
    add x4, x4, #8
    mov x5, #0
2:  cmp x5, x21
    b.hs 5f
    ldr x6, [x4, x5, lsl #3]
    mov x7, #0
    cbz x6, 4f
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
    ldp x29, x30, [sp], #16
    finish
    host_memory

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
    bl __hirsel_sha256_blocks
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

// x19 carries the tagged descriptor, x22 the accepted prefix. Preserve
// a write error across F_FULLFSYNC, but count no bytes if the flush fails.
.macro durable_sync
    tbz x19, #36, .Lsync_done\@
    cbz x22, .Lsync_done\@
    mov x24, x0
    mov w0, w19
    mov w1, #51                     // F_FULLFSYNC
    str xzr, [sp, #-16]!
    bl fcntl
    add sp, sp, #16
    tbnz w0, #31, .Lsync_error\@
    mov x0, x24
    b .Lsync_done\@
.Lsync_error\@:
    bl __error
    ldr w0, [x0]
    normalize_errno
    neg x0, x0
    mov x22, #0
.Lsync_done\@:
.endm

.macro write_all file=0, positioned=0
    stp x29, x30, [sp, #-16]!
    ldp x20, x21, [x1]
    mov x22, #0
    .if \positioned
        tbz x19, #35, .Lpwrite_checked
        orr x9, x20, x21
        orr x9, x9, x23
        tst x9, #4095
        b.ne .Lpwrite_invalid
.Lpwrite_checked:
    .endif
    mov x0, #0
    cbz x21, 3f
1:  mov w0, w19
    mov x1, x20
    mov x2, x21
    .if \positioned
        tbnz x23, #63, .Lpwrite_range
        mov x3, x23
        bl pwrite
    .else
        bl write
    .endif
    tbnz x0, #63, 4f
    cbz x0, 2f
    add x22, x22, x0
    add x20, x20, x0
    .if \positioned
        add x23, x23, x0
        tbz x19, #35, .Lpwrite_next
        tst x0, #4095
        b.ne 2f
.Lpwrite_next:
    .endif
    subs x21, x21, x0
    b.ne 1b
    mov x0, #0
    b 3f
4:  bl __error
    ldr w0, [x0]
    cmp w0, #4                      // EINTR
    b.eq 1b
    .if \positioned
        tbz x19, #35, .Lpwrite_error
        cmp w0, #35                 // EAGAIN
        b.eq 1b
.Lpwrite_error:
    .endif
    normalize_errno
    neg x0, x0
    b 3f
    .if \positioned
.Lpwrite_invalid:
        mov x0, #-22
        b 3f
.Lpwrite_range:
        mov x0, #-27
        b 3f
    .endif
2:  mov x0, #-5
3:  .if \file
        durable_sync
    .endif
    mov x2, x22
    ldp x29, x30, [sp], #16
    finish
.endm

.section .text.write_bytes,"ax"
    keep 22
    mov w19, w1
    mov x1, x0
    write_all

.section .text.file_write,"ax"
    keep 24
    tbz x0, #33, 5f
    mov x19, x0
    write_all 1
5:  mov x0, #-13
    mov x2, #0
    finish

.section .text.file_write_at,"ax"
    keep 24
    tbz x0, #33, 5f
    tbnz x0, #34, 5f
    mov x19, x0
    mov x23, x1
    mov x1, x2
    write_all 1, 1
5:  mov x0, #-13
    mov x2, #0
    finish

.macro read_spare file
    stp x29, x30, [sp, #-16]!
    mov x20, x1
    ldp x22, x21, [x20]
    ldr x23, [x20, #16]
    add x22, x22, x21
    subs x23, x23, x21
    b.eq 2f
1:  mov w0, w19
    mov x1, x22
    mov x2, x23
    bl read
    tbnz x0, #63, 4f
    add x21, x21, x0
    str x21, [x20, #8]
    b 3f
4:  bl __error
    ldr w0, [x0]
    .if \file
        cmp w0, #4                  // EINTR
        b.eq 1b
    .endif
    normalize_errno
    neg x0, x0
    b 3f
2:  .if \file
        mov x0, #-28
    .else
        mov x0, #0
    .endif
3:  ldp x29, x30, [sp], #16
    finish
.endm

.section .text.read_stdin,"ax"
    keep 23
    mov x1, x0
    mov w19, #0
    read_spare 0

.section .text.file_read,"ax"
    keep 23
    tbz x0, #32, 5f
    mov w19, w0
    read_spare 1
5:  mov x0, #-13
    finish

.section .text.file_close,"ax"
    stp x29, x30, [sp, #-16]!
    mov w0, w0
    bl close
    cbz w0, 1f
    bl __error
    ldr w0, [x0]
    normalize_errno
    neg x0, x0
1:  ldp x29, x30, [sp], #16
    finish

.macro stat_words
    // Translate macOS arm64 struct stat to the words lower_host.file_stat reads:
    // word 1 = st_ino (already at 8), word 3 = st_mode (from u16 at 4),
    // word 6 = st_size (from i64 at 96), words 11..12 = st_mtime (from 48..56).
    ldrh w9, [x19, #4]
    ldr x10, [x19, #48]
    ldr x11, [x19, #56]
    ldr x12, [x19, #96]
    str x9, [x19, #24]
    str x12, [x19, #48]
    str x10, [x19, #88]
    str x11, [x19, #96]
.endm

.section .text.file_stat,"ax"
    keep 19
    stp x29, x30, [sp, #-16]!
    mov w0, w0
    mov x19, x1
    bl fstat
    cbnz w0, 1f
    stat_words
    mov x0, #0
    b 2f
1:  bl __error
    ldr w0, [x0]
    normalize_errno
    neg x0, x0
2:  ldp x29, x30, [sp], #16
    finish

// dir_stat(dir, path, stat) describes a final link itself. The kernel follows an earlier
// link only while it stays beneath dir.
.section .text.dir_stat,"ax"
    keep 22
    stp x29, x30, [sp, #-16]!
    mov w20, w0
    mov x19, x2
    mov w21, #64
    ldp x4, x5, [x1]
    cmp x5, #4096
    b.hs .Lds_long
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
.Lds_again:
    mov w0, w20
    mov x1, sp
    mov x2, x19
    mov w3, #0x2020                 // AT_RESOLVE_BENEATH | AT_SYMLINK_NOFOLLOW
    bl fstatat
    cbnz w0, .Lds_errno
    add sp, sp, #4096
    stat_words
    mov x0, #0
    b .Lds_done
.Lds_errno:
    retry_replaced_link .Lds_again, w21
    add sp, sp, #4096
    normalize_errno
    neg x0, x0
    b .Lds_done
5:  add sp, sp, #4096
    mov x0, #-13
    b .Lds_done
.Lds_long:
    mov x0, #-36
.Lds_done:
    ldp x29, x30, [sp], #16
    finish

// A failure returns its negative errno, which the entry wrapper reports.
.section .text.dir_grant,"ax"
    keep 23
    stp x29, x30, [sp, #-16]!
    mov x19, x1
    ldp x20, x21, [x0]
    cmp x21, #14
    b.ls .Ldg_path
    ldr x9, [x20]
    movz x10, #0x702f
    movk x10, #0x6f72, lsl #16
    movk x10, #0x2f63, lsl #32
    movk x10, #0x6573, lsl #48
    cmp x9, x10                     // "/proc/se"
    b.ne .Ldg_path
    ldr w9, [x20, #8]
    movz w10, #0x666c
    movk w10, #0x662f, lsl #16
    cmp w9, w10                     // "lf/f"
    b.ne .Ldg_path
    ldrh w9, [x20, #12]
    movz w10, #0x2f64
    cmp w9, w10                     // "d/"
    b.ne .Ldg_path
    // Parse inherited descriptor number after "/proc/self/fd/".
    sub x23, x21, #14
    cmp x23, #9
    b.hi .Ldg_invalid
    ldrb w9, [x20, #14]
    cmp x23, #1
    b.eq .Ldg_parse
    cmp w9, #48                     // forbid leading zero on multi-digit fd
    b.eq .Ldg_invalid
.Ldg_parse:
    mov w22, #0
    mov x10, #0
    mov w11, #10
1:  add x12, x10, #14
    ldrb w9, [x20, x12]
    sub w9, w9, #48
    cmp w9, #9
    b.hi .Ldg_invalid
    madd w22, w22, w11, w9
    add x10, x10, #1
    cmp x10, x23
    b.lo 1b
    // Verify inherited fd is a live directory and dup with CLOEXEC.
    sub sp, sp, #144
    mov w0, w22
    mov x1, sp
    bl fstat
    ldrh w9, [sp, #4]
    add sp, sp, #144
    cbnz w0, .Ldg_refuse
    and w9, w9, #0xf000
    cmp w9, #0x4000                 // S_IFDIR
    b.ne .Ldg_other
    sub sp, sp, #16
    str xzr, [sp]
    mov w0, w22
    mov w1, #67                     // F_DUPFD_CLOEXEC
    bl fcntl
    add sp, sp, #16
    tbnz w0, #31, .Ldg_refuse
    mov w0, w0
    orr x0, x0, x19
    ldp x29, x30, [sp], #16
    finish
.Ldg_path:
    sub sp, sp, #16
    str xzr, [sp]
    mov w0, #-2                     // AT_FDCWD
    mov x1, x20
    movz w2, #0x4110, lsl #16       // O_SEARCH | O_CLOEXEC
    bl openat
    add sp, sp, #16
    tbnz w0, #31, .Ldg_refuse
    mov w0, w0
    orr x0, x0, x19
    ldp x29, x30, [sp], #16
    finish
.Ldg_invalid:
    mov x0, #-22
    b .Ldg_done
.Ldg_other:
    mov x0, #-20
    b .Ldg_done
.Ldg_refuse:
    bl __error
    ldr w0, [x0]
    normalize_errno
    neg x0, x0
.Ldg_done:
    ldp x29, x30, [sp], #16
    finish

.section .text.dir_open,"ax"
    keep 23
    stp x29, x30, [sp, #-16]!
    mov w19, w0
    mov x20, x2
    and x21, x0, #0x100000000
    movz w22, #0x1004               // O_RESOLVE_BENEATH | O_NONBLOCK
    movk w22, #0x0100, lsl #16      // O_CLOEXEC
    mov x23, #0
    cbz x20, .Ldo_path
    cmp x20, #8
    b.eq .Ldo_dir
    cmp x20, #9
    b.eq .Ldo_regular
    cmp x20, #7
    b.eq .Ldo_device
    cbnz x21, .Ldo_denied
    cmp x20, #11
    b.eq .Ldo_existing
    mov x23, #438                   // 0666
    cmp x20, #1
    b.eq .Ldo_write
    cmp x20, #2
    b.eq .Ldo_append
    cmp x20, #3
    b.eq .Ldo_excl
    cmp x20, #4
    b.eq .Ldo_both
    cmp x20, #6
    b.hi .Ldo_unsupported
.Ldo_write:
    add w22, w22, #0x601            // O_WRONLY | O_CREAT | O_TRUNC
    b .Ldo_path
.Ldo_append:
    add w22, w22, #0x209            // O_WRONLY | O_CREAT | O_APPEND
    b .Ldo_path
.Ldo_excl:
    add w22, w22, #0xa01            // O_WRONLY | O_CREAT | O_EXCL
    b .Ldo_path
.Ldo_existing:
    add w22, w22, #1
    b .Ldo_path
.Ldo_both:
    add w22, w22, #0x202            // O_RDWR | O_CREAT
    b .Ldo_path
.Ldo_device:
    movz w22, #0x9004               // O_EVTONLY | O_RESOLVE_BENEATH | O_NONBLOCK
    movk w22, #0x0100, lsl #16      // O_CLOEXEC
    b .Ldo_path
.Ldo_dir:
    movz w22, #0x1100               // O_RESOLVE_BENEATH | O_NOFOLLOW
    movk w22, #0x4110, lsl #16      // O_SEARCH | O_CLOEXEC | O_DIRECTORY
    b .Ldo_path
.Ldo_regular:
    movz w22, #0x1004               // O_RESOLVE_BENEATH | O_NONBLOCK
    movk w22, #0x2100, lsl #16      // O_NOFOLLOW_ANY | O_CLOEXEC, which excludes O_NOFOLLOW
.Ldo_path:
    ldp x4, x5, [x1]
    cmp x5, #4096
    b.hs .Ldo_long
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
    mov w24, #64
.Ldo_again:
    sub sp, sp, #16
    str x23, [sp]
    mov w0, w19
    add x1, sp, #16
    mov w2, w22
    bl openat
    add sp, sp, #16
    tbnz w0, #31, .Ldo_errno
    add sp, sp, #4096
    mov w0, w0
    cmp x20, #8
    b.eq .Ldo_rights
    cmp x20, #7
    b.eq .Ldo_named
    cmp x20, #9
    b.eq .Ldo_open
    // Only the open must not wait for the peer of a named pipe.
    mov w19, w0
    and w9, w22, #0xfffffffb
    mov w1, #4                      // F_SETFL
    str x9, [sp, #-16]!
    bl fcntl
    add sp, sp, #16
    mov w0, w19
.Ldo_open:
    mov x21, #0x100000000
    cbz x20, .Ldo_rights
    cmp x20, #9
    b.eq .Ldo_rights
    mov x21, #0x200000000
    cmp x20, #11
    b.eq .Ldo_rights
    cmp x20, #2
    b.ne .Lnot_append
    orr x21, x21, #0x400000000
.Lnot_append:
    cmp x20, #5
    b.lo .Ldo_ordinary
    orr x21, x21, #0x1000000000     // flush each accepted prefix
    b.eq .Ldo_rights
    orr x21, x21, #0x800000000      // Direct even when buffered
    mov w19, w0
    mov w1, #48                     // F_NOCACHE
    mov x9, #1
    str x9, [sp, #-16]!
    bl fcntl
    add sp, sp, #16
    tbz w0, #31, .Ldo_direct
    bl __error
    ldr w0, [x0]
    normalize_errno
    cmp w0, #22
    b.eq .Ldo_direct
    cmp w0, #95
    b.eq .Ldo_direct
    neg x24, x0
.Ldo_refuse:
    mov w0, w19
    bl close
    mov x0, x24
    b .Ldo_done
.Ldo_direct:
    mov w0, w19
    b .Ldo_rights
.Ldo_ordinary:
    cmp x20, #4
    b.ne .Ldo_rights
    orr x21, x21, #0x100000000
.Ldo_rights:
    orr x0, x0, x21
.Ldo_done:
    ldp x29, x30, [sp], #16
    finish
.Ldo_errno:
    retry_replaced_link .Ldo_again, w24
    add sp, sp, #4096
    normalize_errno
    neg x0, x0
    b .Ldo_done
5:  add sp, sp, #4096
.Ldo_denied:
    mov x0, #-13
    b .Ldo_done
.Ldo_long:
    mov x0, #-36
    b .Ldo_done
.Ldo_named:
    mov w19, w0
    movn x24, #0x4000, lsl #16      // -DEVICE_READ_UNAVAILABLE
    b .Ldo_refuse
.Ldo_unsupported:
    mov x0, #-95
    b .Ldo_done

// Nanoseconds of a clock into x0 using 16 bytes at [sp], leaving 1e9 in x12.
.macro clock_nanos clock, error
    mov w0, #\clock
    mov x1, sp
    bl clock_gettime
    cbnz w0, \error
    ldp x0, x1, [sp]
    movz x12, #0xca00
    movk x12, #0x3b9a, lsl #16
    madd x0, x0, x12, x1
.endm

.macro monotonic error
    clock_nanos 8, \error           // CLOCK_UPTIME_RAW
.endm

// x20 points to the request; w0 holds the fd; [sp, #0..#23] holds timespec + pollfd.
// On error, jumps to \error with positive Darwin errno in w24.
.macro await_fd offset, events, timeout, error, wait=poll
    str w0, [sp, #16]
    mov w9, #\events
    str w9, [sp, #20]
.Lpoll_again\@:
    ldr x9, [x20, #\offset]
    mov w2, #-1
    cbz x9, .Lpoll\@
    monotonic .Lpoll_clock\@
    ldr x10, [x20, #(\offset + 16)]
    subs x10, x10, x0
    b.ls \timeout
    movz x11, #0x423f
    movk x11, #0x000f, lsl #16      // 999999
    adds x10, x10, x11
    b.cs .Lpoll_clamp\@
    add x11, x11, #1                // 1000000
    udiv x2, x10, x11
    mov w11, #0x7fffffff
    cmp x2, x11
    b.ls .Lpoll\@
.Lpoll_clamp\@:
    mov w2, #0x7fffffff
.Lpoll\@:
    add x0, sp, #16
    mov x1, #1
    bl \wait
    cmp w0, #0
    b.gt .Lpoll_ready\@
    cbz w0, .Lpoll_again\@
    bl __error
    ldr w24, [x0]
    cmp w24, #4                     // EINTR
    b.eq .Lpoll_again\@
    b \error
.Lpoll_clock\@:
    bl __error
    ldr w24, [x0]
    b \error
.Lpoll_ready\@:
.endm

// poll for one row on stdin, called as \name(row, 1, millis). Neither poll nor kqueue
// reports that the last writer of a named FIFO has closed it. Only select does. A pipe has
// no device number.
.macro stdin_poll name
\name:
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #160                // struct stat, then the row and the milliseconds
    stp x0, x2, [sp, #144]
    mov w0, #0
    mov x1, sp
    bl fstat
    cbnz w0, .Lrow\@
    ldrh w9, [sp, #4]
    and w9, w9, #0xf000
    cmp w9, #0x1000                 // S_IFIFO
    b.ne .Lrow\@
    ldr w9, [sp]
    cbz w9, .Lrow\@
    mov x9, #1
    str x9, [sp]
    mov x4, #0
    ldr w2, [sp, #152]
    tbnz w2, #31, .Lselect\@
    mov w9, #1000
    udiv w10, w2, w9
    msub w11, w10, w9, w2
    mul w11, w11, w9
    stp x10, x11, [sp, #16]
    add x4, sp, #16
.Lselect\@:
    mov w0, #1
    mov x1, sp
    mov x2, #0
    mov x3, #0
    bl __select
    b .Lpolled\@
.Lrow\@:
    ldr x0, [sp, #144]
    mov x1, #1
    ldr w2, [sp, #152]
    bl poll
.Lpolled\@:
    add sp, sp, #160
    ldp x29, x30, [sp], #16
    ret
.endm

// stdin_wait(&Until) returns readiness, zero on expiry or negative errno.
.section .text.stdin_wait,"ax"
    keep 24
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #32
    mov x20, x0
    mov w0, #0
    await_fd 0, 1, .Lstdin_timeout, .Lstdin_error, .Lstdin_wait_poll
    b .Lstdin_done
.Lstdin_error:
    mov w0, w24
    normalize_errno
    neg x0, x0
    b .Lstdin_done
.Lstdin_timeout:
    mov x0, #0
.Lstdin_done:
    add sp, sp, #32
    ldp x29, x30, [sp], #16
    finish
    stdin_poll .Lstdin_wait_poll

// Readiness of stdin without waiting.
.section .text.stdin_ready,"ax"
    stp x29, x30, [sp, #-32]!
    mov x9, #0x100000000
    str x9, [sp, #16]
    add x0, sp, #16
    mov x1, #1
    mov w2, #0
    bl .Lstdin_ready_poll
    mov w0, w0
    tbz w0, #31, .Lstdin_polled
    bl __error
    ldr w0, [x0]
    normalize_errno
    neg x0, x0
.Lstdin_polled:
    ldp x29, x30, [sp], #32
    finish
    stdin_poll .Lstdin_ready_poll

.section .text.stdin_terminal,"ax"
    stp x29, x30, [sp, #-16]!
    mov w0, #0
    bl isatty
    cmp w0, #0
    cset x0, ne
    ldp x29, x30, [sp], #16
    finish

.macro pipe_error frame
    mov x9, #1
    str x9, [x19]
    cmp w24, #32                    // EPIPE
    b.eq .Lreset\@
    cmp w24, #54                    // ECONNRESET
    b.eq .Lreset\@
    cmp w24, #57                    // ENOTCONN
    b.ne .Lother\@
.Lreset\@:
    mov x9, #4
    str x9, [x19, #8]
    add sp, sp, #\frame
    ldp x29, x30, [sp], #16
    finish
.Lother\@:
    mov x9, #7
    str x9, [x19, #8]
    str x24, [x19, #16]
    add sp, sp, #\frame
    ldp x29, x30, [sp], #16
    finish
.endm

.macro pipe_timeout frame
    mov x9, #1
    str x9, [x19]
    mov x9, #5
    str x9, [x19, #8]
    add sp, sp, #\frame
    ldp x29, x30, [sp], #16
    finish
.endm

.macro clock_member clock
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #16
    clock_nanos \clock, .Lclock_error\@
    add sp, sp, #16
    ldp x29, x30, [sp], #16
    finish
.Lclock_error\@:
    add sp, sp, #16
    ldp x29, x30, [sp], #16
    mov x0, #0
    mov x1, #5
    ret
.endm

.section .text.mono_ns,"ax"
    clock_member 8                  // CLOCK_UPTIME_RAW never reads above boot_ns.

.section .text.boot_ns,"ax"
    clock_member 4                  // CLOCK_MONOTONIC_RAW counts through sleep.

.section .text.thread_cpu_ns,"ax"
    clock_member 16                 // CLOCK_THREAD_CPUTIME_ID

.section .text.private_umask,"ax"
    stp x29, x30, [sp, #-16]!
    mov w0, #63                     // 077
    bl umask
    ldp x29, x30, [sp], #16
    finish

.section .text.wall_ms,"ax"
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #16
    mov w0, #0                      // CLOCK_REALTIME
    mov x1, sp
    bl clock_gettime
    cbnz w0, .Lwall_error
    ldp x0, x1, [sp]
    movz x12, #0x4240
    movk x12, #15, lsl #16
    udiv x1, x1, x12
    mov x12, #1000
    madd x0, x0, x12, x1
    add sp, sp, #16
    ldp x29, x30, [sp], #16
    finish
.Lwall_error:
    add sp, sp, #16
    ldp x29, x30, [sp], #16
    mov x0, #0
    mov x1, #5
    ret

// Resolve dyld's launch name, then verify the vnode of this code mapping.
.section .text.args_executable,"ax"
    keep 20
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #1440
    mov x19, x0
    mov w9, #4096
    str w9, [sp]
    mov x1, sp
    bl _NSGetExecutablePath
    cbnz w0, .Lpath_long
    mov w0, #-2
    mov x1, x19
    movz w2, #0x8004                 // O_EVTONLY | O_NONBLOCK | O_CLOEXEC
    movk w2, #0x0100, lsl #16
    str xzr, [sp]
    bl openat
    tbnz w0, #31, .Lpath_error
    mov w20, w0
    mov w1, #50                      // F_GETPATH follows the resolved vnode
    str x19, [sp]
    bl fcntl
    tbnz w0, #31, .Lpath_close_error
    mov w0, w20
    bl close
    ldrb w9, [x19]
    cmp w9, #47
    b.ne .Lpath_none
    mov x10, #0
.Lpath_length:
    ldrb w9, [x19, x10]
    cbz w9, .Lpath_stat
    add x10, x10, #1
    cmp x10, #1024
    b.lo .Lpath_length
.Lpath_long:
    mov x0, #-36
    b .Lpath_done
.Lpath_stat:
    mov x20, x10
    mov w0, #-2
    mov x1, x19
    mov x2, sp
    mov w3, #32                      // AT_SYMLINK_NOFOLLOW
    bl fstatat
    cbnz w0, .Lpath_error
    bl getpid
    mov w1, #8                       // PROC_PIDREGIONPATHINFO
.Lpath_anchor:
    adr x2, .Lpath_anchor
    mov x19, x2
    add x3, sp, #144
    mov w4, #1272
    bl proc_pidinfo
    cmp w0, #1272
    b.ne .Lpath_unreadable
    ldp x9, x10, [sp, #224]          // region.address and region.size
    sub x9, x19, x9
    cmp x9, x10
    b.hs .Lpath_none
    ldr w9, [sp, #240]               // vst_dev
    ldr w10, [sp]
    cmp w9, w10
    b.ne .Lpath_none
    ldr x9, [sp, #248]               // vst_ino
    ldr x10, [sp, #8]
    cmp x9, x10
    b.ne .Lpath_none
    mov x0, x20
    b .Lpath_done
.Lpath_unreadable:
    mov x0, #-5
    b .Lpath_done
.Lpath_close_error:
    bl __error
    ldr w19, [x0]
    mov w0, w20
    bl close
    mov w0, w19
    b .Lpath_errno
.Lpath_error:
    bl __error
    ldr w0, [x0]
.Lpath_errno:
    cmp w0, #2
    b.eq .Lpath_none
    cmp w0, #20
    b.eq .Lpath_none
    normalize_errno
    neg x0, x0
    b .Lpath_done
.Lpath_none:
    mov x0, #0
.Lpath_done:
    add sp, sp, #1440
    ldp x29, x30, [sp], #16
    finish

// env_raw(stack) maps a List[Bytes] over the environment strings, which Darwin places
// after the argument pointers. env_release_raw unmaps it.
.section .text.env_raw,"ax"
    keep 20
    stp x29, x30, [sp, #-16]!
    ldp x9, x10, [x0]
    add x19, x10, x9, lsl #3
    add x19, x19, #8
    mov x20, #0
1:  ldr x11, [x19, x20, lsl #3]
    cbz x11, 2f
    add x20, x20, #1
    b 1b
2:  lsl x1, x20, #5
    add x1, x1, #24
    mov x0, #0
    mov w2, #3                      // PROT_READ | PROT_WRITE
    mov w3, #0x1002                 // MAP_PRIVATE | MAP_ANON
    mov w4, #-1
    mov x5, #0
    bl mmap
    cmn x0, #1
    b.eq 6f
    add x11, x0, #24
    stp x11, x20, [x0]
    str x20, [x0, #16]
    add x12, x11, x20, lsl #3
3:  cbz x20, 5f
    str x12, [x11], #8
    ldr x13, [x19], #8
    mov x14, x13
4:  ldrb w15, [x14], #1
    cbnz w15, 4b
    sub x14, x14, x13
    sub x14, x14, #1
    stp x13, x14, [x12]
    str x14, [x12, #16]
    add x12, x12, #24
    sub x20, x20, #1
    b 3b
5:  ldp x29, x30, [sp], #16
    finish
6:  ldp x29, x30, [sp], #16
    mov x1, #7
    ret

.section .text.env_release_raw,"ax"
    stp x29, x30, [sp, #-16]!
    ldr x1, [x0, #8]
    lsl x1, x1, #5
    add x1, x1, #24
    bl munmap
    ldp x29, x30, [sp], #16
    finish

.section .text.wait_until,"ax"
    keep 19
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #16
    mov x19, x0
.Lsleep:
    monotonic .Lsleep_error
    subs x10, x19, x0
    b.ls .Lsleep_ok
    udiv x9, x10, x12
    msub x11, x9, x12, x10
    stp x9, x11, [sp]
    mov x0, sp
    mov x1, #0
    bl nanosleep
    cbz w0, .Lsleep_ok
    bl __error
    ldr w9, [x0]
    cmp w9, #4                      // EINTR
    b.eq .Lsleep
.Lsleep_error:
    add sp, sp, #16
    ldp x29, x30, [sp], #16
    mov x0, #0
    mov x1, #5
    ret
.Lsleep_ok:
    add sp, sp, #16
    ldp x29, x30, [sp], #16
    mov x0, #0
    finish

.section .text.pipe_send,"ax"
    keep 24
    stp x29, x30, [sp, #-16]!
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
    mov w2, #2
    bl writev
    tbnz x0, #63, .Lsend_check
.Lsent:
    str x0, [x19, #8]
    add sp, sp, #64
    ldp x29, x30, [sp], #16
    finish
.Lsend_check:
    bl __error
    ldr w24, [x0]
    cmp w24, #4                     // EINTR
    b.eq .Lsend
    cmp w24, #35                    // EAGAIN
    b.eq .Lsend
.Lsend_error:
    pipe_error 64
.Lsend_timeout:
    pipe_timeout 64

.section .text.pipe_recv,"ax"
    keep 24
    stp x29, x30, [sp, #-16]!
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
    bl read
    tbnz x0, #63, .Lrecv_check
    ldr x9, [x21, #8]
    add x9, x9, x0
    str x9, [x21, #8]
    str x0, [x19, #8]
    add sp, sp, #32
    ldp x29, x30, [sp], #16
    finish
.Lrecv_check:
    bl __error
    ldr w24, [x0]
    cmp w24, #4                     // EINTR
    b.eq .Lrecv
    cmp w24, #35                    // EAGAIN
    b.eq .Lrecv
.Lrecv_error:
    pipe_error 32
.Lno_space:
    mov x9, #1
    str x9, [x19]
    mov x9, #12
    str x9, [x19, #8]
    add sp, sp, #32
    ldp x29, x30, [sp], #16
    finish
.Lrecv_timeout:
    pipe_timeout 32

.section .text.unix_connect,"ax"
    keep 24
    stp x29, x30, [sp, #-16]!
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
    // Darwin struct sockaddr_un: sun_len (u8), sun_family (u8=1), sun_path[104].
    add w22, w11, #3
    strb w22, [sp, #64]
    mov w12, #1
    strb w12, [sp, #65]
    add x14, sp, #66
    mov x12, x10
    mov x13, x11
.Luc_copy_name:
    ldrb w16, [x12], #1
    strb w16, [x14], #1
    subs x13, x13, #1
    b.ne .Luc_copy_name
    strb wzr, [x14]
    mov w0, #1                      // AF_UNIX
    mov w1, #1                      // SOCK_STREAM
    mov w2, #0
    bl socket
    tbnz w0, #31, .Luc_errno
    mov w21, w0
    // Set FD_CLOEXEC and O_NONBLOCK via Apple variadic fcntl.
    sub sp, sp, #16
    mov x9, #1                      // FD_CLOEXEC
    str x9, [sp]
    mov w0, w21
    mov w1, #2                      // F_SETFD
    bl fcntl
    add sp, sp, #16
    tbnz w0, #31, .Luc_errno
    sub sp, sp, #16
    mov x9, #4                      // O_NONBLOCK
    str x9, [sp]
    mov w0, w21
    mov w1, #4                      // F_SETFL
    bl fcntl
    add sp, sp, #16
    tbnz w0, #31, .Luc_errno
    // Scope relative AF_UNIX connect to the held directory fd on this thread.
    ldr w0, [x20]
    bl pthread_fchdir_np
    cbnz w0, .Luc_errno
.Luc_connect:
    mov w0, w21
    add x1, sp, #64
    mov w2, w22
    bl connect
    mov w23, w0
    cbz w23, .Luc_restore_cwd
    bl __error
    ldr w24, [x0]
    cmp w24, #4                     // EINTR
    b.eq .Luc_connect
.Luc_restore_cwd:
    mov w0, #-1
    bl pthread_fchdir_np
    cbz w23, .Luc_connected
    cmp w24, #36                    // EINPROGRESS
    b.eq .Luc_wait
    cmp w24, #35                    // EAGAIN
    b.ne .Luc_have_errno
.Luc_wait:
    mov w0, w21
    await_fd 16, 4, .Luc_timeout, .Luc_have_errno
    mov w9, #4
    str w9, [sp, #24]
    str wzr, [sp, #28]
    mov w0, w21
    mov w1, #0xffff                 // SOL_SOCKET
    mov w2, #0x1007                 // SO_ERROR
    add x3, sp, #28
    add x4, sp, #24
    bl getsockopt
    cbnz w0, .Luc_errno
    ldr w24, [sp, #28]
    cbnz w24, .Luc_have_errno
.Luc_connected:
    mov w0, w21
    add x1, sp, #32
    add x2, sp, #36
    bl getpeereid
    cbnz w0, .Luc_denied
    bl geteuid
    ldr w9, [sp, #32]
    cmp w0, w9
    b.ne .Luc_denied
    sub sp, sp, #16
    str xzr, [sp]
    mov w0, w21
    mov w1, #67                     // F_DUPFD_CLOEXEC
    bl fcntl
    add sp, sp, #16
    tbnz w0, #31, .Luc_errno
    mov w0, w0
    mov x9, #0x100000000
    orr x10, x21, x9
    orr x11, x0, x9
    str x10, [x19, #8]
    str x11, [x19, #16]
    add sp, sp, #192
    ldp x29, x30, [sp], #16
    finish
.Luc_denied:
    mov w24, #13
    b .Luc_have_errno
.Luc_timeout:
    mov w24, #60                    // ETIMEDOUT
    b .Luc_have_errno
.Luc_errno:
    bl __error
    ldr w24, [x0]
.Luc_have_errno:
    tbnz x21, #63, .Luc_closed
    mov w0, w21
    bl close
.Luc_closed:
    mov x9, #1
    str x9, [x19]
    cmp w24, #13                    // EACCES
    b.eq .Luc_e_denied
    cmp w24, #1                     // EPERM
    b.eq .Luc_e_denied
    cmp w24, #2                     // ENOENT
    b.eq .Luc_e_refused
    cmp w24, #61                    // ECONNREFUSED
    b.eq .Luc_e_refused
    cmp w24, #54                    // ECONNRESET
    b.eq .Luc_e_reset
    cmp w24, #32                    // EPIPE
    b.eq .Luc_e_reset
    cmp w24, #57                    // ENOTCONN
    b.eq .Luc_e_reset
    cmp w24, #60                    // ETIMEDOUT
    b.eq .Luc_e_timeout
    mov x9, #7
    str x9, [x19, #8]
    str x24, [x19, #16]
    b .Luc_exit
.Luc_e_denied:
    str xzr, [x19, #8]
    b .Luc_exit
.Luc_e_refused:
    mov x9, #1
    str x9, [x19, #8]
    b .Luc_exit
.Luc_e_reset:
    mov x9, #4
    str x9, [x19, #8]
    b .Luc_exit
.Luc_e_timeout:
    mov x9, #5
    str x9, [x19, #8]
.Luc_exit:
    add sp, sp, #192
    ldp x29, x30, [sp], #16
    finish

.section .text.unix_shutdown_write,"ax"
    keep 21
    stp x29, x30, [sp, #-16]!
    mov x19, x1
    ldr w20, [x0]
    mov w0, w20
    mov w1, #1                      // SHUT_WR
    bl shutdown
    mov w21, #0
    cbz w0, .Lusw_close
    bl __error
    ldr w21, [x0]
.Lusw_close:
    mov w0, w20
    bl close
    cbz w21, .Lusw_ok
    mov x9, #1
    str x9, [x19]
    cmp w21, #57                    // ENOTCONN
    b.eq .Lusw_reset
    cmp w21, #32                    // EPIPE
    b.eq .Lusw_reset
    cmp w21, #54                    // ECONNRESET
    b.eq .Lusw_reset
    mov x9, #7
    str x9, [x19, #8]
    str x21, [x19, #16]
    b .Lusw_ok
.Lusw_reset:
    mov x9, #4
    str x9, [x19, #8]
.Lusw_ok:
    ldp x29, x30, [sp], #16
    finish

.section .text.static_base,"ax"
    load_static x0
    finish

.section .text.host_random,"ax"
    keep 23
    stp x29, x30, [sp, #-16]!
    mov x19, x0
    ldr x20, [x19]
    ldr x21, [x19, #16]
    mov x22, #0
.Lrand_loop:
    sub x1, x21, x22
    cmp x1, #256
    b.ls .Lrand_chunk
    mov x1, #256
.Lrand_chunk:
    mov x23, x1
    add x0, x20, x22
    bl getentropy
    cbnz w0, .Lrand_err
    add x22, x22, x23
    cmp x22, x21
    b.lo .Lrand_loop
    str x21, [x19, #8]
    mov x0, #0
    ldp x29, x30, [sp], #16
    finish
.Lrand_err:
    mov x0, #0
    mov x1, #5
    ldp x29, x30, [sp], #16
    ret

// macOS has no WSL; validate the descriptor with fstat and return 0 (false) or -errno.
.section .text.dir_windows_backed,"ax"
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #160
    cbnz x2, .Lwsl_false
    mov w0, w0
    mov x1, sp
    bl fstat
    cbz w0, .Lwsl_false
    bl __error
    ldr w9, [x0]
    neg x0, x9
    add sp, sp, #160
    ldp x29, x30, [sp], #16
    finish
.Lwsl_false:
    mov x0, #0
    add sp, sp, #160
    ldp x29, x30, [sp], #16
    finish

// installed_dir_grant(path_string, rights) opens a read-only InstalledDir grant
// beneath the running executable's verified installation root (launch.md:218-247).
// Uses _NSGetExecutablePath + openat(O_EVTONLY) + fstat + fcntl(F_GETPATH) +
// fstatat(AT_SYMLINK_NOFOLLOW) + openat(O_RESOLVE_BENEATH|O_NOFOLLOW_ANY).
// Never consults cwd, argv, or env; refuses with stderr + _exit(103) before main.
.section .text.installed_dir_grant,"ax"
    keep 25
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #24576
    // Stack layout from sp:
    //   [sp + 0..143]        st1 (144 B: st_dev @ +0 w, st_ino @ +8 x)
    //   [sp + 144..287]      st2 (144 B: st_dev @ +144 w, st_ino @ +152 x)
    //   [sp + 288..291]      u32 bufsize for _NSGetExecutablePath
    //   [sp + 304..4399]     raw_exe_buf (4096 B)
    //   [sp + 4400..5423]    exe_buf (1024 B, MAXPATHLEN from F_GETPATH)
    //   [sp + 5424..9519]    path_buf (4096 B)
    //   [sp + 9520..20479]   err_buf (10960 B)
    //   [sp + 20480..21751]  proc_regionwithpathinfo (1272 B)
    ldp x19, x20, [x0]               // x19 = path_ptr, x20 = path_len
    mov x21, x1                      // x21 = rights (READ_ONLY_DIR)
    mov x22, #0                      // x22 = root_len (0 if unavailable)
    mov w23, #-1                     // w23 = root_fd (-1 if not open)

    // Validate path: "." or /-separated non-empty components, none "." or "..", not absolute, no NUL.
    cbz x20, .Lidg_bad_path
    cmp x20, #4096
    b.hs .Lidg_bad_path
    add x11, sp, #4096
    add x11, x11, #1328              // path_buf = sp + 5424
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
    mov x12, #0
    mov x13, #0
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
    // _NSGetExecutablePath(raw_exe_buf, &bufsize)
    mov w9, #4096
    str w9, [sp, #288]
    add x0, sp, #304
    add x1, sp, #288
    bl _NSGetExecutablePath
    cbnz w0, .Lidg_no_root

    // openat(AT_FDCWD=-2, raw_exe_buf, O_EVTONLY|O_NONBLOCK|O_CLOEXEC=0x01008004, 0)
    sub sp, sp, #16
    str xzr, [sp]
    mov w0, #-2
    add x1, sp, #320                 // 304 + 16
    movz w2, #0x8004
    movk w2, #0x0100, lsl #16
    bl openat
    add sp, sp, #16
    tbnz w0, #31, .Lidg_no_root
    mov w24, w0                      // exe_fd

    // fstat(exe_fd, &st1)
    mov w0, w24
    mov x1, sp
    bl fstat
    cbnz w0, .Lidg_close_exe_fail

    // Verify opened exe_fd matches the running __TEXT vnode via
    // proc_pidinfo(getpid(), PROC_PIDREGIONPATHINFO=8, pc, &region, 1272).
    // Rejects a replaced or renamed binary at the launch path before main.
    add x9, sp, #5, lsl #12          // region = sp + 20480
    mov x10, #159                    // 159 * 8 = 1272 bytes
.Lidg_zero_region:
    str xzr, [x9], #8
    subs x10, x10, #1
    b.ne .Lidg_zero_region
    bl getpid
    mov w1, #8                       // PROC_PIDREGIONPATHINFO
.Lidg_text_anchor:
    adr x2, .Lidg_text_anchor
    mov x25, x2
    add x3, sp, #5, lsl #12
    mov w4, #1272
    bl proc_pidinfo
    cmp w0, #1272
    b.ne .Lidg_close_exe_fail
    add x9, sp, #5, lsl #12
    ldr x10, [x9, #80]               // region.address
    ldr x11, [x9, #88]               // region.size
    cmp x25, x10
    b.lo .Lidg_close_exe_fail
    sub x12, x25, x10
    cmp x12, x11
    b.hs .Lidg_close_exe_fail
    ldr w10, [x9, #96]               // vst_dev
    ldr w12, [sp]                    // st1.st_dev
    cmp w10, w12
    b.ne .Lidg_close_exe_fail
    ldr x11, [x9, #104]              // vst_ino
    ldr x13, [sp, #8]                // st1.st_ino
    cmp x11, x13
    b.ne .Lidg_close_exe_fail

    // fcntl(exe_fd, F_GETPATH=50, exe_buf) — Apple variadic arg on stack
    add x9, sp, #4096
    add x9, x9, #304                 // exe_buf = sp + 4400
    sub sp, sp, #16
    str x9, [sp]
    mov w0, w24
    mov w1, #50
    bl fcntl
    add sp, sp, #16
    tbnz w0, #31, .Lidg_close_exe_fail

    mov w0, w24
    bl close

    // Measure canonical exe_buf (MAXPATHLEN = 1024), must start with '/'.
    add x11, sp, #4096
    add x11, x11, #304               // exe_buf
    mov x12, #0
.Lidg_exe_len:
    cmp x12, #1024
    b.hs .Lidg_no_root
    ldrb w9, [x11, x12]
    cbz w9, .Lidg_exe_measured
    add x12, x12, #1
    b .Lidg_exe_len
.Lidg_exe_measured:
    cbz x12, .Lidg_no_root
    ldrb w9, [x11]
    cmp w9, #47
    b.ne .Lidg_no_root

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
    // openat(AT_FDCWD=-2, root_path, O_SEARCH|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW_ANY=0x61100000, 0)
    sub sp, sp, #16
    str xzr, [sp]
    mov w0, #-2
    movz w2, #0x6110, lsl #16
    bl openat
    add sp, sp, #16
    tbnz w0, #31, .Lidg_no_root
    mov w23, w0                      // root_fd

    // fstatat(root_fd, exe_name, &st2, AT_SYMLINK_NOFOLLOW=0x20)
    mov w0, w23
    mov x1, x24
    add x2, sp, #144
    mov w3, #32
    bl fstatat
    cbnz w0, .Lidg_no_root
    ldr w9, [sp]                     // st1.st_dev
    ldr w11, [sp, #144]              // st2.st_dev
    cmp w9, w11
    b.ne .Lidg_no_root
    ldr x10, [sp, #8]                // st1.st_ino
    ldr x12, [sp, #152]              // st2.st_ino
    cmp x10, x12
    b.ne .Lidg_no_root

    // openat(root_fd, path_buf, O_SEARCH|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW_ANY|O_RESOLVE_BENEATH=0x61101000, 0)
    add x1, sp, #4096
    add x1, x1, #1328                // path_buf
    sub sp, sp, #16
    str xzr, [sp]
    mov w0, w23
    movz w2, #0x1000
    movk w2, #0x6110, lsl #16
    bl openat
    add sp, sp, #16
    mov w24, w0
    tbnz w24, #31, .Lidg_open_err

    mov w0, w23
    bl close
    mov w23, #-1
    mov w0, w24
    orr x0, x0, x21
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish

.Lidg_close_exe_fail:
    mov w0, w24
    bl close
.Lidg_no_root:
    mov x22, #0
    mov x24, #1
    b .Lidg_refuse

.Lidg_bad_path:
    mov x22, #0
    mov x24, #0
    b .Lidg_refuse

.Lidg_open_err:
    bl __error
    ldr w9, [x0]
    cmp w9, #2                       // ENOENT
    b.eq .Lidg_err_enoent
    cmp w9, #62                      // ELOOP
    b.eq .Lidg_err_symlink
    cmp w9, #18                      // EXDEV
    b.eq .Lidg_err_symlink
    cmp w9, #107                     // ENOTCAPABLE
    b.eq .Lidg_err_symlink
    cmp w9, #20                      // ENOTDIR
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
    tbnz w23, #31, .Lidg_fmt
    mov w0, w23
    bl close
    mov w23, #-1

.Lidg_fmt:
    add x25, sp, #8192
    add x25, x25, #1328              // err_buf = sp + 9520
    mov x11, x25

    adr x12, .Lidg_prefix
    mov x13, #40
1:  ldrb w9, [x12], #1
    strb w9, [x11], #1
    subs x13, x13, #1
    b.ne 1b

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
    mov w9, #96
    strb w9, [x11], #1
    mov w9, #32
    strb w9, [x11], #1
    mov w9, #40
    strb w9, [x11], #1

    cbnz x22, .Lidg_fmt_has_root
    mov w9, #47
    strb w9, [x11], #1
    b .Lidg_fmt_join

.Lidg_fmt_has_root:
    add x12, sp, #4096
    add x12, x12, #304               // exe_buf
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
    mov w9, #41
    strb w9, [x11], #1
    mov w9, #58
    strb w9, [x11], #1
    mov w9, #32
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
    mov w9, #10
    strb w9, [x11], #1

    mov x19, x25
    sub x20, x11, x25
.Lidg_write_loop:
    cbz x20, .Lidg_exit
    mov w0, #2
    mov x1, x19
    mov x2, x20
    bl write
    tbnz x0, #63, .Lidg_write_err
    cbz x0, .Lidg_exit
    add x19, x19, x0
    sub x20, x20, x0
    b .Lidg_write_loop
.Lidg_write_err:
    bl __error
    ldr w9, [x0]
    cmp w9, #4                       // EINTR
    b.eq .Lidg_write_loop
.Lidg_exit:
    mov w0, #103
    bl _exit
    brk #0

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

// dir_entries(dir, some, path) opens a macOS directory stream via openat + fdopendir.
// Cursor block (4096 B mmap): [0]=DIR*, [8]=eof, [16]=has_buf, [24]=buf_kind,
// [32]=buf_len, [40]=pending_err, [48]=dir_fd, [64..1087]=buf_name.
.section .text.dir_entries,"ax"
    keep 22
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #4096
    mov w19, w0
    cbnz x1, .Lde_path
    mov w9, #46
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
    mov w22, #64
.Lde_again:
    // O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW | O_RESOLVE_BENEATH = 0x01101100
    sub sp, sp, #16
    str xzr, [sp]
    mov w0, w19
    add x1, sp, #16
    movz w2, #0x1100
    movk w2, #0x0110, lsl #16
    bl openat
    add sp, sp, #16
    tbnz w0, #31, .Lde_open_errno
    mov w20, w0                      // opened dir fd
    bl fdopendir
    cbz x0, .Lde_fdopendir_err
    mov x21, x0                      // DIR*
    mov x0, #0
    mov x1, #4096
    mov w2, #3                       // PROT_READ | PROT_WRITE
    mov w3, #0x1002                  // MAP_PRIVATE | MAP_ANON
    mov x4, #-1
    mov x5, #0
    bl mmap
    cmn x0, #1
    b.eq .Lde_mmap_err
    str x21, [x0]
    str x20, [x0, #48]
    b .Lde_done
.Lde_mmap_err:
    bl __error
    ldr w22, [x0]
    mov x0, x21
    bl closedir
    mov w0, w22
    normalize_errno
    neg x0, x0
    b .Lde_done
.Lde_fdopendir_err:
    bl __error
    ldr w22, [x0]
    mov w0, w20
    bl close
    mov w0, w22
    normalize_errno
    neg x0, x0
    b .Lde_done
.Lde_open_errno:
    retry_replaced_link .Lde_again, w22
    cmp w0, #20                      // ENOTDIR -> -EACCES
    b.eq .Lde_denied
    normalize_errno
    neg x0, x0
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

// entries_next(listing, buf) appends whole (kind: u8, len: u16 LE, name) records.
.section .text.entries_next,"ax"
    keep 26
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #160                 // 144 B struct stat at [sp]
    mov x19, x0                      // listing
    mov x20, x1                      // buf
    mov x21, #0                      // appended count
.Len_loop:
    ldp x9, x10, [x20, #8]           // buf.len, buf.cap
    sub x10, x10, x9
    cmp x10, #4
    b.lo .Len_end

    // Flush buffered overflow entry from a previous call first.
    ldr x9, [x19, #16]               // has_buf
    cbz x9, .Len_chk_err
    ldr x23, [x19, #32]              // buf_len
    add x12, x23, #3
    ldp x13, x14, [x20]
    ldr x15, [x20, #16]
    sub x15, x15, x14
    cmp x15, x12
    b.lo .Len_end
    ldr x26, [x19, #24]              // buf_kind
    add x25, x19, #64                // buf_name
    add x13, x13, x14
    strb w26, [x13], #1
    strb w23, [x13], #1
    lsr x15, x23, #8
    strb w15, [x13], #1
    mov x15, #0
1:  cmp x15, x23
    b.hs 2f
    ldrb w9, [x25, x15]
    strb w9, [x13, x15]
    add x15, x15, #1
    b 1b
2:  add x14, x14, x12
    str x14, [x20, #8]
    str xzr, [x19, #16]
    add x21, x21, #1
    b .Len_loop

.Len_chk_err:
    ldr x0, [x19, #40]               // pending_err
    cbz x0, .Len_chk_eof
    cbnz x21, .Len_end
    str xzr, [x19, #40]
    b .Len_done

.Len_chk_eof:
    ldr x9, [x19, #8]
    cbnz x9, .Len_end

    // Clear errno, then readdir(DIR*).
    bl __error
    str wzr, [x0]
    ldr x0, [x19]
    bl readdir
    cbnz x0, .Len_got
    bl __error
    ldr w0, [x0]
    cbz w0, .Len_exhausted
    normalize_errno
    neg x0, x0
    b .Len_failed
.Len_exhausted:
    mov x9, #1
    str x9, [x19, #8]
    b .Len_end
.Len_failed:
    cbz x21, .Len_done
    str x0, [x19, #40]
    b .Len_end

.Len_got:
    mov x22, x0                      // dirent*
    ldrh w23, [x22, #18]             // d_namlen
    ldrb w24, [x22, #20]             // d_type
    add x25, x22, #21                // d_name
    cmp x23, #2
    b.hi .Len_named
    ldrb w9, [x25]
    cmp w9, #46
    b.ne .Len_named
    cmp x23, #1
    b.eq .Len_loop
    ldrb w9, [x25, #1]
    cmp w9, #46
    b.eq .Len_loop
.Len_named:
    cbnz w24, .Len_typed
    ldr w0, [x19, #48]               // dir_fd
    mov x1, x25
    mov x2, sp
    mov w3, #32                      // AT_SYMLINK_NOFOLLOW
    bl fstatat
    cbz w0, .Len_stat_ok
    bl __error
    ldr w0, [x0]
    cmp w0, #2                       // ENOENT -> skip vanished entry
    b.eq .Len_loop
    cmp w0, #9                       // EBADF -> a closed descriptor in /dev/fd
    b.eq .Len_loop
    normalize_errno
    neg x0, x0
    b .Len_failed
.Len_stat_ok:
    ldrh w10, [sp, #4]               // st_mode
    and w10, w10, #0xf000
    mov w24, #1
    cmp w10, #0x8000
    mov w11, #8
    csel w24, w11, w24, eq
    cmp w10, #0x4000
    mov w11, #4
    csel w24, w11, w24, eq
    cmp w10, #0xa000
    mov w11, #10
    csel w24, w11, w24, eq
.Len_typed:
    mov w26, #3                      // Other
    cmp w24, #8
    csel w26, wzr, w26, eq           // File = 0
    cmp w24, #4
    mov w11, #1
    csel w26, w11, w26, eq           // Dir = 1
    cmp w24, #10
    mov w11, #2
    csel w26, w11, w26, eq           // Symlink = 2
    add x12, x23, #3
    ldp x13, x14, [x20]
    ldr x15, [x20, #16]
    sub x15, x15, x14
    cmp x15, x12
    b.lo .Len_defer
    add x13, x13, x14
    strb w26, [x13], #1
    strb w23, [x13], #1
    lsr x15, x23, #8
    strb w15, [x13], #1
    mov x15, #0
3:  cmp x15, x23
    b.hs 4f
    ldrb w9, [x25, x15]
    strb w9, [x13, x15]
    add x15, x15, #1
    b 3b
4:  add x14, x14, x12
    str x14, [x20, #8]
    add x21, x21, #1
    b .Len_loop

.Len_defer:
    mov x9, #1
    str x9, [x19, #16]
    str x26, [x19, #24]
    str x23, [x19, #32]
    add x13, x19, #64
    mov x15, #0
5:  cmp x15, x23
    b.hs .Len_end
    ldrb w9, [x25, x15]
    strb w9, [x13, x15]
    add x15, x15, #1
    b 5b

.Len_end:
    mov x0, x21
.Len_done:
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish

// entries_close(listing) closes DIR* (and its owned fd) and unmaps the 4096 B cursor block.
.section .text.entries_close,"ax"
    keep 19
    stp x29, x30, [sp, #-16]!
    mov x19, x0
    ldr x0, [x19]
    bl closedir
    mov x0, x19
    mov x1, #4096
    bl munmap
    ldp x29, x30, [sp], #16
    finish

.section .text.exec_resize,"ax"
    mov x9, #1
    mov x10, #3
    stp x9, x10, [x1]
    mov x9, #25
    str x9, [x1, #16]
    finish

.section .text.zero_extension,"ax"
    mov x0, #0
    finish

.section .text.file_zero_at,"ax"
    keep 24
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
    mov x19, x0
    mov x0, #0
    cbz x2, .Lzero_done
    mov x20, x1
    mov x21, x2
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #8192
    add x1, sp, #4095
    and x23, x1, #-4096
    mov x1, x23
    mov x9, #256
.Lzero_fill:
    stp xzr, xzr, [x1], #16
    subs x9, x9, #1
    b.ne .Lzero_fill
    mov x22, #0
.Lzero_more:
    mov w0, w19
    mov x1, x23
    mov x9, #4096
    cmp x21, x9
    csel x2, x21, x9, lo
    mov x3, x20
    bl pwrite
    tbnz x0, #63, .Lzero_error
    cbz x0, .Lzero_short
    add x22, x22, x0
    tbz x19, #35, .Lzero_next
    cmp x0, #4096
    b.ne .Lzero_short
.Lzero_next:
    add x20, x20, x0
    subs x21, x21, x0
    b.ne .Lzero_more
    mov x0, #0
.Lzero_release:
    add sp, sp, #8192
    durable_sync
    ldp x29, x30, [sp], #16
.Lzero_done:
    finish
.Lzero_error:
    bl __error
    ldr w0, [x0]
    cmp w0, #4
    b.eq .Lzero_more
    tbz x19, #35, .Lzero_errno
    cmp w0, #35
    b.eq .Lzero_more
.Lzero_errno:
    normalize_errno
    neg x0, x0
    b .Lzero_release
.Lzero_short:
    mov x0, #-5
    b .Lzero_release
.Lzero_invalid:
    mov x0, #-22
    finish
.Lzero_range:
    mov x0, #-27
    finish
.Lzero_denied:
    mov x0, #-13
    finish

// file_write_behind(handle, at, len) checks the handle and range. macOS has no call that starts
// writeback of a range, and file_sync reports every error.
.section .text.file_write_behind,"ax"
    tbz x0, #33, .Lbehind_denied
    adds x9, x1, x2
    b.cs .Lbehind_range
    b.mi .Lbehind_range
    mov x0, #0
    finish
.Lbehind_range:
    mov x0, #-27
    finish
.Lbehind_denied:
    mov x0, #-13
    finish

// The grant pool is followed by offsets of its pointer fields. Rebase
// only those fields against this image's region before sealing it.
// An Exec start also requires the approval as argv[1]. It then sets mask bit
// 13 and stores the loader's operation table. The refusal text's address and
// length precede the binding, and `--hirsel-exec=` precedes its request.
.macro scoped_entry exec
    brk #2
    add x16, x16, #0
    tbnz w0, #31, .Lscope_bad\@
    cbz x1, .Lscope_bad\@
    mov w0, w0
    mov x19, x16
    load_static x22
    add x20, x22, #0x300, lsl #12
    stp x0, x1, [x20]
    sub x20, x20, #4096
    ldr x9, [x19], #8
    sub x21, x20, x9
1:  cmp x20, x21
    b.eq 2f
    ldp w9, w10, [x19], #8
    stp x9, x10, [x20, #-16]!
    str x19, [x20, #-8]!
    add x19, x19, x9
    add x19, x19, #7
    and x19, x19, #-8
    b 1b
2:  ldr x10, .Lscope_size\@
    mov x11, x22
3:  ldr x9, [x19], #8
    str x9, [x11], #8
    subs x10, x10, #8
    b.ne 3b
    ldr x10, [x19], #8
    sub x11, x22, #0x100, lsl #12
4:  cbz x10, 5f
    ldr x12, [x19], #8
    ldr x13, [x22, x12]
    add x13, x13, x11
    str x13, [x22, x12]
    sub x10, x10, #1
    b 4b
5:  str x19, [x22, #144] // OsConfig.sources
    ldr x9, [x22, #16]
    cbz x9, .Largs_done\@
    add x9, x22, #0x300, lsl #12
    ldp x10, x11, [x9]
    cbz x10, .Largs_empty\@
    sub x10, x10, #1
.Largs_empty\@:
    str x10, [x22, #16]
.Largs_next\@:
    cbz x10, .Largs_ready\@
    ldr x12, [x11, x10, lsl #3]
    mov x13, #0
.Largs_length\@:
    ldrb w14, [x12, x13]
    cbz w14, .Largs_push\@
    add x13, x13, #1
    b .Largs_length\@
.Largs_push\@:
    stp x12, x13, [sp, #-16]!
    sub x10, x10, #1
    b .Largs_next\@
.Largs_ready\@:
    mov x9, sp
    str x9, [x22, #8]
.Largs_done\@:
.if \exec
    add x9, x22, #0x300, lsl #12
    ldp x10, x11, [x9]
    ldr x12, [x22, #176]
    cmp x10, #2
    b.lo .Lexec_refused\@
    ldr x10, [x11, #8]
    ldr x11, [x12]
    sub x11, x11, #14
1:  ldrb w13, [x10], #1
    ldrb w14, [x11], #1
    cmp w13, w14
    b.ne .Lexec_refused\@
    cbnz w13, 1b
    adrp x9, __hirsel_atom_exec_binding
    add x9, x9, :lo12:__hirsel_atom_exec_binding
    ldr x9, [x9]
    str x9, [x22, #192]
    ldr x9, [x22, #40]
    orr x9, x9, #0x2000
    str x9, [x22, #40]
.endif
    mov x0, x22
    mov x1, #0x300000
    mov w2, #1
    bl mprotect
    cbnz w0, .Lscope_bad\@
    mov x0, x22
    add x1, x22, #320
    adr x2, .Lscope_root\@
    brk #1
    ldr x16, [x16]
    blr x16
    and w0, w0, #255
    bl _exit
.if \exec
    b .Lscope_bad\@
.Lexec_refused\@:
    ldp x1, x2, [x12, #-16]
    mov w0, #2
    bl write
.endif
.Lscope_bad\@:
    mov w0, #103
    bl _exit
    brk #0
.Lscope_root\@:
    stp x29, x30, [sp, #-96]!
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    mov x28, x0
    load_state x0
    ldr x9, .Lscope_tasks\@
    cbz x9, 6f
    ldr x9, [x1, #24]
    ldr x1, [x9]
6:  str x2, [sp, #-16]!
    bl __hirsel_entry
    ldr x9, [sp], #16
    cbnz x1, 7f
    cbz x0, 7f
    mov w10, #2
    strb w10, [x9]
    strb w2, [x9, #1]
7:
    mov w0, wzr
    cbz x1, .Ldone_scope\@
    lsr x2, x1, #8
    and w9, w1, #255
    cmp w9, #255
    b.eq .Lfailed_scope\@
    mov w1, #0
    cmp w9, #1
    b.eq .Lraise_scope\@
    mov w1, #2
    cmp w9, #8
    b.eq .Lraise_scope\@
    mov w1, #1
    cmp w9, #3
    b.eq .Lraise_scope\@
    mov w1, #3
.Lraise_scope\@:
    mov x0, x28
    brk #1
    ldr x16, [x16]
    blr x16
.Lfailed_scope\@:
    mov w0, #1
.Ldone_scope\@:
    ldp x27, x28, [sp, #80]
    ldp x25, x26, [sp, #64]
    ldp x23, x24, [sp, #48]
    ldp x21, x22, [sp, #32]
    ldp x19, x20, [sp, #16]
    ldp x29, x30, [sp], #96
    ret
.Lscope_size\@:
    .quad 0
.Lscope_tasks\@:
    .quad 0
.endm

.section .text.scoped_start,"ax"
    scoped_entry 0

.section .text.scoped_exec_start,"ax"
    scoped_entry 1

.macro create_error
    bl __error
    ldr w0, [x0]
    normalize_errno
    neg x0, x0
.endm

// openat(w0, x1) for a directory descriptor: O_SEARCH | O_CLOEXEC and \extra.
.macro create_open extra=0
    sub sp, sp, #16
    str xzr, [sp]
    movz w2, #0x4110, lsl #16
    .if \extra
    orr w2, w2, #\extra
    .endif
    bl openat
    add sp, sp, #16
    tbnz w0, #31, .Lopen_error\@
    mov w0, w0
    b .Lopen_done\@
.Lopen_error\@:
    create_error
.Lopen_done\@:
.endm

// dir_create(path) creates the missing end of a writable grant and opens it. The nearest
// existing ancestor opens as named. Below it each component is made with mode 0700 and opened
// relative to its parent, so none may be a symlink or "..". A failure returns its errno.
.section .text.dir_create,"ax"
    keep 25
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #4096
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
    mov w0, #-2                       // AT_FDCWD
    mov x1, x19
    create_open
    strb w23, [x21]
    cmn x0, #2
    b.eq .Lcreate_back
    b .Lcreate_opened
.Lcreate_here:
    mov w9, #46
    str x9, [sp, #4096]
    mov w0, #-2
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
    mov w0, w22
    mov x1, x21
    mov w2, #448
    bl mkdirat
    cbz w0, .Lcreate_enter
    create_error
    mov x25, x0
    cmn x0, #17
    b.ne .Lcreate_close
.Lcreate_enter:
    mov w0, w22
    mov x1, x21
    create_open 0x100                 // O_NOFOLLOW
    mov x25, x0
.Lcreate_close:
    mov w0, w22
    bl close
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
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish

// dir_overlaps(dir, root, up) compares two open directories, the second one climbed `up`
// levels first. It returns 1 when one is the other or lies above it, 0 when neither does, or an
// errno. Each step up is found by identity, so no link or name decides.
.macro up_stat fd, count
    mov x9, \count
    cmp x9, #341
    b.hs .Loverlap_deep
    add x1, sp, #144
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
    mov w0, \fd
    mov x2, sp
    mov w3, #0
    bl fstatat
    cbnz w0, .Loverlap_errno
.endm
.section .text.dir_overlaps,"ax"
    keep 25
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #1200
    mov x19, x0
    mov x20, x1
    mov x21, x2
    mov x22, #0
    mov x23, #0
.Loverlap_pass:
    up_stat w20, x21
    ldr w24, [sp]                    // device
    ldr x25, [sp, #8]                // inode
    mov x9, #-1
    str x9, [sp, #1184]
.Loverlap_step:
    up_stat w19, x22
    ldr w9, [sp]
    ldr x10, [sp, #8]
    cmp x9, x24
    ccmp x10, x25, #0, eq
    b.eq .Loverlap_found
    ldr x12, [sp, #1184]
    ldr x13, [sp, #1192]
    cmp x9, x12
    ccmp x10, x13, #0, eq
    b.eq .Loverlap_top
    str x9, [sp, #1184]
    str x10, [sp, #1192]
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
.Loverlap_errno:
    create_error
.Loverlap_done:
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish

// dir_create_private(dir, path) and dir_create_readonly(dir, path) atomically create a
// write-only handle beneath a writable Dir. The one openat sets the final mode, subject to
// umask, and O_EXCL refuses any existing name, a link included.
.macro create_beneath mode
    keep 20
    tbnz x0, #32, .Lcb_denied\@
    ldp x4, x5, [x1]
    cmp x5, #4096
    b.hs .Lcb_long\@
    stp x29, x30, [sp, #-16]!
    mov x29, sp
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
    mov w19, w0
    mov w20, #64
    mov x9, #\mode
    str x9, [sp, #-16]!
.Lcb_again\@:
    mov w0, w19
    add x1, sp, #16
    movz w2, #0x1b01                // O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_RESOLVE_BENEATH
    movk w2, #0x0100, lsl #16       // O_CLOEXEC
    bl openat
    tbnz w0, #31, .Lcb_errno\@
    mov w0, w0
    orr x0, x0, #0x200000000
.Lcb_done\@:
    mov sp, x29
    ldp x29, x30, [sp], #16
    finish
.Lcb_errno\@:
    retry_replaced_link .Lcb_again\@, w20
    normalize_errno
    neg x0, x0
    b .Lcb_done\@
5:  mov x0, #-13
    b .Lcb_done\@
.Lcb_denied\@:
    mov x0, #-13
    finish
.Lcb_long\@:
    mov x0, #-36
    finish
.endm

.section .text.dir_create_private,"ax"
    create_beneath 384              // 0600

.section .text.dir_create_readonly,"ax"
    create_beneath 292              // 0444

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
    stp x29, x30, [sp, #-48]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    stp x21, x0, [sp, #32]
    ldp x9, x10, [x0]
    add x9, x10, x9, lsl #3
    add x9, x9, #8
    mov x10, x9
    mov x19, #0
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
2:  cbnz x19, .Lpoints_env
    mov x19, x14
    b .Lpoints_env
.Lpoints_rest:
    cbz x19, .Lpoints_enter
    str xzr, [x10]
    bl issetugid
    cbnz w0, .Lpoints_enter
    mov x9, #384
    str x9, [sp, #-16]!
    mov w0, #-2                     // AT_FDCWD
    mov x1, x19
    mov w2, #0x309
    movk w2, #0x100, lsl #16        // O_WRONLY | O_APPEND | O_CREAT | O_NOFOLLOW | O_CLOEXEC
    bl openat
    add sp, sp, #16
    adr x20, .Lpoints_open
    cmp w0, #3
    b.lt .Lpoints_refuse
    mov w21, w0
    mov x0, #0
    mov x1, #16384
    mov w2, #3
    mov w3, #0x1002
    mov w4, #-1
    mov x5, #0
    bl mmap
    adr x20, .Lpoints_map
    cmn x0, #1
    b.eq .Lpoints_refuse
    adr x1, .Lpoints_record
    ldp x2, x3, [x1]
    str x2, [x0]
    mov x4, #16384
    stp x3, x4, [x0, #16]
    str x21, [x0, #POINT_FD]
    mov x1, #CACHE_LIMIT
    str x1, [x0, #POINT_KEPT_LIMIT]
    load_state x1
    str x0, [x1, #POINTS]
.Lpoints_enter:
    ldp x21, x0, [sp, #32]
    ldp x19, x20, [sp, #16]
    bl __hirsel_entry
    ldp x29, x30, [sp], #48
    ret
    // A path byte outside printable ASCII shows as a question mark.
.Lpoints_refuse:
    mov x9, x19
    mov w10, #63
1:  ldrb w13, [x9]
    cbz w13, 2f
    sub w13, w13, #32
    cmp w13, #95
    b.lo 3f
    strb w10, [x9]
3:  add x9, x9, #1
    b 1b
2:  sub x9, x9, x19
    sub sp, sp, #48
    adr x13, .Lpoints_before
    mov x14, #35
    stp x13, x14, [sp]
    stp x19, x9, [sp, #16]
    mov x14, #19
    stp x20, x14, [sp, #32]
    mov w0, #2
    mov x1, sp
    mov w2, #3
    bl writev
    mov w0, #103
    bl _exit
    brk #0
    .balign 8, 0
.Lpoints_record:
    .quad 0x504d4c4553524948, 0x300000002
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
    load_state x4
    ldr x5, [x4, #FREED]
    give_back times=0
    mov x0, #0
    finish

// memory_point(words): the name's bytes and length, then the count.
.section .text.memory_point,"ax"
    keep 20
    stp x29, x30, [sp, #-16]!
    load_state x9
    ldr x19, [x9, #POINTS]
    cbz x19, .Lpoint_done
    ldp x1, x2, [x0]
    ldr x3, [x0, #16]
    str x3, [x19, #POINT_COUNT]
    add x3, x19, #(POINT_NAME + 8)
    stp xzr, xzr, [x3]
    stp xzr, xzr, [x3, #16]
    stp xzr, xzr, [x3, #32]
    stp xzr, xzr, [x3, #48]
    mov x4, #64
    cmp x2, x4
    csel x2, x2, x4, lo
    str x2, [x19, #POINT_NAME]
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
    stp x1, x2, [x19, #POINT_COUNTER]
    ldp x1, x2, [x9]
    sub x1, x2, x1
    ldr x2, [x9, #(CACHE + 8)]
    stp x1, x2, [x19, #POINT_REST]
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
    stp x1, x2, [x19, #POINT_FREE]
    // PROC_PIDTASKINFO, whose second word is the resident bytes.
    sub sp, sp, #96
    bl getpid
    mov w1, #4
    mov x2, #0
    mov x3, sp
    mov w4, #96
    bl proc_pidinfo
    ldr x1, [sp, #8]
    add sp, sp, #96
    cmp w0, #96
    mov x2, #8
    csel x2, x2, xzr, eq
    stp x2, x1, [x19, #POINT_RESIDENT]
    ldr x3, [x19, #POINT_CACHES]
    lsl x3, x3, #6
    add x20, x3, #(POINT_ROWS + 8)
    str x20, [x19, #8]
    ldr x4, [x19]
    add x3, x19, x3
    str x4, [x3, #POINT_ROWS]
    // A failed write leaves a gap in the sequence, which the reader names.
8:  ldr x1, [x19, #8]
    sub x1, x1, x20
    add x1, x1, x19
    mov x2, x20
    ldr x0, [x19, #POINT_FD]
    bl write
    tbnz x0, #63, 0f
    cbz x0, 9f
    subs x20, x20, x0
    b.ne 8b
    b 9f
0:  bl __error
    ldr w0, [x0]
    cmp w0, #4
    b.eq 8b
9:  ldr x1, [x19, #POINT_SEQUENCE]
    add x1, x1, #1
    str x1, [x19, #POINT_SEQUENCE]
.Lpoint_done:
    ldp x29, x30, [sp], #16
    mov x0, #0
    mov x2, #0
    finish

// memory_cache(words): the name's bytes and length, the bytes held, whether there is a cap
// and the cap. A row is the first 32 bytes of the name, their length and those three words.
.section .text.memory_cache,"ax"
    load_state x9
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
