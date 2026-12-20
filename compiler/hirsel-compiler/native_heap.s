.intel_syntax noprefix
.equ STATE, 0x3ff000
.equ LIMIT, STATE+24
.equ BOUND, STATE+32
.equ EPOCH, STATE+40
.equ FREE, STATE+64
.equ CAUSE_REQ, STATE+2224
.equ LARGE_LIMIT, 262144
.equ DIRECT_CLASS, 255

# The Direct observer writes (time, address, payload, class, caller) atomically.
# Class 256 retires the address before it can be reused.
.equ OBSERVE, STATE+2304
.macro observe ptr, size, class, caller
    mov ecx, OBSERVE
    mov rcx, [rcx]
    test rcx, rcx
    je .Lskip_trace\@
    sub rsp, 88
    mov [rsp + 48], rax
    mov [rsp + 56], rdi
    mov [rsp + 64], rsi
    mov [rsp + 72], rdx
    mov [rsp + 80], r11
    mov [rsp + 16], \ptr
    mov [rsp + 24], \size
    mov [rsp + 32], \class
    mov rdx, [rsp + 88 + \caller]
    mov [rsp + 40], rdx
    mov edi, 1
    mov rsi, rsp
    mov eax, 228
    syscall
    test rax, rax
    jne .Lbad_trace\@
    mov rax, [rsp]
    mov ecx, 1000000000
    mul rcx
    mov rcx, [rsp + 8]
    add rax, rcx
    mov [rsp + 8], rax
.Ltrace_write\@:
    mov edi, 198
    lea rsi, [rsp + 8]
    mov edx, 40
    mov eax, 1
    syscall
    cmp rax, -4
    je .Ltrace_write\@
    cmp rax, 40
    jne .Lbad_trace\@
    mov rax, [rsp + 48]
    mov rdi, [rsp + 56]
    mov rsi, [rsp + 64]
    mov rdx, [rsp + 72]
    mov r11, [rsp + 80]
    add rsp, 88
    jmp .Lskip_trace\@
.Lbad_trace\@:
    mov edi, 74
    mov eax, 231
    syscall
.Lskip_trace\@:
.endm

# rsi is the payload size. rbx and r12..r15 survive.
.macro allocate charge, denied, caller=0
    add rsi, 15
    jc \denied
    and rsi, -16
.Ladmit\@:
    mov ecx, LIMIT
    mov r11, [rcx]
    add r11, \charge
    jnc .Ladmitted\@
    mov r11, [rcx]
    not r11
    mov ecx, CAUSE_REQ
    mov [rcx], \charge
    mov [rcx + 8], r11
    jmp \denied
.Ladmitted\@:
    cmp rsi, LARGE_LIMIT
    ja .Ldirect\@
    mov r8, rsi
    mov r9, rsi
    shr r9, 4
    cmp rsi, 2048
    jbe .Lclass\@
    mov r8d, 4096
    mov r9d, 129
.Ldouble\@:
    cmp r8, rsi
    jae .Lclass\@
    add r8, r8
    jc \denied
    add r9, 1
    jmp .Ldouble\@
.Lclass\@:
    mov r10d, FREE
    lea r10, [r10 + 8*r9]
    mov rax, [r10]
    test rax, rax
    je .Lbump\@
    mov rdx, [rax + 8]
    mov [r10], rdx
    lea rdi, [rax + 16]
    mov rcx, rsi
    xor edx, edx
.Lclear\@:
    test rcx, rcx
    je .Lcommit\@
    mov [rdi], rdx
    add rdi, 8
    sub rcx, 8
    jmp .Lclear\@
.Lbump\@:
    mov ecx, STATE
    mov rax, [rcx]
    lea r10, [r8 + 16]
    add r10, rax
    jc \denied
    mov rdx, [rcx + 8]
    cmp r10, rdx
    jbe .Lfit\@
    mov [rcx + 16], rsi
    mov esi, 67108864
    xor edi, edi
    mov edx, 3
    mov r10d, 0x4022
    movabs r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    movabs rcx, -4096
    cmp rax, rcx
    ja 99f
    mov ecx, STATE
    mov [rcx], rax
    add rax, rsi
    mov [rcx + 8], rax
    mov rsi, [rcx + 16]
    jmp .Ladmit\@
.Lfit\@:
    mov [rcx], r10
    jmp .Lcommit\@
