# Linux LP64 native adapters. No linked objects: `hirsel self-host linux-runtime` encodes
# these as ordinary members. Each IMPORT must be bound by the verified placer.
.intel_syntax noprefix
.equ STATE, 0x3ff000
# A list made in one block has its storage this far from its header.
.equ LIST_STORAGE, 32
.equ LIST_STORAGE_LIMIT, 480
.macro IMPORT
    call [rip+0]
.endm

# Copy exactly \count bytes from disjoint \source to \destination. Full tails overlap the
# preceding move, and fewer than 8 bytes go one at a time so spare capacity is never read.
.macro COPY_EXACT source, destination, count
    cmp \count, 32
    jb .Lcopy_small\@
    cmp \count, 64
    jbe .Lcopy_tail\@
.Lcopy_more\@:
    movups xmm0, [\source]
    movups xmm1, [\source+16]
    movups [\destination], xmm0
    movups [\destination+16], xmm1
    add \source, 32
    add \destination, 32
    sub \count, 32
    cmp \count, 64
    ja .Lcopy_more\@
.Lcopy_tail\@:
    movups xmm0, [\source]
    movups xmm1, [\source+16]
    movups [\destination], xmm0
    movups [\destination+16], xmm1
    cmp \count, 32
    je .Lcopy_done\@
    lea r10, [\source+\count-32]
    lea r11, [\destination+\count-32]
    movups xmm0, [r10]
    movups xmm1, [r10+16]
    movups [r11], xmm0
    movups [r11+16], xmm1
    jmp .Lcopy_done\@
.Lcopy_small\@:
    cmp \count, 16
    jb .Lcopy_bytes\@
    movups xmm0, [\source]
    movups [\destination], xmm0
    cmp \count, 16
    je .Lcopy_done\@
    lea r10, [\source+\count-16]
    lea r11, [\destination+\count-16]
    movups xmm0, [r10]
    movups [r11], xmm0
    jmp .Lcopy_done\@
.Lcopy_bytes\@:
    cmp \count, 8
    jb .Lcopy_short\@
    mov r10, [\source]
    mov r11, [\source+\count-8]
    mov [\destination], r10
    mov [\destination+\count-8], r11
    jmp .Lcopy_done\@
.Lcopy_short\@:
    test \count, \count
    je .Lcopy_done\@
.Lcopy_byte\@:
    movzx r10d, BYTE PTR [\source]
    mov BYTE PTR [\destination], r10b
    add \source, 1
    add \destination, 1
    sub \count, 1
    jne .Lcopy_byte\@
.Lcopy_done\@:
.endm

# The compiler reserves r14 across every call. It holds the Context of this fiber.
# Save every SysV callee-save register that the compiler may write. Five saves
# keep the stack aligned for the compiler and for the runtime calls below.
.macro ENTER_TASK
    push rbx
    push r14
    push r15
    sub rsp, 16
    mov [rsp], r12
    mov [rsp+8], r13
    mov r14, rdi
.endm
.macro LEAVE_TASK
    mov r12, [rsp]
    mov r13, [rsp+8]
    add rsp, 16
    pop r15
    pop r14
    pop rbx
    ret
.endm

# Before the root enters or a child starts, the host owns an unused
# primary cause. A runtime refusal has already installed it (status 255).
# Translate the remaining checked scalar failures at the callback boundary.
.macro FINISH
    mov eax, 0
    mov r11, rdx
    and edx, 255
    test edx, edx
    je .Ldone\@
    mov r10, r11
    shr r10, 8
    shl r10, 9
    shr r10, 9
    shr r11, 63
    cmp edx, 255
    je .Lrecorded\@
    mov esi, 0
    cmp edx, 1
    je .Lraise\@
    mov esi, 2
    cmp edx, 8
    je .Lraise\@
    mov esi, 1
    cmp edx, 3
    je .Lraise\@
    mov esi, 3
.Lraise\@:
    test r11, r11
    je .Lappend\@
    add esi, 128
.Lappend\@:
    mov rdi, r14
    mov rdx, r10
    IMPORT
    jmp .Lfailed\@
.Lrecorded\@:
    test r10, r10
    je .Lfailed\@
    mov rax, [r14 + 200]
    test rax, rax
    je .Lfailed\@
    test r11, r11
    jne .Lset_site\@
    # The kernel keeps a link of the chain in ctx + 632 (causes.hirsel). A cause's own link is
    # its fifth word.
    mov rcx, [r14 + 632]
    test rcx, rcx
    je .Ltail_site\@
    lea rax, [rcx - 32]
.Ltail_site\@:
    mov rcx, [rax + 32]
    test rcx, rcx
    je .Lset_site\@
    mov rax, rcx
    jmp .Ltail_site\@
.Lset_site\@:
    mov rcx, [rax + 24]
    test rcx, rcx
    jne .Lfailed\@
    mov [rax + 24], r10
.Lfailed\@:
    mov eax, 1
.Ldone\@:
.endm

# A callback is entered as (Context, a, b, c, d, e, f) and its body takes (a, b, c, d, e, f).
# The seventh argument is above the return address and the five words ENTER_TASK saves.
.section .text.task_prologue
    ENTER_TASK
    mov rdi, rsi
    mov rsi, rdx
    mov rdx, rcx
    mov rcx, r8
    mov r8, r9
    mov r9, [rsp+48]

.section .text.task_epilogue
    LEAVE_TASK

.section .text.task_status
    test rdx, rdx
    je .Lstatus_ok
    sub rsp, 8
    FINISH
    add rsp, 8
.Lstatus_ok:
    ret

