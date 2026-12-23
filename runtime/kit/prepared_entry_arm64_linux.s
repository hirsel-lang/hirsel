.text
.p2align 2
.globl main
.type main, %function
main:
    stp x0, x1, [sp, #-16]!
    mov x0, x2
    adrp x1, .Lrelease
    add x1, x1, :lo12:.Lrelease
    adrp x2, generation_compiler_identity
    add x2, x2, :lo12:generation_compiler_identity
    bl hirsel_core_boot
    ldp x0, x1, [sp], #16
    b hirsel_launcher_code
.size main, .-main

.globl hirsel_sigreturn
hirsel_sigreturn:
    mov x8, #139
    svc #0

.globl hirsel_affinity
hirsel_affinity:
    mov x2, x0
    mov x1, #128
    mov x0, #0
    mov x8, #123
    svc #0
    ret

.macro slot name
    .quad hirsel_core_\name
.endm
.macro compare
    bl hirsel_core_compare_bytes
.endm
.globl hirsel_core_launcher_same_bytes
hirsel_core_launcher_same_bytes:
.include "prepared_entry_arm64.inc"

.section .rodata,"a",%progbits
.p2align 3
.ascii "HIRSEL-REL-TAG\0\1"
.Lrelease:
    .zero 128
.Lpool:
    .quad hirsel_launcher_pool
.Lentry:
    .quad hirsel_launcher_code
.globl hirsel_launcher_abi
.type hirsel_launcher_abi, %object
hirsel_launcher_abi:
    .ascii "HIRSEL_LSH_ABI03"
    .quad 1, 37, .Lpool, .Lentry, generation_compiler_identity
    launcher_slots
.size hirsel_launcher_abi, .-hirsel_launcher_abi
.section .note.GNU-stack,"",%progbits