.Ldirect\@:
    mov r8, rsi
    add r8, 4127
    jc \denied
    and r8, -4096
    mov ecx, STATE
    mov [rcx + 16], rsi
    mov [rcx + 48], r8
    mov rsi, r8
    xor edi, edi
    mov edx, 3
    mov r10d, 0x4022
    movabs r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    movabs rcx, -4096
    cmp rax, rcx
    ja 99f
    mov ecx, STATE
    mov r8, [rcx + 48]
    mov rsi, [rcx + 16]
    mov [rax], r8
    add rax, 16
    mov r11, [rcx + 24]
    add r11, \charge
    mov r9d, DIRECT_CLASS
.Lcommit\@:
    mov ecx, EPOCH
    mov rdx, [rcx]
    or r9, rdx
    mov [rax], r9
    mov [rax + 8], \charge
    add rax, 16
    mov ecx, LIMIT
    mov [rcx], r11
    observe rax, rsi, r9, \caller
.endm

# The low byte names the size class. An allocation predating a still-open
# bound refunds through that bound's saved parent word. Closed frames are gone.
.macro release
    test rdi, rdi
    je .Ldone\@
    mov r8d, 256
    observe rdi, r8, r8, 0
    sub rdi, 16
    mov rax, [rdi]
    mov rsi, rax
    and rsi, -256
    mov r8d, 255
    and rax, r8
    mov edx, LIMIT
    mov ecx, BOUND
    mov rcx, [rcx]
.Lpayer\@:
    test rcx, rcx
    je .Lrefund\@
    mov r8, [rcx + 16]
    cmp rsi, r8
    jae .Lrefund\@
    mov rdx, rcx
    mov rcx, [rcx + 8]
    jmp .Lpayer\@
.Lrefund\@:
    mov r8, [rdx]
    mov rcx, [rdi + 8]
    sub r8, rcx
    jae .Lstore\@
    xor r8d, r8d
.Lstore\@:
    mov [rdx], r8
    mov r10d, DIRECT_CLASS
    cmp rax, r10
    je .Lunmap\@
    mov [rdi], rax
    mov r10d, FREE
    lea r10, [r10 + 8*rax]
    mov rax, [r10]
    mov [rdi + 8], rax
    mov [r10], rdi
    jmp .Ldone\@
.Lunmap\@:
    sub rdi, 16
    mov rsi, [rdi]
    mov eax, 11
    syscall
.Ldone\@:
.endm

# Host refusal after admission bypasses both cleanup and isolate.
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

.macro finish denied
    xor edx, edx
    ret
\denied:
    mov edx, 7
    ret
    host_memory
.endm

.section .text.list_new,"ax"
    mov esi, 24
    xor r15d, r15d
    allocate r15, .Lnew_denied
    finish .Lnew_denied

.section .text.map_alloc,"ax"
    mov r15, rsi
    mov rsi, rdi
    allocate r15, .Lmap_denied
    finish .Lmap_denied

.section .text.list_reserve,"ax"
    mov r15, rdi
    mov rbx, rdx
    mov r12, rsi
    mov r10, [r15 + 8]
    mov rdx, [r15 + 16]
    mov r9, r10
    add r9, rbx
    jc .Ldenied
    cmp r9, rdx
    jbe .Lroom
    mov r13, rdx
    add r13, r13
    jc .Ldenied
    cmp r13, r9
    cmovb r13, r9
    cmp r13, r8
    cmovb r13, r8
    # Allocate by stride. Charge round8(capacity * logical width).
    mov rax, r13
    mul r12
    jo .Ldenied
    mov rsi, rax
    mov rax, r10
    mul r12
    mov r12, rax
    mov rax, r13
    mul rcx
    jo .Ldenied
    add rax, 7
    jc .Ldenied
    and rax, -8
    push rbx
    mov rbx, rax
    allocate rbx, .Lrestore_denied, 8
    pop rbx
    mov r9, rax
    mov rdi, rax
    mov rsi, [r15]
    mov rcx, r12
    # Copy whole words then trailing bytes; the first borrow restores 0..7.
    jmp .Lcopy_check
.Lcopy_word:
    mov rax, [rsi]
    mov [rdi], rax
    add rsi, 8
    add rdi, 8
.Lcopy_check:
    sub rcx, 8
    jae .Lcopy_word
    add rcx, 8
    je .Lrelease
