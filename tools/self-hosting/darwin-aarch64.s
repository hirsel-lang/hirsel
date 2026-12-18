// Direct AArch64 macOS 26 runtime members using checked libSystem imports only.
// Direct arguments x0..x5, results x0 and x2, status x1. x28 is the budget.
// Never emit raw svc instructions or touch x18 (Darwin platform register).
// Static headers and grants live in the image-relative 16 KiB-aligned __DATA,__bss
// zerofill region __hirsel_region[0..0x300000) (sealed PROT_READ before entry), and
// writable runtime state lives at __hirsel_region[0x300000..0x310000).
.arch armv8-a+crypto

.macro load_static reg
    adrp \reg, __hirsel_region
    add \reg, \reg, :lo12:__hirsel_region
.endm

.macro load_state reg
    load_static \reg
    add \reg, \reg, #0x300, lsl #12
.endm

.macro finish
    mov x1, #0
    ret
.endm

.macro capacity
    mov x1, #7
    ret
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
.endm

.section .text.start,"ax"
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
    and x10, x20, #0x3ffffffffffffff8
    add x12, x9, x10
    cbz x10, .Lseed
1:  ldr x13, [x19], #8
    str x13, [x11], #8
    subs x10, x10, #8
    b.ne 1b
    mov x11, x9