.section .text.task_spawn
    # Native (grant, bytes, input, body, &layout, site). SysV sret,
    # Context, grant, bytes, input, body; Layout and site by value on stack.
    sub rsp, 104
    mov [rsp+64], r9
    mov r9, rcx
    mov rcx, rsi
    mov rsi, r14
    mov rax, rdi
    lea rdi, [rsp+72]
    .irp off,0,8,16,24,32,40,48,56
    mov r10, [r8+\off]
    mov [rsp+\off], r10
    .endr
    mov r8, rdx
    mov rdx, rax
    IMPORT
    mov rax, [rsp+72]
    mov r11, [rsp+80]
    movzx edx, BYTE PTR [rsp+88]
    add rsp, 104
    test edx, edx
    je .Lspawn_done
    mov edx, 255
.Lspawn_done:
    ret

.section .text.task_join
    # Native (handle, result, site). SysV sret, ctx, handle, result, site.
    sub rsp, 24
    mov r8, rdx
    mov rcx, rsi
    mov rdx, rdi
    mov rdi, rsp
    mov rsi, r14
    IMPORT
    movzx eax, BYTE PTR [rsp]
    mov r11, [rsp+8]
    movzx edx, BYTE PTR [rsp+16]
    add rsp, 24
    test edx, edx
    je .Ljoin_done
    mov edx, 255
.Ljoin_done:
    ret

.section .text.task_try_join
    sub rsp, 8
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, r14
    IMPORT
    movzx eax, al
    mov r11, rdx
    xor edx, edx
    add rsp, 8
    ret

.macro VOID_CALL
    sub rsp, 8
    IMPORT
    add rsp, 8
    xor edx, edx
    ret
.endm

.section .text.task_cancel
    mov rsi, rdi
    mov rdi, r14
    VOID_CALL

.section .text.task_causes_drop
    VOID_CALL

.section .text.task_limit_exit
    mov rdi, r14
    VOID_CALL

.section .text.task_limit_enter
    sub rsp, 24
    mov rdx, rdi
    mov rsi, r14
    mov rdi, rsp
    IMPORT
    mov rax, [rsp]
    mov r11, [rsp+16]
    xor edx, edx
    add rsp, 24
    ret

.macro STATUS_CALL
    mov rsi, rdi
    mov rdi, r14
    sub rsp, 8
    IMPORT
    add rsp, 8
    xor edx, edx
    movzx eax, al
    test eax, eax
    je .Lreturned\@
    mov edx, 255
.Lreturned\@:
    ret
.endm

# A guard and a large charge pass their failure location short when the source's number and
# the place both fit 16 bits: the number above the place in one 32-bit word. A full location
# is never below 2^32, because its number starts at one.
.macro WIDEN_SITE full, word, half
    mov rax, \full
    shr rax, 32
    jne .Lfull\@
    movzx eax, \half
    shr \word, 16
    shl \full, 32
    or \full, rax
.Lfull\@:
.endm

.section .text.task_tick
    mov rax, [r14+16]
    sub rax, 1
    mov [r14+16], rax
    jg .Lpaid
    WIDEN_SITE rdi, edi, di
    STATUS_CALL
.Lpaid:
    xor edx, edx
    ret

.section .text.task_check_cancel
    STATUS_CALL

// The check a waiting operation makes before anything else. Without a visible request it
// makes no call, so an observed run counts only explicit checks.
.section .text.task_poll_cancel
    movzx eax, BYTE PTR [r14+176]
    test eax, eax
    je .Lunrequested
    mov rax, [r14+184]
    test rax, rax
    jne .Lunrequested
    STATUS_CALL
.Lunrequested:
    xor edx, edx
    ret

// Context.task points to the scheduler's Task, whose input starts with
// the spawn grant. The root has no Task and reads Config.root_limit.
.section .text.task_root_limit
    mov rax, [r14+232]
    test rax, rax
    je .Lroot_config
    mov rax, [rax+64]
    jmp .Lread_limit
.Lroot_config:
    mov rax, [r14+160]
.Lread_limit:
    mov rax, [rax]
    xor edx, edx
    ret

.section .text.task_work_steps
    mov r9, rcx
    mov rcx, rsi
    xor eax, eax
    test rdi, rdi
    je .Lwork_add_weight
    mov rax, rdi
    sub rax, 1
    shr rax, cl
    add rax, 1
.Lwork_add_weight:
    add rax, rdx
    jc .Lwork_slow
    mov r10, [r14+16]
    cmp rax, r10
    jae .Lwork_slow
    sub r10, rax
    mov [r14+16], r10
    xor edx, edx
    ret
.Lwork_slow:
    WIDEN_SITE r9, r9d, r9w
    mov r8, r9
    mov rcx, rdx
    mov rdx, rsi
    STATUS_CALL

.section .text.task_foreign_call
    mov r8, rcx
    mov rcx, rdx
    mov rdx, rsi
    STATUS_CALL

.section .text.task_drop
    xor edx, edx
    test rdi, rdi
    je .Lempty
    STATUS_CALL
.Lempty:
    ret

.section .text.task_raise_capacity
    sub rsp, 8
    mov rcx, rdx
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, r14
    IMPORT
    add rsp, 8
    mov edx, 255
    ret

.section .text.task_raise_string
    # Borrowed static bytes (capacity zero), live for the entire image.
    sub rsp, 8
    test rdi, rdi
    je .Lassert
    mov rdx, [rdi]
    mov rcx, [rdi+8]
    jmp .Lmessage
.Lassert:
    # Keep the six static bytes inside a decoded immediate, pinned by code.
.Ltext:
    movabs rax, 0x747265737361
    lea rax, [rip+.Ltext]
    add rax, 2
    mov rdx, rax
    mov ecx, 6
.Lmessage:
    xor r8d, r8d
    mov rdi, r14
    IMPORT
    add rsp, 8
    mov edx, 255
    ret

.section .text.task_step_enter
    mov rcx, rdx
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, r14
    sub rsp, 8
    IMPORT
    movzx eax, al
    xor edx, edx
    add rsp, 8
    ret

.section .text.task_step_clamped
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, r14
    VOID_CALL

.section .text.task_step_leave
    mov rdi, r14
    VOID_CALL

.section .text.task_step_catch
    mov rdi, r14
    sub rsp, 8
    IMPORT
    movzx eax, al
    mov r11, rdx
    xor edx, edx
    add rsp, 8
    ret

.section .text.task_test_start
    # Save initial argc/argv pointer (r12 from shell_start) in writable STATE[0].
    mov eax, STATE
    mov [rax], r12
    sub rsp, 384
    xor eax, eax
    mov rdi, rsp
    mov ecx, 48
.Ltzero:
    mov [rdi], rax
    add rdi, 8
    sub ecx, 1
    jne .Ltzero
    mov [rsp], r13
    # Grant Tasks, and with bit 58 say that the process exits after the run.
    movabs rax, 0x400000000000200
    mov [rsp+40], rax
    mov DWORD PTR [rsp+48], 1
    mov DWORD PTR [rsp+52], 2
    lea rax, [rsp+320]
    mov [rsp+56], rax
    mov QWORD PTR [rsp+64], 1
    mov QWORD PTR [rsp+320], 9
    mov rax, [rbx]
    mov [rsp+360], rax
    lea rax, [rbx+8]
    mov [rsp+352], rax
    mov rdi, rsp
    lea rsi, [rsp+336]
    lea rdx, [rsp+352]
    lea rax, [rip+.Ltroot]
    mov rcx, rax
    IMPORT
    movzx edi, al
    mov eax, 231
    syscall
    ud2
.Ltroot:
    ENTER_TASK
    mov r15, [rsi+24]
    mov rsi, [r15]
    mov eax, STATE
    mov rdi, [rax]
    sub rsp, 16
    mov [rsp], rdx
    .byte 0xe8
    .long 0
    mov r15, [rsp]
    add rsp, 16
    test rdx, rdx
    jne .Ltroot_end
    test rax, rax
    je .Ltroot_end
    mov eax, 2
    mov [r15], al
    mov [r15+1], r11b
.Ltroot_end:
    FINISH
    LEAVE_TASK

.section .text.task_stack_check
    mov rax, [r14+24]
    cmp rsp, rax
    jb .Lstack_out
    xor edx, edx
    ret
.Lstack_out:
    WIDEN_SITE rdi, edi, di
    STATUS_CALL

.section .text.task_isolate_enter
    mov rsi, rdi
    mov rdi, r14
    sub rsp, 8
    IMPORT
    movzx eax, al
    mov r11, rdx
    xor edx, edx
    add rsp, 8
    ret

.section .text.task_isolate_leave
    mov rdi, r14
    VOID_CALL

.section .text.task_isolate_catch
    sub rsp, 8
    mov rdx, rdi
    FINISH
    mov rdi, r14
    IMPORT
    add rsp, 8
    movzx edx, dl
    test edx, edx
    je .Liso_ok
    mov edx, 255
.Liso_ok:
    ret

.section .text.task_reserve_pair
    mov rsi, rdi
    mov rdi, r14
    sub rsp, 8
    IMPORT
    mov r11, rdx
    xor edx, edx
    add rsp, 8
    ret

.section .text.task_reserve_catch
    push rsi
    mov rdx, rdi
    FINISH
    mov rsi, [rsp]
    mov rdi, r14
    IMPORT
    add rsp, 8
    movzx edx, dl
    test edx, edx
    je .Lreserve_ok
    mov edx, 255
.Lreserve_ok:
    ret

.section .text.task_fail_causes
    STATUS_CALL

.section .text.task_clean_fail
    sub rsp, 24
    mov [rsp+8], r12
    mov r12, rsi
    mov rdx, rdi
    FINISH
    test eax, eax
    je .Lcf_done
    movzx eax, BYTE PTR [r12+40]
    or eax, 1
    mov BYTE PTR [r12+40], al
.Lcf_done:
    mov r12, [rsp+8]
    add rsp, 24
    xor edx, edx
    ret

.section .text.task_client_drop
    test rdi, rdi
    je .Lclient_empty
    mov rsi, rdi
    mov rdi, r14
    VOID_CALL
.Lclient_empty:
    xor edx, edx
    ret

.section .text.task_conn_new
    sub rsp, 24
    mov [rsp], r9
    mov [rsp+8], rdi
    mov r9, r8
    mov r8, rcx
    mov rcx, rdx
    mov rdx, rsi
    mov rsi, r14
    IMPORT
    mov rdi, [rsp+8]
    movzx edx, BYTE PTR [rdi+24]
    add rsp, 24
    test edx, edx
    je .Lconn_new_done
    mov edx, 255
.Lconn_new_done:
    ret

.macro CONN_TRANSFER
    sub rsp, 8
    mov r8, rcx
    mov rcx, rdx
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, r14
    IMPORT
    add rsp, 8
.endm

.macro CONN_STATUS
    mov edx, eax
    shr edx, 8
    and edx, 255
    test edx, edx
    je .Lconn_ok\@
    mov edx, 255
.Lconn_ok\@:
    ret
.endm

.section .text.task_conn_send
    CONN_TRANSFER
    movzx eax, ax
    CONN_STATUS

.section .text.task_conn_receive
    CONN_TRANSFER
    mov r11, rdx
    CONN_STATUS

.section .text.task_conn_receive_until
    sub rsp, 8
    mov rax, [rdi+40]
    mov [rsp], rax
    mov rsi, [rdi]
    mov rdx, [rdi+8]
    mov rcx, [rdi+16]
    mov r8, [rdi+24]
    mov r9, [rdi+32]
    mov rdi, r14
    IMPORT
    add rsp, 8
    mov r11, rdx
    CONN_STATUS

.section .text.task_channel_new
    # Native (cap, &Value, site, out_ptr). SysV sret, ctx, cap, site; Value on stack.
    sub rsp, 72
    mov [rsp+64], rcx
    mov rcx, rdx
    mov rdx, rdi
    .irp off,0,8,16,24
    mov r10, [rsi+\off]
    mov [rsp+\off], r10
    .endr
    mov rsi, r14
    lea rdi, [rsp+32]
    IMPORT
    mov r8, [rsp+64]
    mov rax, [rsp+32]
    mov [r8], rax
    mov rax, [rsp+40]
    mov [r8+8], rax
    mov rax, [rsp+48]
    mov [r8+16], rax
    movzx edx, BYTE PTR [rsp+56]
    add rsp, 72
    test edx, edx
    je .Lcn_ok
    mov edx, 255
.Lcn_ok:
    ret

.section .text.task_channel_send
    sub rsp, 8
    mov rcx, rdx
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, r14
    IMPORT
    add rsp, 8
    mov edx, eax
    shr edx, 8
    and edx, 255
    movzx eax, al
    test edx, edx
    je .Lcs_ok
    mov edx, 255
.Lcs_ok:
    ret

.section .text.task_channel_try_send
    sub rsp, 8
    IMPORT
    add rsp, 8
    movzx eax, al
    xor edx, edx
    ret

.section .text.task_channel_receive
    sub rsp, 8
    mov rcx, rdx
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, r14
    IMPORT
    add rsp, 8
    mov edx, eax
    shr edx, 8
    and edx, 255
    movzx eax, al
    test edx, edx
    je .Lcr_ok
    mov edx, 255
.Lcr_ok:
    ret

.section .text.task_channel_try_receive
    sub rsp, 8
    IMPORT
    add rsp, 8
    movzx eax, al
    xor edx, edx
    ret

.section .text.task_sender_drop
    test rdi, rdi
    je .Lsd_empty
    VOID_CALL
.Lsd_empty:
    xor edx, edx
    ret

.section .text.task_receiver_drop
    xor edx, edx
    test rdi, rdi
    je .Lrd_empty
    STATUS_CALL
.Lrd_empty:
    ret

.section .text.task_list_new
    # Allocates 32-byte list header [data=0, len=0, cap=0, charge=0] with 0 logical charge.
    # Both imports clear the block, so its four words are already zero.
    sub rsp, 56
    mov rdi, r14
    mov esi, 32
    xor edx, edx
    IMPORT
    test rax, rax
    jne .Ltln_got
    mov QWORD PTR [rsp], 0
    mov QWORD PTR [rsp+8], 0
    lea rdi, [rsp+16]
    mov rsi, r14
    xor edx, edx
    mov ecx, 32
    mov r8d, 8
    xor r9d, r9d
    IMPORT
    mov rax, [rsp+16]
    test rax, rax
    je .Ltln_oom
.Ltln_got:
    add rsp, 56
    xor edx, edx
    ret
.Ltln_oom:
    mov rdi, r14
    xor esi, esi
    mov rdx, [rsp+24]
    mov rcx, [rsp+32]
    IMPORT
    add rsp, 56
    mov edx, 255
    ret

.section .text.task_map_alloc
    # Native (physical, charge) -> ptr + 16; stores charge at [ptr].
    sub rsp, 72
    mov [rsp+56], rsi
    mov rcx, rdi
    add rcx, 16
    jb .Ltma_ovf
    mov [rsp+48], rcx
    mov rdi, r14
    mov rdx, rsi
    mov rsi, rcx
    IMPORT
    test rax, rax
    jne .Ltma_got
    mov rcx, [rsp+48]
    mov rsi, [rsp+56]
    mov QWORD PTR [rsp], 0
    mov QWORD PTR [rsp+8], 0
    lea rdi, [rsp+16]
    mov r9, rsi
    mov rsi, r14
    xor edx, edx
    mov r8d, 16
    IMPORT
    mov rax, [rsp+16]
    test rax, rax
    je .Ltma_oom
.Ltma_got:
    mov rcx, [rsp+56]
    mov [rax], rcx
    add rax, 16
    add rsp, 72
    xor edx, edx
    ret
.Ltma_ovf:
    mov QWORD PTR [rsp+24], -1
    mov QWORD PTR [rsp+32], 0
.Ltma_oom:
    mov rdi, r14
    xor esi, esi
    mov rdx, [rsp+24]
    mov rcx, [rsp+32]
    IMPORT
    add rsp, 72
    mov edx, 255
    ret

.section .text.task_free
    test rdi, rdi
    je .Ltf_empty
    sub rsp, 24
    sub rdi, 16
    mov [rsp+8], rdi
    mov rdx, [rdi]
    mov rsi, rdi
    mov rdi, r14
    IMPORT
    movzx eax, al
    test eax, eax
    jne .Ltf_done
    mov rsi, [rsp+8]
    mov rdx, [rsi]
    mov rdi, r14
    IMPORT
.Ltf_done:
    add rsp, 24
.Ltf_empty:
    xor edx, edx
    ret

.section .text.task_free_list
    test rdi, rdi
    je .Ltfl_empty
    sub rsp, 24
    mov [rsp+8], rdi
    mov rsi, [rdi]
    test rsi, rsi
    je .Ltfl_hdr
    lea rax, [rdi+LIST_STORAGE]
    cmp rsi, rax
    je .Ltfl_one
    mov rdx, [rdi+24]
    mov rdi, r14
    IMPORT
    movzx eax, al
    test eax, eax
    je .Ltfl_data
.Ltfl_hdr:
    mov rsi, [rsp+8]
    xor edx, edx
    mov rdi, r14
    IMPORT
    movzx eax, al
    test eax, eax
    je .Ltfl_header
    add rsp, 24
.Ltfl_empty:
    xor edx, edx
    ret
.Ltfl_data:
    mov rax, [rsp+8]
    mov rsi, [rax]
    mov rdx, [rax+24]
    mov rdi, r14
    IMPORT
    jmp .Ltfl_hdr
.Ltfl_header:
    mov rsi, [rsp+8]
    xor edx, edx
    mov rdi, r14
    IMPORT
    add rsp, 24
    xor edx, edx
    ret
.Ltfl_one:
    mov rsi, rdi
    mov rdx, [rdi+24]
    mov [rsp+16], rdx
    mov rdi, r14
    IMPORT
    movzx eax, al
    test eax, eax
    jne .Ltfl_freed
    mov rsi, [rsp+8]
    mov rdx, [rsp+16]
    mov rdi, r14
    IMPORT
.Ltfl_freed:
    add rsp, 24
    xor edx, edx
    ret

.section .text.task_list_reserve
    # Native (l=rdi, stride=rsi, count=rdx, logical=rcx, minimum=r8, alignment=r9) -> element_ptr in rax.
    test rdi, rdi
    je .Ltlr_initial
    mov r11, [rdi+8]
    mov r10, [rdi+16]
    mov rax, r11
    add rax, rdx
    jb .Ltlr_frame_ovf
    cmp rax, r10
    ja .Ltlr_frame_grow
    mov [rdi+8], rax
    mov rax, r11
    mul rsi
    mov rcx, [rdi]
    add rax, rcx
    xor edx, edx
    ret
.Ltlr_frame_grow:
    xor r11d, r11d
.Ltlr_frame:
    sub rsp, 120
    mov [rsp+48], rdi
    mov [rsp+56], rsi
    mov [rsp+64], r11
    mov [rsp+72], rcx
    mov [rsp+80], r9
    mov [rsp+88], rax
    jmp .Ltlr_grow
.Ltlr_initial:
    # A null list passes a fresh header in r8 and the caller PC in r11.
    # The task observer reads the word above the reserve frame. Give it
    # the caller PC, keeping the real return address and stack alignment.
    sub rsp, 8
    push r11
    mov r11d, 16
    mov rdi, r8
    xor r8d, r8d
    mov rax, rdx
    xor r10d, r10d
    jmp .Ltlr_frame
.Ltlr_frame_ovf:
    sub rsp, 120
    mov [rsp+48], rdi
    mov [rsp+56], rsi
    mov QWORD PTR [rsp+64], 0
    mov [rsp+72], rcx
    mov [rsp+80], r9
    jmp .Ltlr_ovf
.Ltlr_grow:
    # new_cap = max(max(old_cap * 2, need), minimum)
    mov r11, r10
    add r11, r10
    jnc .Ltlr_doubled
    mov r11, -1
.Ltlr_doubled:
    cmp r11, rax
    jae .Ltlr_c1
    mov r11, rax
.Ltlr_c1:
    cmp r11, r8
    jae .Ltlr_c2
    mov r11, r8
.Ltlr_c2:
    mov [rsp+96], r11
    # new_phys = new_cap * stride
    mov rax, r11
    mul rsi
    jo .Ltlr_ovf
    test rax, rax
    jne .Ltlr_phys_ok
    mov eax, 8
.Ltlr_phys_ok:
    mov r10, rax
    # new_charge = (new_cap * logical + 7) & ~7
    mov QWORD PTR [rsp], 0
    mov rax, r11
    mov r9, [rsp+72]
    mul r9
    jo .Ltlr_chg_ovf
    add rax, 7
    jb .Ltlr_chg_ovf
    and rax, -8
    cmp QWORD PTR [rsp+80], 32
    ja .Ltlr_chg_done
    mov [rsp+104], r10
    mov [rsp+112], rax
    mov rdi, r14
    mov rsi, r10
    mov rdx, rax
    IMPORT
    mov [rsp+16], rax
    mov rdi, rax
    test rax, rax
    jne .Ltlr_got
    mov r10, [rsp+104]
    mov rax, [rsp+112]
    jmp .Ltlr_chg_done
.Ltlr_ovf:
    # The allocator refuses an overflow with the room its budget has.
    mov r10d, 8
.Ltlr_chg_ovf:
    mov QWORD PTR [rsp], 1
    mov rax, -1
.Ltlr_chg_done:
    mov [rsp+112], rax
    mov QWORD PTR [rsp+8], 0
    lea rdi, [rsp+16]
    mov rsi, r14
    xor edx, edx
    mov rcx, r10
    mov r8, [rsp+80]
    mov r9, rax
    # Bits 32 and up of the alignment ask for storage that reads as zero.
    cmp QWORD PTR [rsp+80], 0x7fffffff
    ja .Ltlr_cleared
    IMPORT
.Ltlr_made:
    mov rdi, [rsp+16]
    test rdi, rdi
    je .Ltlr_oom
.Ltlr_got:
    # Copy old_len * stride bytes. Spare capacity is never read, so it stays as allocated.
    mov r8, [rsp+48]
    mov rsi, [r8]
    mov rax, [r8+8]
    mov r10, [rsp+56]
    mul r10
    mov rcx, rax
    mov r9, rdi
    COPY_EXACT rsi, r9, rcx
.Ltlr_free_old:
    mov r8, [rsp+48]
    mov rsi, [r8]
    test rsi, rsi
    je .Ltlr_commit
    mov rdx, [r8+24]
    lea rax, [r8+LIST_STORAGE]
    cmp rsi, rax
    je .Ltlr_leave
    mov rdi, r14
    IMPORT
    movzx eax, al
    test eax, eax
    jne .Ltlr_commit
    mov r8, [rsp+48]
    mov rsi, [r8]
    mov rdx, [r8+24]
    mov rdi, r14
    IMPORT
.Ltlr_commit:
    mov r8, [rsp+48]
    mov rax, [r8+8]
    mov r10, [rsp+56]
    mul r10
    mov rdi, [rsp+16]
    mov [r8], rdi
    mov rcx, [rsp+88]
    mov [r8+8], rcx
    mov rcx, [rsp+96]
    mov [r8+16], rcx
    mov rcx, [rsp+112]
    mov [r8+24], rcx
    add rax, rdi
    add rsp, [rsp+64]
    add rsp, 120
    xor edx, edx
    ret
    # The storage in the header's block stays with the header and is charged no more.
.Ltlr_leave:
    mov rdi, [r8-8]
    mov rsi, rdx
    xor eax, eax
    mov [r8-16], rax
    mov [r8-8], rax
    IMPORT
    jmp .Ltlr_commit
.Ltlr_oom:
    mov rdi, r14
    xor esi, esi
    mov rdx, [rsp+24]
    mov rcx, [rsp+32]
    IMPORT
    add rsp, [rsp+64]
    add rsp, 120
    mov edx, 255
    ret
.Ltlr_cleared:
    mov r8d, r8d
    IMPORT
    jmp .Ltlr_made

.section .text.task_list_one_block
    # Native (stride=rdi, count=rsi, logical=rdx, alignment=rcx) -> a list of count items as
    # task_list_new and task_list_reserve leave it, with its storage in the header's block if it fits.
    sub rsp, 104
    mov r8, rdx
    mov rax, rsi
    mul rdi
    jo .Ltlo_apart
    lea r9, [rax-1]
    cmp r9, LIST_STORAGE_LIMIT
    jae .Ltlo_apart
    # MEM-28: the first storage stays behind on growth to at least max(2*count, 4).
    # Only a narrower logical width needs checking, so the product is at most 4*480.
    cmp rdi, r8
    jbe .Ltlo_fits
    lea r10, [rsi+rsi]
    mov r11d, 4
    cmp r10, r11
    cmovb r10, r11
    imul r10, r8
    add r10, 7
    and r10, -8
    cmp rax, r10
    ja .Ltlo_apart
.Ltlo_fits:
    cmp rcx, 32
    ja .Ltlo_apart
    lea r10, [rax+LIST_STORAGE]
    mov rax, rsi
    mul r8
    jo .Ltlo_apart
    add rax, 7
    jb .Ltlo_apart
    and rax, -8
    mov [rsp+48], rsi
.Ltlo_take:
    mov [rsp+56], rax
    mov [rsp+64], r10
    mov rdi, r14
    mov rsi, r10
    mov rdx, rax
    IMPORT
    test rax, rax
    jne .Ltlo_got
    mov QWORD PTR [rsp], 0
    mov QWORD PTR [rsp+8], 0
    lea rdi, [rsp+16]
    mov rsi, r14
    xor edx, edx
    mov rcx, [rsp+64]
    mov r8d, 32
    mov r9, [rsp+56]
    IMPORT
    mov rax, [rsp+16]
    test rax, rax
    je .Ltlo_oom
.Ltlo_got:
    mov rcx, [rsp+48]
    mov rdx, [rsp+56]
    mov [rax+24], rdx
    xor edx, edx
    test rcx, rcx
    je .Ltlo_reserve
    lea r8, [rax+LIST_STORAGE]
    mov [rax], r8
    mov [rax+8], rcx
    mov [rax+16], rcx
    add rsp, 104
    ret
.Ltlo_apart:
    mov [rsp+72], rdi
    mov [rsp+80], rsi
    mov [rsp+88], r8
    mov [rsp+96], rcx
    xor eax, eax
    mov [rsp+48], rax
    mov r10d, LIST_STORAGE
    jmp .Ltlo_take
.Ltlo_reserve:
    mov [rax], rdx
    mov [rax+8], rdx
    mov [rax+16], rdx
    cmp QWORD PTR [rsp+80], 0
    je .Ltlo_done
    mov [rsp+64], rax
    # The profiler subtracts one. Use the opcode of the Hirsel call rel32
    # for storage and its last byte for the header, as on the plain heap.
    mov r11, [rsp+104]
    sub r11, 4
    mov r8, rax
    xor edi, edi
    mov rsi, [rsp+72]
    mov rdx, [rsp+80]
    mov rcx, [rsp+88]
    mov r9, [rsp+96]
    # The placer binds this call to task_list_reserve.
    .byte 0xe8
    .long 0
    mov rax, [rsp+64]
    test edx, edx
    jne .Ltlo_undo
.Ltlo_done:
    add rsp, 104
    ret
.Ltlo_undo:
    # The refusal is already raised.
    mov rdi, r14
    mov rsi, rax
    xor edx, edx
    IMPORT
    jmp .Ltlo_refused
.Ltlo_oom:
    mov rdi, r14
    xor esi, esi
    mov rdx, [rsp+24]
    mov rcx, [rsp+32]
    IMPORT
.Ltlo_refused:
    add rsp, 104
    mov edx, 255
    ret

.section .text.task_list_detach
    # Native (l=rdi, stride=rsi, logical=rdx, alignment=rcx). Moves storage out of the header's
    # block into one of the same capacity, with its charge and payer, so the list is as if its
    # storage had never shared a block. It admits nothing, so no limit refuses it. A refused block
    # raises and leaves the list as it was. The bytes left behind are uncharged.
    lea rax, [rdi+LIST_STORAGE]
    cmp [rdi], rax
    je .Ltld_inside
    xor edx, edx
    ret
.Ltld_inside:
    sub rsp, 88
    mov [rsp+48], rdi
    mov [rsp+72], rcx
    mov rax, [rdi+8]
    imul rax, rsi
    mov [rsp+56], rax
    imul rsi, [rdi+16]
    mov [rsp+64], rsi
    mov rdi, r14
    xor edx, edx
    IMPORT
    test rax, rax
    jne .Ltld_got
    mov QWORD PTR [rsp], 0
    mov QWORD PTR [rsp+8], 0
    lea rdi, [rsp+16]
    mov rsi, r14
    xor edx, edx
    mov rcx, [rsp+64]
    mov r8, [rsp+72]
    xor r9d, r9d
    IMPORT
    mov rax, [rsp+16]
    test rax, rax
    je .Ltld_oom
.Ltld_got:
    mov r8, [rsp+48]
    lea rsi, [r8+LIST_STORAGE]
    mov r9, rax
    mov rcx, [rsp+56]
    COPY_EXACT rsi, r9, rcx
    mov rdx, [r8+24]
    mov rdi, [r8-8]
    mov [rax-16], rdx
    mov [rax-8], rdi
    mov [r8], rax
    xor edx, edx
    mov [r8-16], rdx
    mov [r8-8], rdx
    add rsp, 88
    ret
.Ltld_oom:
    mov rdi, r14
    xor esi, esi
    mov rdx, [rsp+24]
    mov rcx, [rsp+32]
    IMPORT
    add rsp, 88
    mov edx, 255
    ret

.section .text.task_sha256
    # Native (l=rdi) -> digest_ptr in rax (allocated as 16+32 with charge=0 header).
    # Calls sha256_blocks via direct call ref, imports: alloc, free_value, alloc, raise_capacity.
    sub rsp, 152
    mov rax, [rdi]
    mov [rsp+48], rax
    mov rax, [rdi+8]
    mov [rsp+56], rax
    add rax, 72
    jb .Ltsh_ovf
    and rax, -64
    mov [rsp+64], rax
    mov QWORD PTR [rsp], 0
    mov QWORD PTR [rsp+8], 0
    lea rdi, [rsp+16]
    mov rsi, r14
    xor edx, edx
    mov rcx, rax
    mov r8d, 8
    xor r9d, r9d
    IMPORT
    mov rdi, [rsp+16]
    test rdi, rdi
    je .Ltsh_oom
    mov [rsp+72], rdi
    # Copy input, write 0x80 and big-endian bit length.
    mov rsi, [rsp+48]
    mov r9, rdi
    mov rcx, [rsp+56]
.Ltsh_c1:
    test rcx, rcx
    je .Ltsh_pad
    movzx edx, BYTE PTR [rsi]
    mov BYTE PTR [r9], dl
    add rsi, 1
    add r9, 1
    sub rcx, 1
    jmp .Ltsh_c1
.Ltsh_pad:
    mov edx, 0x80
    mov BYTE PTR [r9], dl
    mov rax, [rsp+56]
    shl rax, 3
    bswap rax
    mov rcx, [rsp+64]
    mov [rdi+rcx-8], rax
    # Initialize SHA-256 IV in [rsp+80..144] (8 qwords).
    mov DWORD PTR [rsp+80], 0x6a09e667
    mov DWORD PTR [rsp+88], 0xbb67ae85
    mov DWORD PTR [rsp+96], 0x3c6ef372
    mov DWORD PTR [rsp+104], 0xa54ff53a
    mov DWORD PTR [rsp+112], 0x510e527f
    mov DWORD PTR [rsp+120], 0x9b05688c
    mov DWORD PTR [rsp+128], 0x1f83d9ab
    mov DWORD PTR [rsp+136], 0x5be0cd19
    lea rdi, [rsp+80]
    mov rsi, [rsp+72]
    mov rdx, [rsp+64]
    shr rdx, 6
    .byte 0xe8
    .long 0
    # Free padded buffer.
    mov rdi, r14
    mov rsi, [rsp+72]
    xor edx, edx
    IMPORT
    # Allocate 16 + 32 bytes for digest with charge=0 header.
    mov QWORD PTR [rsp], 0
    mov QWORD PTR [rsp+8], 0
    lea rdi, [rsp+16]
    mov rsi, r14
    xor edx, edx
    mov ecx, 48
    mov r8d, 16
    xor r9d, r9d
    IMPORT
    mov rax, [rsp+16]
    test rax, rax
    je .Ltsh_oom
    add rax, 16
    lea rsi, [rsp+80]
    xor ecx, ecx
.Ltsh_out:
    cmp ecx, 8
    jae .Ltsh_done
    mov edx, DWORD PTR [rsi+rcx*8]
    bswap rdx
    shr rdx, 32
    mov DWORD PTR [rax+rcx*4], edx
    add ecx, 1
    jmp .Ltsh_out
.Ltsh_done:
    add rsp, 152
    xor edx, edx
    ret
.Ltsh_ovf:
    mov QWORD PTR [rsp+24], -1
    mov QWORD PTR [rsp+32], 0
.Ltsh_oom:
    mov rdi, r14
    xor esi, esi
    mov rdx, [rsp+24]
    mov rcx, [rsp+32]
    IMPORT
    add rsp, 152
    mov edx, 255
    ret

.section .text.task_list_try_reserve
    # Native (l=rdi, stride=rsi, count=rdx, logical=rcx, minimum=r8, out_cap=r9) -> 0 ok, 1 refused.
    # Never raises or touches context.primary; writes (requested, available) to out_cap on refusal.
    mov r11, [rdi+8]
    mov r10, [rdi+16]
    mov rax, r11
    add rax, rdx
    jb .Ltltr_frame_ovf
    cmp rax, r10
    ja .Ltltr_frame_grow
    xor eax, eax
    xor edx, edx
    ret
