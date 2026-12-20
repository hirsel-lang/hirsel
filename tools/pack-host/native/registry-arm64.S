.bss
.balign 8
pools:
    .zero 32
.text
.hidden hirsel_pool_registry
.globl hirsel_pool_registry
.type hirsel_pool_registry,%function
hirsel_pool_registry:
    adrp x0, pools
    add x0, x0, :lo12:pools
    ret
.size hirsel_pool_registry,.-hirsel_pool_registry
.hidden hirsel_pool_addresses
.globl hirsel_pool_addresses
.type hirsel_pool_addresses,%function
hirsel_pool_addresses:
    adrp x0, addresses
    add x0, x0, :lo12:addresses
    ret
.size hirsel_pool_addresses,.-hirsel_pool_addresses
.section .note.GNU-stack,"",%progbits
.section .data.rel.ro,"aw",%progbits
.balign 8
addresses:
