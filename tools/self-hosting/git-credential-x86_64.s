.intel_syntax noprefix
.section .rodata.live_metadata,"a",@progbits
.Lfd: .ascii "/proc/self/fd/"
.set PREFIX_LEN, . - .Lfd

.section .text.live_metadata,"ax",@progbits
.hidden checker_stat

# rdi borrows a read-only Direct handle. rsi receives four Direct words
# (owned_by_caller, mode, device, inode) only on success. rcx is null for
# mut HostFile, or an empty mut Bytes header with PATH_MAX bytes for Dir.
# The host supplies rdx from the pinned run, never from a guest argument.
# 0 = unavailable, 1 = live, 2 = recording, 3 = replay. Unknown runs refuse.
.globl live_metadata
.hidden live_metadata
.type live_metadata,@function
live_metadata:
    cmp rdx, 1
    jne .Ldenied
    mov rax, rdi
    shr rax, 32
    cmp eax, 1
    jne .Ldenied
    test rcx, rcx
    jz .Linspect
    cmp qword ptr [rcx + 8], 0
    jne .Ldenied
    cmp qword ptr [rcx + 16], 4096
    jb .Lshort
    cmp qword ptr [rcx], 0
    je .Ldenied
.Linspect:
    push rbx
    push r12
    push r13
    sub rsp, 48
    mov rbx, rsi
    mov r12, rcx
    mov r13d, edi
    mov edi, edi
    mov rsi, rsp
    call checker_stat
    test rax, rax
    jnz .Ldone
    mov edx, [rsp + 24]
    and edx, 0xf000
    test r12, r12
    jnz .Ldir
    cmp edx, 0x8000              # S_IFREG
    jne .Lwrong_kind
    jmp .Lcommit
.Ldir:
    cmp edx, 0x4000              # S_IFDIR
    jne .Lwrong_kind
    mov edi, r13d
    mov rsi, r12
    mov rdx, rsp
    call .Lcanonical
    test rax, rax
    jnz .Ldone
.Lcommit:
    mov edx, [rsp + 24]
    and edx, 0xfff               # permissions and special bits only
    mov rcx, [rsp + 32]
    cmp rcx, [rsp + 40]
    sete cl
    movzx ecx, cl
    mov [rbx], rcx
    mov [rbx + 8], rdx
    mov rcx, [rsp]
    mov [rbx + 16], rcx
    mov rcx, [rsp + 8]
    mov [rbx + 24], rcx
.Ldone:
    add rsp, 48
    pop r13
    pop r12
    pop rbx
    ret
.Lwrong_kind:
    mov rax, -13
    jmp .Ldone
.Ldenied:
    mov rax, -13
    ret
.Lshort:
    mov rax, -34                  # ERANGE
    ret
.size live_metadata, .-live_metadata

# Keep the scoped Git file borrow's original two-word destination.
.globl git_credential_metadata
.hidden git_credential_metadata
.type git_credential_metadata,@function
git_credential_metadata:
    push rbx
    sub rsp, 32
    mov rbx, rsi
    mov rsi, rsp
    xor ecx, ecx
    call live_metadata
    test rax, rax
    jnz .Lgit_done
    mov rcx, [rsp]
    mov [rbx], rcx
    mov rcx, [rsp + 8]
    mov [rbx + 8], rcx
.Lgit_done:
    add rsp, 32
    pop rbx
    ret
.size git_credential_metadata, .-git_credential_metadata

# Read the kernel spelling for this fd, never a caller path. A stale
# spelling (including a deleted directory) must not name a different
# object. Keep both the bytes and the second lookup private until verified.
.Lcanonical:
    push rbx
    push r12
    push r13
    sub rsp, 4160                 # PATH_MAX, scratch for name/how/stat, fd
    mov rbx, rsi
    mov r12, rdx
    cmp qword ptr [r12 + 16], 0
    je .Lstale
    mov eax, edi
    lea rsi, [rsp + 4143]
    mov byte ptr [rsi], 0
    mov ecx, 10
.Ldigit:
    xor edx, edx
    div ecx
    add dl, '0'
    dec rsi
    mov [rsi], dl
    test eax, eax
    jnz .Ldigit
    lea rdi, [rsi - PREFIX_LEN]
    mov r8, rdi
    lea rsi, [rip + .Lfd]
    mov ecx, PREFIX_LEN
    rep movsb
    mov rdi, r8
    mov rsi, rsp
    mov edx, 4096
    mov eax, 89                   # readlink
    syscall
    test rax, rax
    js .Lpath_done
    jz .Lstale
    cmp rax, 4096
    jae .Llong
    cmp byte ptr [rsp], '/'
    jne .Lstale
    cmp rax, 1
    je .Labsolute
    cmp byte ptr [rsp + rax - 1], '/'
    je .Lstale
.Labsolute:
    mov r13, rax
    mov byte ptr [rsp + rax], 0
    lea rdx, [rsp + 4096]
    mov qword ptr [rdx], 0x290000 # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov qword ptr [rdx + 8], 0
    mov qword ptr [rdx + 16], 4   # RESOLVE_NO_SYMLINKS
    mov rdi, -100
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                  # openat2
    syscall
    test rax, rax
    js .Lpath_done
    mov [rsp + 4144], eax
    mov edi, eax
    lea rsi, [rsp + 4096]
    call checker_stat
    mov [rsp + 4152], rax
    mov edi, [rsp + 4144]
    mov eax, 3                    # close only the temporary lookup
    syscall
    mov rax, [rsp + 4152]
    test rax, rax
    jnz .Lpath_done
    mov rcx, [rsp + 4096]
    cmp rcx, [r12]
    jne .Lstale
    mov rcx, [rsp + 4104]
    cmp rcx, [r12 + 8]
    jne .Lstale
    mov rdi, [rbx]
    mov rsi, rsp
    mov rcx, r13
    rep movsb
    mov [rbx + 8], r13
.Lpath_done:
    add rsp, 4160
    pop r13
    pop r12
    pop rbx
    ret
.Lstale:
    mov rax, -116                 # ESTALE
    jmp .Lpath_done
.Llong:
    mov rax, -36                  # ENAMETOOLONG
    jmp .Lpath_done
.section .note.GNU-stack,"",@progbits
