.text
.p2align 2
.globl _main
_main:
    stp x0, x1, [sp, #-16]!
    mov x0, x2
    adrp x1, Lrelease@PAGE
    add x1, x1, Lrelease@PAGEOFF
    adrp x2, _generation_compiler_identity@PAGE
    add x2, x2, _generation_compiler_identity@PAGEOFF
    bl _hirsel_core_boot
    ldp x0, x1, [sp], #16
    b _hirsel_launcher_code

.macro slot name
    .quad _hirsel_core_\name
.endm
.macro compare
    bl _hirsel_core_compare_bytes
.endm
.globl _hirsel_core_launcher_same_bytes
_hirsel_core_launcher_same_bytes:
.include "prepared_entry_arm64.inc"

.section __TEXT,__const
.p2align 3
.ascii "HIRSEL-REL-TAG\0\1"
Lrelease:
    .zero 128
.section __DATA_CONST,__const
.p2align 3
Lpool:
    .quad _hirsel_launcher_pool
Lentry:
    .quad _hirsel_launcher_code
.globl _hirsel_launcher_abi
_hirsel_launcher_abi:
    .ascii "HIRSEL_LSH_ABI03"
    .quad 1, 35, Lpool, Lentry, _generation_compiler_identity
    launcher_slots

.text
.p2align 2
.globl _hirsel_core_launcher_arc_init
_hirsel_core_launcher_arc_init:
    mov x9, #1
    str x9, [x0]
    mov x1, #0
    ret

.globl _hirsel_core_launcher_arc_decrement
_hirsel_core_launcher_arc_decrement:
    ldr x9, [x0]
    subs x9, x9, #1
    str x9, [x0]
    cset x0, eq
    mov x1, #0
    ret

.macro retain name, message
.globl _hirsel_core_launcher_\name
_hirsel_core_launcher_\name:
    ldr x9, [x0]
    adds x9, x9, #1
    b.cs 1f
    str x9, [x0]
    mov x1, #0
    ret
1:
    adrp x1, \message@PAGE
    add x1, x1, \message@PAGEOFF
    b Loverflow
.endm
retain arc_share, Lcount
retain latest_handle, Llatest
Loverflow:
    mov x0, #2
    mov x2, #24
    bl _write
    mov x0, #102
    b __exit

.section __TEXT,__const
Lcount:
    .ascii "run stop: CountOverflow\n"
Llatest:
    .ascii "run stop: LatestHandles\n"