.Lcopy_tail:
    movzx eax, byte ptr [rsi]
    mov [rdi], al
    add rsi, 1
    add rdi, 1
    sub rcx, 1
    jne .Lcopy_tail
.Lrelease:
    mov rdi, [r15]
    release
    mov [r15], r9
    mov [r15 + 16], r13
    jmp .Lextend
.Lrestore_denied:
    pop rbx
    jmp .Ldenied
.Lroom:
    mov rax, r10
    mul r12
    mov r12, rax
.Lextend:
    mov rax, [r15]
    add rax, r12
    mov rcx, [r15 + 8]
    add rcx, rbx
    mov [r15 + 8], rcx
    finish .Ldenied

.section .text.free,"ax"
    release
    xor eax, eax
    xor edx, edx
    ret

.section .text.free_list,"ax"
    test rdi, rdi
    je .Lempty
    mov r9, rdi
    mov rdi, [r9]
    release
    mov rdi, r9
    release
.Lempty:
    xor eax, eax
    xor edx, edx
    ret

.section .text.arg_text,"ax"
    mov r8, [rdi]
    add rsi, 1
    jc .Lmissing
    cmp rsi, r8
    jae .Lmissing
    mov r12, [rdi + 8*rsi + 8]
    xor r13d, r13d
.Lscan:
    movzx edx, byte ptr [r12 + r13]
    test edx, edx
    je .Largument
    add r13, 1
    jmp .Lscan
.Largument:
    mov esi, 24
    allocate rsi, .Larg_denied
    mov rbx, rax
    mov rsi, r13
    allocate rsi, .Larg_cleanup
    mov [rbx], rax
    mov [rbx + 8], r13
    mov [rbx + 16], r13
    xor ecx, ecx
.Larg_copy:
    cmp rcx, r13
    je .Larg_done
    movzx edx, byte ptr [r12 + rcx]
    mov [rax + rcx], dl
    add rcx, 1
    jmp .Larg_copy
.Larg_cleanup:
    mov rdi, rbx
    release
    jmp .Larg_denied
.Lmissing:
    xor ebx, ebx
.Larg_done:
    mov rax, rbx
    finish .Larg_denied

.section .text.sha256,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 96
    mov r12, [rdi + 8]
    mov r13, [rdi]
    mov rsi, r12
    add rsi, 72
    jc .Lsha_denied
    and rsi, -64
    mov [rbp - 16], rsi
    add rsi, 32
    jc .Lsha_denied
    allocate rsi, .Lsha_denied, 104
    mov [rbp - 8], rax
    xor ecx, ecx
.Lpad_copy:
    cmp rcx, r12
    je .Lpad
    movzx edx, byte ptr [r13 + rcx]
    mov [rax + rcx], dl
    add rcx, 1
    jmp .Lpad_copy
.Lpad:
    mov edx, 128
    mov [rax + rcx], dl
    mov rdx, r12
    shl rdx, 3
    mov rcx, [rbp - 16]
    bswap rdx
    mov [rax + rcx - 8], rdx
    mov dword ptr [rbp - 80], 0x6a09e667
    mov dword ptr [rbp - 72], 0xbb67ae85
    mov dword ptr [rbp - 64], 0x3c6ef372
    mov dword ptr [rbp - 56], 0xa54ff53a
    mov dword ptr [rbp - 48], 0x510e527f
    mov dword ptr [rbp - 40], 0x9b05688c
    mov dword ptr [rbp - 32], 0x1f83d9ab
    mov dword ptr [rbp - 24], 0x5be0cd19
    lea rdi, [rbp - 80]
    mov rsi, rax
    mov rdx, rcx
    shr rdx, 6
    call .+5
    mov esi, 32
    allocate rsi, .Lsha_cleanup, 104
    mov rbx, rax
    lea rsi, [rbp - 80]
    xor ecx, ecx
.Ldigest:
    mov edx, [rsi + 8*rcx]
    bswap rdx
    shr rdx, 32
    mov [rbx + 4*rcx], edx
    add rcx, 1
    cmp rcx, 8
    jb .Ldigest
    mov rdi, [rbp - 8]
    release
    mov rax, rbx
    xor edx, edx
    leave
    ret
.Lsha_cleanup:
    mov rdi, [rbp - 8]
    release
.Lsha_denied:
    mov edx, 7
    leave
    ret
    host_memory
