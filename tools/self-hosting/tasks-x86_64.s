# Linux LP64 Direct adapters. No linked objects: linux-runtime.py encodes
# these as ordinary members. Each IMPORT must be bound by the verified placer.
.intel_syntax noprefix
.macro IMPORT
    call [rip+0]
.endm

# Direct reserves r14 across every call. It holds the Context of this fiber.
# Save every SysV callee-save register that Direct may write. Five saves
# keep the stack aligned for Direct and for the runtime calls below.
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
    test rdx, rdx
    je .Ldone\@
    mov r10, rdx
    shr r10, 8
    and edx, 255
    cmp edx, 255
    je .Lfailed\@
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
    mov rdi, r14
    mov rdx, r10
    IMPORT
.Lfailed\@:
    mov eax, 1
.Ldone\@:
.endm

.section .text.task_start
    # Zero an OsConfig, a Requirement, its name and the SourceTable.
    sub rsp, 384
    xor eax, eax
    mov rdi, rsp
    mov ecx, 48
.Lzero:
    mov [rdi], rax
    add rdi, 8
    sub ecx, 1
    jne .Lzero
    mov QWORD PTR [rsp], 67108864   # development root_limit
    mov QWORD PTR [rsp+40], 512     # GrantKind::Tasks and no other bit
    mov DWORD PTR [rsp+48], 1
    mov DWORD PTR [rsp+52], 2
    lea rax, [rsp+320]
    mov [rsp+56], rax
    mov QWORD PTR [rsp+64], 1
    mov QWORD PTR [rsp+320], 9      # Tasks, ordinal 0
    mov rax, [rbx]
    mov [rsp+360], rax
    lea rax, [rbx+8]
    mov [rsp+352], rax
    mov rdi, rsp
    lea rsi, [rsp+336]
    lea rdx, [rsp+352]
    lea rax, [rip+.Lroot]
    mov rcx, rax
    IMPORT
    movzx edi, al
    mov eax, 231
    syscall
    ud2
.Lroot:
    ENTER_TASK
    mov r15, [rsi+24]              # Config.grants
    mov rdi, [r15]
    sub rsp, 16
    mov [rsp], rdx                 # MainResult
    .byte 0xe8
    .long 0
    mov r15, [rsp]
    add rsp, 16
    test rdx, rdx
    jne .Lroot_end
    test rax, rax
    je .Lroot_end
    mov eax, 2                     # Error(Exit)
    mov [r15], al
    mov [r15+1], r11b
.Lroot_end:
    FINISH
    LEAVE_TASK

.section .text.task_prologue
    ENTER_TASK
    mov rdi, rsi
    mov rsi, rdx

.section .text.task_epilogue
    LEAVE_TASK

.section .text.task_status
    sub rsp, 8
    FINISH
    add rsp, 8
    ret

.section .text.task_spawn
    # Direct (grant, bytes, input, body, &layout, site). SysV sret,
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
    # Direct (handle, result, site). SysV sret, ctx, handle, result, site.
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

.section .text.task_tick
    mov rax, [r14+16]
    sub rax, 1
    mov [r14+16], rax
    jg .Lpaid
    STATUS_CALL
.Lpaid:
    xor edx, edx
    ret

.section .text.task_check_cancel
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