.Ltltr_frame_grow:
    sub rsp, 120
    mov [rsp+48], rdi
    mov [rsp+56], rsi
    mov [rsp+64], rdx
    mov [rsp+72], rcx
    mov [rsp+80], r8
    mov [rsp+88], r9
    jmp .Ltltr_grow
.Ltltr_frame_ovf:
    sub rsp, 120
    mov [rsp+48], rdi
    mov [rsp+56], rsi
    mov [rsp+64], rdx
    mov [rsp+72], rcx
    mov [rsp+80], r8
    mov [rsp+88], r9
    jmp .Ltltr_ovf
.Ltltr_grow:
    mov r11, r10
    add r11, r10
    jnc .Ltltr_doubled
    mov r11, -1
.Ltltr_doubled:
    cmp r11, rax
    jae .Ltltr_c1
    mov r11, rax
.Ltltr_c1:
    cmp r11, r8
    jae .Ltltr_c2
    mov r11, r8
.Ltltr_c2:
    mov [rsp+96], r11
    mov rax, r11
    mul rsi
    jo .Ltltr_ovf
    mov [rsp+104], rax
    test rax, rax
    jne .Ltltr_phys_ok
    mov eax, 8
.Ltltr_phys_ok:
    mov r10, rax
    mov QWORD PTR [rsp], 0
    mov rax, r11
    mov r9, [rsp+72]
    mul r9
    jo .Ltltr_chg_ovf
    add rax, 7
    jb .Ltltr_chg_ovf
    and rax, -8
    jmp .Ltltr_alloc
.Ltltr_ovf:
    mov r10d, 8
.Ltltr_chg_ovf:
    mov QWORD PTR [rsp], 1
    mov rax, -1
.Ltltr_alloc:
    mov [rsp+112], rax
    mov QWORD PTR [rsp+8], 0
    lea rdi, [rsp+16]
    mov rsi, r14
    xor edx, edx
    mov rcx, r10
    mov r8d, 8
    mov r9, rax
    IMPORT
    mov rdi, [rsp+16]
    test rdi, rdi
    je .Ltltr_oom
    mov r8, [rsp+48]
    mov rsi, [r8]
    mov rax, [r8+8]
    mov r10, [rsp+56]
    mul r10
    mov rcx, rax
    mov r9, rdi
    COPY_EXACT rsi, r9, rcx
.Ltltr_free_old:
    mov r8, [rsp+48]
    mov rsi, [r8]
    test rsi, rsi
    je .Ltltr_commit
    mov rdx, [r8+24]
    lea rax, [r8+LIST_STORAGE]
    cmp rsi, rax
    je .Ltltr_leave
    mov rdi, r14
    IMPORT
.Ltltr_commit:
    mov r8, [rsp+48]
    mov rdi, [rsp+16]
    mov [r8], rdi
    mov rcx, [rsp+96]
    mov [r8+16], rcx
    mov rcx, [rsp+112]
    mov [r8+24], rcx
    add rsp, 120
    xor eax, eax
    xor edx, edx
    ret
    # The storage in the header's block stays with the header and is charged no more.
.Ltltr_leave:
    mov rdi, [r8-8]
    mov rsi, rdx
    xor eax, eax
    mov [r8-16], rax
    mov [r8-8], rax
    IMPORT
    jmp .Ltltr_commit
.Ltltr_oom:
    mov r8, [rsp+88]
    mov rax, [rsp+24]
    mov [r8], rax
    mov rax, [rsp+32]
    mov [r8+8], rax
    add rsp, 120
    mov eax, 1
    xor edx, edx
    ret

.section .text.task_map_try_alloc
    # Native (physical=rdi, charge=rsi, overflow=rdx, out_cap=rcx) -> ptr+16 or 0.
    # Never raises or touches context.primary; writes (requested, available) to out_cap on refusal.
    sub rsp, 72
    mov [rsp+56], rsi
    mov [rsp+64], rcx
    test rdx, rdx
    jne .Ltmta_ovf
    mov rcx, rdi
    add rcx, 16
    jb .Ltmta_ovf
    mov QWORD PTR [rsp], 0
    mov r9, rsi
    jmp .Ltmta_alloc
.Ltmta_ovf:
    mov QWORD PTR [rsp], 1
    mov ecx, 16
    mov r9, -1
.Ltmta_alloc:
    mov QWORD PTR [rsp+8], 0
    lea rdi, [rsp+16]
    mov rsi, r14
    xor edx, edx
    mov r8d, 16
    IMPORT
    mov rax, [rsp+16]
    test rax, rax
    je .Ltmta_oom
    mov rcx, [rsp+56]
    mov [rax], rcx
    add rax, 16
    add rsp, 72
    xor edx, edx
    ret
.Ltmta_oom:
    mov r8, [rsp+64]
    mov rax, [rsp+24]
    mov [r8], rax
    mov rax, [rsp+32]
    mov [r8+8], rax
    add rsp, 72
    xor eax, eax
    xor edx, edx
    ret

.section .text.task_arg_views
    mov rcx, [r12]
    test rcx, rcx
    jz .Largs_empty
    sub rcx, 1
.Largs_empty:
    mov [rdi + 16], rcx
.Largs_next:
    test rcx, rcx
    jz .Largs_ready
    mov rax, [r12 + rcx*8 + 8]
    xor edx, edx
.Largs_length:
    movzx r9d, byte ptr [rax + rdx]
    test r9d, r9d
    jz .Largs_push
    add rdx, 1
    jmp .Largs_length
.Largs_push:
    sub rsp, 16
    mov [rsp], rax
    mov [rsp + 8], rdx
    sub rcx, 1
    jmp .Largs_next
.Largs_ready:
    mov [rdi + 8], rsp
