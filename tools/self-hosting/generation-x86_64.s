.intel_syntax noprefix
.section .rodata.generation,"a",@progbits
.Limage: .asciz "/proc/self/exe"
.globl generation_host
.hidden generation_host
generation_host: .asciz "x86_64-unknown-linux-gnu"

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

# The checked owner passes the prefix slice selected by generation.admit.
# Only open the kernel's own physical spelling, even if the image moved.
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
    mov ecx, 5
.Lslash:
    test rax, rax
    jz .Lwrong
    dec rax
    cmp byte ptr [rsp + rax], '/'
    jne .Lslash
    dec ecx
    jnz .Lslash
    test rax, rax
    jnz .Lprefix
    inc rax
.Lprefix:
    cmp [rbx + 8], rax
    jne .Lwrong
    mov rcx, rax
    mov rdi, rsp
    mov rsi, [rbx]
    repe cmpsb
    jne .Lwrong
    mov byte ptr [rdi], 0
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
