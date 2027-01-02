.intel_syntax noprefix
.equ STATE, 0x3ff000
.equ LIMIT, STATE+24
.equ BOUND, STATE+32
.equ EPOCH, STATE+40
.equ HEAP_SCRATCH_1, 48
.equ WORKER_CHUNKS, 56
.equ FREE, STATE+64
.equ CAUSE_REQ, STATE+2224
.equ ROOT_LIMIT, 2248
.equ MT_FLAG, 2312
.equ BOOT_TID, 2320
.equ MT_WORKERS, 2344
.equ WORKER_TIDS, 2368
.equ WORKER_STATES, 2624
.equ ENTRY_STACK, 3088
.equ LARGE_LIMIT, 262144
.equ DIRECT_CLASS, 255
# The items of an aligned list lie inside a block of another class. The word before this
# header is the address of that block's header, which holds the charge.
.equ ALIGNED_CLASS, 253
.equ SLAB_CLASS, 254
# Payloads through 2048 bytes have a class per 16 bytes, larger ones eight per doubling.
.equ LAST_CLASS, 184
# A list header takes 32 bytes, so its blocks wait on this class's list.
.equ HEADER_CLASS, 2
# A list made in one block has its storage this far from its header.
.equ LIST_STORAGE, 32
.equ LIST_STORAGE_LIMIT, 480
.equ HEADER_FREE, FREE-STATE+8*HEADER_CLASS

# Once a heap has bumped RUN_AFTER bytes of an arena, map_alloc takes blocks of up to 1024 bytes
# from runs: 64 KiB each, aligned, all of one size and carved from the arena's end. A run whose
# blocks are all free starts over in address order, and serves any size once it is not its
# size's current one. So what is built after a large structure dies lies as on a fresh heap.
# A block of a run has RUN_BIAS added to its class, and its run is its address rounded down.
.equ RUNS, 2904
.equ RUN_AT, 2912
.equ RUN_AFTER, 262144
.equ RUN_BIAS, 184
.equ RUN_CLASSES, 64
.equ RUN_BYTES, 65536
# RUNS names a table: idle runs, then the current run of each class. At RUN_READY stands the
# newest of all runs, then each class's other runs with a free block.
.equ RUN_READY, 8*(RUN_CLASSES+1)
.equ RUN_TABLE, 2*RUN_READY
# A run starts with its free blocks, its unused end, its count of live blocks, its neighbours
# among the ready runs and its state: 0 when full, 1 when ready, 2 when current, 3 when idle.
.equ RUN_CURSOR, 8
.equ RUN_LIVE, 16
.equ RUN_NEXT, 24
.equ RUN_PREV, 32
.equ RUN_STATE, 40
.equ RUN_CLASS, 48
.equ RUN_OLDER, 56
.equ RUN_HEADER, 64

# Freed direct mappings kept for reuse, oldest first: the bytes used of the slots, the
# bytes they map, then (base, length) slots. A slot is at its end offset from CACHE.
# Only the boot thread keeps any. HEAP_SCRATCH_1 reserves room for the idle slab
# and larger mappings lent to growing lists. Bit 0 of a lent length marks the loan.
.equ CACHE, 1552
.equ CACHE_FULL, 512
.equ CACHE_LIMIT, 96 << 20
.equ SYS_mremap, 25
.equ MREMAP_MAYMOVE, 1

# Whole pages inside free blocks of 8 KiB or more go back to the system once enough of them
# were freed and the heap holds four times what is charged. A free block's first word is its
# class, with the bytes it gave back above. Those bytes may read as anything afterwards.
.equ RETURN_CLASS, 144
.equ RETURN_STEP, 67108864
.equ LOOK_STEP, 4194304
# Every second allows a return of 16 MiB, so the time a program loses to fetching pages
# again stays a small share of its run, whatever it does with them. Seconds not used add up
# to CREDIT. A return waits for what is free, or for WORTH seconds when more is.
# So the first large drops after a long idle time pay for it, once: using up CREDIT (2 GiB)
# took about 1 s longer on x86-64 Linux and 0.14 s on an M4 Mac, up to 0.14 s of it in one
# refill of 300 MB. Dropping 2.4 GB at once took 0.2 to 0.35 s on Linux and 0.1 s on the Mac.
.equ PACE_SHIFT, 24
.equ CREDIT, 128
.equ WORTH, 8
# Bytes such blocks freed since the last return, and the count that looks again.
.equ FREED, 2080
.equ LOOK, 2088
# The second since which returns are allowed for, at first that of the first look.
.equ WHEN, 2096
# Bytes given back and not reused.
.equ AWAY, 2104
# Bytes of heap mappings, without the unused ends of the ones before the current.
.equ MAPPED, 2112
# The direct mappings of a worker, newest first. The last 16 bytes of each hold the next one and
# the one before, so the dispatch that joins the worker can unmap those it still has.
.equ WORKER_MAPS, 2120
.equ SLAB_ACTIVE, 2880
.equ SLAB_LIST, 2888
.equ SLAB_CACHE, 2896
.equ SLAB_FIRST, 65536
.equ SLAB_MAX, 4194304
.equ SLAB_CHUNKS, 8
.equ SLAB_CURSOR, 16
.equ SLAB_END, 24
.equ SLAB_EPOCH, 32
.equ SLAB_CHARGED, 40
.equ SLAB_DIRECT, 48
.equ SLAB_GROW, 56
.equ SLAB_CHILD, 64
.equ SLAB_EXTERNAL, 72
.equ SLAB_INITIAL_LIMIT, 80
.equ SLAB_LENGTH, 88
.equ SLAB_DESCRIPTOR, 96

# The empty shell has no kernel imports. Enter once with the text base in
# rdi and the decimal rate (or null) in rsi. Only a profiling launch maps a
# stream. Use the same Q62 byte intervals and address set as memory_trace.
.equ OBSERVE, STATE+2304
.equ TRACE_TEXT, 8
.equ TRACE_LOCK, 16
.equ TRACE_RANDOM, 24
.equ TRACE_LEFT, 32
.equ TRACE_FREE, 40
.equ TRACE_SURVIVAL, 48
.equ TRACE_BUCKETS, TRACE_SURVIVAL+64*8

# Copy exactly \count bytes from disjoint \source to \destination. The tail overlaps
# the preceding move, and short copies read one byte at a time.
.macro copy_exact source, destination, count
    cmp \count, 32
    jb .Lcopy_small\@
    cmp \count, 64
    jbe .Lcopy_tail\@
.Lcopy_more\@:
    movups xmm0, [\source]
    movups xmm1, [\source + 16]
    movups [\destination], xmm0
    movups [\destination + 16], xmm1
    movups xmm0, [\source + 32]
    movups xmm1, [\source + 48]
    movups [\destination + 32], xmm0
    movups [\destination + 48], xmm1
    add \source, 64
    add \destination, 64
    sub \count, 64
    cmp \count, 64
    ja .Lcopy_more\@
    cmp \count, 32
    jb .Lcopy_last\@
.Lcopy_tail\@:
    movups xmm0, [\source]
    movups xmm1, [\source + 16]
    movups [\destination], xmm0
    movups [\destination + 16], xmm1
    cmp \count, 32
    je .Lcopy_done\@
.Lcopy_last\@:
    lea r10, [\source + \count - 32]
    movups xmm0, [r10]
    movups xmm1, [r10 + 16]
    movups [\destination + \count - 32], xmm0
    movups [\destination + \count - 16], xmm1
    jmp .Lcopy_done\@
.Lcopy_small\@:
    cmp \count, 16
    jb .Lcopy_bytes\@
    movups xmm0, [\source]
    movups [\destination], xmm0
    cmp \count, 16
    je .Lcopy_done\@
    lea r10, [\source + \count - 16]
    movups xmm0, [r10]
    movups [\destination + \count - 16], xmm0
    jmp .Lcopy_done\@
.Lcopy_bytes\@:
    cmp \count, 8
    jb .Lcopy_short\@
    mov r10, [\source]
    mov [\destination], r10
    mov r10, [\source + \count - 8]
    mov [\destination + \count - 8], r10
    jmp .Lcopy_done\@
.Lcopy_short\@:
    test \count, \count
    je .Lcopy_done\@
.Lcopy_byte\@:
    movzx eax, BYTE PTR [\source]
    mov BYTE PTR [\destination], al
    add \source, 1
    add \destination, 1
    sub \count, 1
    jne .Lcopy_byte\@
.Lcopy_done\@:
.endm

.macro trace_pages size
    xor edi, edi
    mov esi, \size
    mov edx, 3
    mov r10d, 34
    mov r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    mov rcx, -4096
    cmp rax, rcx
    ja .Ltrace_fault
.endm

# (rdx:rax) >> 62
.macro trace_product rhs
    mul \rhs
    shr rax, 62
    shl rdx, 2
    or rax, rdx
.endm

.section .text.observer,"ax"
    push rbx
    push rdi
    mov ebx, 1
    test rsi, rsi
    je .Ltrace_setup
    xor ebx, ebx
    movabs rdi, 1099511627776
.Ltrace_digit:
    movzx ecx, byte ptr [rsi]
    test ecx, ecx
    je .Ltrace_parsed
    sub ecx, 48
    cmp ecx, 9
    ja .Ltrace_fault
    imul rbx, rbx, 10
    add rbx, rcx
    cmp rbx, rdi
    ja .Ltrace_fault
    add rsi, 1
    jmp .Ltrace_digit
.Ltrace_parsed:
    test rbx, rbx
    je .Ltrace_fault
.Ltrace_setup:
    trace_pages TRACE_BUCKETS+65536
    mov rsi, rax
    lea rax, [rip + .Ltrace_event]
    mov [rsi], rax
    pop rdi
    mov [rsi + TRACE_TEXT], rdi
    mov ecx, OBSERVE
    mov [rcx], rsi
    cmp rbx, 1
    je .Ltrace_ready

    # Read the launch seed without moving the publication offset on fd 198.
    mov r8, rsi
.Ltrace_seed:
    mov edi, 198
    lea rsi, [r8 + TRACE_RANDOM]
    mov edx, 8
    xor r10d, r10d
    mov eax, 17
    syscall
    cmp rax, -4
    je .Ltrace_seed
    cmp rax, 8
    je .Ltrace_table
    mov rdi, rsi
    mov esi, 8
    xor edx, edx
    mov eax, 318
    syscall
    cmp rax, 8
    jne .Ltrace_fault
.Ltrace_table:
    movabs rdi, 1 << 62
    mov rax, rdi
    xor edx, edx
    div rbx
    sub rdi, rax
    xor ecx, ecx
.Ltrace_power:
    mov [r8 + TRACE_SURVIVAL + rcx*8], rdi
    mov rax, rdi
    trace_product rdi
    mov rdi, rax
    add ecx, 1
    cmp ecx, 64
    jb .Ltrace_power
    sub rsp, 48
    mov qword ptr [rsp + 16], 1
    mov [rsp + 24], rbx
    mov qword ptr [rsp + 32], 272
    mov qword ptr [rsp + 40], 0
    mov rcx, r8
    mov rax, [rcx]
    call rax
    add rsp, 48
    jmp .Ltrace_ready

# rcx points to the stream. The caller supplies space for a timespec followed
# by (address, payload, class, return slot). Only kept events read the caller and clock.
.Ltrace_event:
    push rbx
    push r12
    push rdi
    push rsi
    push r8
    push r9
    sub rsp, 24
    mov [rsp], rdx
    mov [rsp + 8], r10
    mov [rsp + 16], r11
    lea r12, [rsp + 80]
    mov rbx, rcx
    mov edi, 1
