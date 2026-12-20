.bss
.balign 8
pools:
    .zero 32
.text
.hidden hirsel_pool_registry
.globl hirsel_pool_registry
.type hirsel_pool_registry,@function
hirsel_pool_registry:
    lea pools(%rip), %rax
    ret
.size hirsel_pool_registry,.-hirsel_pool_registry
.section .note.GNU-stack,"",@progbits
.text
.hidden hirsel_pool_addresses
.globl hirsel_pool_addresses
.type hirsel_pool_addresses,@function
hirsel_pool_addresses:
    lea addresses(%rip), %rax
    ret
.size hirsel_pool_addresses,.-hirsel_pool_addresses
.section .data.rel.ro,"aw",@progbits
.balign 8
addresses:
