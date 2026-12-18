.intel_syntax noprefix
.section .rodata.generation,"a",@progbits
.Limage: .asciz "/proc/self/exe"
.globl generation_host
.hidden generation_host
generation_host: .asciz "x86_64-unknown-linux-gnu"
.Ldeleted: .ascii " (deleted)"
.Lbin: .ascii "bin/"
.Llibexec: .ascii "libexec/hirsel/"
.Ltools: .ascii "toolchains/"
.Lcompiler_name: .ascii "hirsel"
.ascii "HIRSEL-REL-TAG\0\1"
.Lslot: .zero 128

.section .text.generation,"ax",@progbits
.hidden checker_stat

# (buffer, capacity) -> physical byte count or negative errno. No truncation.
.globl generation_image
.hidden generation_image
.type generation_image,@function
generation_image:
    mov rdx, rsi
    mov rsi, rdi
    lea rdi, [rip + .Limage]
    mov eax, 89
    syscall
    cmp rax, rdx
    jne .Limage_done
    mov rax, -36
.Limage_done:
    ret
.size generation_image, .-generation_image

# Read the mapped record at call time, including malformed stamped bytes.
.globl generation_slot
.hidden generation_slot
.type generation_slot,@function
generation_slot:
    lea rsi, [rip + .Lslot]
    mov ecx, 16
    rep movsq
    ret
.size generation_slot, .-generation_slot

# The private link supplies exactly the compiler's host identity.
.hidden generation_compiler_identity
.globl generation_compiler
.hidden generation_compiler
.type generation_compiler,@function
generation_compiler:
    lea rsi, [rip + generation_compiler_identity]
    mov ecx, 4
    rep movsq
    ret
.size generation_compiler, .-generation_compiler

# Reject a stale or substituted spelling before stat. Linux can append
# " (deleted)" to an image, or the suffix can be part of a live filename.
.globl generation_named
.hidden generation_named
.type generation_named,@function
generation_named:
    push rbx
    sub rsp, 4096 + 288
    mov rbx, rdi
    mov rdi, rsp
    mov esi, 4096
    call generation_image
    test rax, rax
    js .Lnamed_done
    cmp rax, [rbx + 8]
    jne .Lnot_image
    mov rcx, rax
    mov rdi, rsp
    mov rsi, [rbx]
    repe cmpsb
    jne .Lnot_image
    cmp rax, 10
    jb .Lnamed
    mov byte ptr [rdi], 0
    sub rdi, 10
    lea rsi, [rip + .Ldeleted]
    mov ecx, 10
    repe cmpsb
    jne .Lnamed
    mov rdi, rsp
    lea rsi, [rsp + 4096]
    mov eax, 4                  # stat
    syscall
    test rax, rax
    js .Lunnamed
    lea rdi, [rip + .Limage]
    lea rsi, [rsp + 4096 + 144]
    mov eax, 4
    syscall
    test rax, rax
    js .Lnamed_done
    lea rdi, [rsp + 4096]
    mov ecx, 2                  # st_dev, st_ino
    repe cmpsq
    jne .Lunnamed
.Lnamed:
    mov eax, 1
    jmp .Lnamed_done
.Lnot_image:
    mov rax, -13
    jmp .Lnamed_done
.Lunnamed:
    xor eax, eax
.Lnamed_done:
    add rsp, 4096 + 288
    pop rbx
    ret
.size generation_named, .-generation_named

# Match only a complete physical prefix. Never open the supplied bytes.
.macro match_part part, length, miss
    cmp rcx, \length
    jb \miss
    lea rsi, [rip + \part]
    mov r8, rcx
    mov ecx, \length
    repe cmpsb
    jne \miss
    lea rcx, [r8 - \length]
.endm

.globl generation_home
.hidden generation_home
.type generation_home,@function
generation_home:
    push rbx
    sub rsp, 4096
    mov rbx, rdi
    mov rdi, rsp
    mov esi, 4096
    call generation_image
    test rax, rax
    js .Lhome_done
    mov rdx, [rbx + 8]
    test rdx, rdx
    jz .Lwrong
    cmp rdx, rax
    jae .Lwrong
    cmp byte ptr [rsp], '/'
    jne .Lwrong
    mov rdi, rsp
    mov rsi, [rbx]
    mov rcx, rdx
    repe cmpsb
    jne .Lwrong
    mov rcx, rax
    sub rcx, rdx
    cmp rdx, 1
    je .Lrelative
    cmp byte ptr [rdi], '/'
    jne .Lwrong
    inc rdi
    dec rcx
.Lrelative:
    mov r9, rdi
    mov r10, rcx
    mov al, '/'
    repne scasb
    jne .Lprefix                # image parent
    mov rdi, r9
    mov rcx, r10
    match_part .Lbin, 4, .Ltry_libexec
    jmp .Lleaf
.Ltry_libexec:
    mov rdi, r9
    mov rcx, r10
    match_part .Llibexec, 15, .Ltry_managed
.Lleaf:
    mov al, '/'
    repne scasb
    je .Lwrong
    jmp .Lprefix
.Ltry_managed:
    mov rdi, r9
    mov rcx, r10
    match_part .Ltools, 11, .Lwrong
    mov al, '/'
    repne scasb                 # version tag
    jne .Lwrong
    match_part generation_host, 24, .Lwrong
    cmp rcx, 1
    jbe .Lwrong
    scasb
    jne .Lwrong
    dec rcx
    repne scasb                 # archive
    jne .Lwrong
    cmp rcx, 6
    jne .Lwrong
    match_part .Lcompiler_name, 6, .Lwrong
.Lprefix:
    mov byte ptr [rsp + rdx], 0
    mov rdi, -100
    mov rsi, rsp
    mov edx, 0x2b0000            # O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    mov eax, 257
    syscall
    test rax, rax
    js .Lhome_done
    bts rax, 32
    jmp .Lhome_done
.Lwrong:
    mov rax, -13
.Lhome_done:
    add rsp, 4096
    pop rbx
    ret
.size generation_home, .-generation_home

# Only the first three words are visible as generation.Metadata. The owner
# keeps the rest with the exclusive lease borrow across receipt validation.
.globl generation_metadata
.hidden generation_metadata
.type generation_metadata,@function
generation_metadata:
    mov rax, rdi
    shr rax, 32
    cmp eax, 1
    jne .Ldenied
    push rbx
    sub rsp, 48
    mov rbx, rsi
    mov rsi, rsp
    call checker_stat
    test rax, rax
    jnz .Lmeta_done
    mov rdx, [rsp + 32]
    cmp rdx, [rsp + 40]
    sete dl
    movzx edx, dl
    mov [rbx], rdx
    mov rdx, [rsp + 24]
    mov [rbx + 8], rdx
    mov rdx, [rsp + 16]
    mov [rbx + 16], rdx
    mov rdx, [rsp]
    mov [rbx + 24], rdx
    mov rdx, [rsp + 8]
    mov [rbx + 32], rdx
.Lmeta_done:
    add rsp, 48
    pop rbx
    ret
.Ldenied:
    mov rax, -13
    ret
.size generation_metadata, .-generation_metadata

# The sealed caller alone establishes successful lock and receipt checks.
# Compare the actual handle and facts again before clearing its descriptor flag.
.globl generation_inherit
.hidden generation_inherit
.type generation_inherit,@function
generation_inherit:
    cmp [rsi], rdi
    jne .Ldenied
    push rbx
    push r12
    sub rsp, 40
    mov rbx, rdi
    lea r12, [rsi + 8]
    mov rsi, rsp
    call generation_metadata
    test rax, rax
    jnz .Ldone
    mov rdi, r12
    mov rsi, rsp
    mov ecx, 5
    repe cmpsq
    jne .Linvalid
    cmp qword ptr [rsp], 1
    jne .Linvalid
    cmp qword ptr [rsp + 16], 1
    jne .Linvalid
    mov eax, [rsp + 8]
    and eax, 0xf012
    cmp eax, 0x8000
    jne .Linvalid
    mov edi, ebx
    mov esi, 3                  # F_GETFL
    mov eax, 72
    syscall
    test rax, rax
    js .Ldone
    test eax, 0x200003          # O_PATH or writable
    jnz .Linvalid
    mov esi, 1                  # F_GETFD
    mov eax, 72
    syscall
    test rax, rax
    js .Ldone
    cmp eax, 1
    jne .Linvalid
    mov esi, 2                  # F_SETFD
    xor edx, edx
    mov eax, 72
    syscall
    jmp .Ldone
.Linvalid:
    mov rax, -13
.Ldone:
    add rsp, 40
    pop r12
    pop rbx
    ret
.size generation_inherit, .-generation_inherit
.section .note.GNU-stack,"",@progbits