.Ltrace_acquire:
    xor eax, eax
    lock cmpxchg [rbx + TRACE_LOCK], rdi
    jne .Ltrace_acquire
    mov rcx, [r12 + 32]
    cmp rcx, 272
    je .Ltrace_draw
    mov rsi, [rbx + TRACE_LEFT]
    test rsi, rsi
    je .Ltrace_publish
    cmp rcx, 256
    je .Ltrace_member
    mov rax, [r12 + 24]
    test rax, rax
    je .Ltrace_keep
    sub rsi, rax
    jbe .Ltrace_draw
    mov [rbx + TRACE_LEFT], rsi
    jmp .Ltrace_unlock

.Ltrace_draw:
    movabs rax, 0x9e3779b97f4a7c15
    add rax, [rbx + TRACE_RANDOM]
    mov [rbx + TRACE_RANDOM], rax
    mov rdi, rax
    shr rax, 30
    xor rax, rdi
    movabs rdi, 0xbf58476d1ce4e5b9
    imul rax, rdi
    mov rdi, rax
    shr rax, 27
    xor rax, rdi
    movabs rdi, 0x94d049bb133111eb
    imul rax, rdi
    mov r9, rax
    shr rax, 31
    xor r9, rax
    shr r9, 2
    movabs rdi, 1 << 62
    xor esi, esi
    mov ecx, 63
.Ltrace_bit:
    sub ecx, 1
    shl rsi, 1
    mov rax, [rbx + TRACE_SURVIVAL + rcx*8]
    trace_product rdi
    cmp rax, r9
    jbe .Ltrace_next
    mov rdi, rax
    add rsi, 1
.Ltrace_next:
    test ecx, ecx
    jne .Ltrace_bit
    add rsi, 1
    mov [rbx + TRACE_LEFT], rsi
    mov rcx, [r12 + 32]
    cmp rcx, 272
    je .Ltrace_clock

.Ltrace_keep:
    mov rax, [rbx + TRACE_FREE]
    test rax, rax
    jne .Ltrace_member
    trace_pages 16384
    lea rdi, [rax + 16384]
    xor ecx, ecx
.Ltrace_refill:
    mov [rax], rcx
    mov rcx, rax
    add rax, 16
    cmp rax, rdi
    jb .Ltrace_refill
    mov [rbx + TRACE_FREE], rcx
.Ltrace_member:
    mov rdi, [r12 + 16]
    mov rsi, rdi
    shr rsi, 3
    movabs rax, 0x9e3779b97f4a7c15
    imul rsi, rax
    shr rsi, 51
    lea rsi, [rbx + TRACE_BUCKETS + rsi*8]
    mov rcx, [r12 + 32]
    cmp rcx, 256
    je .Ltrace_find
    mov rax, [rbx + TRACE_FREE]
    mov rcx, [rax]
    mov [rbx + TRACE_FREE], rcx
    mov rcx, [rsi]
    mov [rax], rcx
    mov [rax + 8], rdi
    mov [rsi], rax
    jmp .Ltrace_publish
.Ltrace_find:
    mov rax, [rsi]
    test rax, rax
    je .Ltrace_unlock
    cmp [rax + 8], rdi
    je .Ltrace_remove
    mov rsi, rax
    jmp .Ltrace_find
.Ltrace_remove:
    mov rcx, [rax]
    mov [rsi], rcx
    mov rcx, [rbx + TRACE_FREE]
    mov [rax], rcx
    mov [rbx + TRACE_FREE], rax

.Ltrace_publish:
    mov rax, [r12 + 40]
    mov rax, [rax]
    sub rax, [rbx + TRACE_TEXT]
    movabs rdx, 1 << 63
    or rax, rdx
    mov [r12 + 40], rax
.Ltrace_clock:
    mov edi, 1
    mov rsi, r12
    mov eax, 228
    syscall
    test rax, rax
    jne .Ltrace_fault
    mov rax, [r12]
    imul rax, rax, 1000000000
    add rax, [r12 + 8]
    mov [r12 + 8], rax
.Ltrace_write:
    mov edi, 198
    lea rsi, [r12 + 8]
    mov edx, 40
    mov eax, 1
    syscall
    cmp rax, -4
    je .Ltrace_write
    cmp rax, 40
    jne .Ltrace_fault
.Ltrace_unlock:
    mov qword ptr [rbx + TRACE_LOCK], 0
    mov rdx, [rsp]
    mov r10, [rsp + 8]
    mov r11, [rsp + 16]
    add rsp, 24
    pop r9
    pop r8
    pop rsi
    pop rdi
    pop r12
    pop rbx
    ret
.Ltrace_fault:
    mov edi, 74
    mov eax, 231
    syscall
.Ltrace_ready:
    pop rbx

.macro observe ptr, size, class, caller
    mov rcx, [OBSERVE]
    test rcx, rcx
    je .Lskip_trace\@
    sub rsp, 56
    mov [rsp + 48], rax
    mov [rsp + 16], \ptr
    mov [rsp + 24], \size
    .ifc \class,r9
    # The upper bits of an allocation's header are payer and worker tags.
    movzx eax, r9b
    mov [rsp + 32], rax
    .else
    mov [rsp + 32], \class
    .endif
    lea rax, [rsp + 56 + \caller]
    mov [rsp + 40], rax
    mov rax, [rcx]
    call rax
    mov rax, [rsp + 48]
    add rsp, 56
.Lskip_trace\@:
.endm

# Dispatch registers fs:0 for the duration of a callback. Check four live slots per
# group, so the first group needs neither a loop nor a shared hint. The boot thread
# may have no TLS outside dispatch. Only dst and tid are changed.
.macro worker_state dst, tid, boot
    mov \tid, qword ptr fs:[0]
    cmp [\dst + BOOT_TID], \tid
    je \boot
.Lgroup\@:
    .irp slot, 0, 1, 2, 3
    cmp [\dst + WORKER_TIDS + 8*\slot], \tid
    je .Lfound\@_\slot
    .endr
    add \dst, 32
    cmp \dst, STATE + WORKER_STATES - WORKER_TIDS
    jne .Lgroup\@
    ud2
    .irp slot, 3, 2, 1, 0
.Lfound\@_\slot:
    mov \dst, [\dst + WORKER_STATES + 8*\slot]
    .if \slot
    jmp .Lstate_ok\@
    .endif
    .endr
.Lstate_ok\@:
.endm

.macro load_state dst, tid
    mov \dst, STATE
    cmp qword ptr [STATE + MT_FLAG], 0
    je .Lready\@
    worker_state \dst, \tid, .Lready\@
.Lready\@:
.endm

# The live worker tag is 11 followed by the low six bits of the state page number.
.macro check_owner page, tag, low, owner, trap
    mov \tag, \page
    shr \tag, 12
    or \tag, 192
    cmp \owner, \low
    jne \trap
.endm

# The size of the blocks of \class, 129 or more. Clobbers rcx.
.macro block_size size, class
    lea rcx, [\class - 65]
    mov \size, rcx
    and \size, 7
    add \size, 9
    shr rcx, 3
    shl \size, cl
.endm

# Assembled with HIRSEL_DEBUG_HEAP, a free block has DEAD_BIT in its first word, above any epoch
# and below the owner's tag, and 0xDD in its payload. Releasing it again traps, and so does
# taking it after a write to it. Without the symbol none of this leaves a byte.
.ifdef HIRSEL_DEBUG_HEAP
.equ DEAD_BIT, 55

# Traps when the block at \block is free.
.macro debug_live block
    bt qword ptr [\block], DEAD_BIT
    jnc .Llive\@
    ud2
.Llive\@:
.endm

# rdx is the payload size of \class. Clobbers rcx.
.macro debug_size class
    mov rdx, \class
    shl rdx, 4
    cmp \class, 128
    jbe .Lsized\@
    sub rdx, 16*RUN_BIAS
    cmp \class, RUN_BIAS
    ja .Lsized\@
    block_size rdx, \class
.Lsized\@:
.endm

# Marks the block at rdi, of the class in rax, and fills its payload.
.macro debug_kill
    push rax
    push rcx
    push rdx
    push rdi
    bts qword ptr [rdi], DEAD_BIT
    debug_size rax
    mov rcx, rdx
    shr rcx, 3
    add rdi, 16
    movabs rax, 0xdddddddddddddddd
    rep stosq
    pop rdi
    pop rdx
    pop rcx
    pop rax
.endm

# Checks the block at rax, just taken off the list of \class. The whole pages it gave back
# read as zero.
.macro debug_take class
    push rax
    push rcx
    push rdx
    push rsi
    push rdi
    push r8
    mov rsi, [rax]
    bt rsi, DEAD_BIT
    jnc .Lbad_block\@
    btr rsi, DEAD_BIT
    movzx r8d, sil
    cmp r8, \class
    jne .Lbad_block\@
    debug_size r8
    lea rdi, [rax + 16]
    lea r8, [rdi + rdx]
    shl rsi, 8
    shr rsi, 16
    je .Lwhole\@
    lea rcx, [rdi + 4095]
    and rcx, -4096
    sub rcx, rdi
    movabs rax, 0xdddddddddddddddd
    shr rcx, 3
    repe scasq
    jne .Lbad_block\@
    xor eax, eax
    mov rcx, rsi
    shr rcx, 3
    repe scasq
    jne .Lbad_block\@
.Lwhole\@:
    movabs rax, 0xdddddddddddddddd
    mov rcx, r8
    sub rcx, rdi
    shr rcx, 3
    repe scasq
    je .Lgood_block\@
.Lbad_block\@:
    ud2
.Lgood_block\@:
    pop r8
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rax
.endm
.endif

# Lets the rsi bytes mapped at rax use pages of 2 MiB, whose first use clears one in one fault
# instead of 512. A kernel without such pages refuses. Clobbers rcx, rdx, rdi, r8 and r11.
.macro advise_huge
    mov r8, rax
    mov rdi, rax
    mov edx, 14
    mov eax, 28
    syscall
    mov rax, r8
.endm

# LIMIT is the complement of the remaining credit. The outermost bound saves the root's.
.macro cache_room state, room, frame
    mov \room, [\state + 24]
    mov \frame, [\state + 32]
.Loutermost\@:
    test \frame, \frame
    je .Lroom\@
    mov \room, [\frame]
    mov \frame, [\frame + 8]
    jmp .Loutermost\@
.Lroom\@:
    not \room
    sub \room, [\state + HEAP_SCRATCH_1]
    jnc .Lroom_left\@
    xor \room, \room
.Lroom_left\@:
.endm

# r8 is the state, rdx the nonzero slot byte count.
.macro flush_cache
.Lflush\@:
    mov rdi, [r8 + rdx + CACHE]
    mov rsi, [r8 + rdx + CACHE + 8]
    mov eax, 11
    syscall
    sub rdx, 16
    jne .Lflush\@
    mov [r8 + CACHE], rdx
    mov [r8 + CACHE + 8], rdx
.endm

# Only links in 1..65535 fail. Avoid a page walk on the null link at the tail.
.macro pop_free head
    mov rdx, [rax + 8]
    test rdx, rdx
    je .Lnext_ok\@
    cmp rdx, 65535
    jbe .Lbad_link\@
    prefetcht0 [rdx]
    .subsection 1
.Lbad_link\@:
    ud2
    .previous
.Lnext_ok\@:
    mov [\head], rdx
.endm

# Dispatch initializes the worker epoch with its complete owner tag.
.macro commit_block charge, class
    or \class, [rdi + EPOCH - STATE]
    mov [rax], \class
    mov [rax + 8], \charge
    add rax, 16
    mov [rdi + 24], r11
.endm

.macro trim_cache
    mov rdx, [rdi + CACHE]
    test rdx, rdx
    je .Lallocated\@
    cache_room rdi, r10, rcx
    cmp [rdi + CACHE + 8], r10
    jbe .Lallocated\@
    mov r8, rdi
    mov r10, rax
    flush_cache
    mov rdi, r8
    mov rax, r10
.Lallocated\@:
.endm

# rsi is the payload size. rbx and r12..r15 survive. A reused block keeps its
# old bytes under zero=0, for a caller that writes every byte a reader can reach.
# zero=2 clears it if bits 32 and up of the caller's alignment at [rsp + 16] ask for that.
.macro allocate charge, denied, caller=0, zero=1, grow=0, resolved=0, exhausted=99f, runs=0
    .if !\resolved
    load_state rdi, rax
    .endif
    add rsi, 15
    jc .Lalloc_ovf\@
    and rsi, -16
.Ladmit\@:
    mov r11, [rdi + 24]
    add r11, \charge
    jnc .Ladmitted\@
    mov r11, [rdi + 24]
    not r11
    mov [rdi + CAUSE_REQ - STATE], \charge
    mov [rdi + CAUSE_REQ - STATE + 8], r11
    jmp \denied
.Lalloc_ovf\@:
    mov r11, [rdi + 24]
    not r11
    mov qword ptr [rdi + CAUSE_REQ - STATE], -1
    mov [rdi + CAUSE_REQ - STATE + 8], r11
    jmp \denied
.Ladmitted\@:
    cmp rsi, LARGE_LIMIT
    ja .Ldirect\@
    mov r8, rsi
    mov r9, rsi
    shr r9, 4
    cmp rsi, 2048
    ja .Lsteps\@
    lea r10, [rdi + 8*r9 + 64]
    mov rax, [r10]
    test rax, rax
    je .Lbump\@
    pop_free r10
.ifdef HIRSEL_DEBUG_HEAP
    debug_take r9
.endif
.Lreused\@:
    .if \zero == 2
    cmp qword ptr [rsp + 16], 0x7fffffff
    jbe .Lcommit\@
    # Such a block is large, where clearing upwards is faster. The first 64 bytes may overlap
    # the whole steps of 64 that end with the payload.
    pxor xmm0, xmm0
    movups [rax + 16], xmm0
    movups [rax + 32], xmm0
    movups [rax + 48], xmm0
    movups [rax + 64], xmm0
    lea rdx, [rax + rsi + 16]
    mov rcx, rsi
    and rcx, -64
    neg rcx
.Lclear_up\@:
    movups [rdx + rcx], xmm0
    movups [rdx + rcx + 16], xmm0
    movups [rdx + rcx + 32], xmm0
    movups [rdx + rcx + 48], xmm0
    add rcx, 64
    jne .Lclear_up\@
    .elseif \zero
    # Payloads are whole multiples of 16 bytes. Clear from the end down.
    mov rcx, rsi
    pxor xmm0, xmm0
    sub rcx, 64
    jb .Lclear_rest\@
.Lclear\@:
    movups [rax + rcx + 64], xmm0
    movups [rax + rcx + 48], xmm0
    movups [rax + rcx + 32], xmm0
    movups [rax + rcx + 16], xmm0
    sub rcx, 64
    jae .Lclear\@
.Lclear_rest\@:
    add rcx, 64
    je .Lcommit\@
.Lclear_block\@:
    movups [rax + rcx], xmm0
    sub rcx, 16
    jne .Lclear_block\@
    .endif
    jmp .Lcommit\@
.Lsteps\@:
    lea rax, [rsi - 1]
    bsr rcx, rax
    sub ecx, 3
    shr rax, cl
    add rax, 1
    lea r9, [8*rcx + rax + 56]
    shl rax, cl
    mov r8, rax
    # A free block of up to twice the size serves before new memory does, or blocks of
    # near sizes would each wait for an exact match.
    lea rcx, [r9 + 8]
    mov edx, LAST_CLASS
    cmp rcx, rdx
    cmova rcx, rdx
    mov rdx, r9
.Lseek_block\@:
    lea r10, [rdi + 8*rdx + 64]
    mov rax, [r10]
    test rax, rax
    jne .Ltake\@
    add rdx, 1
    cmp rdx, rcx
    jbe .Lseek_block\@
    jmp .Lbump\@
.Ltake\@:
    mov r9, rdx
    pop_free r10
.ifdef HIRSEL_DEBUG_HEAP
    debug_take r9
.endif
    mov rdx, [rax]
.ifdef HIRSEL_DEBUG_HEAP
    btr rdx, DEAD_BIT
.endif
    # A worker's tag is above the bytes given back.
    shl rdx, 8
    shr rdx, 16
    je .Lreused\@
    sub [rdi + AWAY], rdx
.ifdef HIRSEL_DEBUG_HEAP
    jnc .Laway_ok\@
    ud2
.Laway_ok\@:
.endif
    jmp .Lreused\@
.Lbump\@:
    .if \runs
    lea r10, [r9 - 1]
    cmp r10, RUN_CLASSES
    jae .Lplain\@
    mov r10, [rdi + RUNS]
    test r10, r10
    jne .Lrun\@
.Lplain\@:
    .endif
    mov rax, [rdi]
    lea r10, [r8 + 16]
    add r10, rax
    jc \denied
    mov rdx, [rdi + 8]
    cmp r10, rdx
    jbe .Lfit\@
.Lmap_arena\@:
    mov [rdi + 16], rsi
    mov esi, 67108864
    mov eax, STATE
    cmp rdi, rax
    je .Lmmap_do\@
    mov esi, 4194304
.Lmmap_do\@:
    push rdi
    xor edi, edi
    mov edx, 3
    mov r10d, 0x4022
    movabs r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    pop rdi
    movabs rcx, -4096
    cmp rax, rcx
    ja .Lrefused\@
    # Keep a thread's first bump arena on 4 KiB pages so small binaries do not fault a 2 MiB
    # page on their first allocation; subsequent arenas opt into 2 MiB pages.
    mov rcx, [rdi + MAPPED]
    test rcx, rcx
    je .Lfirst_arena\@
    push rdi
    advise_huge
    pop rdi
.Lfirst_arena\@:
    mov rcx, [rdi]
    sub rcx, [rdi + 8]
    add rcx, rsi
    add [rdi + MAPPED], rcx
    mov edx, STATE
    cmp rdi, rdx
    je .Lmmap_main\@
    mov r8, [rdi + WORKER_CHUNKS]
    mov [rax], r8
    mov [rax + 8], rsi
    mov [rdi + WORKER_CHUNKS], rax
    add rsi, rax
    add rax, 16
    mov [rdi], rax
    lea rax, [rax + RUN_AFTER]
    mov [rdi + RUN_AT], rax
    mov [rdi + 8], rsi
    mov rsi, [rdi + 16]
    jmp .Ladmit\@
.Lmmap_main\@:
    mov [rdi], rax
    lea rcx, [rax + RUN_AFTER]
    mov [rdi + RUN_AT], rcx
    add rax, rsi
    mov [rdi + 8], rax
    mov rsi, [rdi + 16]
    jmp .Ladmit\@
.Lfit\@:
    mov [rdi], r10
    .if \runs
    cmp r10, [rdi + RUN_AT]
    jb .Lcommit\@
    cmp qword ptr [rdi + RUNS], 0
    jne .Lcommit\@
    lea rcx, [r10 + RUN_TABLE + 16]
    cmp rcx, rdx
    ja .Lcommit\@
    # The table is a block like any other. Arena memory reads as zero.
    mov [rdi], rcx
    mov ecx, RUN_TABLE / 16
    or rcx, [rdi + EPOCH - STATE]
    mov [r10], rcx
    add r10, 16
    mov [rdi + RUNS], r10
    .endif
    jmp .Lcommit\@
    .if \runs
.Lrun\@:
    mov rcx, [r10 + 8*r9]
    test rcx, rcx
    je .Lrun_next\@
.Lrun_take\@:
    mov rax, [rcx]
    test rax, rax
    je .Lrun_unused\@
    pop_free rcx
.ifdef HIRSEL_DEBUG_HEAP
    add r9, RUN_BIAS
    debug_take r9
    sub r9, RUN_BIAS
.endif
.Lrun_taken\@:
    add qword ptr [rcx + RUN_LIVE], 1
    add r9, RUN_BIAS
    jmp .Lreused\@
.Lrun_unused\@:
    mov rax, [rcx + RUN_CURSOR]
    lea rdx, [rax + r8 + 16]
    lea r10, [rcx + RUN_BYTES]
    cmp rdx, r10
    ja .Lrun_full\@
    mov [rcx + RUN_CURSOR], rdx
    jmp .Lrun_taken\@
.Lrun_full\@:
    mov r10, [rdi + RUNS]
    mov qword ptr [rcx + RUN_STATE], 0
    mov qword ptr [r10 + 8*r9], 0
.Lrun_next\@:
    mov rcx, [r10 + 8*r9 + RUN_READY]
    test rcx, rcx
    je .Lrun_idle\@
    mov rdx, [rcx + RUN_NEXT]
    mov [r10 + 8*r9 + RUN_READY], rdx
    test rdx, rdx
    je .Lrun_use\@
    mov qword ptr [rdx + RUN_PREV], 0
    jmp .Lrun_use\@
.Lrun_idle\@:
    mov rcx, [r10]
    test rcx, rcx
    je .Lrun_carve\@
    mov rdx, [rcx + RUN_NEXT]
    mov [r10], rdx
    jmp .Lrun_start\@
.Lrun_carve\@:
    mov rcx, [rdi + 8]
    sub rcx, RUN_BYTES
    and rcx, -RUN_BYTES
    cmp rcx, [rdi]
    jb .Lmap_arena\@
    mov [rdi + 8], rcx
    mov rdx, [r10 + RUN_READY]
    mov [rcx + RUN_OLDER], rdx
    mov [r10 + RUN_READY], rcx
    lea rdx, [rcx + RUN_HEADER]
    mov [rcx + RUN_CURSOR], rdx
.Lrun_start\@:
    mov [rcx + RUN_CLASS], r9
.Lrun_use\@:
    mov qword ptr [rcx + RUN_STATE], 2
    mov [r10 + 8*r9], rcx
    jmp .Lrun_take\@
    .endif
.Ldirect\@:
    # Its header takes 32 bytes and a worker's links 16.
    mov r8, rsi
    add r8, 4143
    jc \denied
    and r8, -4096
    cmp r8, CACHE_LIMIT
    ja .Ldirect_ready\@
    # Round up in eighths of a power of two, so that near sizes share mappings.
    lea rax, [r8 - 1]
    bsr rcx, rax
    sub ecx, 3
    shr rax, cl
    add rax, 1
    shl rax, cl
    mov r8, rax
.Ldirect_ready\@:
    .if \grow
    resize_list .Lseek_first\@, .Lcommit\@, \caller
.Lseek_first\@:
    xor r10d, r10d
    .endif
    mov rcx, [rdi + CACHE]
.Lseek\@:
    test rcx, rcx
    .if \grow
    je .Lsearched\@
    .else
    je .Lmap\@
    .endif
    lea rdx, [rdi + rcx + CACHE]
    sub rcx, 16
    cmp [rdx + 8], r8
    .if \grow
    # Prefer the newest exact hit, then the smallest larger backing for a growing list.
    jb .Lseek\@
    je .Ltake_mapping\@
    test r10, r10
    je .Lbetter\@
    mov rax, [rdx + 8]
    cmp rax, [r10 + 8]
    jae .Lseek\@
.Lbetter\@:
    mov r10, rdx
    jmp .Lseek\@
.Lsearched\@:
    test r10, r10
    je .Lmap\@
    mov rax, [r15]
    test rax, rax
    je .Lmap\@
    mov rdx, r10
    mov r8, [rdx + 8]
    add [rdi + HEAP_SCRATCH_1], r8
    mov rax, [rdx]
    lea r10, [r8 + 1]
    mov [rax], r10
    .else
    jne .Lseek\@
    .endif
.Ltake_mapping\@:
    mov rax, [rdx]
    sub [rdi + CACHE + 8], r8
    mov rcx, [rdi + CACHE]
    lea r10, [rdi + rcx + CACHE]
    sub rcx, 16
    mov [rdi + CACHE], rcx
