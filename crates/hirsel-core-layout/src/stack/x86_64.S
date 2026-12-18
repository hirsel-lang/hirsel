.intel_syntax noprefix
.text

.macro entry name, root=1
.globl \name
.hidden \name
.type \name, @function
\name:
    .cfi_startproc
    .if \root
    .cfi_def_cfa rsp, 0
    .cfi_undefined rip
    .endif
.endm

.macro end name
    .cfi_endproc
.size \name, .-\name
.endm

entry hs_switch
    push rbp
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 8
    stmxcsr [rsp]
    fnstcw [rsp + 4]
    mov [rdi], rsp
    mov rsp, rsi
.Lrestore:
    ldmxcsr [rsp]
    fldcw [rsp + 4]
    add rsp, 8
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    pop rbp
    ret
end hs_switch

entry hs_switch_abandon
    mov rsp, rdi
    jmp .Lrestore
end hs_switch_abandon

entry hs_resume_saved
    cld
    jmp .Lrestore
end hs_resume_saved

entry hs_fiber_start
    mov rdi, r12
    mov rsi, r13
    call r14
    ud2
end hs_fiber_start

.section .text.hs_fp_reset,"ax",@progbits
entry hs_fp_reset, 0
    fninit
    ldmxcsr [rip + .Lmxcsr]
    ret
end hs_fp_reset
.Lmxcsr:
    .long 0x1f80

.section .text.hs_ct_barrier,"ax",@progbits
entry hs_ct_barrier, 0
    mov rax, rdi
    ret
end hs_ct_barrier

#ifdef __linux__
.section .text.hs_pidfd_open,"ax",@progbits
entry hs_pidfd_open, 0
    mov eax, 434
    xor esi, esi
    syscall
    ret
end hs_pidfd_open

.section .text.hs_pidfd_send_signal,"ax",@progbits
entry hs_pidfd_send_signal, 0
    mov eax, 424
    xor edx, edx
    xor r10d, r10d
    syscall
    ret
end hs_pidfd_send_signal
#endif

.section .note.GNU-stack,"",@progbits
