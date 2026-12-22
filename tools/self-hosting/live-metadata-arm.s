// Private native member for the authenticated untaped shell only.
// x0 = read-only handle, x1 = four result words, x2 = borrowed Bytes
// header (directory) or null (file). On failure publish nothing.
// Darwin references are fixed Call26 sites for the checked Mach-O writer.
.text
.globl live_metadata
.hidden live_metadata
.type live_metadata, %function
live_metadata:
    lsr x9, x0, #32
    cmp x9, #1
    b.ne .Ldenied
    cbz x2, .Linspect
    ldp x9, x10, [x2, #8]
    cbnz x9, .Ldenied
    cmp x10, #4096
    b.lo .Lshort
    ldr x9, [x2]
    cbz x9, .Ldenied
.Linspect:
    stp x29, x30, [sp, #-64]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    mov x19, x1
    mov x20, x2
    mov w21, w0
    // Two stat records plus space for open_how or the Darwin vararg.
    sub sp, sp, #320
    add x22, sp, #32
.ifdef DARWIN
    sub sp, sp, #1024
.else
    sub sp, sp, #4096
.endif
    mov w0, w21
    mov x1, x22
.ifdef DARWIN
    bl fstat
    cbnz w0, .Lerrno
    ldrh w9, [x22, #4]
    ldrh w10, [x22, #6]
.else
    mov x8, #80                     // fstat
    svc #0
    cbnz x0, .Lreturn
    ldp w9, w10, [x22, #16]
.endif
    and w9, w9, #0xf000
    cbnz x20, .Ldir
    cmp w9, #0x8000
    b.ne .Lkind
    b .Lcommit
.Ldir:
    cmp w9, #0x4000
    b.ne .Lkind
    cbz w10, .Lstale
.ifdef DARWIN
    // Apple arm64 passes variadic arguments on the stack. Keep the
    // pathname above the outgoing slot, in a MAXPATHLEN scratch buffer.
    sub sp, sp, #16
    add x9, sp, #16
    str x9, [sp]
    mov w0, w21
    mov w1, #50                     // F_GETPATH
    bl fcntl
    add sp, sp, #16
    tbnz w0, #31, .Lerrno
    mov x23, #0
.Lscan:
    ldrb w9, [sp, x23]
    cbz w9, .Labsolute
    add x23, x23, #1
    cmp x23, #1024
    b.lo .Lscan
    b .Llong
.else
    // Format only the borrowed descriptor, ending inside stat scratch.
    add x1, x22, #208
    strb wzr, [x1]
    mov w9, #10
.Ldigit:
    udiv w10, w21, w9
    msub w11, w10, w9, w21
    add w11, w11, #48
    strb w11, [x1, #-1]!
    mov w21, w10
    cbnz w21, .Ldigit
    sub x1, x1, #14
    mov x9, #0x702f
    movk x9, #0x6f72, lsl #16
    movk x9, #0x2f63, lsl #32
    movk x9, #0x6573, lsl #48
    str x9, [x1]                    // /proc/se
    mov w9, #0x666c
    movk w9, #0x662f, lsl #16
    str w9, [x1, #8]                // lf/f
    mov w9, #0x2f64
    strh w9, [x1, #12]              // d/
    mov x0, #-100
    mov x2, sp
    mov x3, #4096
    mov x8, #78                     // readlinkat
    svc #0
    tbnz x0, #63, .Lreturn
    cmp x0, #4096
    b.hs .Llong
    mov x23, x0
    strb wzr, [sp, x23]
.endif
.Labsolute:
    cbz x23, .Lstale
    ldrb w9, [sp]
    cmp w9, #47
    b.ne .Lstale
    cmp x23, #1
    b.eq .Lreopen
    sub x9, x23, #1
    ldrb w9, [sp, x9]
    cmp w9, #47
    b.eq .Lstale
.Lreopen:
    // Revalidate the kernel spelling without following symlinks.
    mov x1, sp
.ifdef DARWIN
    mov w0, #-2                     // AT_FDCWD
    mov w2, #0x61100000             // O_SEARCH | O_CLOEXEC | O_NOFOLLOW_ANY
    bl openat
    tbnz w0, #31, .Lerrno
    mov w21, w0
    add x1, x22, #144
    bl fstat
    mov w24, #0
    cbz w0, .Lclose
    bl __error
    ldr w24, [x0]
.Lclose:
    mov w0, w21
    bl close
    cbnz w24, .Lsaved
    ldr w9, [x22, #144]
    ldr w10, [x22]
.else
    mov x0, #-100
    sub x2, x22, #32
    mov x9, #0x280000
    orr x9, x9, #0x4000             // O_PATH | O_CLOEXEC | O_DIRECTORY
    stp x9, xzr, [x2]
    mov x9, #4                      // RESOLVE_NO_SYMLINKS
    str x9, [x2, #16]
    mov x3, #24
    mov x8, #437                    // openat2
    svc #0
    tbnz x0, #63, .Lreturn
    mov x21, x0
    add x1, x22, #144
    mov x8, #80
    svc #0
    mov x24, x0
    mov x0, x21
    mov x8, #57
    svc #0
    mov x0, x24
    cbnz x0, .Lreturn
    ldr x9, [x22, #144]
    ldr x10, [x22]
.endif
    cmp x9, x10
    b.ne .Lstale
    ldr x9, [x22, #152]
    ldr x10, [x22, #8]
    cmp x9, x10
    b.ne .Lstale
.Lcommit:
.ifdef DARWIN
    bl geteuid
    ldr w9, [x22, #16]
    ldrh w10, [x22, #4]
    ldrsw x11, [x22]
.else
    mov x8, #175                    // geteuid
    svc #0
    tbnz x0, #63, .Lreturn
    ldr w9, [x22, #24]
    ldr w10, [x22, #16]
    ldr x11, [x22]
.endif
    cmp w0, w9
    cset x9, eq
    and x10, x10, #0xfff
    ldr x12, [x22, #8]
    stp x9, x10, [x19]
    stp x11, x12, [x19, #16]
    cbz x20, .Lok
    ldr x10, [x20]
    mov x9, #0
.Lcopy:
    ldrb w11, [sp, x9]
    strb w11, [x10, x9]
    add x9, x9, #1
    cmp x9, x23
    b.lo .Lcopy
    str x23, [x20, #8]
.Lok:
    mov x0, #0
.Lreturn:
    mov sp, x29
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x23, x24, [sp, #48]
    ldp x29, x30, [sp], #64
    mov x1, #0
    ret
.ifdef DARWIN
.Lerrno:
    bl __error
    ldr w24, [x0]
.Lsaved:
    cmp w24, #62                    // ELOOP
    mov w9, #40
    csel w24, w9, w24, eq
    cmp w24, #63                    // ENAMETOOLONG
    b.eq .Llong
    cmp w24, #70                    // ESTALE
    b.eq .Lstale
    neg x0, x24
    b .Lreturn
.endif
.Lkind:
    mov x0, #-13
    b .Lreturn
.Lstale:
    mov x0, #-116
    b .Lreturn
.Llong:
    mov x0, #-36
    b .Lreturn
.Ldenied:
    mov x0, #-13
    mov x1, #0
    ret
.Lshort:
    mov x0, #-34
    mov x1, #0
    ret
.size live_metadata, .-live_metadata
.section .note.GNU-stack,"",%progbits