.Lclose\@:
    cmp rdx, r10
    je .Lclosed\@
    movups xmm0, [rdx + 16]
    movups [rdx], xmm0
    add rdx, 16
    jmp .Lclose\@
.Lclosed\@:
    mov qword ptr [rax + 8], 1
    add rax, 16
    mov r9d, DIRECT_CLASS
    jmp .Lreused\@
    # A refusal may be for want of what the cache still maps.
.Lrefused\@:
    mov r8, rdi
    mov rdx, [r8 + CACHE]
    test rdx, rdx
    je \exhausted
    flush_cache
    mov rdi, r8
    mov rsi, [rdi + 16]
    jmp .Ladmit\@
.Lmap\@:
    mov [rdi + 16], rsi
    mov rsi, r8
    push rdi
    xor edi, edi
    mov edx, 3
    mov r10d, 0x4022
    movabs r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    pop rdi
    movabs rcx, -4096
    cmp rax, rcx
    ja .Lrefused\@
    mov [rax], rsi
    cmp rdi, STATE
    je .Lmapped\@
    hold_map rax, rsi, rdi, rcx
.Lmapped\@:
    mov rsi, [rdi + 16]
    mov qword ptr [rax + 8], 1
    add rax, 16
    mov r11, [rdi + 24]
    add r11, \charge
    mov r9d, DIRECT_CLASS
.Lcommit\@:
    commit_block \charge, r9
    observe rax, rsi, r9, \caller
    trim_cache
.endm

# rdx is the count at FREED and r11 the state. The heap must hold 1 << \times times its charge.
# A worker gives nothing back: its whole heap is unmapped when the dispatch ends.
.macro give_back times=2
    mov eax, STATE
    cmp r11, rax
    jne .Lgiven\@
    lea rax, [rdx + LOOK_STEP]
    mov [r11 + LOOK], rax
    cmp rdx, RETURN_STEP
    jb .Lgiven\@
    push r9
    push r12
    push r13
    push r14
    sub rsp, 24
    mov r12, r11
    mov edi, 1
    mov rsi, rsp
    mov eax, 228
    syscall
    mov r13, [rsp]
    mov r9, [r12 + WHEN]
    test r9, r9
    je .Lstart\@
    # What the heap holds against the charge of the outermost bound or the root.
    mov rax, [r12 + MAPPED]
    sub rax, [r12 + 8]
    add rax, [r12]
    sub rax, [r12 + AWAY]
    mov rcx, [r12 + 24]
    mov rdx, [r12 + 32]
.Louter\@:
    test rdx, rdx
    je .Lcharge\@
    mov rcx, [rdx]
    mov rdx, [rdx + 8]
    jmp .Louter\@
.Lcharge\@:
    mov rdx, [r12 + ROOT_LIMIT]
    test rdx, rdx
    je .Lcompare\@
    lea rcx, [rcx + rdx + 1]
.Lcompare\@:
    mov rdx, rax
    .if \times
    shr rdx, \times
    .endif
    cmp rdx, rcx
    jb .Lkept\@
    sub rax, rcx
    shr rax, PACE_SHIFT
    mov edx, WORTH
    cmp rax, rdx
    cmova rax, rdx
    mov rcx, r13
    sub rcx, r9
    cmp rax, rcx
    jae .Lkept\@
    mov edx, CREDIT
    cmp rcx, rdx
    cmova rcx, rdx
    sub r13, rcx
    mov [r12 + WHEN], r13
    shl rcx, PACE_SHIFT
    mov [rsp + 16], rcx
    mov ecx, RETURN_STEP
    mov [r12 + LOOK], rcx
    xor r13d, r13d
    mov [r12 + FREED], r13
    mov r14d, LAST_CLASS
.Lgive_class\@:
    block_size r9, r14
    mov r8, [r12 + 8*r14 + 64]
    jmp .Lgive_check\@
.Lgive\@:
    mov rcx, [r8]
.ifdef HIRSEL_DEBUG_HEAP
    btr rcx, DEAD_BIT
.endif
    cmp rcx, 255
    ja .Lgive_next\@
    lea rdi, [r8 + 4111]
    and rdi, -4096
    lea rsi, [r8 + r9 + 16]
    and rsi, -4096
    sub rsi, rdi
    jbe .Lgive_next\@
    lea rcx, [r13 + rsi]
    cmp rcx, [rsp + 16]
    ja .Lspent\@
    mov edx, 4
    mov eax, 28
    syscall
    test rax, rax
    jne .Lgive_next\@
    add r13, rsi
    shl rsi, 8
    or rsi, r14
    mov [r8], rsi
.ifdef HIRSEL_DEBUG_HEAP
    bts qword ptr [r8], DEAD_BIT
.endif
.Lgive_next\@:
    mov r8, [r8 + 8]
.Lgive_check\@:
    test r8, r8
    jne .Lgive\@
    sub r14, 1
    cmp r14, RETURN_CLASS
    jae .Lgive_class\@
.Lspent\@:
    add [r12 + AWAY], r13
    add r13, (1 << PACE_SHIFT) - 1
    shr r13, PACE_SHIFT
    add [r12 + WHEN], r13
    jmp .Lkept\@
.Lstart\@:
    mov [r12 + WHEN], r13
.Lkept\@:
    add rsp, 24
    pop r14
    pop r13
    pop r12
    pop r9
.Lgiven\@:
.endm

# Refund the charge at rdi + 8 to the payer of epoch rsi in state r11.
.macro refund
    mov rcx, [rdi + 8]
    test rcx, rcx
    je .Lrefunded\@
    lea rdx, [r11 + 24]
    mov r10, [r11 + 32]
    test r10, r10
    je .Lrefund\@
    and rsi, -256
    shl rsi, 8
.Lpayer\@:
    mov r8, [r10 + 16]
    shl r8, 8
    cmp rsi, r8
    jae .Lrefund\@
    mov rdx, r10
    mov r10, [r10 + 8]
    test r10, r10
    jne .Lpayer\@
.Lrefund\@:
    mov r8, [rdx]
    sub r8, rcx
    jae .Lstore\@
    xor r8d, r8d
.Lstore\@:
    mov [rdx], r8
.Lrefunded\@:
.endm

# Puts the mapping of \size bytes at \base first among those of worker \state. Clobbers \link.
.macro hold_map base, size, state, link
    mov \link, [\state + WORKER_MAPS]
    mov [\base + \size - 16], \link
    mov qword ptr [\base + \size - 8], 0
    mov [\state + WORKER_MAPS], \base
    test \link, \link
    je .Lheld\@
    add \link, [\link]
    mov [\link - 8], \base
.Lheld\@:
.endm

.macro leave_map base, size, state, next, before
    mov \next, [\base + \size - 16]
    mov \before, [\base + \size - 8]
    test \next, \next
    je .Llast\@
    add \next, [\next]
    mov [\next - 8], \before
    mov \next, [\base + \size - 16]
.Llast\@:
    test \before, \before
    je .Lfirst\@
    add \before, [\before]
    mov [\before - 16], \next
    jmp .Lleft\@
.Lfirst\@:
    mov [\state + WORKER_MAPS], \next
.Lleft\@:
.endm

# Called on final release or when the logical backing has reached the borrowed size.
.macro end_loan base, length, state
    mov \length, [\base]
    and \length, -2
    cmp [\base], \length
    je .Lregular\@
    sub [\state + HEAP_SCRATCH_1], \length
    mov [\base], \length
.Lregular\@:
.endm

# Only a release with give=1 looks whether to give pages back. The others count for it.
.macro release known=0, give=0, resolved=0, header=0, caller=0, slab=1
    .if \known == 0
    test rdi, rdi
    je .Ldone\@
    .endif
    sub rdi, 16
.ifdef HIRSEL_DEBUG_HEAP
    debug_live rdi
.endif
    mov rax, [rdi]
    .if \slab
    movzx edx, al
    cmp edx, SLAB_CLASS
    je .Ldone\@
    .endif
    .if !\resolved
    mov r11d, STATE
    .endif
    cmp qword ptr [STATE + MT_FLAG], 0
    je .Lrel_own\@
    movzx edx, byte ptr [rdi + 7]
    cmp edx, 64
    jb .Ldone\@
    .if \resolved
    cmp r11, STATE
    je .Lrel_trap\@
    .else
    worker_state r11, rdx, .Lrel_trap\@
    .endif
    check_owner r11, r8, r8b, [rdi+7], .Lrel_trap\@
.Lrel_own\@:
    .if \header
    mov rcx, [OBSERVE]
    or rcx, [rdi + 8]
    jne .Lgeneric\@
    movzx edx, al
    cmp edx, HEADER_CLASS
    jne .Lgeneric\@
    movabs rcx, 0x7f000000000000ff
    and rax, rcx
    mov [rdi], rax
    mov rcx, [r11 + HEADER_FREE]
    mov [rdi + 8], rcx
    mov [r11 + HEADER_FREE], rdi
.ifdef HIRSEL_DEBUG_HEAP
    mov eax, HEADER_CLASS
    debug_kill
.endif
    jmp .Ldone\@
.Lgeneric\@:
    .endif
.Lblock\@:
    mov rsi, rax
    movzx eax, al
    mov edx, DIRECT_CLASS
    cmp rax, rdx
    jne .Lretire\@
    mov rdx, [rdi - 8]
    sub rdx, 1
    mov [rdi - 8], rdx
    jne .Ldone\@
.Lretire\@:
    lea rdx, [rdi + 16]
    mov r8d, 256
    observe rdx, r8, r8, \caller
    refund
    mov r10d, RETURN_CLASS
    cmp rax, r10
    jae .Llarge\@
    movabs r10, 0x7f000000000000ff
    and r10, [rdi]
    mov [rdi], r10
    lea r10, [r11 + 8*rax + 64]
    mov rcx, [r10]
    mov [rdi + 8], rcx
    mov [r10], rdi
.ifdef HIRSEL_DEBUG_HEAP
    debug_kill
.endif
    jmp .Ldone\@
.Lrun\@:
    movabs r10, 0x7f000000000000ff
    and r10, [rdi]
    mov [rdi], r10
    mov rcx, rdi
    and rcx, -RUN_BYTES
    mov rdx, [rcx]
    mov [rdi + 8], rdx
    mov [rcx], rdi
.ifdef HIRSEL_DEBUG_HEAP
    debug_kill
.endif
    sub qword ptr [rcx + RUN_LIVE], 1
    je .Lrun_empty\@
    cmp qword ptr [rcx + RUN_STATE], 0
    jne .Ldone\@
    # The next block comes from here, as the one just freed is likely still cached.
    mov r10, [r11 + RUNS]
    lea r10, [r10 + 8*rax - 8*RUN_BIAS]
    mov rdx, [r10]
    mov [r10], rcx
    mov qword ptr [rcx + RUN_STATE], 2
    test rdx, rdx
    je .Ldone\@
    cmp qword ptr [rdx + RUN_LIVE], 0
    je .Lrun_displaced\@
    mov qword ptr [rdx + RUN_STATE], 1
    mov rcx, [r10 + RUN_READY]
    mov [rdx + RUN_NEXT], rcx
    mov qword ptr [rdx + RUN_PREV], 0
    mov [r10 + RUN_READY], rdx
    test rcx, rcx
    je .Ldone\@
    mov [rcx + RUN_PREV], rdx
    jmp .Ldone\@
.Lrun_displaced\@:
    mov rcx, rdx
    mov r10, [r11 + RUNS]
    jmp .Lrun_keep\@
.Lrun_empty\@:
    lea rdx, [rcx + RUN_HEADER]
    mov [rcx + RUN_CURSOR], rdx
    mov qword ptr [rcx], 0
    cmp qword ptr [rcx + RUN_STATE], 1
    jne .Ldone\@
    mov r10, [r11 + RUNS]
    mov rdx, [rcx + RUN_NEXT]
    mov rsi, [rcx + RUN_PREV]
    test rsi, rsi
    je .Lrun_first\@
    mov [rsi + RUN_NEXT], rdx
    jmp .Lrun_after\@
