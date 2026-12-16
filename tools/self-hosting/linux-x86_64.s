# Each section is one Direct member. Internal branches use rel32. No external relocations.
.intel_syntax noprefix
.macro finish
    xor edx, edx
    ret
.endm

# Directory handles retain the read-only bit above the descriptor.
.section .text.dir_grant,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 32
    mov r8, rsi
    mov rsi, [rdi]
    mov rdi, -100
    mov QWORD PTR [rbp-24], 0x290000  # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov QWORD PTR [rbp-16], 0
    mov QWORD PTR [rbp-8], 0
    mov rdx, rsp
    add rdx, 8
    mov r10d, 24
    mov eax, 437
    syscall
    leave
    test rax, rax
    js .Lgrant_error
    or rax, r8
    finish
.Lgrant_error:
    mov edi, 103
    mov eax, 231
    syscall

# dir_open(dir, path, mode). Modes 8 and 9 are directory and metadata opens.
.section .text.dir_open,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 4128
    mov r8, rdx
    mov r9, 0x100000000
    and r9, rdi
    mov edi, edi
    xor eax, eax
    mov [rbp-16], rax
    mov QWORD PTR [rbp-8], 10        # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    mov r11d, 0x80000                # O_CLOEXEC
    test r8, r8
    jz .Lpath
    cmp r8, 8
    je .Ldirectory
    cmp r8, 9
    je .Lmetadata
    test r9, r9
    jnz .Ldenied
    mov QWORD PTR [rbp-16], 438     # 0666, subject to umask
    cmp r8, 1
    je .Lwrite
    cmp r8, 2
    je .Lappend
    cmp r8, 3
    je .Lexclusive
    cmp r8, 4
    je .Lboth
    cmp r8, 5
    jne .Lunsupported
    or r11d, 0x101000                # O_SYNC
.Lwrite:
    or r11d, 0x241
    jmp .Lpath
.Lappend:
    or r11d, 0x441
    jmp .Lpath
.Lexclusive:
    or r11d, 0xc1
    jmp .Lpath
.Lboth:
    or r11d, 0x42
    jmp .Lpath
.Ldirectory:
    or r11d, 0x10000
.Lmetadata:
    or r11d, 0x220000                # O_PATH | O_NOFOLLOW
.Lpath:
    mov [rbp-24], r11
    mov rbx, [rsi]
    add rsi, 8
    mov rcx, [rsi]
    cmp rcx, 4096
    jae .Llong
    mov rsi, rsp
    mov rdx, rsi
    xor r10d, r10d
.Lcopy:
    test rcx, rcx
    jz .Llast
    movzx eax, BYTE PTR [rbx]
    test eax, eax
    jz .Ldenied
    mov [rdx], al
    add rdx, 1
    add rbx, 1
    sub rcx, 1
    cmp eax, 47
    je .Lseparator
    cmp eax, 46
    jne .Lordinary
    add r10, 1
    jmp .Lcopy
.Lordinary:
    mov r10d, 3
    jmp .Lcopy
.Lseparator:
    cmp r10, 3
    jb .Ldenied
    xor r10d, r10d
    jmp .Lcopy
.Llast:
    cmp r10, 3
    jb .Ldenied
    xor eax, eax
    mov [rdx], al
    mov rdx, rbp
    sub rdx, 24
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Ldone
    cmp r8, 8
    je .Lchild
    cmp r8, 9
    je .Ldone
    # Bit 32 permits reading, bit 33 writing. Zero is a moved-out handle.
    mov rdx, 0x100000000
    test r8, r8
    jz .Lrights
    mov rdx, 0x200000000
    cmp r8, 4
    jne .Lrights
    mov rdx, 0x300000000
.Lrights:
    or rax, rdx
    jmp .Ldone
.Lchild:
    or rax, r9
    jmp .Ldone
.Lunsupported:
    mov rax, -95
    jmp .Ldone
.Llong:
    mov rax, -36
    jmp .Ldone
.Ldenied:
    mov rax, -13
.Ldone:
    leave
    finish

.section .text.file_stat,"ax"
    mov edi, edi
    mov eax, 5
    syscall
    finish

.section .text.file_close,"ax"
    mov edi, edi
    mov eax, 3
    syscall
    finish

.section .text.file_read,"ax"
    mov rax, 0x100000000
    and rax, rdi
    jz .Lread_denied
    mov edi, edi
    mov r8, rsi
    mov rsi, [r8]
    add r8, 8
    mov r9, [r8]
    add rsi, r9
    mov rdx, r8
    add rdx, 8
    mov rdx, [rdx]
    sub rdx, r9
    jz .Lfull
.Lread:
    xor eax, eax
    syscall
    cmp rax, -4
    je .Lread
    test rax, rax
    js .Lread_done
    add r9, rax
    mov [r8], r9
.Lread_done:
    finish
.Lread_denied:
    mov rax, -13
    finish
.Lfull:
    mov rax, -28
    finish

.section .text.file_write,"ax"
    xor r8d, r8d
    mov rax, 0x200000000
    and rax, rdi
    jz .Lwrite_denied
    mov edi, edi
    mov rdx, rsi
    add rdx, 8
    mov rdx, [rdx]
    mov rsi, [rsi]
.Lmore:
    xor eax, eax
    test rdx, rdx
    jz .Lwritten
    mov eax, 1
    syscall
    cmp rax, -4
    je .Lmore
    test rax, rax
    js .Lwritten
    jz .Lzero
    add r8, rax
    add rsi, rax
    sub rdx, rax
    jmp .Lmore
.Lzero:
    mov rax, -5
    jmp .Lwritten
.Lwrite_denied:
    mov rax, -13
.Lwritten:
    mov r11, r8
    finish

# A temporary borrowed List[Bytes] over the original envp, following argv's null.
.section .text.env_raw,"ax"
    mov rax, [rdi]
    add rax, rax
    add rax, rax
    add rax, rax
    add rax, rdi
    add rax, 16
    mov rbx, rax
    xor r15d, r15d
.Lcount:
    mov rdx, [rax]
    test rdx, rdx
    jz .Lallocate
    add r15, 1
    add rax, 8
    jmp .Lcount
.Lallocate:
    mov esi, 32
    imul rsi, r15
    add rsi, 24
    xor edi, edi
    mov edx, 3
    mov r10d, 34
    mov r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    test rax, rax
    js .Loom
    mov rdi, rax
    mov rsi, rax
    add rsi, 24
    mov [rdi], rsi
    add rdi, 8
    mov [rdi], r15
    mov edi, 8
    imul rdi, r15
    add rdi, rsi
.Lline:
    test r15, r15
    jz .Lraw_done
    mov [rsi], rdi
    add rsi, 8
    mov rcx, [rbx]
    mov [rdi], rcx
    add rdi, 8
    xor r8d, r8d
.Lbyte:
    movzx edx, BYTE PTR [rcx]
    test edx, edx
    jz .Llength
    add rcx, 1
    add r8, 1
    jmp .Lbyte
.Llength:
    mov [rdi], r8
    add rdi, 16
    add rbx, 8
    sub r15, 1
    jmp .Lline
.Lraw_done:
    finish
.Loom:
    mov edx, 7
    ret

.section .text.env_release_raw,"ax"
    mov rsi, rdi
    add rsi, 8
    mov rsi, [rsi]
    mov eax, 32
    imul rsi, rax
    add rsi, 24
    mov eax, 11
    syscall
    finish
