// Install the packed code provider before main.
    .section .init_array, "aw"
    .p2align 3
    .quad hirsel_core_pack_loader
    .section .note.GNU-stack, "", %progbits