.Lrun_first\@:
    mov [r10 + 8*rax - 8*RUN_BIAS + RUN_READY], rdx
.Lrun_after\@:
    test rdx, rdx
    je .Lrun_keep\@
    mov [rdx + RUN_PREV], rsi
.Lrun_keep\@:
    mov qword ptr [rcx + RUN_STATE], 3
    mov rdx, [r10]
    mov [rcx + RUN_NEXT], rdx
    mov [r10], rcx
    jmp .Ldone\@
.Llarge\@:
    lea r10d, [rax - RUN_BIAS - 1]
    cmp r10d, RUN_CLASSES
    jb .Lrun\@
    mov r10d, DIRECT_CLASS
    cmp rax, r10
    je .Lunmap\@
    mov r10d, ALIGNED_CLASS
    cmp rax, r10
    je .Laligned\@
    mov [rdi], rax
    lea r10, [r11 + 8*rax + 64]
    mov rcx, [r10]
    mov [rdi + 8], rcx
    mov [r10], rdi
.ifdef HIRSEL_DEBUG_HEAP
    debug_kill
.endif
    block_size rdx, rax
    add rdx, [r11 + FREED]
    mov [r11 + FREED], rdx
    .if \give
    cmp rdx, [r11 + LOOK]
    jb .Ldone\@
    give_back
    .endif
    jmp .Ldone\@
.Lunmap\@:
.ifdef HIRSEL_DEBUG_HEAP
    bts qword ptr [rdi], DEAD_BIT
.endif
    sub rdi, 16
    end_loan rdi, rsi, r11
    mov eax, STATE
    cmp r11, rax
    je .Lboot\@
    leave_map rdi, rsi, r11, rax, rcx
    jmp .Lreturn\@
.Lboot\@:
    mov r8, r11
.Lkeep\@:
    cache_room r8, rax, rcx
    mov ecx, CACHE_LIMIT
    sub rcx, [r8 + HEAP_SCRATCH_1]
    cmp rax, rcx
    cmova rax, rcx
    cmp rsi, rax
    ja .Lreturn\@
    mov rcx, [r8 + CACHE]
    mov rdx, [r8 + CACHE + 8]
    add rdx, rsi
    cmp rdx, rax
    ja .Levict\@
    cmp rcx, CACHE_FULL
    je .Levict\@
    add rcx, 16
    mov [r8 + CACHE], rcx
    mov [r8 + CACHE + 8], rdx
    mov [r8 + rcx + CACHE], rdi
    mov [r8 + rcx + CACHE + 8], rsi
    jmp .Ldone\@
.Levict\@:
    mov r10, rdi
    mov rdx, rsi
    mov rdi, [r8 + CACHE + 16]
    mov rsi, [r8 + CACHE + 24]
    sub [r8 + CACHE + 8], rsi
    mov eax, 11
    syscall
    mov rcx, [r8 + CACHE]
    sub rcx, 16
    mov [r8 + CACHE], rcx
    lea rax, [r8 + CACHE + 16]
    add rcx, rax
.Lslide\@:
    cmp rax, rcx
    je .Lslid\@
    mov rsi, [rax + 16]
    mov [rax], rsi
    mov rsi, [rax + 24]
    mov [rax + 8], rsi
    add rax, 16
    jmp .Lslide\@
.Lslid\@:
    mov rdi, r10
    mov rsi, rdx
    jmp .Lkeep\@
.Laligned\@:
.ifdef HIRSEL_DEBUG_HEAP
    bts qword ptr [rdi], DEAD_BIT
.endif
    mov rdi, [rdi - 8]
    mov rax, [rdi]
    jmp .Lblock\@
.Lrel_trap\@:
    ud2
.Lreturn\@:
    mov eax, 11
    syscall
.Ldone\@:
.endm

# Host refusal after admission bypasses both cleanup and isolate.
.macro restore kept:vararg
    .irp reg, \kept
    .ifnb \reg
    pop \reg
    .endif
    .endr
.endm

.macro host_memory
99:
    sub rsp, 24
    movabs rax, 0x706f7473206e7572  # "run stop"
    mov [rsp], rax
    movabs rax, 0x654d74736f48203a  # ": HostMe"
    mov [rsp+8], rax
    movabs rax, 0x0a79726f6d        # "mory\n"
    mov [rsp+16], rax
    mov edi, 2
    mov rsi, rsp
    mov edx, 21
.Lwrite\@:
    mov eax, 1
    syscall
    cmp rax, -4
    je .Lwrite\@
    test rax, rax
    jle .Lstop\@
    add rsi, rax
    sub rdx, rax
    jne .Lwrite\@
.Lstop\@:
    mov edi, 102
    mov eax, 231
    syscall
    ud2
.endm

# `kept` names the registers the routine saved at its entry, last first.
.macro finish denied, kept:vararg
    xor edx, edx
    restore \kept
    ret
\denied:
    mov edx, 7
    restore \kept
    ret
    host_memory
.endm

.section .text.list_new,"ax"
    # A header has a fixed class and no charge, so a returned one needs no admission.
    load_state rdi, rax
    mov rax, [rdi + HEADER_FREE]
    test rax, rax
    je .Lnew_header
    pop_free rdi+HEADER_FREE
.ifdef HIRSEL_DEBUG_HEAP
    debug_take HEADER_CLASS
.endif
    mov r9, [rdi + EPOCH - STATE]
    or r9, HEADER_CLASS
    xor edx, edx
    mov [rax], r9
    mov [rax + 8], rdx
    add rax, 16
    pxor xmm0, xmm0
    movups [rax], xmm0
    movups [rax + 16], xmm0
    mov esi, 32
    observe rax, rsi, r9, 0
    xor edx, edx
    ret
.Lnew_header:
    push r15
    mov esi, 24
    xor r15d, r15d
    allocate r15, .Lnew_denied, 8, resolved=1
    finish .Lnew_denied, r15

.section .text.map_alloc,"ax"
    push r15
    mov r15, rsi
    mov rsi, rdi
    allocate r15, .Lmap_denied, 8, runs=1
    finish .Lmap_denied, r15

# A direct backing starts with (mapping bytes, references), then (epoch/class, charge).
# The full new charge has passed admission. Neither counter changes until the resize succeeds.
.macro resize_list fallback, commit, caller
    mov rax, [r15]
    test rax, rax
    je \fallback
    lea rdx, [r15 + LIST_STORAGE]
    cmp rax, rdx
    je \fallback
    movzx edx, byte ptr [rax - 16]
    cmp edx, DIRECT_CLASS
    jne \fallback
.ifdef HIRSEL_DEBUG_HEAP
    debug_live rax-16
.endif
    # The header's owner was checked on entry. During dispatch a boot backing is borrowed.
    mov edx, STATE
    mov rdx, [rdx + MT_FLAG]
    test rdx, rdx
    je .Lexclusive\@
    movzx edx, byte ptr [rax - 9]
    cmp edx, 64
    jb \fallback
    cmp edx, 192
    jb .Lresize_trap
    cmp [r15 - 9], dl
    jne .Lresize_trap
.Lexclusive\@:
    mov rdx, [rax - 24]
    cmp rdx, 1
    jne \fallback
    sub rax, 32
    mov rdx, [rax]
    and rdx, -2
    cmp rdx, r8
    ja .Lresized\@
    je .Lfilled\@
    mov r9, rdi
    mov rdi, rax
    push rsi
    mov rsi, rdx
    cmp r9, STATE
    je .Lunheld\@
    leave_map rdi, rsi, r9, rcx, r10
    # The items may grow over these words.
    xor ecx, ecx
    mov [rdi + rsi - 16], rcx
    mov [rdi + rsi - 8], rcx
.Lunheld\@:
    mov rdx, r8
    mov r10d, MREMAP_MAYMOVE
    mov eax, SYS_mremap
    syscall
    cmp r9, STATE
    je .Lreheld\@
    movabs rcx, -4096
    cmp rax, rcx
    ja .Lunmoved\@
    mov rdi, rax
    mov rsi, rdx
.Lunmoved\@:
    hold_map rdi, rsi, r9, rcx
.Lreheld\@:
    pop rsi
    mov rdi, r9
    mov r11, [rdi + 24]
    add r11, rbx
    movabs rcx, -4096
    cmp rax, rcx
    ja \fallback
.Lfilled\@:
    # Even after a move the old length survives in the first word of the new mapping.
    end_loan rax, rdx, rdi
    mov [rax], r8
.Lresized\@:
    mov [rdi + 24], r11
    mov r11, rdi
    mov rdx, [r15]
    mov r8d, 256
    observe rdx, r8, r8, \caller
    add rax, 16
    lea rdi, [rax + 16]
    mov [r15], rdi
    mov rdi, rax
    push rsi
    mov rsi, [rdi]
    refund
    pop rsi
    mov rdi, r11
    mov r11, [rdi + 24]
    mov r9d, DIRECT_CLASS
    jmp \commit
.endm

.macro slab_map
    xor edi, edi
    mov edx, 3
    mov r10d, 34
    mov r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    movabs rcx, -4096
    cmp rax, rcx
    ja 99f
    add [r12 + MAPPED], rsi
.endm

.macro slab_first
    cmp r12, STATE
    jne .Lslab_fresh\@
    mov rax, [r12 + SLAB_CACHE]
    test rax, rax
    je .Lslab_fresh\@
    mov qword ptr [r12 + SLAB_CACHE], 0
    mov rsi, [rax + SLAB_LENGTH]
    sub [r12 + HEAP_SCRATCH_1], rsi
    pxor xmm0, xmm0
    .irp offset, 0, 16, 32, 48, 64, 80
    movups [rax + \offset], xmm0
    .endr
    jmp .Lslab_init\@
.Lslab_fresh\@:
    mov esi, SLAB_FIRST
    slab_map
.Lslab_init\@:
    mov [rax + SLAB_LENGTH], rsi
    lea rdx, [rax + SLAB_DESCRIPTOR]
    mov [rax + SLAB_CURSOR], rdx
    lea rdx, [rax + rsi]
    mov [rax + SLAB_END], rdx
    mov [rax + SLAB_GROW], rsi
    mov rdx, [r12 + EPOCH - STATE]
    mov [rax + SLAB_EPOCH], rdx
.endm

# rdi is the resolved state, r9 the region, rsi the physical bytes and rbx
# the exact logical charge. The descriptor, not its sub-blocks, owns the debit.
.macro slab_allocate denied
    push r12
    push r13
    push r14
    mov r12, rdi
    mov r13, r9
    mov r14, rbx
    mov rbx, rsi
    add rbx, 15
    jc .Lslab_overflow\@
    and rbx, -16
    mov rax, [r12 + 24]
    add rax, r14
    jc .Lslab_refuse\@
    # EPOCH never rewinds. Each new payer gets its own child and chunk chain,
    # even when an outer Region is lent through a call inside a byte bound.
    mov rax, [r12 + EPOCH - STATE]
    cmp [r13 + SLAB_EPOCH], rax
    je .Lslab_ready\@
    mov rdx, [r13 + SLAB_CHILD]
    test rdx, rdx
    je .Lslab_child\@
    cmp [rdx + SLAB_EPOCH], rax
    jne .Lslab_child\@
    mov r13, rdx
    jmp .Lslab_ready\@
.Lslab_overflow\@:
    mov r14, -1
.Lslab_refuse\@:
    mov rdi, r12
    mov rax, r14
    pop r14
    pop r13
    pop r12
    jmp \denied
.Lslab_child\@:
    slab_first
    mov rdx, [r13 + SLAB_CHILD]
    mov [rax + SLAB_CHILD], rdx
    mov [r13 + SLAB_CHILD], rax
    mov r13, rax