2:  cmp x11, x12
    b.hs .Lseed
    ldr x13, [x11]
    add x13, x13, x9
    str x13, [x11]
    ldr x14, [x11, #8]
    add x14, x14, #32               // 24-byte header + NUL + 7-byte pad
    and x14, x14, #-8
    add x11, x11, x14
    b 2b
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
    mov x0, x25
    mov x28, #-1
    bl __hirsel_entry
    cbnz x1, .Luncaught
    ldr x9, .Lconfig
    tbz x9, #0, .Lexit
    cmp x0, #0
    csel x0, xzr, x2, eq
.Lexit:
    bl _exit
    brk #0
.Lrefused:
    mov w0, #103
    b .Lexit
.Luncaught:
    lsr x21, x1, #8
    and x10, x1, #255
    mov x22, #0
    cmp x10, #6
    b.ne .Lcause
    load_state x22
    add x22, x22, #2048             // native.ASSERTION
.Lcause:
    adr x23, .Lcauses
1:  ldrb w24, [x23], #1
    subs x10, x10, #1
    b.eq .Lreport
    add x23, x23, x24
    b 1b
.Lreport:
    mov w0, #2
    mov x1, x23
    mov x2, x24
    bl write
    tbnz x0, #63, .Lreport_err
    cbz x0, .Lfailed
    add x23, x23, x0
    subs x24, x24, x0
    b.ne .Lreport
    cbz x21, .Ldetail
    ldr w24, [x21]
    add x23, x21, #4
    mov x21, #0
    cbz x22, .Lreport
    sub x24, x24, #1
    b .Lreport
.Lreport_err:
    bl __error
    ldr w9, [x0]
    cmp w9, #4                      // EINTR
    b.eq .Lreport
    b .Lfailed
.Ldetail:
    cbz x22, .Lfailed
    ldr x24, [x22]
    add x23, x22, #96
    sub x23, x23, x24
    mov x22, #0
    b .Lreport
.Lfailed:
    mov w0, #101
    b .Lexit
.Lcauses:
    .ascii "\010Overflow\011OutOfTime\006Bounds\006Unwrap\004Fail\016Fail(\"assert\")\010Capacity\010Division"
    .balign 8, 0
.Lconfig:
    // Aligned grant byte count, program/seed in bits 0..1.
    .quad 0

// x0 = payload size, x1 = logical charge for maps. x19..x27 and x29/x30 survive.
.macro allocate denied, charge=x6
    adds x6, x0, #15
    b.cs \denied
    and x6, x6, #-16
    mov x7, \charge
    load_state x9
    ldr x10, [x9, #24]
    adds x10, x10, x7
    b.cs \denied
    mov x11, x6
    lsr x12, x6, #4
    cmp x6, #2048
    b.ls .Lclass\@
    mov x11, #4096
    mov x12, #129
.Ldouble\@:
    cmp x11, x6
    b.hs .Lclass\@
    adds x11, x11, x11
    b.cs \denied
    add x12, x12, #1
    b .Ldouble\@
.Lclass\@:
    add x13, x9, x12, lsl #3
    ldr x0, [x13, #64]
    cbz x0, .Lbump\@
    ldr x14, [x0, #8]
    str x14, [x13, #64]
    add x13, x0, #16
    mov x14, x6
    cbz x14, .Lcommit\@
.Lclear\@:
    stp xzr, xzr, [x13], #16
    subs x14, x14, #16
    b.ne .Lclear\@
    b .Lcommit\@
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
    str x1, [sp, #64]
    mov x0, #0
    mov w2, #3                      // PROT_READ | PROT_WRITE
    mov w3, #0x1002                 // MAP_PRIVATE | MAP_ANON
    mov x4, #-1
    mov x5, #0
    bl mmap
    ldr x1, [sp, #64]
    ldp x12, x14, [sp, #48]
    ldp x10, x11, [sp, #32]
    ldp x7, x9, [sp, #16]
    ldp x29, x30, [sp], #80
    cmn x0, #1                      // MAP_FAILED
    b.eq \denied
    add x13, x0, x1
    str x13, [x9, #8]
    add x15, x0, x14
.Lfit\@:
    str x15, [x9]
.Lcommit\@:
    ldr x13, [x9, #40]
    orr x12, x12, x13
    stp x12, x7, [x0], #16
    str x10, [x9, #24]
.endm

// Refund to the nearest still-open payer at or before the block's epoch.
.macro release
    cbz x0, .Ldone\@
    sub x0, x0, #16
    ldp x2, x3, [x0]
    load_state x4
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
    and x2, x2, #255
    add x4, x4, x2, lsl #3
    ldr x3, [x4, #64]
    stp x2, x3, [x0]
    str x0, [x4, #64]
.Ldone\@:
.endm

.section .text.list_new,"ax"
    mov x0, #24
    allocate 9f, xzr
    finish
9:  capacity

.section .text.map_alloc,"ax"
    allocate 9f, x1
    finish
9:  capacity

.section .text.free,"ax"
    release
    mov x0, #0
    finish

.section .text.free_list,"ax"
    cbz x0, 1f
    mov x19, x0
    ldr x0, [x0]
    release
    mov x0, x19
    release
1:  mov x0, #0
    finish

.section .text.list_reserve,"ax"
    mov x19, x0
    ldp x5, x6, [x0, #8]
    adds x20, x5, x2
    b.cs 9f
    mul x21, x5, x1
    cmp x20, x6
    b.ls 3f
    adds x22, x6, x6
    b.cs 9f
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
    allocate 9f, x5
    mov x23, x0
    ldr x0, [x19]
    mov x1, #0
    cbz x21, 2f
1:  ldrb w2, [x0, x1]
    strb w2, [x23, x1]
    add x1, x1, #1
    cmp x1, x21
    b.lo 1b
2:  release
    str x23, [x19]
    str x22, [x19, #16]
3:  str x20, [x19, #8]
    ldr x0, [x19]
    add x0, x0, x21
    finish
9:  capacity

.section .text.arg_text,"ax"
    // x0 points to [argc, argv] saved by Darwin start.
    ldr x2, [x0]
    adds x1, x1, #1
    b.cs 4f
    cmp x1, x2
    b.hs 4f
    ldr x0, [x0, #8]
    ldr x19, [x0, x1, lsl #3]
    cbz x19, 4f
    mov x20, #0
1:  ldrb w3, [x19, x20]
    cbz w3, 2f
    add x20, x20, #1
    b 1b
2:  mov x0, #24
    allocate 9f
    mov x21, x0
    mov x0, x20
    allocate 8f
    stp x0, x20, [x21]
    str x20, [x21, #16]
    mov x1, #0
    cbz x20, 5f
3:  ldrb w2, [x19, x1]
    strb w2, [x0, x1]
    add x1, x1, #1
    cmp x1, x20
    b.lo 3b
5:  mov x0, x21
    finish
4:  mov x0, #0
    finish
8:  mov x0, x21
    release
9:  capacity

.section .text.sha256,"ax"
    sub sp, sp, #80
    str x30, [sp, #72]
    ldp x19, x20, [x0]
    adds x21, x20, #72
    b.cs 9f
    and x21, x21, #-64
    adds x0, x21, #32
    b.cs 9f
    allocate 9f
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
    mov x0, #32
    allocate 8f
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
    capacity
.Linitial:
    .word 0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19

.macro write_all
    stp x29, x30, [sp, #-16]!
    ldp x20, x21, [x1]
    mov x22, #0
    mov x0, #0
    cbz x21, 3f
1:  mov w0, w19
    mov x1, x20
    mov x2, x21
    bl write
    tbnz x0, #63, 4f
    cbz x0, 2f
    add x22, x22, x0
    add x20, x20, x0
    subs x21, x21, x0
    b.ne 1b
    mov x0, #0
    b 3f
4:  bl __error
    ldr w0, [x0]
    cmp w0, #4                      // EINTR
    b.eq 1b
    normalize_errno
    neg x0, x0
    b 3f
2:  mov x0, #-5
3:  mov x2, x22
    ldp x29, x30, [sp], #16
    finish
.endm

.section .text.write_bytes,"ax"
    mov w19, w1
    mov x1, x0
    write_all

.section .text.file_write,"ax"
    tbz x0, #33, 5f
    mov w19, w0
    write_all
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
    mov x1, x0
    mov w19, #0
    read_spare 0

.section .text.file_read,"ax"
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

.section .text.file_stat,"ax"
    stp x29, x30, [sp, #-16]!
    mov w0, w0
    mov x19, x1
    bl fstat
    cbnz w0, 1f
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
    mov x0, #0
    b 2f
1:  bl __error
    ldr w0, [x0]
    normalize_errno
    neg x0, x0
2:  ldp x29, x30, [sp], #16
    finish

.section .text.dir_grant,"ax"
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
    b.hi .Ldg_refuse
    ldrb w9, [x20, #14]
    cmp x23, #1
    b.eq .Ldg_parse
    cmp w9, #48                     // forbid leading zero on multi-digit fd
    b.eq .Ldg_refuse
.Ldg_parse:
    mov w22, #0
    mov x10, #0
    mov w11, #10
1:  add x12, x10, #14
    ldrb w9, [x20, x12]
    sub w9, w9, #48
    cmp w9, #9
    b.hi .Ldg_refuse
    madd w22, w22, w11, w9
    add x10, x10, #1
    cmp x10, x23
    b.lo 1b
    // Verify inherited fd is a live directory and dup with CLOEXEC.
    sub sp, sp, #144
    mov w0, w22
    mov x1, sp
    bl fstat
    cbnz w0, .Ldg_refuse
    ldrh w9, [sp, #4]
    add sp, sp, #144
    and w9, w9, #0xf000
    cmp w9, #0x4000                 // S_IFDIR
    b.ne .Ldg_refuse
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
.Ldg_refuse:
    mov w0, #103
    bl _exit
    brk #0

.section .text.dir_open,"ax"
    stp x29, x30, [sp, #-16]!
    mov w19, w0
    mov x20, x2
    and x21, x0, #0x100000000
    movz w22, #0x2100, lsl #16      // O_CLOEXEC | O_NOFOLLOW_ANY
    mov x23, #0
    cbz x20, .Ldo_path
    cmp x20, #8
    b.eq .Ldo_dir
    cmp x20, #9
    b.eq .Ldo_meta
    cbnz x21, .Ldo_denied
    mov x23, #438                   // 0666
    cmp x20, #1
    b.eq .Ldo_write
    cmp x20, #2
    b.eq .Ldo_append
    cmp x20, #3
    b.eq .Ldo_excl
    cmp x20, #4
    b.eq .Ldo_both
    cmp x20, #5
    b.ne .Ldo_unsupported
    orr w22, w22, #0x80             // O_SYNC
.Ldo_write:
    add w22, w22, #0x601            // O_WRONLY | O_CREAT | O_TRUNC
    b .Ldo_path
.Ldo_append:
    add w22, w22, #0x209            // O_WRONLY | O_CREAT | O_APPEND
    b .Ldo_path
.Ldo_excl:
    add w22, w22, #0xa01            // O_WRONLY | O_CREAT | O_EXCL
    b .Ldo_path
.Ldo_both:
    add w22, w22, #0x202            // O_RDWR | O_CREAT
    b .Ldo_path
.Ldo_dir:
    movz w22, #0x6110, lsl #16      // O_SEARCH | O_CLOEXEC | O_NOFOLLOW_ANY
    b .Ldo_path
.Ldo_meta:
    movz w22, #0x8000               // O_EVTONLY
    movk w22, #0x0120, lsl #16      // | O_SYMLINK | O_CLOEXEC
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
    sub sp, sp, #16
    str x23, [sp]
    mov w0, w19
    add x1, sp, #16
    mov w2, w22
    bl openat
    add sp, sp, #16
    add sp, sp, #4096
    tbnz w0, #31, .Ldo_errno
    mov w0, w0
    cmp x20, #8
    b.eq .Ldo_rights
    cmp x20, #9
    b.eq .Ldo_done
    mov x21, #0x100000000
    cbz x20, .Ldo_rights
    mov x21, #0x200000000
    cmp x20, #4
    b.ne .Ldo_rights
    orr x21, x21, #0x100000000
.Ldo_rights:
    orr x0, x0, x21
.Ldo_done:
    ldp x29, x30, [sp], #16
    finish
.Ldo_errno:
    bl __error
    ldr w0, [x0]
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
.Ldo_unsupported:
    mov x0, #-95
    b .Ldo_done

// Monotonic nanoseconds into x0 using 16 bytes at [sp], leaving 1e9 in x12.
.macro monotonic error
    mov w0, #6                      // CLOCK_MONOTONIC
    mov x1, sp
    bl clock_gettime
    cbnz w0, \error
    ldp x0, x1, [sp]
    movz x12, #0xca00
    movk x12, #0x3b9a, lsl #16
    madd x0, x0, x12, x1
.endm

// x20 points to the request; w0 holds the fd; [sp, #0..#23] holds timespec + pollfd.
// On error, jumps to \error with positive Darwin errno in w24.
.macro await_fd offset, events, timeout, error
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
    bl poll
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

.section .text.mono_ns,"ax"
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #16
    monotonic .Lclock_error
    add sp, sp, #16
    ldp x29, x30, [sp], #16
    finish
.Lclock_error:
    add sp, sp, #16
    ldp x29, x30, [sp], #16
    mov x0, #0
    mov x1, #5
    ret

.section .text.wait_until,"ax"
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
