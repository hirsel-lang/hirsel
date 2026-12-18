.intel_syntax noprefix
.section .text.checker_files,"ax",@progbits
.hidden checker_stat

# Internal component names are immutable C strings, one per lookup.
.Lcomponent:
    xor ecx, ecx
.Lscan:
    mov al, [rsi + rcx]
    test al, al
    jz .Lend
    cmp al, '/'
    je .Ldeny
    inc ecx
    cmp ecx, 256
    jb .Lscan
.Ldeny:
    mov rax, -13
    ret
.Lend:
    test ecx, ecx
    jz .Ldeny
    cmp byte ptr [rsi], '.'
    jne .Lok
    cmp ecx, 1
    je .Ldeny
    cmp ecx, 2
    jne .Lok
    cmp byte ptr [rsi + 1], '.'
    je .Ldeny
.Lok:
    xor eax, eax
    ret

# rdi borrows [fd, device, inode]. rsi borrows one component.
# Return an owned close-on-exec descriptor or negative errno.
.macro lookup name, flags, mode
.globl \name
.hidden \name
.type \name,@function
\name:
    mov edx, \flags
    mov ecx, \mode
    jmp .Llookup
.size \name, .-\name
.endm
# O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK, plus O_DIRECTORY or O_CREAT | O_EXCL | O_RDWR
lookup checker_directory, 0xb0800, 0
lookup checker_mkdir,     0xb0800, 0700
lookup checker_open,      0xa0800, 0
lookup checker_create,    0xa08c2, 0600

# Startup reads share the same component, resolution and regular-file checks.
# Admission applies its own ownership and mode policy to the held descriptor.
.globl generation_open
.hidden generation_open
.type generation_open,@function
generation_open:
    mov rax, rdi
    shr rax, 32
    cmp eax, 1
    jne .Ldeny
    mov rcx, [rsi + 8]
    cmp rcx, 255
    ja .Ldeny
    push rbx
    push r12
    push r13
    sub rsp, 80
    sub rsp, 256
    mov ebx, edi
    mov rdi, rsp
    mov rsi, [rsi]
    rep movsb
    mov byte ptr [rdi], 0
    mov r13, rsp
    mov rsi, r13
    call .Lcomponent
    test rax, rax
    jnz .Lstartup_return
    add rcx, rsp
    cmp rcx, rdi                    # embedded NUL
    jne .Lstartup_invalid
    mov edi, ebx
    xor r12d, r12d
    lea rdx, [rsp + 256]
    mov qword ptr [rdx], 0xa0800
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 13
    jmp .Lresolve
.Lstartup_invalid:
    mov rax, -13
.Lstartup_return:
    add rsp, 256
    jmp .Lreturn
.size generation_open, .-generation_open

.Llookup:
    push rbx
    push r12
    push r13
    sub rsp, 80
    mov r12, rdi
    mov r13, rsi
    mov [rsp], rdx
    mov [rsp + 8], rcx
    mov qword ptr [rsp + 16], 13   # RESOLVE_BENEATH | NO_SYMLINKS | NO_XDEV
    call .Lcomponent
    test rax, rax
    jnz .Lreturn
    mov edi, [r12]
    lea rsi, [rsp + 24]
    call checker_stat
    test rax, rax
    jnz .Lreturn
    mov rax, [r12 + 8]
    cmp [rsp + 24], rax
    jne .Linvalid
    mov rax, [r12 + 16]
    cmp [rsp + 32], rax
    jne .Linvalid
    mov rax, [rsp + 56]
    cmp [rsp + 64], rax
    jne .Linvalid
    cmp qword ptr [rsp + 48], 0x41c0
    jne .Linvalid
    cmp qword ptr [rsp + 40], 0
    je .Linvalid
    mov edi, [r12]
    mov rsi, r13
    cmp qword ptr [rsp + 8], 0700
    jne .Lopen
    mov edx, 0700
    mov eax, 258                   # mkdirat
    syscall
    test rax, rax
    jnz .Lreturn
    mov qword ptr [rsp + 8], 0
.Lopen:
    mov rdx, rsp
.Lresolve:
    mov r10d, 24
    mov eax, 437                   # openat2
    syscall
    mov rsp, rdx
    test rax, rax
    js .Lreturn
    mov ebx, eax
    mov edi, eax
    lea rsi, [rsp + 24]
    call checker_stat
    test rax, rax
    jnz .Lclose
    test r12, r12
    jz .Lstartup_file
    mov rax, [r12 + 8]
    cmp [rsp + 24], rax
    jne .Lclose
    mov rax, [rsp + 56]
    cmp [rsp + 64], rax
    jne .Lclose
    test dword ptr [rsp], 0x10000
    jz .Lfile
    cmp qword ptr [rsp + 48], 0x41c0
    jne .Lclose
    cmp qword ptr [rsp + 40], 0
    je .Lclose
    jmp .Lsuccess
.Lfile:
    cmp qword ptr [rsp + 48], 0x8180
    jne .Lclose
    cmp qword ptr [rsp + 40], 1
    jne .Lclose
    jmp .Lsuccess
.Lstartup_file:
    mov eax, [rsp + 48]
    and eax, 0xf000
    cmp eax, 0x8000
    jne .Lclose
    bts rbx, 32
.Lsuccess:
    mov rax, rbx
    jmp .Lreturn
.Lclose:
    mov edi, ebx
    mov eax, 3
    syscall
.Linvalid:
    mov rax, -13
.Lreturn:
    add rsp, 80
    pop r13
    pop r12
    pop rbx
    ret

# The writer retains exclusive custody of its staging name and fd (ecx).
# Both names are direct children of the same checked parent.
.globl checker_publish
.hidden checker_publish
.type checker_publish,@function
checker_publish:
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 96
    mov r12, rdi
    mov r13, rsi
    mov r14, rdx
    mov r15d, ecx
    mov rsi, r14
    call .Lcomponent
    test rax, rax
    jnz .Ldone
    mov rdi, r12
    mov rsi, r13
    call checker_open
    test rax, rax
    js .Ldone
    mov ebx, eax
    mov edi, eax
    mov rsi, rsp
    call checker_stat
    mov rdi, rbx
    mov rbx, rax
    mov eax, 3
    syscall
    test rax, rax
    jnz .Ldone
    mov rax, rbx
    test rax, rax
    jnz .Ldone
    mov edi, r15d
    lea rsi, [rsp + 48]
    call checker_stat
    test rax, rax
    jnz .Ldone
    mov rsi, rsp
    lea rdi, [rsp + 48]
    mov ecx, 6
    repe cmpsq
    mov rax, -116                  # ESTALE
    jne .Ldone
    mov edi, [r12]
    mov rsi, r13
    mov edx, edi
    mov r10, r14
    mov r8d, 1                     # RENAME_NOREPLACE
    mov eax, 316
    syscall
.Ldone:
    add rsp, 96
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    ret
.size checker_publish, .-checker_publish
.section .note.GNU-stack,"",@progbits