.Lslab_ready\@:
    cmp rbx, LARGE_LIMIT
    ja .Lslab_direct\@
    mov rax, [r13 + SLAB_CURSOR]
    lea rdx, [rax + rbx + 16]
    cmp rdx, [r13 + SLAB_END]
    jbe .Lslab_fit\@
    mov rsi, [r13 + SLAB_GROW]
    add rsi, rsi
    mov edx, SLAB_MAX
    cmp rsi, rdx
    cmova rsi, rdx
    lea rdx, [rbx + 32 + 4095]
    and rdx, -4096
    cmp rsi, rdx
    cmovb rsi, rdx
    jmp .Lslab_map\@
.Lslab_direct\@:
    mov rsi, rbx
    add rsi, 32 + 4095
    jc .Lslab_overflow\@
    and rsi, -4096
.Lslab_map\@:
    slab_map
    mov [rax + 8], rsi
    cmp rbx, LARGE_LIMIT
    ja .Lslab_link_direct\@
    mov rcx, [r13 + SLAB_CHUNKS]
    mov [rax], rcx
    mov [r13 + SLAB_CHUNKS], rax
    mov [r13 + SLAB_GROW], rsi
    advise_huge
    lea rdx, [rax + rsi]
    mov [r13 + SLAB_END], rdx
    add rax, 16
    lea rdx, [rax + rbx + 16]
.Lslab_fit\@:
    mov [r13 + SLAB_CURSOR], rdx
    jmp .Lslab_block\@
.Lslab_link_direct\@:
    mov rcx, [r13 + SLAB_DIRECT]
    mov [rax], rcx
    mov [r13 + SLAB_DIRECT], rax
    add rax, 16
.Lslab_block\@:
    mov qword ptr [rax + 8], 0
    mov rcx, [r13 + SLAB_EPOCH]
    or rcx, SLAB_CLASS
    mov [rax], rcx
    add rax, 16
    add [r12 + 24], r14
    add [r13 + SLAB_CHARGED], r14
    mov rdi, r12
    pop r14
    pop r13
    pop r12
.endm

.section .text.slab_open,"ax"
    push r12
    load_state r12, rax
    slab_first
    # The decode preflight must consult the worker that will make its homes.
    mov rdx, [r12 + LIMIT - STATE]
    mov [rax + SLAB_INITIAL_LIMIT], rdx
    mov rdx, [r12 + SLAB_ACTIVE]
    mov [rax], rdx
    mov [r12 + SLAB_ACTIVE], rax
    test rdx, rdx
    jne .Lopened
    mov [r12 + SLAB_LIST], rax
.Lopened:
    pop r12
    xor edx, edx
    ret
    host_memory

.section .text.slab_alloc,"ax"
    push rbx
    mov rbx, rdx
    mov r9, rdi
    load_state rdi, rax
    slab_allocate .Lslab_denied
    xor edx, edx
    pop rbx
    ret
.Lslab_denied:
    mov rcx, [rdi + 24]
    not rcx
    mov [rdi + CAUSE_REQ - STATE], rax
    mov [rdi + CAUSE_REQ - STATE + 8], rcx
    mov edx, 7
    pop rbx
    ret
    host_memory

# Only the boot thread retains a mapping. The newest growth chunk is the
# largest (at most SLAB_MAX), so try it first as the next opening chunk.
# Retained bytes stay in MAPPED. Direct mappings never enter this cache.
.macro slab_return
    cmp r10, STATE
    jne .Lunmap_slab\@
    cmp qword ptr [r10 + SLAB_CACHE], 0
    jne .Lunmap_slab\@
    cache_room r10, rax, rcx
    mov ecx, CACHE_LIMIT
    sub rcx, [r10 + HEAP_SCRATCH_1]
    cmp rax, rcx
    cmova rax, rcx
    sub rax, [r10 + CACHE + 8]
    jc .Lunmap_slab\@
    cmp rax, rsi
    jb .Lunmap_slab\@
    mov [rdi + SLAB_LENGTH], rsi
    mov [r10 + SLAB_CACHE], rdi
    add [r10 + HEAP_SCRATCH_1], rsi
    jmp .Lreturned_slab\@
.Lunmap_slab\@:
    mov eax, 11
    syscall
    sub [r10 + MAPPED], rsi
.Lreturned_slab\@:
.endm

.section .text.slab_drop,"ax"
    mov r9, rdi
    load_state r11, rax
    mov rax, [r9]
    mov [r11 + SLAB_ACTIVE], rax
    test rax, rax
    jne .Lslab_epoch
    mov [r11 + SLAB_LIST], rax
.Lslab_epoch:
    lea rdi, [r9 + SLAB_EPOCH]
    mov rsi, [rdi]
    refund
    mov r10, r11
    .irp head, SLAB_DIRECT, SLAB_CHUNKS
    mov rdi, [r9 + \head]
.Lslab_walk_\head:
    test rdi, rdi
    je .Lslab_end_\head
    mov rdx, [rdi]
    mov rsi, [rdi + 8]
    .ifc \head,SLAB_CHUNKS
    slab_return
    .else
    mov eax, 11
    syscall
    sub [r10 + MAPPED], rsi
    .endif
    mov rdi, rdx
    jmp .Lslab_walk_\head
.Lslab_end_\head:
    .endr
    mov rdi, r9
    mov r9, [rdi + SLAB_CHILD]
    mov rsi, [rdi + SLAB_LENGTH]
    slab_return
    mov r11, r10
    test r9, r9
    jne .Lslab_epoch
    xor eax, eax
    xor edx, edx
    ret

.section .text.list_reserve,"ax"
    # A null list passes a fresh header in r8, its heap in r10 and the caller PC in r11.
    test rdi, rdi
    je .Linitial
    # With room for them, the items go in place and no register is saved.
    mov r9d, STATE
    cmp qword ptr [STATE + MT_FLAG], 0
    je .Lres_go
    worker_state r9, rax, .Lres_boot
    check_owner r9, r10, r10b, [rdi-9], .Lres_trap
.Lres_go:
    mov rax, [rdi + 8]
    mov r11, [rdi + 16]
    mov r10, rax
    add r10, rdx
    jc .Lgrow
    cmp r10, r11
    ja .Lgrow
    mov [rdi + 8], r10
    mul rsi
    add rax, [rdi]
    xor edx, edx
    ret
.Lgrow:
    push r15
    push r13
    push r12
    push rbx
    mov r15, rdi
    mov rdi, r9
    mov r9, rax
    mov rbx, rdx
    mov r12, rsi
    cmp r10, r9
    jb .Loverflow
    mov r13, r11
    add r13, r13
    jnc .Ldoubled
    mov r13, -1
.Ldoubled:
    cmp r13, r10
    cmovb r13, r10
    cmp r13, r8
    cmovb r13, r8
    mov r11, [rsp + 32]
.Lcapacity:
    # Allocate by stride. Charge round8(capacity * logical width).
    mov rax, r13
    mul r12
    jo .Loverflow
    mov rsi, rax
    imul r12, r9
    mov rax, r13
    mul rcx
    jo .Loverflow
    add rax, 7
    jc .Loverflow
    and rax, -8
    push r11
    push rbx
    mov rbx, rax
    movzx edx, byte ptr [r15 - 16]
    cmp edx, SLAB_CLASS
    je .Lslab_storage
    allocate rbx, .Lrestore_denied, 8, zero=0, grow=1, resolved=1, exhausted=.Lres_memory
.Lreserved:
    pop rbx
    add rsp, 8
    mov r9, rax
    cmp rax, [r15]
    je .Linstall
    mov r11, rdi
    mov rdi, rax
    mov rsi, [r15]
    test rsi, rsi
    je .Lfirst
    mov rcx, r12
    copy_exact rsi, rdi, rcx
.Lrelease:
    mov rdi, [r15]
    lea rax, [r15 + LIST_STORAGE]
    cmp rdi, rax
    je .Lleave_storage
    release known=1, resolved=1
.Lfirst:
    mov [r15], r9
.Linstall:
    mov [r15 + 16], r13
    mov rax, [r15]
    add rax, r12
    add [r15 + 8], rbx
    jmp .Lgrown
    # The storage in the header's block stays with the header and is charged no more.
.Lleave_storage:
    lea rdi, [r15 - 16]
    mov rsi, [rdi]
    refund
    xor eax, eax
    mov [rdi + 8], rax
    jmp .Lfirst
.Lslab_storage:
    mov r9, [r15 + 24]
    slab_allocate .Lrestore_price
    jmp .Lreserved
.Linitial:
    push r15
    push r13
    push r12
    push rbx
    mov r15, r8
    mov r13, rdx
    mov rbx, rdx
    mov r12, rsi
    xor r9d, r9d
    mov rdi, r10
    jmp .Lcapacity
.Loverflow:
    mov rax, -1
    jmp .Lrefuse
    # The charge fits 64 bits even where the rounded payload does not.
.Lrestore_denied:
    mov rax, rbx
.Lrestore_price:
    pop rbx
    add rsp, 8
.Lrefuse:
    mov r11, [rdi + 24]
    not r11
    mov [rdi + CAUSE_REQ - STATE], rax
    mov [rdi + CAUSE_REQ - STATE + 8], r11
    jmp .Ldenied
.Lgrown:
    finish .Ldenied, rbx, r12, r13, r15
.Lres_trap:
    ud2
    # A worker's header has bit 63 set and is not the boot thread's to change either.
.Lres_boot:
    mov rax, [rdi - 16]
    test rax, rax
    jns .Lres_go
    jmp .Lres_trap

    # Growth has pushed six words. The entry check has pushed none and slab_allocate
    # pushes three more. Give growth its own terminal PCs after the pop_free traps.
    .subsection 1
.Lresize_trap:
    ud2
.Lres_memory:
    host_memory
    .previous

# The profiler subtracts one from a return PC. Attribute the header to
# the last byte of the Hirsel call rel32 and storage to its opcode, so
# the two lifetimes stay distinct at the same source location.
.macro storage_site dst, caller
    mov \dst, [rsp + \caller]
    sub \dst, 4
.endm

.macro list_frame
    push r15
    push r13
    sub rsp, 24
.endm

.section .text.list_one_block,"ax"
    # list_one_block(stride=rdi, count=rsi, logical=rdx, alignment=rcx) -> a list of count items
    # as list_new and list_reserve leave it, with its storage in the header's block if it fits.
    mov r8, rdx
    cmp rcx, 16
    ja .Lone_separate
    mov rax, rsi
    mul rdi
    jo .Lone_separate
    lea r9, [rax - 1]
    cmp r9, LIST_STORAGE_LIMIT
    jae .Lone_separate
    lea r9, [rax + LIST_STORAGE]
    # MEM-28: the first storage stays behind on growth to at least max(2*count, 4).
    # Only a narrower logical width needs checking, so the product is at most 4*480.
    cmp rdi, r8
    je .Lone_price
    jb .Lone_fits
    lea r10, [rsi+rsi]
    mov r11d, 4
    cmp r10, r11
    cmovb r10, r11
    imul r10, r8
    add r10, 7
    and r10, -8
    cmp rax, r10
    ja .Lone_separate
.Lone_fits:
    mov rax, rsi
    mul r8
    jo .Lone_separate
.Lone_price:
    add rax, 7
    jc .Lone_separate
    and rax, -8
    mov r8, rax
.ifndef HIRSEL_DEBUG_HEAP
    # A returned block on the boot thread needs no frame. Its charge can still
    # displace cached mappings, exactly as for a block from the bump arena.
    mov edi, STATE
    mov rcx, [rdi + MT_FLAG]
    or rcx, [rdi + OBSERVE - STATE]
    jne .Lone_slow
    mov r11, [rdi + 24]
    add r11, r8
    jc .Lone_slow
    lea rcx, [r9 + 15]
    shr rcx, 4
    lea r10, [rdi + 8*rcx + 64]
    mov rax, [r10]
    test rax, rax
    je .Lone_slow
    pop_free r10
    commit_block r8, rcx
    lea rcx, [rax + LIST_STORAGE]
    mov [rax], rcx
    mov [rax + 8], rsi
    mov [rax + 16], rsi
    mov qword ptr [rax + 24], 0
    trim_cache
    xor edx, edx
    ret
