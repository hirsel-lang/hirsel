.intel_syntax noprefix

# Project the first six words of a 144-byte Linux stat scratch area to
# the checker_stat ABI. Only the private object host calls the external
# checker. Native members must be self-contained and independently decodable.
.macro metadata_stat
.ifdef EMPTY_SHELL
    mov eax, 5                      # fstat
    syscall
    test rax, rax
    jnz .Lmeta_stat_done\@
    mov eax, 107                    # geteuid
    syscall
    test rax, rax
    js .Lmeta_stat_done\@
    mov edx, [rsi+28]               # st_uid before widening st_mode
    mov [rsi+32], rdx
    mov edx, [rsi+24]
    mov [rsi+24], rdx
    mov [rsi+40], rax
    xor eax, eax
.Lmeta_stat_done\@:
.else
    call checker_stat
.endif
.endm

.section .text.live_metadata,"ax",@progbits
.ifndef EMPTY_SHELL
.hidden checker_stat
.globl live_metadata
.hidden live_metadata
.type live_metadata,@function
live_metadata:
    # Scoped host only. 0 unavailable, 1 live, 2 record, 3 replay.
    cmp rdx, 1
    jne .Lmeta_denied
.else
    # The compiler links this section only for a verified untaped empty
    # shell. Its third operand is the buffer. No operand selects a run.
    mov rcx, rdx
.endif
    # rdi borrows a read-only Direct handle. rsi receives four native
    # words (owned_by_caller, mode, device, inode) only on success.
    # rcx is null for a regular file or an empty mut Bytes for a directory.
    mov rax, rdi
    shr rax, 32
    cmp rax, 1
    jne .Lmeta_denied
    test rcx, rcx
    jz .Lmeta_inspect
    mov rax, [rcx+8]
    test rax, rax
    jnz .Lmeta_denied
    mov rax, [rcx+16]
    mov r8d, 4096
    cmp rax, r8
    jb .Lmeta_short
    mov rax, [rcx]
    test rax, rax
    jz .Lmeta_denied
.Lmeta_inspect:
    push rbp
    mov rbp, rsp
    # Saved registers and fd, two stat buffers, then PATH_MAX bytes.
    sub rsp, 4464
    mov [rbp-8], rbx
    mov [rbp-16], r12
    mov [rbp-24], r13
    mov [rbp-32], r15
    mov rbx, rsi
    mov r12, rcx
    mov r13d, edi
    mov edi, edi
    lea rsi, [rbp-224]
    metadata_stat
    test rax, rax
    jnz .Lmeta_done
    mov edx, [rbp-200]
    and edx, 0xf000
    test r12, r12
    jnz .Lmeta_dir
    cmp edx, 0x8000                 # S_IFREG
    jne .Lmeta_wrong
    jmp .Lmeta_commit
.Lmeta_dir:
    cmp edx, 0x4000                 # S_IFDIR
    jne .Lmeta_wrong
    mov rax, [rbp-208]              # st_nlink
    test rax, rax
    jz .Lmeta_stale

    # Format /proc/self/fd/<decimal> backwards in the second stat buffer.
    mov eax, r13d
    lea rsi, [rbp-225]
    xor edx, edx
    mov [rsi], dl
    mov ecx, 10
.Lmeta_digit:
    xor edx, edx
    div rcx
    add edx, 48
    sub rsi, 1
    mov [rsi], dl
    test rax, rax
    jnz .Lmeta_digit
    lea rdi, [rsi-14]
    movabs rax, 0x65732f636f72702f  # /proc/se
    mov [rdi], rax
    movabs rax, 0x2f64662f666c6573  # self/fd/
    mov [rdi+6], rax
    mov rsi, rsp
    mov edx, 4096
    mov eax, 89                     # readlink
    syscall
    test rax, rax
    js .Lmeta_done
    jz .Lmeta_stale
    mov r8d, 4096
    cmp rax, r8
    jae .Lmeta_long
    movzx edx, BYTE PTR [rsp]
    cmp edx, 47
    jne .Lmeta_stale
    cmp rax, 1
    je .Lmeta_absolute
    movzx edx, BYTE PTR [rsp+rax-1]
    cmp edx, 47
    je .Lmeta_stale
.Lmeta_absolute:
    mov r15, rax
    xor edx, edx
    mov [rsp+rax], dl
    # Reopen only the kernel spelling for this fd. Never use a caller
    # path. Reject stale or substituted directories before committing.
    lea rdx, [rbp-368]
    mov QWORD PTR [rdx], 0x290000   # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov QWORD PTR [rdx+8], 0
    mov QWORD PTR [rdx+16], 4       # RESOLVE_NO_SYMLINKS
    mov rdi, -100
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                    # openat2
    syscall
    test rax, rax
    js .Lmeta_done
    mov [rbp-40], rax
    mov edi, eax
    lea rsi, [rbp-368]
    metadata_stat
    mov r13, rax
    mov rdi, [rbp-40]
    mov eax, 3                      # close only the temporary lookup
    syscall
    mov rax, r13
    test rax, rax
    jnz .Lmeta_done
    mov rcx, [rbp-368]
    mov rdx, [rbp-224]
    cmp rcx, rdx
    jne .Lmeta_stale
    mov rcx, [rbp-360]
    mov rdx, [rbp-216]
    cmp rcx, rdx
    jne .Lmeta_stale
    mov rdi, [r12]
    xor ecx, ecx
.Lmeta_copy:
    movzx edx, BYTE PTR [rsp+rcx]
    mov [rdi+rcx], dl
    add rcx, 1
    cmp rcx, r15
    jb .Lmeta_copy
    mov [r12+8], r15
.Lmeta_commit:
    mov edx, [rbp-200]
    and edx, 0xfff
    mov rcx, [rbp-192]
    mov rdi, [rbp-184]
    xor esi, esi
    mov r8d, 1
    cmp rcx, rdi
    cmove rsi, r8
    mov [rbx], rsi
    mov [rbx+8], rdx
    mov rcx, [rbp-224]
    mov [rbx+16], rcx
    mov rcx, [rbp-216]
    mov [rbx+24], rcx
    xor eax, eax
.Lmeta_done:
    mov rbx, [rbp-8]
    mov r12, [rbp-16]
    mov r13, [rbp-24]
    mov r15, [rbp-32]
    leave
    xor edx, edx
    ret
.Lmeta_wrong:
    mov rax, -13
    jmp .Lmeta_done
.Lmeta_stale:
    mov rax, -116
    jmp .Lmeta_done
.Lmeta_long:
    mov rax, -36
    jmp .Lmeta_done
.Lmeta_denied:
    mov rax, -13
    xor edx, edx
    ret
.Lmeta_short:
    mov rax, -34
    xor edx, edx
    ret
.ifndef EMPTY_SHELL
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
.endif
.section .note.GNU-stack,"",@progbits