.Lone_slow:
.endif
    list_frame
    mov r15, r8
    mov r13, rsi
    mov rsi, r9
.Ltake_block:
    load_state rdi, rax
    allocate r15, .Lone_denied, 40, zero=0, resolved=1
    xor edx, edx
    mov [rax + 24], rdx
    test r13, r13
    je .Lreserve_apart
    lea rcx, [rax + LIST_STORAGE]
    mov [rax], rcx
    mov [rax + 8], r13
    mov [rax + 16], r13
.Lone_made:
    add rsp, 24
    pop r13
    pop r15
    ret
.Lone_separate:
    list_frame
    cmp rcx, 16
    jbe .Lapart
    test rsi, rsi
    je .Lapart
    mov rax, rsi
    mul rdi
    jo .Laligned_ovf
    mov r9, rax
    mov rax, rsi
    mul r8
    jo .Laligned_ovf
    add rax, 7
    jc .Laligned_ovf
    and rax, -8
    mov r15, rax
    mov [rsp + 8], rsi
    mov [rsp + 16], rcx
    mov rsi, r9
    cmp qword ptr [rsp + 16], 0x7fffffff
    ja .Lsized
    add rsi, rcx
    jc .Laligned_ovf
    add rsi, 16
    jc .Laligned_ovf
.Lsized:
    storage_site r10, 40
    mov [rsp], r10
    load_state rdi, rax
    allocate r15, .Lone_denied, 0, zero=2, resolved=1
    xor r15d, r15d
    # Cleared items fill a block of their own, as list_reserve leaves them.
    mov r13, rax
    cmp qword ptr [rsp + 16], 0x7fffffff
    ja .Lplaced
    # Aligned items follow a header of their own, which leads a release to the block.
    mov rcx, [rsp + 16]
    lea r13, [rax + rcx + 31]
    neg rcx
    and r13, rcx
    sub rax, 16
    mov [r13 - 24], rax
    mov r9d, ALIGNED_CLASS
    or r9, [rdi + EPOCH - STATE]
    mov [r13 - 16], r9
    mov [r13 - 8], r15
.Lplaced:
    mov esi, LIST_STORAGE
    allocate r15, .Lone_denied, 40, zero=0, resolved=1
    mov rsi, [rsp + 8]
    xor edx, edx
    mov [rax], r13
    mov [rax + 8], rsi
    mov [rax + 16], rsi
    mov [rax + 24], rdx
    jmp .Lone_made
.Laligned_ovf:
    load_state rdi, rax
    mov r15, -1
    mov r11, [rdi + 24]
    not r11
    mov [rdi + CAUSE_REQ - STATE], r15
    mov [rdi + CAUSE_REQ - STATE + 8], r11
    jmp .Lone_denied
.Lapart:
    mov [rsp], rdi
    mov [rsp + 8], rsi
    mov [rsp + 16], r8
    mov esi, LIST_STORAGE
    xor r15d, r15d
    xor r13d, r13d
    jmp .Ltake_block
.Lreserve_apart:
    mov [rax], rdx
    mov [rax + 8], rdx
    mov [rax + 16], rdx
    cmp qword ptr [rsp + 8], 0
    je .Lone_made
    mov r13, rax
    mov r10, rdi
    storage_site r11, 40
    mov r8, rax
    xor edi, edi
    mov rsi, [rsp]
    mov rdx, [rsp + 8]
    mov rcx, [rsp + 16]
    # The placer binds this call to list_reserve.
    .byte 0xe8
    .long 0
    mov rax, r13
    test edx, edx
    je .Lone_made
    mov rdi, r13
    release known=1, header=1
.Lone_denied:
    mov edx, 7
    jmp .Lone_made
    host_memory

.section .text.list_detach,"ax"
    # list_detach(list=rdi, stride=rsi) moves storage out of the header's block into one of the
    # same capacity, with its charge, so the list is as if its storage had never shared a block.
    # It admits nothing, so no limit refuses it. The bytes left behind are uncharged.
    lea rax, [rdi + LIST_STORAGE]
    cmp [rdi], rax
    je .Linside
    xor eax, eax
    xor edx, edx
    ret
.Linside:
    mov r9d, STATE
    cmp qword ptr [STATE + MT_FLAG], 0
    je .Ldet_go
    worker_state r9, rax, .Ldet_boot
    check_owner r9, r10, r10b, [rdi-9], .Ldet_trap
.Ldet_go:
    push r15
    push r13
    push r12
    push rbx
    mov r15, rdi
    mov rdi, r9
    mov r12, [r15 + 8]
    imul r12, rsi
    imul rsi, [r15 + 16]
    xor ebx, ebx
    mov r11, rdi
    allocate rbx, .Ldet_denied, 32, zero=0, resolved=1
    movzx ecx, byte ptr [rax - 16]
    mov rdx, [r15 - 16]
    and rdx, -256
    or rdx, rcx
    mov [rax - 16], rdx
    mov rcx, [r15 - 8]
    mov [rax - 8], rcx
    # Both payloads are whole multiples of 16 bytes.
    add r12, 15
    and r12, -16
    je .Lmoved
.Lmove_items:
    movups xmm0, [r15 + r12 + LIST_STORAGE - 16]
    movups [rax + r12 - 16], xmm0
    sub r12, 16
    jne .Lmove_items
.Lmoved:
    mov [r15], rax
    xor eax, eax
    mov [r15 - 8], rax
    finish .Ldet_denied, rbx, r12, r13, r15
.Ldet_trap:
    ud2
.Ldet_boot:
    mov rax, [rdi - 16]
    test rax, rax
    jns .Ldet_go
    jmp .Ldet_trap

.section .text.free,"ax"
    release give=1
    xor eax, eax
    xor edx, edx
    ret

.section .text.free_list,"ax"
    test rdi, rdi
    je .Lempty
.ifndef HIRSEL_DEBUG_HEAP
    # A list still in its one block, which the boot thread charged to no scope.
    lea rax, [rdi + LIST_STORAGE]
    cmp [rdi], rax
    jne .Lfree_other
    movzx ecx, byte ptr [rdi - 16]
    cmp ecx, RETURN_CLASS
    jae .Lfree_other
    mov rdx, [STATE + MT_FLAG]
    or rdx, [OBSERVE]
    or rdx, [BOUND]
    jne .Lfree_other
    mov rdx, [LIMIT]
    sub rdx, [rdi - 8]
    jb .Lfree_other
    mov [LIMIT], rdx
    movabs rax, 0x7f000000000000ff
    and [rdi - 16], rax
    mov rdx, [FREE + 8*rcx]
    mov [rdi - 8], rdx
    sub rdi, 16
    mov [FREE + 8*rcx], rdi
    xor eax, eax
    xor edx, edx
    ret
.Lfree_other:
.endif
    movzx edx, byte ptr [rdi - 16]
    cmp edx, SLAB_CLASS
    je .Lempty
    mov r9, rdi
.ifdef HIRSEL_DEBUG_HEAP
    debug_live r9-16
.endif
    load_state r11, rdx
    mov rdi, [r9]
    test rdi, rdi
    je .Lheader
    lea rax, [r9 + LIST_STORAGE]
    cmp rdi, rax
    je .Lheader
    push r11
    release known=1, give=1, resolved=1, caller=8
    pop r11
.Lheader:
    mov rdi, r9
    release known=1, resolved=1, header=1, slab=0
.Lempty:
    xor eax, eax
    xor edx, edx
    ret

.section .text.arg_text,"ax"
    # arg_text(stack=rdi, skip=rsi) -> unmetered List[String] header [ptr_array, n, 0]
    # where each entry points to a (cstr, len, 0) header in host memory outside every limit.
    sub rsp, 24
    mov [rsp], rdi
    mov [rsp + 8], rsi
    mov rax, [rdi]
    lea rcx, [rsi + 1]
    xor r8d, r8d
    cmp rcx, rsi
    jb .Larg_count_ok
    cmp rax, rcx
    jbe .Larg_count_ok
    mov r8, rax
    sub r8, rcx
.Larg_count_ok:
    mov [rsp + 16], r8
    mov rsi, r8
    shl rsi, 5
    add rsi, 24
    xor edi, edi
    mov edx, 3
    mov r10d, 34
    mov r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    movabs rcx, -4096
    cmp rax, rcx
    ja 99f
    mov rdi, [rsp]
    mov rsi, [rsp + 8]
    mov r8, [rsp + 16]
    lea rdx, [rax + 24]
    mov [rax], rdx
    mov [rax + 8], r8
    mov QWORD PTR [rax + 16], 0
    lea r9, [rdx + r8 * 8]
    lea rsi, [rdi + rsi * 8 + 16]
    xor ecx, ecx
.Larg_loop:
    cmp rcx, r8
    jae .Larg_done
    mov r10, [rsi + rcx * 8]
    xor r11d, r11d
.Larg_scan:
    movzx edi, BYTE PTR [r10 + r11]
    test edi, edi
    je .Larg_store
    add r11, 1
    jmp .Larg_scan
.Larg_store:
    mov [rdx + rcx * 8], r9
    mov [r9], r10
    mov [r9 + 8], r11
    mov QWORD PTR [r9 + 16], 0
    add r9, 24
    add rcx, 1
    jmp .Larg_loop
.Larg_done:
    add rsp, 24
    xor edx, edx
    ret
    host_memory

# Memory points of a run started with HIRSEL_MEMORY_REPORT=FILE. POINTS holds the page
# mapped for them, or zero. The page starts with the record in the layout that
# core/hosts/prof_image/memory_points.hirsel reads as version 2.
.equ POINTS, 2272
.equ POINT_SEQUENCE, 32
.equ POINT_SKIPPED, 40
.equ POINT_COUNT, 48
.equ POINT_COUNTER, 56
.equ POINT_LIMIT, 64
.equ POINT_FREE_BLOCKS, 72
.equ POINT_FREE_BYTES, 80
.equ POINT_REST, 88
.equ POINT_KEPT, 96
.equ POINT_KEPT_LIMIT, 104
.equ POINT_OTHERS, 112
.equ POINT_REFUSED, 120
.equ POINT_CACHES, 128
.equ POINT_NAME, 136
.equ POINT_RESIDENT, 208
.equ POINT_ROWS, 280
.equ POINT_FD, 2048

# The start code calls this in place of the entry, which it then calls. rdi, rbx, r12 and
# r14 reach the entry unchanged.
.section .text.points_open,"ax"
    push rdi
    mov eax, STATE
    mov rsi, [rax + ENTRY_STACK]
.Lpoints_args:
    mov rax, [rsi]
    add rsi, 8
    test rax, rax
    jne .Lpoints_args
    mov rdx, rsi
    xor r13d, r13d
.Lpoints_env:
    mov rdi, [rsi]
    test rdi, rdi
    je .Lpoints_rest
    movabs rax, 0x4d5f4c4553524948
    cmp [rdi], rax
    jne .Lpoints_keep
    movabs rax, 0x45525f59524f4d45
    cmp [rdi + 8], rax
    jne .Lpoints_keep
    movabs rax, 0x3d54524f5045525f
    cmp [rdi + 13], rax
    jne .Lpoints_keep
    test r13, r13
    jne .Lpoints_next
    lea r13, [rdi + 21]
    jmp .Lpoints_next
.Lpoints_keep:
    mov [rdx], rdi
    add rdx, 8
.Lpoints_next:
    add rsi, 8
    jmp .Lpoints_env
.Lpoints_rest:
    test r13, r13
    je .Lpoints_enter
    # The auxiliary vector follows the null, so it moves down with the environment.
    mov [rdx], rdi
    xor r8d, r8d
.Lpoints_aux:
    mov rax, [rsi + 8]
    mov rcx, [rsi + 16]
    mov [rdx + 8], rax
    mov [rdx + 16], rcx
    add rsi, 16
    add rdx, 16
    cmp rax, 23                       # AT_SECURE
    jne .Lpoints_more
    mov r8, rcx
.Lpoints_more:
    test rax, rax
    jne .Lpoints_aux
    test r8, r8
    jne .Lpoints_enter
    mov rdi, -100
    mov rsi, r13
    mov edx, 0xa0441                  # O_WRONLY | O_CREAT | O_APPEND | O_NOFOLLOW | O_CLOEXEC
    mov r10d, 384
    mov eax, 257
    syscall
    cmp rax, 3
    jl .Lpoints_refuse
    mov r15, rax
    xor edi, edi
    mov esi, 4096
    mov edx, 3
    mov r10d, 34
    mov r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    test rax, rax
    js .Lpoints_unmapped
    movabs rcx, 0x504d4c4553524948
    mov [rax], rcx
    movabs rcx, 0x100000002
    mov [rax + 16], rcx
    mov ecx, 4096
    mov [rax + 24], rcx
    mov [rax + POINT_FD], r15
    mov ecx, CACHE_LIMIT
    mov [rax + POINT_KEPT_LIMIT], rcx
    mov ecx, STATE
    mov [rcx + POINTS], rax
.Lpoints_enter:
    mov rdi, [rsp]
    call .Lpoints_enter
    add rsp, 8
    ret
.Lpoints_unmapped:
    movabs rbx, 0x7070616d20656220
    jmp .Lpoints_named
.Lpoints_refuse:
    movabs rbx, 0x6e65706f20656220
    # A path byte outside printable ASCII shows as a question mark.
.Lpoints_named:
    mov rsi, r13
    mov ecx, 63
.Lpoints_show:
    movzx eax, byte ptr [rsi]
    test eax, eax
    je .Lpoints_shown
    sub eax, 32
    cmp eax, 95
    jb .Lpoints_plain
    mov [rsi], cl
.Lpoints_plain:
    add rsi, 1
    jmp .Lpoints_show
.Lpoints_shown:
    sub rsi, r13
    sub rsp, 120
    movabs rax, 0x7261747320746f6e
    mov [rsp], rax
    movabs rax, 0x524948203a646574
    mov [rsp + 8], rax
    movabs rax, 0x4f4d454d5f4c4553
    mov [rsp + 16], rax
    movabs rax, 0x524f5045525f5952
    mov [rsp + 24], rax
    mov eax, 0x223d54
    mov [rsp + 32], rax
    movabs rax, 0x746f6e6e61632022
    mov [rsp + 40], rax
    mov [rsp + 48], rbx
    mov eax, 0xa6465
    mov [rsp + 56], rax
    mov [rsp + 64], rsp
    mov ecx, 35
    mov [rsp + 72], rcx
    mov [rsp + 80], r13
    mov [rsp + 88], rsi
    lea rax, [rsp + 40]
    mov [rsp + 96], rax
    mov ecx, 19
    mov [rsp + 104], rcx
    mov edi, 2
    lea rsi, [rsp + 64]
    mov edx, 3
    mov eax, 20
    syscall
    mov edi, 103
    mov eax, 231
    syscall

# rcx is the page, or the routine is over. Only the boot thread writes records. A call on
# another leaves the skipped word set, which every later record shows.
.macro points_page
    mov esi, STATE
    mov rcx, [rsi + POINTS]
    test rcx, rcx
    je .Lpoints_off\@
    mov rax, [rsi + MT_FLAG]
    test rax, rax
    je .Lpoints_boot\@
    xor eax, eax
    mov rax, qword ptr fs:[rax]
    cmp [rsi + BOOT_TID], rax
    je .Lpoints_boot\@
    mov eax, 1
    mov [rcx + POINT_SKIPPED], rax
.Lpoints_off\@:
    xor eax, eax
    xor edx, edx
    ret
.Lpoints_boot\@:
.endm

# idle_return(): a program with nothing to do gives back what it holds past its charge,
# within the same allowance.
.section .text.idle_return,"ax"
    load_state r11, rdx
    mov rdx, [r11 + FREED]
    give_back times=0
    xor eax, eax
    xor edx, edx
    ret

# memory_point(words): the name's bytes and length, then the count.
.section .text.memory_point,"ax"
    points_page
    push rbx
    push r12
    mov rax, [rdi + 16]
    mov [rcx + POINT_COUNT], rax
    pxor xmm0, xmm0
    movups [rcx + POINT_NAME + 8], xmm0
    movups [rcx + POINT_NAME + 24], xmm0
    movups [rcx + POINT_NAME + 40], xmm0
    movups [rcx + POINT_NAME + 56], xmm0
    mov rdx, [rdi + 8]
    mov rdi, [rdi]
    cmp rdx, 64
    jbe .Lpoint_named
    mov edx, 64
.Lpoint_named:
    mov [rcx + POINT_NAME], rdx
.Lpoint_name:
    test rdx, rdx
    je .Lpoint_charge
    sub rdx, 1
    movzx eax, byte ptr [rdi + rdx]
    mov [rcx + rdx + POINT_NAME + 8], al
    jmp .Lpoint_name
    # The outermost open bound holds the root's own counter.
.Lpoint_charge:
    mov rax, [rsi + 24]
    mov rdx, [rsi + 32]
.Lpoint_bound:
    test rdx, rdx
    je .Lpoint_root
    mov rax, [rdx]
    mov rdx, [rdx + 8]
    jmp .Lpoint_bound
.Lpoint_root:
    mov [rcx + POINT_COUNTER], rax
    mov rax, [rsi + ROOT_LIMIT]
    mov [rcx + POINT_LIMIT], rax
    mov rax, [rsi + 8]
    sub rax, [rsi]
    mov [rcx + POINT_REST], rax
    mov rax, [rsi + CACHE + 8]
    mov [rcx + POINT_KEPT], rax
    mov rax, [rsi + MT_FLAG]
    test rax, rax
    je .Lpoint_alone
    mov rax, [rsi + MT_WORKERS]
.Lpoint_alone:
    mov [rcx + POINT_OTHERS], rax
    xor r8d, r8d
    xor r9d, r9d
    mov edi, 1
.Lpoint_class:
    mov eax, edi
    shl rax, 4
    cmp edi, 128
    jbe .Lpoint_size
    block_size rax, rdi
.Lpoint_size:
    add rax, 16
    mov rdx, [rsi + 8*rdi + FREE - STATE]
.Lpoint_block:
    test rdx, rdx
    je .Lpoint_listed
    add r8, 1
    add r9, rax
    mov rdx, [rdx + 8]
    jmp .Lpoint_block
.Lpoint_listed:
    add edi, 1
    cmp edi, LAST_CLASS
    jbe .Lpoint_class
    mov rdi, [rsi + RUNS]
    test rdi, rdi
    je .Lpoint_runs_counted
    lea rdi, [rdi + RUN_READY - RUN_OLDER]
.Lpoint_run:
    mov rdi, [rdi + RUN_OLDER]
    test rdi, rdi
    je .Lpoint_runs_counted
    # What a run has not handed out counts as one block.
    mov rax, [rdi + RUN_CLASS]
    add rax, 1
    shl rax, 4
    imul rax, [rdi + RUN_LIVE]
    add r8, 1
    add r9, RUN_BYTES - RUN_HEADER
    sub r9, rax
    jmp .Lpoint_run
.Lpoint_runs_counted:
    mov rax, [rsi + AWAY]
    sub r9, rax
    mov rbx, [rsi + POINTS]
    mov [rbx + POINT_FREE_BLOCKS], r8
    mov [rbx + POINT_FREE_BYTES], r9
    # The first 64 bytes of the kernel's totals, whose second word counts resident pages.
    sub rsp, 24
    movabs rax, 0x65732f636f72702f
    mov [rsp], rax
    movabs rax, 0x6d746174732f666c
    mov [rsp + 8], rax
    xor eax, eax
    mov [rsp + 16], rax
    mov rdi, -100
    mov rsi, rsp
    mov edx, 0x80000
    xor r10d, r10d
    mov eax, 257
    syscall
    add rsp, 24
    mov r12, rax
    test rax, rax
    js .Lpoint_resident
    mov rdi, rax
    lea rsi, [rbx + POINT_RESIDENT + 8]
    mov edx, 64
    xor eax, eax
    syscall
    mov rdi, r12
    mov r12, rax
    mov eax, 3
    syscall
.Lpoint_resident:
    mov [rbx + POINT_RESIDENT], r12
    mov rcx, [rbx + POINT_CACHES]
    shl rcx, 6
    lea r12, [rcx + POINT_ROWS + 8]
    mov [rbx + 8], r12
    mov rax, [rbx]
    mov [rbx + rcx + POINT_ROWS], rax
    # A failed write leaves a gap in the sequence, which the reader names.
    mov rsi, rbx
.Lpoint_write:
    mov rdi, [rbx + POINT_FD]
    mov rdx, r12
    mov eax, 1
    syscall
    cmp rax, -4
    je .Lpoint_write
    test rax, rax
    jle .Lpoint_written
    add rsi, rax
    sub r12, rax
    jne .Lpoint_write
.Lpoint_written:
    mov rax, [rbx + POINT_SEQUENCE]
    add rax, 1
    mov [rbx + POINT_SEQUENCE], rax
    restore r12, rbx
    xor eax, eax
    xor edx, edx
    ret

# memory_cache(words): the name's bytes and length, the bytes held, whether there is a cap
# and the cap. A row is the first 32 bytes of the name, their length and those three words.
.section .text.memory_cache,"ax"
    points_page
    sub rsp, 72
    pxor xmm0, xmm0
    movups [rsp], xmm0
    movups [rsp + 16], xmm0
    mov rdx, [rdi + 8]
    mov rsi, [rdi]
    cmp rdx, 32
    jbe .Lcache_named
    mov edx, 32
.Lcache_named:
    mov [rsp + 32], rdx
.Lcache_name:
    test rdx, rdx
    je .Lcache_find
    sub rdx, 1
    movzx eax, byte ptr [rsi + rdx]
    mov [rsp + rdx], al
    jmp .Lcache_name
.Lcache_find:
    mov rdx, [rcx + POINT_CACHES]
    lea rsi, [rcx + POINT_ROWS]
.Lcache_row:
    test rdx, rdx
    je .Lcache_new
    xor r8d, r8d
.Lcache_same:
    mov rax, [rsp + r8]
    cmp [rsi + r8], rax
    jne .Lcache_other
    add r8, 8
    cmp r8, 40
    jne .Lcache_same
    jmp .Lcache_set
.Lcache_other:
    add rsi, 64
    sub rdx, 1
    jmp .Lcache_row
.Lcache_new:
    mov rdx, [rcx + POINT_CACHES]
    cmp rdx, 16
    je .Lcache_refuse
    add rdx, 1
    mov [rcx + POINT_CACHES], rdx
    movups xmm0, [rsp]
    movups [rsi], xmm0
    movups xmm0, [rsp + 16]
    movups [rsi + 16], xmm0
    mov rax, [rsp + 32]
    mov [rsi + 32], rax
.Lcache_set:
    movups xmm0, [rdi + 16]
    movups [rsi + 40], xmm0
    mov rax, [rdi + 32]
    mov [rsi + 56], rax
    jmp .Lcache_done
.Lcache_refuse:
    mov eax, 1
    mov [rcx + POINT_REFUSED], rax
.Lcache_done:
    add rsp, 72
    xor eax, eax
    xor edx, edx
    ret
