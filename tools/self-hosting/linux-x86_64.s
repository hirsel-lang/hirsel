# Each section is one native member. Internal branches use rel32. No external relocations.
.intel_syntax noprefix

.equ STATE, 0x3ff000
.equ EPOCH, 40
.equ WORKER_CHUNKS, 56
.equ WORKER_MAPS, 2120
.equ CAUSE_CHAIN, 2208
.equ FAIL_TEXT, 2240
.equ STACK_FLOOR, 2256
.equ MT_FLAG, 2312
.equ BOOT_TID, 2320
.equ PAR_CPUS, 2328
.equ PAR_HOOK, 2336
.equ MT_WORKERS, 2344
.equ WORKER_TIDS, 2368
.equ WORKER_STATES, 2624
.equ VDSO_CLOCK, STATE+3096
.equ ASSERTION, STATE+3104
.equ ASSERTION_TEXT, ASSERTION+64
.equ STOP_LATCH, STATE+4048

# Every routine returns with rbx, r12, r13 and r15 as it found them. `keep` saves the ones it
# changes, before any frame, and each way out restores them.
.macro keep regs:vararg
    .irp reg, \regs
    push \reg
    .endr
.endm
.macro restore regs:vararg
    .irp reg, \regs
    .ifnb \reg
    pop \reg
    .endif
    .endr
.endm

# `kept` names the registers `keep` saved, last first.
.macro finish kept:vararg
    xor edx, edx
    restore \kept
    ret
.endm

# Directory handles retain the read-only bit above the descriptor. A failure returns its
# negative errno, which the entry wrapper reports.
.section .text.dir_grant,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 48
    mov r8, rsi
    mov rsi, [rdi]
    mov rdi, -100
    mov QWORD PTR [rbp-24], 0x290000  # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov QWORD PTR [rbp-16], 0
    mov QWORD PTR [rbp-8], 0
    mov rdx, rsp
    add rdx, 24
    mov r10d, 24
    mov eax, 437
    syscall
    cmp rax, -13
    jne .Lgrant_opened
    movzx eax, WORD PTR [rsi]
    cmp eax, 0x2e                     # "."
    jne .Lgrant_denied
    # Without search permission this link still opens the same directory, and each use fails.
    mov rax, 0x65732f636f72702f       # "/proc/self/cwd"
    mov [rsp], rax
    mov rax, 0x6477632f666c
    mov [rsp+8], rax
    mov rsi, rsp
    mov eax, 437
    syscall
    test rax, rax
    jns .Lgrant_opened
.Lgrant_denied:
    mov rax, -13
.Lgrant_opened:
    leave
    test rax, rax
    js .Lgrant_error
    or rax, r8
.Lgrant_error:
    finish

# openat2(edi, rsi, rdx, r10). A rename anywhere can interrupt a link's `..`
# with EAGAIN, so try again a bounded number of times.
.macro open_beneath
    sub rsp, 8
    mov ecx, 64
    mov [rsp], rcx
.Lbeneath_again\@:
    mov eax, 437
    syscall
    cmp rax, -11
    jne .Lbeneath_done\@
    mov rcx, [rsp]
    sub rcx, 1
    mov [rsp], rcx
    test rcx, rcx
    jne .Lbeneath_again\@
.Lbeneath_done\@:
    add rsp, 8
.endm

# A relative path below the frame at rsp: no NUL, and no empty, "." or ".." component.
# A register passed as nested becomes 1 when the path has more than one component.
.macro beneath_path denied, long, nested
    mov rbx, [rsi]
    add rsi, 8
    mov rcx, [rsi]
    cmp rcx, 4096
    jae \long
    mov rsi, rsp
    mov rdx, rsi
    xor r10d, r10d
.Lpath_copy\@:
    test rcx, rcx
    jz .Lpath_last\@
    movzx eax, BYTE PTR [rbx]
    test eax, eax
    jz \denied
    mov [rdx], al
    add rdx, 1
    add rbx, 1
    sub rcx, 1
    cmp eax, 47
    je .Lpath_separator\@
    cmp eax, 46
    jne .Lpath_ordinary\@
    add r10, 1
    jmp .Lpath_copy\@
.Lpath_ordinary\@:
    mov r10d, 3
    jmp .Lpath_copy\@
.Lpath_separator\@:
    cmp r10, 3
    jb \denied
    xor r10d, r10d
    .ifnb \nested
        mov \nested, 1
    .endif
    jmp .Lpath_copy\@
.Lpath_last\@:
    cmp r10, 3
    jb \denied
    xor eax, eax
    mov [rdx], al
.endm

# dir_open(dir, path, mode). Mode 8 opens a directory. Mode 9 reads like mode 0, but refuses a
# link anywhere in the path and never waits for a FIFO's writer.
.section .text.dir_open,"ax"
    keep rbx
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
    mov r11d, 0x80800                # O_CLOEXEC | O_NONBLOCK
    test r8, r8
    jz .Lpath
    cmp r8, 8
    je .Ldirectory
    cmp r8, 9
    je .Lregular
    cmp r8, 7
    je .Ldevice
    test r9, r9
    jnz .Ldenied
    cmp r8, 11
    je .Lexisting
    mov QWORD PTR [rbp-16], 438     # 0666, subject to umask
    cmp r8, 1
    je .Lwrite
    cmp r8, 2
    je .Lappend
    cmp r8, 3
    je .Lexclusive
    cmp r8, 4
    je .Lboth
    cmp r8, 6
    ja .Lunsupported
    or r11d, 0x1000                  # O_DSYNC, including buffered fallback
.Lwrite:
    or r11d, 0x241
    jmp .Lpath
.Lappend:
    or r11d, 0x441
    jmp .Lpath
.Lexclusive:
    or r11d, 0xc1
    jmp .Lpath
.Lexisting:
    or r11d, 1
    jmp .Lpath
.Lboth:
    or r11d, 0x42
    jmp .Lpath
.Lregular:
    or r11d, 0x20000                 # O_NOFOLLOW
    mov QWORD PTR [rbp-8], 12        # RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS
    jmp .Lpath
.Ldirectory:
    mov r11d, 0x2b0000               # O_PATH | O_CLOEXEC | O_NOFOLLOW | O_DIRECTORY
    jmp .Lpath
.Ldevice:
    mov r11d, 0x280000               # O_PATH | O_CLOEXEC
.Lpath:
    mov [rbp-24], r11
    beneath_path .Ldenied, .Llong
    mov rdx, rbp
    sub rdx, 24
    mov r10d, 24
    open_beneath
    test rax, rax
    js .Ldone
    cmp r8, 8
    je .Lchild
    cmp r8, 7
    je .Lnamed
    cmp r8, 9
    je .Lopened
    # Only the open must not wait for the peer of a named pipe.
    mov rdi, rax
    mov rdx, [rbp-24]
    and edx, 0xfffff7ff
    mov esi, 4                       # F_SETFL
    mov eax, 72
    syscall
    mov rax, rdi
.Lopened:
    # Bit 32 permits reading, bit 33 writing. Zero is a moved-out handle.
    mov rdx, 0x100000000
    test r8, r8
    jz .Lrights
    cmp r8, 9
    je .Lrights
    mov rdx, 0x200000000
    cmp r8, 2
    jne .Lnot_append
    mov rdx, 0x600000000
    jmp .Lrights
.Lnot_append:
    cmp r8, 6
    je .Ldirect
    cmp r8, 4
    jne .Lrights
    mov rdx, 0x300000000
.Lrights:
    or rax, rdx
    jmp .Ldone
.Lchild:
    or rax, r9
    jmp .Ldone
.Ldirect:
    # Reuse the path scratch. Only enable O_DIRECT when both statx
    # alignment requirements divide the language's 4096-byte block.
    mov edi, eax
    mov r8, rsp
    mov rsi, rsp
    add rsi, 256
    mov QWORD PTR [rsi], 0
    mov edx, 4096                    # AT_EMPTY_PATH
    mov r10d, 0x2000                 # STATX_DIOALIGN
    mov eax, 332
    syscall
    test rax, rax
    jnz .Ldirect_tag
    mov ecx, [r8]
    and ecx, 0x2000
    jz .Ldirect_tag
    add r8, 152
    mov r9d, 2
.Ldirect_align:
    mov ecx, [r8]
    mov edx, ecx
    sub edx, 1
    cmp edx, 4095
    ja .Ldirect_tag
    test edx, ecx
    jnz .Ldirect_tag
    add r8, 4
    sub r9d, 1
    jnz .Ldirect_align
    mov esi, 3                       # F_GETFL
    mov eax, 72
    syscall
    test rax, rax
    js .Ldirect_error
    mov edx, eax
    or edx, 0x4000                   # O_DIRECT (x86-64)
    mov esi, 4                       # F_SETFL
    mov eax, 72
    syscall
    test rax, rax
    jns .Ldirect_tag
.Ldirect_error:
    cmp rax, -22
    je .Ldirect_tag
    cmp rax, -95
    je .Ldirect_tag
.Lrefuse:
    mov r8, rax
    mov eax, 3
    syscall
    mov rax, r8
    jmp .Ldone
.Ldirect_tag:
    mov rax, 0xa00000000             # writable + Direct even on fallback
    or rax, rdi
    jmp .Ldone
.Lnamed:
    mov edi, eax
    mov rax, -0x40000001            # -DEVICE_READ_UNAVAILABLE
    jmp .Lrefuse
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
    finish rbx

.section .text.file_stat,"ax"
    mov edi, edi
    mov eax, 5
    syscall
    finish

# dir_stat(dir, path, stat) never follows a final link.
.section .text.dir_stat,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4128
    mov r8, rdx
    mov edi, edi
    xor r9d, r9d
    beneath_path .Lstat_denied, .Lstat_long, r9d
    test r9d, r9d
    jnz .Lstat_nested
    mov rdx, r8
    mov r10d, 256                    # AT_SYMLINK_NOFOLLOW
    mov eax, 262
    syscall
    jmp .Lstat_done
.Lstat_nested:
    mov QWORD PTR [rbp-24], 0x2a0000 # O_PATH | O_NOFOLLOW | O_CLOEXEC
    mov QWORD PTR [rbp-16], 0
    mov QWORD PTR [rbp-8], 10        # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    mov rdx, rbp
    sub rdx, 24
    mov r10d, 24
    open_beneath
    test rax, rax
    js .Lstat_done
    mov edi, eax
    mov rsi, r8
    mov eax, 5
    syscall
    mov r8, rax
    mov eax, 3
    syscall
    mov rax, r8
    jmp .Lstat_done
.Lstat_long:
    mov rax, -36
    jmp .Lstat_done
.Lstat_denied:
    mov rax, -13
.Lstat_done:
    leave
    finish rbx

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

# Return the length in a 4096-byte buffer, zero for no name, or negative errno.
# Check the name against the image even when it literally ends in " (deleted)".
.section .text.args_executable,"ax"
    sub rsp, 304
    mov r8, rdi
    mov rax, 0x65732f636f72702f
    mov [rsp], rax
    mov rax, 0x6578652f666c
    mov [rsp+8], rax
    mov rdi, -100
    mov rsi, rsp
    mov rdx, r8
    mov r10d, 4096
    mov eax, 267                     # readlinkat
    syscall
    test rax, rax
    js .Lpath_error
    jz .Lpath_none
    cmp rax, r10
    jae .Lpath_long
    mov r9, rax
    movzx eax, BYTE PTR [r8]
    cmp eax, 47
    jne .Lpath_none
    xor eax, eax
    mov [r8+r9], al
    lea rdx, [rsp+16]
    xor r10d, r10d
    mov eax, 262                     # newfstatat, following /proc/self/exe
    syscall
    test rax, rax
    js .Lpath_error
    mov rsi, r8
    lea rdx, [rsp+160]
    mov r10d, 256                    # AT_SYMLINK_NOFOLLOW
    mov eax, 262
    syscall
    cmp rax, -36                     # deleted suffix past NAME_MAX
    je .Lpath_none
    test rax, rax
    js .Lpath_error
    mov rax, [rsp+16]
    cmp rax, [rsp+160]
    jne .Lpath_none
    mov rax, [rsp+24]
    cmp rax, [rsp+168]
    jne .Lpath_none
    mov rax, r9
    jmp .Lpath_done
.Lpath_long:
    mov rax, -36
    jmp .Lpath_done
.Lpath_error:
    cmp rax, -2
    je .Lpath_none
    cmp rax, -20
    jne .Lpath_done
.Lpath_none:
    xor eax, eax
.Lpath_done:
    add rsp, 304
    finish

# A temporary borrowed List[Bytes] over the original envp, following argv's null.
.section .text.env_raw,"ax"
    keep rbx, r15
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
    finish r15, rbx
.Loom:
    mov edx, 7
    restore r15, rbx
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

.macro action number, failure
    mov edi, \number
    mov rsi, rsp
    xor edx, edx
    mov r10d, 8
    mov eax, 13
    syscall
    test rax, rax
    js \failure
.endm

.macro install_if_not_ignored number, failure
    mov edi, \number
    xor esi, esi
    lea rdx, [rbp-64]
    mov r10d, 8
    mov eax, 13
    syscall
    test rax, rax
    js \failure
    cmp QWORD PTR [rbp-64], 1
    je 1f
    mov edi, \number
    lea rsi, [rbp-32]
    xor edx, edx
    mov r10d, 8
    mov eax, 13
    syscall
    test rax, rax
    js \failure
1:
.endm

# STOP_LATCH sits right after EMPTY_MAP and before MAP_SEED.
.section .text.process_grant,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 64
    lea rax, [rip+.Lstop]
    mov [rbp-32], rax
    mov QWORD PTR [rbp-24], 0x14000000
    lea rax, [rip+.Lrestore]
    mov [rbp-16], rax
    mov QWORD PTR [rbp-8], 0x4002
    install_if_not_ignored 2, .Lstop_error
    install_if_not_ignored 15, .Lstop_error
    mov edi, 1
    lea rsi, [rbp-8]
    xor edx, edx
    mov r10d, 8
    mov eax, 14
    syscall
    test rax, rax
    js .Lstop_error
    mov eax, STOP_LATCH
    leave
    finish
.Lstop:
    push rbp
    mov rbp, rsp
    sub rsp, 64
    mov eax, STOP_LATCH
    mov QWORD PTR [rax], 1
    xor eax, eax
    mov [rbp-32], rax
    mov [rbp-24], rax
    mov [rbp-16], rax
    mov [rbp-8], rax
    install_if_not_ignored 2, .Lstop_error
    install_if_not_ignored 15, .Lstop_error
    leave
    ret
.Lrestore:
    mov eax, 15
    syscall
.Lstop_error:
    mov edi, 103
    mov eax, 231
    syscall

.section .text.process_stopped,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 16
    mov rbx, rdi
    mov QWORD PTR [rbp-8], 0x4002
    xor edi, edi
    lea rsi, [rbp-8]
    mov rdx, rsp
    mov r10d, 8
    mov eax, 14
    syscall
.Lawait_stop:
    mov rax, [rbx]
    test rax, rax
    jnz .Lstopped
    mov rdi, rsp
    mov esi, 8
    mov eax, 130
    syscall
    jmp .Lawait_stop
.Lstopped:
    mov edi, 2
    mov rsi, rsp
    xor edx, edx
    mov r10d, 8
    mov eax, 14
    syscall
    leave
    finish rbx

.section .text.exec_init,"ax"
    keep rbx, r15
    push rbp
    mov rbp, rsp
    sub rsp, 192
    mov r15, [rdi]
    add rdi, 8
    mov r8, [rdi]
    mov [rbp-168], r8
    xor edi, edi
.Lcheck_stream:
    mov esi, 1
    mov eax, 72
    syscall
    test rax, rax
    js .Linit_error
    add rdi, 1
    cmp rdi, 3
    jb .Lcheck_stream
    mov eax, 102
    syscall
    test eax, eax
    jz .Linit_error
    mov ebx, eax
    mov eax, 107
    syscall
    cmp ebx, eax
    jne .Linit_error
    mov eax, 104
    syscall
    mov ebx, eax
    mov eax, 108
    syscall
    cmp ebx, eax
    jne .Linit_error
    mov QWORD PTR [rbp-160], 0x20080522
    lea rdi, [rbp-160]
    lea rsi, [rbp-152]
    mov eax, 125
    syscall
    mov rdx, [rbp-152]
    or rax, rdx
    mov rdx, [rbp-144]
    or rax, rdx
    mov rdx, [rbp-136]
    or rax, rdx
    jnz .Linit_error
    mov edi, 4
    xor esi, esi
    mov eax, 157
    syscall
    test rax, rax
    js .Linit_error
.Lprofile:
    add r15, 48
    mov rax, [r15]
    add r15, 8
    mov r9, [rax]
    add rax, 8
    mov r8, [rax]
.Ldirectory_check:
    add r9, 8
    mov rdi, [r9]
    add r9, 8
    lea rsi, [rbp-160]
    mov eax, 5
    syscall
    test rax, rax
    js .Linit_error
    mov edx, [rbp-136]
    and edx, 0xf000
    cmp edx, 0x4000
    jne .Linit_error
    sub r8, 1
    jnz .Ldirectory_check
    mov rax, [rbp-168]
    sub rax, 1
    mov [rbp-168], rax
    jnz .Lprofile
    xor eax, eax
    mov [rbp-160], rax
    mov [rbp-152], rax
    mov [rbp-144], rax
    mov [rbp-136], rax
    add rsp, 32
    action 17, .Linit_error
    mov QWORD PTR [rbp-160], 1
    action 13, .Linit_error
    leave
    finish r15, rbx
.Linit_error:
    mov edi, 103
    mov eax, 231
    syscall

.section .text.exec_image,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 144
    mov rbx, rdi
    mov rdi, rsi
    mov rsi, rsp
    mov eax, 5
    syscall
    test rax, rax
    js .Limage_error
    mov rdx, [rbp-120]
    mov [rbx+24], rdx
    and edx, 0xf000
    cmp edx, 0x8000
    jne .Limage_error
    mov rsi, [rbp-96]
    cmp rsi, 64
    jl .Limage_error
    mov r8, rdi
    xor edi, edi
    mov edx, 1
    mov r10d, 2
    xor r9d, r9d
    mov eax, 9
    syscall
    test rax, rax
    js .Limage_error
    mov edx, [rax]
    cmp edx, 0x464c457f
    jne .Lnot_elf
    mov [rbx], rax
    add rbx, 8
    mov [rbx], rsi
    leave
    finish rbx
.Lnot_elf:
    mov rdi, rax
    mov eax, 11
    syscall
.Limage_error:
    xor eax, eax
    leave
    finish rbx

.section .text.exec_unmap,"ax"
    mov rsi, rdi
    add rsi, 8
    mov rsi, [rsi]
    mov rdi, [rdi]
    mov eax, 11
    syscall
    finish

.macro fd_close offset
    mov edi, [rbp-\offset]
    mov eax, 3
    syscall
.endm
.macro stream mode, parent, child, input
.ifdef PREPARED_RUN
    mov edi, (\mode - 32) / 8
.if \mode == 32
    mov rax, [rbp-16]
    mov rax, [rax + 32]
    test rax, rax
    jz .Lcopy_stream\@
    mov rdi, rax
.Lcopy_stream\@:
.else
    # Tests need independently drained output even when both streams exceed pipe capacity.
    mov rax, [rbp-16]
    cmp qword ptr [rax + \mode], 0
    je .Lcopy_stream\@
    mov dword ptr [rbp-128], 0x74756f
    lea rdi, [rbp-128]
    mov esi, 9                     # MFD_CLOEXEC | MFD_NOEXEC_SEAL
    mov eax, 319
    syscall
    test rax, rax
    js .Lsetup_failed
    mov [rbp-\parent], rax
    mov rdi, rax
.Lcopy_stream\@:
.endif
    mov esi, 1030                  # F_DUPFD_CLOEXEC
    mov edx, 3
    mov eax, 72
    syscall
    test rax, rax
    js .Lsetup_failed
    mov [rbp-\child], rax
.else
    mov rax, [rbp-16]
    add rax, \mode
    mov rax, [rax]
    test rax, rax
    jz .Ldiscard\@
    lea rdi, [rbp-128]
    mov esi, 0x80000
    mov eax, 293
    syscall
    test rax, rax
    js .Lsetup_failed
    mov eax, [rbp-128]
    mov edx, [rbp-124]
.if \input
    mov [rbp-\child], rax
    mov [rbp-\parent], rdx
.else
    mov [rbp-\parent], rax
    mov [rbp-\child], rdx
.endif
    mov edi, [rbp-\parent]
    mov esi, 4
    mov edx, 2048
    mov eax, 72
    syscall
    test rax, rax
    js .Lsetup_failed
    jmp .Lstream_done\@
.Ldiscard\@:
    lea rdi, [rbp-144]
    mov esi, 0x80102
    xor edx, edx
    mov eax, 2
    syscall
    test rax, rax
    js .Lsetup_failed
    mov [rbp-\child], rax
.Lstream_done\@:
.endif
.endm
.macro deliver offset
    mov rax, [rbp-\offset]
    test rax, rax
    js .Ldiscarded\@
    mov QWORD PTR [rsi], 1
    add rsi, 8
    mov [rsi], rax
    add rsi, 8
    jmp .Ldelivered\@
.Ldiscarded\@:
    add rsi, 16
.Ldelivered\@:
.endm
.macro install offset, fd
    mov edi, [rbp-\offset]
    mov esi, \fd
    mov eax, 33
    syscall
    test rax, rax
    js .Lchild_failure
.endm

.macro vector
    mov rcx, [rbx]
    add rbx, 8
    mov r8, [rcx]
    add rcx, 8
    mov r9, [rcx]
.Lvector\@:
    test r9, r9
    jz .Lend_vector\@
    mov rdx, [r8]
    mov rdx, [rdx]
    mov [rax], rdx
    add rax, 8
    add r8, 8
    sub r9, 1
    jmp .Lvector\@
.Lend_vector\@:
    add rax, 8
.endm

.section .text.exec_spawn,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 256
    mov [rbp-8], rsi
    mov [rbp-16], rdi
.ifdef PREPARED_RUN
    mov rax, [rdi + 56]
    mov [rbp-176], rax
.endif
    mov rax, [rdi]
    mov [rbp-152], rax
    add rdi, 8
    mov rax, [rdi]
    mov [rbp-160], rax
    add rdi, 8
    mov rbx, rdi
    mov rcx, [rdi]
    add rcx, 8
    mov rsi, [rcx]
    add rdi, 8
    mov rcx, [rdi]
    add rcx, 8
    mov rdx, [rcx]
    add rsi, rdx
    add rsi, 2
    mov ecx, 3
    shl rsi, cl
    mov [rbp-32], rsi
    xor edi, edi
    mov edx, 3
    mov r10d, 34
    mov r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    test rax, rax
    js .Lspawn_other
    mov [rbp-24], rax
    vector
    mov [rbp-168], rax
    vector
    mov rax, -1
    mov [rbp-64], rax
    mov [rbp-72], rax
    mov [rbp-80], rax
    mov [rbp-88], rax
    mov [rbp-96], rax
    mov [rbp-104], rax
    mov [rbp-112], rax
    mov [rbp-120], rax
    mov rax, 0x6c756e2f7665642f
    mov [rbp-144], rax
    mov QWORD PTR [rbp-136], 108
    stream 32, 80, 104, 1
    stream 40, 88, 112, 0
    stream 48, 96, 120, 0
    lea rdi, [rbp-72]
    mov esi, 0x80000
    mov eax, 293
    syscall
    test rax, rax
    js .Lsetup_failed
    mov eax, 39
    syscall
    mov [rbp-48], rax
    mov rdi, rsp
    xor eax, eax
    mov ecx, 8
.Lclone_zero:
    mov [rdi], rax
    add rdi, 8
    sub rcx, 1
    jnz .Lclone_zero
    mov QWORD PTR [rbp-256], 4096
    lea rax, [rbp-64]
    mov [rbp-248], rax
    mov QWORD PTR [rbp-224], 17
    mov rdi, rsp
    mov esi, 64
    mov eax, 435
    syscall
    test rax, rax
    js .Lsetup_failed
    jz .Lchild_setup
    mov [rbp-40], rax
    fd_close 68
    mov DWORD PTR [rbp-68], -1
.Lerror_read:
    mov edi, [rbp-72]
    lea rsi, [rbp-56]
    mov edx, 8
    xor eax, eax
    syscall
    cmp rax, -4
    je .Lerror_read
    test rax, rax
    jz .Lstarted
    cmp rax, 8
    je .Lreap
    mov QWORD PTR [rbp-56], -5
    mov rdi, [rbp-40]
    mov esi, 9
    mov eax, 62
    syscall
.Lreap:
    mov rdi, [rbp-40]
    xor esi, esi
    xor edx, edx
    xor r10d, r10d
    mov eax, 61
    syscall
    cmp rax, -4
    je .Lreap
    jmp .Lclose_all
.Lsetup_failed:
    mov [rbp-56], rax
.Lclose_all:
    fd_close 80
    fd_close 88
    fd_close 96
    jmp .Lcleanup
.Lstarted:
    mov QWORD PTR [rbp-56], 0
    mov rsi, [rbp-8]
    add rsi, 16
    mov eax, [rbp-64]
    mov ecx, 32
    shl rax, cl
    mov rdx, [rbp-40]
    or rax, rdx
    mov DWORD PTR [rbp-64], -1
    mov [rsi], rax
    add rsi, 8
    deliver 80
    deliver 88
    deliver 96
.Lcleanup:
    fd_close 64
    fd_close 68
    fd_close 72
    fd_close 104
    fd_close 112
    fd_close 120
    mov rdi, [rbp-24]
    mov rsi, [rbp-32]
    mov eax, 11
    syscall
    mov rax, [rbp-56]
    test rax, rax
    jz .Lspawn_done
.Lspawn_other:
    mov rsi, [rbp-8]
    mov QWORD PTR [rsi], 1
    add rsi, 8
    mov QWORD PTR [rsi], 3
    add rsi, 8
    neg rax
    mov [rsi], rax
.Lspawn_done:
    leave
    finish rbx
.Lchild_setup:
    mov edi, 1
    mov esi, 9
    mov eax, 157
    syscall
    test rax, rax
    js .Lchild_failure
    mov eax, 110
    syscall
    mov rdx, [rbp-48]
    cmp rax, rdx
    jne .Lchild_exit
    mov edi, 38
    mov esi, 1
    xor edx, edx
    xor r10d, r10d
    xor r8d, r8d
    mov eax, 157
    syscall
    test rax, rax
    js .Lchild_failure
    mov eax, 112
    syscall
    test rax, rax
    js .Lchild_failure
    mov edi, [rbp-160]
    mov eax, 81
    syscall
    test rax, rax
    js .Lchild_failure
    install 104, 0
    install 112, 1
    install 120, 2
    mov edi, 3
    mov esi, -1
    mov edx, 4
    mov eax, 436
    syscall
    test rax, rax
    js .Lchild_failure
.ifdef PREPARED_RUN
    mov rax, [rbp-176]
    test rax, rax
    jz .Lno_fixture
    cmp dword ptr [rbp-152], 8
    jne .Lfx_check_err
    mov edi, 8
    mov esi, 1030
    mov edx, 9
    mov eax, 72
    syscall
    test rax, rax
    js .Lchild_failure
    mov [rbp-152], rax
.Lfx_check_err:
    cmp dword ptr [rbp-68], 8
    jne .Lfx_install
    mov edi, 8
    mov esi, 1030
    mov edx, 9
    mov eax, 72
    syscall
    test rax, rax
    js .Lchild_failure
    mov [rbp-68], rax
.Lfx_install:
    mov edi, [rbp-176]
    cmp edi, 8
    je .Lfx_uncloexec
    mov esi, 8
    mov eax, 33
    syscall
    cmp rax, 8
    jne .Lchild_failure
.Lfx_uncloexec:
    mov edi, 8
    mov esi, 2
    xor edx, edx
    mov eax, 72
    syscall
    test rax, rax
    js .Lchild_failure
.Lno_fixture:
.endif
    xor eax, eax
    mov [rbp-256], rax
    mov [rbp-248], rax
    mov [rbp-240], rax
    mov [rbp-232], rax
    mov ebx, 1
.Lsignals:
    cmp ebx, 9
    je .Lnext_signal
    cmp ebx, 19
    je .Lnext_signal
    action ebx, .Lchild_failure
.Lnext_signal:
    add rbx, 1
    cmp rbx, 65
    jb .Lsignals
    mov edi, 2
    mov rsi, rsp
    xor edx, edx
    mov r10d, 8
    mov eax, 14
    syscall
    test rax, rax
    js .Lchild_failure
    mov edi, [rbp-152]
    mov rsi, rsp
    mov rdx, [rbp-24]
    mov r10, [rbp-168]
    mov r8d, 4096
    mov eax, 322
    syscall
.Lchild_failure:
    mov [rbp-56], rax
.Lreport_failure:
    mov edi, [rbp-68]
    lea rsi, [rbp-56]
    mov edx, 8
    mov eax, 1
    syscall
    cmp rax, -4
    je .Lreport_failure
.Lchild_exit:
    mov edi, 127
    mov eax, 231
    syscall

.macro monotonic error
    mov edi, 1
    lea rsi, [rbp-16]
    mov eax, 228
    syscall
    test rax, rax
    js \error
    mov rax, [rbp-16]
    mov ecx, 1000000000
    imul rax, rcx
    mov rdx, [rbp-8]
    add rax, rdx
.endm

# The start saves the entry stack at native.ENTRY_STACK. The first read finds
# __vdso_clock_gettime through AT_SYSINFO_EHDR and keeps it at native.VDSO_CLOCK,
# or 1 when there is none, so later reads make no system call.
.section .text.mono_ns,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 16
    and rsp, -16
    mov r11d, VDSO_CLOCK
    mov rax, [r11]
    test rax, rax
    jnz .Lmono_known
    mov eax, 1
    mov rcx, [r11-8]
    test rcx, rcx
    jz .Lmono_keep
    mov rdx, [rcx]
    lea rcx, [rcx+rdx*8+16]
.Lmono_env:
    mov rdx, [rcx]
    add rcx, 8
    test rdx, rdx
    jnz .Lmono_env
.Lmono_aux:
    mov rdx, [rcx]
    test rdx, rdx
    jz .Lmono_keep
    add rcx, 16
    cmp rdx, 33
    jne .Lmono_aux
    mov r8, [rcx-8]
    test r8, r8
    jz .Lmono_keep
    mov rsi, [r8+32]
    add rsi, r8
    movzx ecx, WORD PTR [r8+56]
    movzx edi, WORD PTR [r8+54]
    mov r10, r8
    xor r9d, r9d
    xor edx, edx
.Lmono_phdr:
    test ecx, ecx
    jz .Lmono_phdr_done
    mov eax, [rsi]
    cmp eax, 2
    jne .Lmono_not_dynamic
    mov r9, [rsi+16]
.Lmono_not_dynamic:
    cmp eax, 1
    jne .Lmono_next_phdr
    test edx, edx
    jnz .Lmono_next_phdr
    mov edx, 1
    mov r10, r8
    mov rax, [rsi+16]
    sub r10, rax
    mov rax, [rsi+8]
    add r10, rax
.Lmono_next_phdr:
    add rsi, rdi
    sub ecx, 1
    jmp .Lmono_phdr
.Lmono_phdr_done:
    mov eax, 1
    test r9, r9
    jz .Lmono_keep
    add r9, r10
    xor esi, esi
    xor edi, edi
    xor r8d, r8d
.Lmono_dyn:
    mov rdx, [r9]
    test rdx, rdx
    jz .Lmono_dyn_done
    mov rcx, [r9+8]
    add rcx, r10
    cmp rdx, 4
    cmove r8, rcx
    cmp rdx, 5
    cmove rsi, rcx
    cmp rdx, 6
    cmove rdi, rcx
    add r9, 16
    jmp .Lmono_dyn
.Lmono_dyn_done:
    mov eax, 1
    test rsi, rsi
    jz .Lmono_keep
    test rdi, rdi
    jz .Lmono_keep
    test r8, r8
    jz .Lmono_keep
    mov ecx, [r8+4]
    movabs rdx, 0x635f6f7364765f5f
    movabs r8, 0x7465675f6b636f6c
    mov r9d, 0x656d6974
.Lmono_sym:
    test ecx, ecx
    jz .Lmono_keep
    movzx eax, WORD PTR [rdi+6]
    test eax, eax
    jz .Lmono_next_sym
    mov eax, [rdi]
    add rax, rsi
    cmp [rax], rdx
    jne .Lmono_next_sym
    cmp [rax+8], r8
    jne .Lmono_next_sym
    cmp [rax+16], r9d
    jne .Lmono_next_sym
    movzx eax, BYTE PTR [rax+20]
    test eax, eax
    jnz .Lmono_next_sym
    mov rax, [rdi+8]
    test rax, rax
    jz .Lmono_next_sym
    add rax, r10
    jmp .Lmono_keep
.Lmono_next_sym:
    add rdi, 24
    sub ecx, 1
    mov eax, 1
    jmp .Lmono_sym
.Lmono_keep:
    mov [r11], rax
.Lmono_known:
    cmp rax, 1
    je .Lmono_system
    mov edi, 1
    lea rsi, [rbp-16]
    call rax
    test eax, eax
    jnz .Lclock_error
    jmp .Lmono_read
.Lmono_system:
    mov edi, 1
    lea rsi, [rbp-16]
    mov eax, 228
    syscall
    test rax, rax
    js .Lclock_error
.Lmono_read:
    mov rax, [rbp-16]
    mov ecx, 1000000000
    imul rax, rcx
    mov rcx, [rbp-8]
    add rax, rcx
    leave
    finish
.Lclock_error:
    leave
    mov edx, 5
    ret

# r15 points to the request. Recompute the relative interval after every interrupt.
.macro await_fd offset, events, timeout, error
    mov [rbp-24], eax
    mov DWORD PTR [rbp-20], \events
.Lpoll_again\@:
    mov rcx, r15
    add rcx, \offset
    mov rax, [rcx]
    xor edx, edx
    test rax, rax
    jz .Lpoll\@
    monotonic \error
    mov rsi, r15
    add rsi, \offset + 16
    mov rsi, [rsi]
    sub rsi, rax
    jbe \timeout
    mov rax, rsi
    xor edx, edx
    div rcx
    mov [rbp-16], rax
    mov [rbp-8], rdx
    lea rdx, [rbp-16]
.Lpoll\@:
    lea rdi, [rbp-24]
    mov esi, 1
    xor r10d, r10d
    mov r8d, 8
    mov eax, 271
    syscall
    cmp rax, -4
    je .Lpoll_again\@
    test rax, rax
    js \error
    jz \timeout
.endm

# stdin_wait(&Until) returns readiness, zero on expiry or negative errno.
.section .text.stdin_wait,"ax"
    keep r15
    push rbp
    mov rbp, rsp
    sub rsp, 32
    mov r15, rdi
    xor eax, eax
    await_fd 0, 1, .Lstdin_timeout, .Lstdin_done
    jmp .Lstdin_done
.Lstdin_timeout:
    xor eax, eax
.Lstdin_done:
    leave
    finish r15

# WNOWAIT keeps the session leader's identity reserved until Proc is released.
.section .text.exec_wait,"ax"
    keep rbx, r15
    push rbp
    mov rbp, rsp
    sub rsp, 128
    mov rbx, rsi
    mov r15, rdi
    mov rax, [r15]
    mov ecx, 32
    shr rax, cl
    await_fd 8, 1, .Lwait_timeout, .Lwait_error
    mov esi, [r15]
    mov edi, 1
    mov rdx, rsp
    mov r10d, 0x1000004
    xor r8d, r8d
.Lwait:
    mov eax, 247
    syscall
    cmp rax, -4
    je .Lwait
    test rax, rax
    js .Lwait_error
    add rbx, 8
    mov eax, [rbp-120]
    cmp eax, 1
    je .Lexited
    mov QWORD PTR [rbx], 1
.Lexited:
    add rbx, 8
    mov eax, [rbp-104]
    mov [rbx], rax
    leave
    finish r15, rbx
.Lwait_timeout:
    mov QWORD PTR [rbx], 1
    add rbx, 8
    mov QWORD PTR [rbx], 1
    leave
    finish r15, rbx
.Lwait_error:
    mov QWORD PTR [rbx], 1
    add rbx, 8
    mov QWORD PTR [rbx], 3
    add rbx, 8
    neg rax
    mov [rbx], rax
    leave
    finish r15, rbx

.section .text.exec_drop,"ax"
    keep rbx
    sub rsp, 144
    mov rbx, rdi
    mov edi, edi
    neg rdi
    mov esi, 9
    mov eax, 62
    syscall
    mov edi, ebx
    xor esi, esi
    xor edx, edx
    mov r10, rsp
.Ldrop_wait:
    mov eax, 61
    syscall
    cmp rax, -4
    je .Ldrop_wait
    xor r8d, r8d
    cmp rax, rdi
    jne .Ldrop_close
    mov rax, [rsp+32]
    mov ecx, 54
    shr rax, cl
    test rax, rax
    jne .Ldrop_close
    mov r8, [rsp+32]
    mov ecx, 10
    shl r8, cl
.Ldrop_close:
    add rsp, 144
    mov rdi, rbx
    mov ecx, 32
    shr rdi, cl
    mov eax, 3
    syscall
    mov rax, r8
    finish rbx

.macro pipe_start
    push rbp
    mov rbp, rsp
    sub rsp, 64
    mov rbx, rsi
    mov r15, rdi
.endm
.macro pipe_args
    mov r8, r15
    mov rdi, [r8]
    add r8, 8
    mov r9, [r8]
    add r8, 8
    mov r8, [r8]
    mov rsi, [r9]
    add r9, 8
    mov rdx, [r9]
.endm
.macro pipe_error
    leave
    mov QWORD PTR [rbx], 1
    add rbx, 8
    cmp rax, -32
    je .Lreset\@
    cmp rax, -104
    je .Lreset\@
    cmp rax, -107
    jne .Lother\@
.Lreset\@:
    mov QWORD PTR [rbx], 4
    finish r15, rbx
.Lother\@:
    mov QWORD PTR [rbx], 7
    add rbx, 8
    neg rax
    mov [rbx], rax
    finish r15, rbx
.endm

.macro pipe_timeout
    mov QWORD PTR [rbx], 1
    add rbx, 8
    mov QWORD PTR [rbx], 5
    leave
    finish r15, rbx
.endm

.section .text.pipe_send,"ax"
    keep rbx, r15
    pipe_start
    pipe_args
    mov [rbp-64], rsi
    mov [rbp-56], rdx
    mov rax, [r8]
    mov [rbp-48], rax
    add r8, 8
    mov rax, [r8]
    mov [rbp-40], rax
    or rax, rdx
    jz .Lsent
.Lsend:
    mov eax, [r15]
    await_fd 24, 4, .Lsend_timeout, .Lsend_error
    mov edi, [r15]
    mov rsi, rsp
    mov edx, 2
    mov eax, 20
    syscall
    cmp rax, -4
    je .Lsend
    cmp rax, -11
    je .Lsend
    test rax, rax
    js .Lsend_error
.Lsent:
    add rbx, 8
    mov [rbx], rax
    leave
    finish r15, rbx
.Lsend_timeout:
    pipe_timeout
.Lsend_error:
    pipe_error

.section .text.pipe_recv,"ax"
    keep rbx, r15
    pipe_start
    pipe_args
    test r8, r8
    jz .Lno_space
    add rsi, rdx
    mov rcx, r9
    add rcx, 8
    mov rcx, [rcx]
    sub rcx, rdx
    jz .Lno_space
    mov rdx, rcx
    cmp rdx, r8
    cmova rdx, r8
    mov [rbp-32], rsi
    mov [rbp-40], rdx
.Lrecv:
    mov eax, [r15]
    await_fd 24, 1, .Lrecv_timeout, .Lrecv_error
    mov edi, [r15]
    mov rsi, [rbp-32]
    mov rdx, [rbp-40]
    xor eax, eax
    syscall
    cmp rax, -4
    je .Lrecv
    cmp rax, -11
    je .Lrecv
    test rax, rax
    js .Lrecv_error
    add [r9], rax
    add rbx, 8
    mov [rbx], rax
    leave
    finish r15, rbx
.Lno_space:
    mov QWORD PTR [rbx], 1
    add rbx, 8
    mov QWORD PTR [rbx], 12
    leave
    finish r15, rbx
.Lrecv_timeout:
    pipe_timeout
.Lrecv_error:
    pipe_error

# exec_signal(input, output): the Proc word and the Signal tag in, Result[(), ExecError] out.
# The retained leader keeps the group's identity, so ESRCH means no member is left.
.section .text.exec_signal,"ax"
    mov r8, rsi
    mov rax, [rdi+8]
    mov edi, [rdi]
    neg rdi
    mov esi, 2
    test rax, rax
    jz .Lsignal_send
    mov esi, 15
    cmp rax, 1
    je .Lsignal_send
    mov esi, 9
.Lsignal_send:
    mov eax, 62
    syscall
    cmp rax, -3
    je .Lsignal_sent
    test rax, rax
    jns .Lsignal_sent
    mov QWORD PTR [r8], 1
    add r8, 8
    mov QWORD PTR [r8], 3
    add r8, 8
    neg rax
    mov [r8], rax
.Lsignal_sent:
    finish

# wait_until(deadline): an absolute CLOCK_MONOTONIC sleep, resumed after interruption.
.section .text.wait_until,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 16
    mov rax, rdi
    xor edx, edx
    mov ecx, 1000000000
    div rcx
    mov [rbp-16], rax
    mov [rbp-8], rdx
.Lsleep:
    mov edi, 1
    mov esi, 1
    lea rdx, [rbp-16]
    xor r10d, r10d
    mov eax, 230
    syscall
    cmp rax, -4
    je .Lsleep
    leave
    test rax, rax
    jnz .Lsleep_error
    finish
.Lsleep_error:
    mov edx, 5
    ret

# The parent of the checked path from rbx to its NUL at r8 opens beneath the Dir in r9 as
# its descriptor at rbp-fd, "." when the path has no separator, and the leaf sits at rbp-leaf,
# resolving under `resolve`.
.macro parent_open fd, leaf, fail, resolve=10
    mov r10, r8
.Lparent_back\@:
    cmp r10, rbx
    je .Lparent_dot\@
    sub r10, 1
    movzx eax, BYTE PTR [r10]
    cmp eax, 47
    jne .Lparent_back\@
    xor eax, eax
    mov [r10], al
    add r10, 1
    mov [rbp-\leaf], r10
    mov rsi, rbx
    jmp .Lparent_open\@
.Lparent_dot\@:
    mov [rbp-\leaf], rbx
    mov eax, 46
    mov [rbp-240], rax
    lea rsi, [rbp-240]
.Lparent_open\@:
    mov QWORD PTR [rbp-24], 0x290000  # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov QWORD PTR [rbp-16], 0
    mov QWORD PTR [rbp-8], \resolve  # RESOLVE_BENEATH | NO_MAGICLINKS (10) or NO_SYMLINKS (12)
    mov edi, r9d
    lea rdx, [rbp-24]
    mov r10d, 24
    open_beneath
    test rax, rax
    js \fail
    mov [rbp-\fd], rax
.endm

# The descriptor at rbp-fd closes unless it is negative; rax survives.
.macro parent_close fd
    mov rdi, [rbp-\fd]
    test rdi, rdi
    js .Lparent_kept\@
    mov [rbp-232], rax
    mov eax, 3
    syscall
    mov rax, [rbp-232]
.Lparent_kept\@:
.endm

# dir_rename(dir, from, to) moves a directory to an absent name within a writable Dir. Both
# parents open beneath the Dir without following any link, and neither leaf is followed: a
# non-directory source, a destination below the source and a link at the destination are
# denied, any other destination exists, and an absent source is not found.
.section .text.dir_rename,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4352
    mov r9, rdi
    mov QWORD PTR [rbp-200], -1
    mov QWORD PTR [rbp-216], -1
    mov [rbp-232], rdx
    mov [rbp-256], rsi
    mov rax, 0x100000000
    and rax, r9
    jnz .Lrename_denied
    beneath_path .Lrename_denied, .Lrename_long
    mov [rbp-248], rdx
    sub rsp, 4112
    mov rsi, [rbp-232]
    beneath_path .Lrename_denied, .Lrename_long
    mov [rbp-224], rdx
    lea rbx, [rbp-4352]
    mov r8, [rbp-248]
    parent_open 200, 208, .Lrename_done, 12
    mov edi, eax
    mov rsi, [rbp-208]
    lea rdx, [rbp-192]
    mov r10d, 0x100                  # AT_SYMLINK_NOFOLLOW
    mov eax, 262
    syscall
    test rax, rax
    js .Lrename_done
    mov ecx, [rbp-168]
    and ecx, 0xf000
    cmp ecx, 0x4000
    jne .Lrename_denied
    mov rsi, [rbp-256]
    mov rbx, [rsi]
    add rsi, 8
    mov rcx, [rsi]
    mov rsi, [rbp-232]
    mov r10, [rsi]
    add rsi, 8
    mov rdx, [rsi]
    cmp rdx, rcx
    jbe .Lrename_target
.Lrename_prefix:
    movzx eax, BYTE PTR [rbx]
    movzx edx, BYTE PTR [r10]
    cmp eax, edx
    jne .Lrename_target
    add rbx, 1
    add r10, 1
    sub rcx, 1
    jnz .Lrename_prefix
    movzx eax, BYTE PTR [r10]
    cmp eax, 47
    je .Lrename_denied
.Lrename_target:
    mov rbx, rsp
    mov r8, [rbp-224]
    parent_open 216, 224, .Lrename_done, 12
    mov edi, eax
    mov rsi, [rbp-224]
    lea rdx, [rbp-192]
    mov r10d, 0x100
    mov eax, 262
    syscall
    cmp rax, -2
    je .Lrename_move
    test rax, rax
    js .Lrename_done
    mov ecx, [rbp-168]
    and ecx, 0xf000
    cmp ecx, 0xa000
    je .Lrename_denied
    mov rax, -17
    jmp .Lrename_done
.Lrename_move:
    mov rdi, [rbp-200]
    mov rsi, [rbp-208]
    mov rdx, [rbp-216]
    mov r10, [rbp-224]
    mov r8d, 1                       # RENAME_NOREPLACE
    mov eax, 316
    syscall
    cmp rax, -22
    jne .Lrename_done
    mov rax, -13
    jmp .Lrename_done
.Lrename_long:
    mov rax, -36
    jmp .Lrename_done
.Lrename_denied:
    mov rax, -13
.Lrename_done:
    parent_close 200
    parent_close 216
    leave
    finish rbx


# name_check(bytes, out): host.component's rules in its order. out[0] is the NameError
# tag plus one (Empty, Dot, Separator, Nul, TooLong) or zero, out[1] the offending index.
.section .text.name_check,"ax"
    keep rbx
    mov rbx, [rdi]
    add rdi, 8
    mov rcx, [rdi]
    mov r8d, 1
    test rcx, rcx
    jz .Lname_done
    mov r8d, 5
    cmp rcx, 1023
    ja .Lname_done
    mov r8d, 2
    cmp rcx, 2
    ja .Lname_scan
    movzx eax, BYTE PTR [rbx]
    cmp eax, 46
    jne .Lname_scan
    cmp rcx, 1
    je .Lname_done
    mov rdx, rbx
    add rdx, 1
    movzx eax, BYTE PTR [rdx]
    cmp eax, 46
    je .Lname_done
.Lname_scan:
    xor edx, edx
.Lname_byte:
    movzx eax, BYTE PTR [rbx]
    mov r8d, 3
    cmp eax, 47
    je .Lname_found
    mov r8d, 4
    test eax, eax
    jz .Lname_found
    add rbx, 1
    add rdx, 1
    cmp rdx, rcx
    jb .Lname_byte
    xor r8d, r8d
    jmp .Lname_done
.Lname_found:
    add rsi, 8
    mov [rsi], rdx
    sub rsi, 8
.Lname_done:
    mov [rsi], r8
    finish rbx

# dir_mkdir(dir, path) makes a directory in a writable Dir, with mode 0777 less the umask.
# The parent prefix opens beneath the Dir, and the leaf is created there without following
# anything.
.section .text.dir_mkdir,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4128
    mov r9, rdi
    mov rax, 0x100000000
    and rax, r9
    jnz .Lmkdir_denied
    beneath_path .Lmkdir_denied, .Lmkdir_long
    mov r8, rdx
.Lmkdir_back:
    cmp r8, rsp
    je .Lmkdir_leaf
    sub r8, 1
    movzx eax, BYTE PTR [r8]
    cmp eax, 47
    jne .Lmkdir_back
    xor eax, eax
    mov [r8], al
    add r8, 1
    mov QWORD PTR [rbp-24], 0x290000  # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov QWORD PTR [rbp-16], 0
    mov QWORD PTR [rbp-8], 10        # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    mov edi, r9d
    mov rsi, rsp
    lea rdx, [rbp-24]
    mov r10d, 24
    open_beneath
    test rax, rax
    js .Lmkdir_done
    mov r9, rax
    mov edi, eax
    mov rsi, r8
    mov edx, 511
    mov eax, 258
    syscall
    mov r8, rax
    mov edi, r9d
    mov eax, 3
    syscall
    mov rax, r8
    jmp .Lmkdir_done
.Lmkdir_leaf:
    mov edi, r9d
    mov rsi, rsp
    mov edx, 511
    mov eax, 258
    syscall
    jmp .Lmkdir_done
.Lmkdir_long:
    mov rax, -36
    jmp .Lmkdir_done
.Lmkdir_denied:
    mov rax, -13
.Lmkdir_done:
    leave
    finish rbx

# dir_remove_tree(dir, path) removes a tree in a writable Dir depth first by descriptor and
# never follows a link. Open levels live in a growing mapping of 264-byte records, each the
# directory descriptor and its name. A level is read again from its start after each removal.
.section .text.dir_remove_tree,"ax"
    keep rbx, r12, r13, r15
    push rbp
    mov rbp, rsp
    sub rsp, 8320
    mov r9, rdi
    mov rax, 0x100000000
    and rax, r9
    jnz .Ltree_denied
    beneath_path .Ltree_denied, .Ltree_long
    mov r8, rdx
    mov eax, r9d
    mov [rbp-32], rax
    xor eax, eax
    mov [rbp-40], rax
    mov [rbp-24], rax
    mov [rbp-8], rax
    mov QWORD PTR [rbp-96], 0x290000  # O_PATH | O_DIRECTORY | O_CLOEXEC
    mov QWORD PTR [rbp-88], 0
    mov QWORD PTR [rbp-80], 10        # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
.Ltree_back:
    cmp r8, rsp
    je .Ltree_root
    sub r8, 1
    movzx eax, BYTE PTR [r8]
    cmp eax, 47
    jne .Ltree_back
    xor eax, eax
    mov [r8], al
    add r8, 1
    mov edi, r9d
    mov rsi, rsp
    lea rdx, [rbp-96]
    mov r10d, 24
    open_beneath
    test rax, rax
    js .Ltree_return
    mov [rbp-32], rax
    mov QWORD PTR [rbp-40], 1
.Ltree_root:
    mov [rbp-56], r8
    mov QWORD PTR [rbp-96], 0xb0000   # O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    xor edi, edi
    mov esi, 4096
    mov edx, 3
    mov r10d, 0x22
    mov r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    test rax, rax
    js .Ltree_finish
    mov [rbp-8], rax
    mov QWORD PTR [rbp-16], 4096
    mov rax, [rbp-32]
.Ltree_open:
    mov [rbp-72], rax
    mov edi, eax
    mov rsi, [rbp-56]
    lea rdx, [rbp-96]
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    jns .Ltree_push
    mov rcx, [rbp-24]
    test rcx, rcx
    jz .Ltree_finish
    cmp rax, -20
    je .Ltree_unlink
    cmp rax, -40
    jne .Ltree_finish
.Ltree_unlink:
    mov edi, [rbp-72]
    mov rsi, [rbp-56]
    xor edx, edx
    mov eax, 263
    syscall
    test rax, rax
    jns .Ltree_scan
    cmp rax, -21
    je .Ltree_rmdir
    cmp rax, -1
    jne .Ltree_finish
.Ltree_rmdir:
    mov [rbp-64], rax
    mov edi, [rbp-72]
    mov rsi, [rbp-56]
    mov edx, 0x200                   # AT_REMOVEDIR
    mov eax, 263
    syscall
    cmp rax, -20
    jne .Ltree_removed
    mov rax, [rbp-64]
.Ltree_removed:
    test rax, rax
    js .Ltree_finish
    jmp .Ltree_scan
.Ltree_push:
    mov [rbp-64], rax
    mov rax, [rbp-24]
    add rax, 1
    mov edx, 264
    imul rax, rdx
    cmp [rbp-16], rax
    jae .Ltree_room
    mov rdi, [rbp-8]
    mov rsi, [rbp-16]
    mov rdx, rsi
    add rdx, rsi
    mov r10d, 1                      # MREMAP_MAYMOVE
    mov eax, 25
    syscall
    test rax, rax
    jns .Ltree_grown
    mov [rbp-48], rax
    mov edi, [rbp-64]
    mov eax, 3
    syscall
    mov rax, [rbp-48]
    jmp .Ltree_finish
.Ltree_grown:
    mov [rbp-8], rax
    mov rax, [rbp-16]
    add [rbp-16], rax
.Ltree_room:
    mov rax, [rbp-24]
    mov edx, 264
    imul rax, rdx
    mov rdx, [rbp-8]
    add rax, rdx
    mov rcx, [rbp-64]
    mov [rax], rcx
    mov rsi, [rbp-56]
    add rax, 8
.Ltree_copy:
    movzx ecx, BYTE PTR [rsi]
    mov [rax], cl
    add rax, 1
    add rsi, 1
    test ecx, ecx
    jnz .Ltree_copy
    mov rax, [rbp-24]
    add rax, 1
    mov [rbp-24], rax
.Ltree_scan:
    mov rax, [rbp-24]
    sub rax, 1
    mov edx, 264
    imul rax, rdx
    mov rdx, [rbp-8]
    add rax, rdx
    mov r15, rax
    mov r12, [r15]
    mov edi, r12d
    xor esi, esi
    xor edx, edx
    mov eax, 8
    syscall
    test rax, rax
    js .Ltree_finish
.Ltree_read:
    mov edi, r12d
    lea rsi, [rbp-4224]
    mov edx, 4096
    mov eax, 217
    syscall
    test rax, rax
    js .Ltree_finish
    jz .Ltree_empty
    mov r14, rax
    xor r13d, r13d
.Ltree_entry:
    cmp r13, r14
    jae .Ltree_read
    lea rsi, [rbp-4224]
    add rsi, r13
    mov ecx, [rsi+16]
    and ecx, 0xffff
    add r13, rcx
    add rsi, 19
    movzx eax, BYTE PTR [rsi]
    cmp eax, 46
    jne .Ltree_found
    movzx eax, BYTE PTR [rsi+1]
    test eax, eax
    jz .Ltree_entry
    cmp eax, 46
    jne .Ltree_found
    movzx eax, BYTE PTR [rsi+2]
    test eax, eax
    jz .Ltree_entry
.Ltree_found:
    mov [rbp-56], rsi
    mov rax, r12
    jmp .Ltree_open
.Ltree_empty:
    mov edi, r12d
    mov eax, 3
    syscall
    mov rax, [rbp-24]
    sub rax, 1
    mov [rbp-24], rax
    lea rsi, [r15+8]
    mov rdi, [rbp-32]
    test rax, rax
    jz .Ltree_level
    mov rdi, [r15-264]
.Ltree_level:
    mov edx, 0x200
    mov eax, 263
    syscall
    test rax, rax
    js .Ltree_finish
    mov rcx, [rbp-24]
    test rcx, rcx
    jnz .Ltree_scan
.Ltree_finish:
    mov [rbp-48], rax
    mov r15, [rbp-24]
.Ltree_close:
    test r15, r15
    jz .Ltree_unmap
    sub r15, 1
    mov rax, r15
    mov edx, 264
    imul rax, rdx
    mov rdx, [rbp-8]
    add rax, rdx
    mov edi, [rax]
    mov eax, 3
    syscall
    jmp .Ltree_close
.Ltree_unmap:
    mov rdi, [rbp-8]
    test rdi, rdi
    jz .Ltree_parent
    mov rsi, [rbp-16]
    mov eax, 11
    syscall
.Ltree_parent:
    mov rax, [rbp-40]
    test rax, rax
    jz .Ltree_result
    mov edi, [rbp-32]
    mov eax, 3
    syscall
.Ltree_result:
    mov rax, [rbp-48]
    jmp .Ltree_return
.Ltree_long:
    mov rax, -36
    jmp .Ltree_return
.Ltree_denied:
    mov rax, -13
.Ltree_return:
    leave
    finish r15, r13, r12, rbx

# The lowest hex digits of a word, at least one, written at rdx.
.macro hex_word reg
    mov ecx, 64
.Lhex_skip\@:
    sub ecx, 4
    jz .Lhex_emit\@
    mov rax, \reg
    shr rax, cl
    and eax, 15
    jz .Lhex_skip\@
.Lhex_emit\@:
    mov rax, \reg
    shr rax, cl
    and eax, 15
    add eax, 48
    cmp eax, 58
    jb .Lhex_put\@
    add eax, 39
.Lhex_put\@:
    mov [rdx], al
    add rdx, 1
    sub ecx, 4
    jns .Lhex_emit\@
.endm

# dir_mktemp(dir, name, file) makes a 0700 directory, or with file a 0600 write-only file,
# named the prefix plus h{pid}x{n} in a writable Dir and appends that suffix to the name. n
# starts at the monotonic clock and moves past every taken name, at most 128 times. The new
# Dir or HostFile opens beneath without links.
.section .text.dir_mktemp,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4208
    mov [rbp-104], rdx
    mov [rbp-8], rsi
    mov [rbp-16], rdi
    mov rax, 0x100000000
    and rax, rdi
    jnz .Ltemp_denied
    mov rbx, [rsi]
    add rsi, 8
    mov rcx, [rsi]
    cmp rcx, 4064
    jae .Ltemp_long
    mov rdx, rsp
    test rcx, rcx
    jz .Ltemp_prefixed
.Ltemp_byte:
    movzx eax, BYTE PTR [rbx]
    test eax, eax
    jz .Ltemp_denied
    cmp eax, 47
    je .Ltemp_denied
    mov [rdx], al
    add rdx, 1
    add rbx, 1
    sub rcx, 1
    jnz .Ltemp_byte
.Ltemp_prefixed:
    mov [rbp-48], rdx
    mov eax, 39
    syscall
    mov [rbp-24], rax
    mov edi, 1
    lea rsi, [rbp-96]
    mov eax, 228
    syscall
    mov rax, [rbp-96]
    mov edx, 1000000000
    imul rax, rdx
    mov rcx, [rbp-88]
    add rax, rcx
    mov [rbp-32], rax
    mov QWORD PTR [rbp-40], 128
.Ltemp_attempt:
    mov rdx, [rbp-48]
    mov eax, 104
    mov [rdx], al
    add rdx, 1
    mov rbx, [rbp-24]
    hex_word rbx
    mov eax, 120
    mov [rdx], al
    add rdx, 1
    mov rbx, [rbp-32]
    hex_word rbx
    mov [rbp-56], rdx
    xor eax, eax
    mov [rdx], al
    mov rcx, [rbp-104]
    test rcx, rcx
    jnz .Ltemp_file
    mov rdi, [rbp-16]
    mov edi, edi
    mov rsi, rsp
    mov edx, 448
    mov eax, 258
    syscall
    mov rcx, [rbp-32]
    add rcx, 1
    mov [rbp-32], rcx
    cmp rax, -17
    jne .Ltemp_made
    mov rcx, [rbp-40]
    sub rcx, 1
    mov [rbp-40], rcx
    jnz .Ltemp_attempt
    mov rax, -11
    jmp .Ltemp_done
.Ltemp_file:
    mov QWORD PTR [rbp-80], 0x800c1  # O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC
    mov QWORD PTR [rbp-72], 384
    mov QWORD PTR [rbp-64], 10       # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    mov rdi, [rbp-16]
    mov edi, edi
    mov rsi, rsp
    lea rdx, [rbp-80]
    mov r10d, 24
    mov eax, 437
    syscall
    mov rcx, [rbp-32]
    add rcx, 1
    mov [rbp-32], rcx
    cmp rax, -17
    jne .Ltemp_file_made
    mov rcx, [rbp-40]
    sub rcx, 1
    mov [rbp-40], rcx
    jnz .Ltemp_attempt
    mov rax, -11
    jmp .Ltemp_done
.Ltemp_file_made:
    test rax, rax
    js .Ltemp_done
    mov rcx, 0x200000000
    add rax, rcx
    jmp .Ltemp_opened
.Ltemp_made:
    test rax, rax
    js .Ltemp_done
    mov QWORD PTR [rbp-80], 0xb0000  # O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    mov QWORD PTR [rbp-72], 0
    mov QWORD PTR [rbp-64], 10       # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    mov rdi, [rbp-16]
    mov edi, edi
    mov rsi, rsp
    lea rdx, [rbp-80]
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    jns .Ltemp_opened
    mov [rbp-40], rax
    mov rdi, [rbp-16]
    mov edi, edi
    mov rsi, rsp
    mov edx, 0x200                   # AT_REMOVEDIR
    mov eax, 263
    syscall
    mov rax, [rbp-40]
    jmp .Ltemp_done
.Ltemp_opened:
    mov rsi, [rbp-8]
    mov rdi, [rsi]
    add rsi, 8
    mov rcx, [rsi]
    add rdi, rcx
    mov rbx, [rbp-48]
.Ltemp_copy:
    movzx edx, BYTE PTR [rbx]
    mov [rdi], dl
    add rdi, 1
    add rcx, 1
    add rbx, 1
    cmp [rbp-56], rbx
    jne .Ltemp_copy
    mov [rsi], rcx
    jmp .Ltemp_done
.Ltemp_long:
    mov rax, -36
    jmp .Ltemp_done
.Ltemp_denied:
    mov rax, -13
.Ltemp_done:
    leave
    finish rbx

# dir_entries(dir, some, path) opens a listing of the Dir or a directory beneath it: a cursor
# block of 8192 bytes holding the descriptor, end of stream, position, end, a pending error
# and the read records from offset 64. A non-directory is denied.
.section .text.dir_entries,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4128
    mov r9, rdi
    test rsi, rsi
    jnz .Lentries_path
    mov eax, 46
    mov [rsp], eax
    jmp .Lentries_open
.Lentries_path:
    mov rsi, rdx
    beneath_path .Lentries_denied, .Lentries_long
.Lentries_open:
    mov QWORD PTR [rbp-24], 0xb0000  # O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    mov QWORD PTR [rbp-16], 0
    mov QWORD PTR [rbp-8], 10        # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    mov edi, r9d
    mov rsi, rsp
    lea rdx, [rbp-24]
    mov r10d, 24
    open_beneath
    cmp rax, -20
    je .Lentries_denied
    test rax, rax
    js .Lentries_done
    mov rbx, rax
    xor edi, edi
    mov esi, 8192
    mov edx, 3
    mov r10d, 0x22
    mov r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    test rax, rax
    js .Lentries_unmapped
    mov [rax], rbx
    jmp .Lentries_done
.Lentries_unmapped:
    mov r8, rax
    mov edi, ebx
    mov eax, 3
    syscall
    mov rax, r8
    jmp .Lentries_done
.Lentries_long:
    mov rax, -36
    jmp .Lentries_done
.Lentries_denied:
    mov rax, -13
.Lentries_done:
    leave
    finish rbx

# entries_next(listing, buf) appends whole records (kind, u16 name length, name) while the
# spare capacity holds the next one, skipping "." and "..". A record that does not fit stays
# next. An error after a record waits for the next call.
.section .text.entries_next,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 192
    mov [rbp-152], rdi
    mov [rbp-160], rsi
    mov QWORD PTR [rbp-168], 0
.Lnext_loop:
    mov rsi, [rbp-160]
    add rsi, 8
    mov r8, [rsi]
    add rsi, 8
    mov r9, [rsi]
    sub r9, r8
    cmp r9, 4
    jb .Lnext_end
    mov rbx, [rbp-152]
    mov rax, [rbx+32]
    test rax, rax
    jz .Lnext_ready
    mov rcx, [rbp-168]
    test rcx, rcx
    jnz .Lnext_end
    xor ecx, ecx
    mov [rbx+32], rcx
    jmp .Lnext_done
.Lnext_ready:
    mov rax, [rbx+16]
    cmp [rbx+24], rax
    ja .Lnext_entry
    mov rax, [rbx+8]
    test rax, rax
    jnz .Lnext_end
    mov edi, [rbx]
    lea rsi, [rbx+64]
    mov edx, 4096
    mov eax, 217
    syscall
    test rax, rax
    js .Lnext_failed
    jz .Lnext_exhausted
    mov [rbx+24], rax
    xor ecx, ecx
    mov [rbx+16], rcx
    jmp .Lnext_loop
.Lnext_exhausted:
    mov ecx, 1
    mov [rbx+8], rcx
    jmp .Lnext_end
.Lnext_failed:
    mov rcx, [rbp-168]
    test rcx, rcx
    jz .Lnext_done
    mov [rbx+32], rax
    jmp .Lnext_end
.Lnext_entry:
    lea r10, [rbx+64]
    add r10, rax
    mov ecx, [r10+16]
    and ecx, 0xffff
    mov [rbp-176], rcx
    lea rdx, [r10+19]
    mov rcx, rdx
.Lnext_strlen:
    movzx eax, BYTE PTR [rcx]
    test eax, eax
    jz .Lnext_measured
    add rcx, 1
    jmp .Lnext_strlen
.Lnext_measured:
    sub rcx, rdx
    cmp rcx, 2
    ja .Lnext_named
    movzx eax, BYTE PTR [rdx]
    cmp eax, 46
    jne .Lnext_named
    cmp rcx, 1
    je .Lnext_skip
    movzx eax, BYTE PTR [rdx+1]
    cmp eax, 46
    je .Lnext_skip
.Lnext_named:
    mov [rbp-184], rcx
    movzx eax, BYTE PTR [r10+18]
    test eax, eax
    jnz .Lnext_typed
    mov edi, [rbx]
    mov rsi, rdx
    lea rdx, [rbp-144]
    mov r10d, 0x100                  # AT_SYMLINK_NOFOLLOW
    mov eax, 262
    syscall
    cmp rax, -2
    je .Lnext_skip
    test rax, rax
    js .Lnext_stat_failed
    mov ecx, [rbp-120]
    and ecx, 0xf000
    mov eax, 1
    mov edx, 8
    cmp ecx, 0x8000
    cmove eax, edx
    mov edx, 4
    cmp ecx, 0x4000
    cmove eax, edx
    mov edx, 10
    cmp ecx, 0xa000
    cmove eax, edx
    mov rbx, [rbp-152]
    lea r10, [rbx+64]
    mov rcx, [rbx+16]
    add r10, rcx
    mov [r10+18], al
.Lnext_typed:
    mov rbx, [rbp-152]
    lea r10, [rbx+64]
    mov rcx, [rbx+16]
    add r10, rcx
    movzx eax, BYTE PTR [r10+18]
    mov edx, 3
    xor ecx, ecx
    cmp eax, 8
    cmove edx, ecx
    mov ecx, 1
    cmp eax, 4
    cmove edx, ecx
    mov ecx, 2
    cmp eax, 10
    cmove edx, ecx
    mov rcx, [rbp-184]
    lea r8, [rcx+3]
    mov rsi, [rbp-160]
    mov rdi, [rsi]
    add rsi, 8
    mov r9, [rsi]
    add rsi, 8
    mov rax, [rsi]
    sub rax, r9
    cmp rax, r8
    jb .Lnext_end
    add rdi, r9
    mov [rdi], dl
    add rdi, 1
    mov [rdi], cl
    add rdi, 1
    mov eax, ecx
    shr eax, 8
    mov [rdi], al
    add rdi, 1
    lea rsi, [r10+19]
.Lnext_copy:
    movzx eax, BYTE PTR [rsi]
    mov [rdi], al
    add rdi, 1
    add rsi, 1
    sub rcx, 1
    jnz .Lnext_copy
    add r9, r8
    mov rsi, [rbp-160]
    add rsi, 8
    mov [rsi], r9
    mov rcx, [rbp-168]
    add rcx, 1
    mov [rbp-168], rcx
.Lnext_skip:
    mov rbx, [rbp-152]
    mov rcx, [rbx+16]
    mov rdx, [rbp-176]
    add rcx, rdx
    mov [rbx+16], rcx
    jmp .Lnext_loop
.Lnext_stat_failed:
    mov rbx, [rbp-152]
    mov rcx, [rbx+16]
    mov rdx, [rbp-176]
    add rcx, rdx
    mov [rbx+16], rcx
    jmp .Lnext_failed
.Lnext_end:
    mov rax, [rbp-168]
.Lnext_done:
    leave
    finish rbx

# entries_close(listing) closes the listing's descriptor and unmaps its cursor block.
.section .text.entries_close,"ax"
    keep rbx
    mov rbx, rdi
    mov edi, [rbx]
    mov eax, 3
    syscall
    mov rdi, rbx
    mov esi, 8192
    mov eax, 11
    syscall
    finish rbx

# Resolve the parent under the grant and inspect the leaf without following it.
.macro existing_leaf denied, done
    mov rbx, rsp
    mov r8, rdx
    parent_open 200, 208, \done
    mov edi, eax
    mov rsi, [rbp-208]
    lea rdx, [rbp-192]
    mov r10d, 0x100
    mov eax, 262
    syscall
    test rax, rax
    js \done
    mov ecx, [rbp-168]
    and ecx, 0xf000
    cmp ecx, 0x8000
    jne \denied
.endm

# dir_hard_link(dir, from, [dest, to]) pins both parents and never follows the source leaf.
.section .text.dir_hard_link,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4352
    mov r9, rdi
    mov QWORD PTR [rbp-200], -1
    mov QWORD PTR [rbp-216], -1
    mov [rbp-232], rdx
    or rdi, [rdx]
    mov rax, 0x100000000
    and rax, rdi
    jnz .Llink_denied
    beneath_path .Llink_denied, .Llink_long
    existing_leaf .Llink_denied, .Llink_done
    sub rsp, 4112
    mov rdx, [rbp-232]
    mov r9, [rdx]
    mov rsi, [rdx+8]
    beneath_path .Llink_denied, .Llink_long
    mov rbx, rsp
    mov r8, rdx
    parent_open 216, 224, .Llink_done
    mov rdi, [rbp-200]
    mov rsi, [rbp-208]
    mov rdx, [rbp-216]
    mov r10, [rbp-224]
    xor r8d, r8d
    mov eax, 265
    syscall
    jmp .Llink_done
.Llink_long:
    mov rax, -36
    jmp .Llink_done
.Llink_denied:
    mov rax, -13
.Llink_done:
    parent_close 200
    parent_close 216
    leave
    finish rbx

.section .text.dir_set_times,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4352
    mov r9, rdi
    mov QWORD PTR [rbp-200], -1
    mov [rbp-216], rdx
    mov rax, 0x100000000
    and rax, r9
    jnz .Ltimes_denied
    beneath_path .Ltimes_denied, .Ltimes_long
    existing_leaf .Ltimes_denied, .Ltimes_done
    mov rsi, [rbp-216]
    lea rdi, [rbp-64]
    mov ecx, 1000000000
.Ltimes_next:
    mov rdx, [rsi]
    cmp rdx, 2
    je .Ltimes_exact
    add rdx, 1073741822
    xor eax, eax
    jmp .Ltimes_put
.Ltimes_exact:
    mov rax, [rsi+8]
    cqo
    idiv rcx
    test rdx, rdx
    jns .Ltimes_put
    sub rax, 1
    add rdx, rcx
.Ltimes_put:
    mov [rdi], rax
    mov [rdi+8], rdx
    add rsi, 16
    add rdi, 16
    lea rax, [rbp-32]
    cmp rdi, rax
    jne .Ltimes_next
    mov rdi, [rbp-200]
    mov rsi, [rbp-208]
    lea rdx, [rbp-64]
    mov r10d, 0x100
    mov eax, 280
    syscall
    jmp .Ltimes_done
.Ltimes_long:
    mov rax, -36
    jmp .Ltimes_done
.Ltimes_denied:
    mov rax, -13
.Ltimes_done:
    parent_close 200
    leave
    finish rbx

# dir_rename_file(dir, from, to) renames a regular file within a writable Dir, replacing a
# regular file at the destination. Both parents open beneath the Dir; neither leaf is followed.
.section .text.dir_rename_file,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4352
    mov r9, rdi
    mov QWORD PTR [rbp-200], -1
    mov QWORD PTR [rbp-216], -1
    mov [rbp-232], rdx
    mov rax, 0x100000000
    and rax, r9
    jnz .Lmove_denied
    beneath_path .Lmove_denied, .Lmove_long
    mov [rbp-248], rdx
    sub rsp, 4112
    mov rsi, [rbp-232]
    beneath_path .Lmove_denied, .Lmove_long
    mov [rbp-224], rdx
    lea rbx, [rbp-4352]
    mov r8, [rbp-248]
    parent_open 200, 208, .Lmove_done
    mov edi, eax
    mov rsi, [rbp-208]
    lea rdx, [rbp-192]
    mov r10d, 0x100                  # AT_SYMLINK_NOFOLLOW
    mov eax, 262
    syscall
    xor ecx, ecx
    cmp rax, -2
    je .Lmove_source
    test rax, rax
    js .Lmove_done
    mov ecx, [rbp-168]
    and ecx, 0xf000
.Lmove_source:
    mov [rbp-248], rcx
    mov rbx, rsp
    mov r8, [rbp-224]
    parent_open 216, 224, .Lmove_done
    mov rcx, [rbp-248]
    test rcx, rcx
    jz .Lmove_absent
    cmp ecx, 0x8000
    jne .Lmove_denied
    mov rdi, [rbp-216]
    mov rsi, [rbp-224]
    lea rdx, [rbp-192]
    mov r10d, 0x100
    mov eax, 262
    syscall
    cmp rax, -2
    je .Lmove_go
    test rax, rax
    js .Lmove_done
    mov ecx, [rbp-168]
    and ecx, 0xf000
    cmp ecx, 0x8000
    jne .Lmove_denied
.Lmove_go:
    mov rdi, [rbp-200]
    mov rsi, [rbp-208]
    mov rdx, [rbp-216]
    mov r10, [rbp-224]
    xor r8d, r8d
    mov eax, 316
    syscall
    jmp .Lmove_done
.Lmove_absent:
    mov rax, -2
    jmp .Lmove_done
.Lmove_long:
    mov rax, -36
    jmp .Lmove_done
.Lmove_denied:
    mov rax, -13
.Lmove_done:
    parent_close 200
    parent_close 216
    leave
    finish rbx

# dir_rename_new(dir, from, to) moves a regular file within a writable Dir only if `to` is
# absent, using renameat2(..., RENAME_NOREPLACE) without inspecting `to` first.
.section .text.dir_rename_new,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4352
    mov r9, rdi
    mov QWORD PTR [rbp-200], -1
    mov QWORD PTR [rbp-216], -1
    mov [rbp-232], rdx
    mov rax, 0x100000000
    and rax, r9
    jnz .Lmvnew_denied
    beneath_path .Lmvnew_denied, .Lmvnew_long
    mov [rbp-248], rdx
    sub rsp, 4112
    mov rsi, [rbp-232]
    beneath_path .Lmvnew_denied, .Lmvnew_long
    mov [rbp-224], rdx
    lea rbx, [rbp-4352]
    mov r8, [rbp-248]
    parent_open 200, 208, .Lmvnew_done
    mov edi, eax
    mov rsi, [rbp-208]
    lea rdx, [rbp-192]
    mov r10d, 0x100                  # AT_SYMLINK_NOFOLLOW
    mov eax, 262
    syscall
    xor ecx, ecx
    cmp rax, -2
    je .Lmvnew_source
    test rax, rax
    js .Lmvnew_done
    mov ecx, [rbp-168]
    and ecx, 0xf000
.Lmvnew_source:
    mov [rbp-248], rcx
    mov rbx, rsp
    mov r8, [rbp-224]
    parent_open 216, 224, .Lmvnew_done
    mov rcx, [rbp-248]
    test rcx, rcx
    jz .Lmvnew_absent
    cmp ecx, 0x8000
    jne .Lmvnew_denied
    mov rdi, [rbp-200]
    mov rsi, [rbp-208]
    mov rdx, [rbp-216]
    mov r10, [rbp-224]
    mov r8d, 1                       # RENAME_NOREPLACE
    mov eax, 316
    syscall
    jmp .Lmvnew_done
.Lmvnew_absent:
    mov rax, -2
    jmp .Lmvnew_done
.Lmvnew_long:
    mov rax, -36
    jmp .Lmvnew_done
.Lmvnew_denied:
    mov rax, -13
.Lmvnew_done:
    parent_close 200
    parent_close 216
    leave
    finish rbx

# dir_remove(dir, path) unlinks a name in a writable Dir, or removes it as an empty directory
# when unlinkat refuses a directory. A name that is no directory keeps the first error.
.section .text.dir_remove,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4352
    mov r9, rdi
    mov QWORD PTR [rbp-200], -1
    mov rax, 0x100000000
    and rax, r9
    jnz .Lunlink_denied
    beneath_path .Lunlink_denied, .Lunlink_long
    mov rbx, rsp
    mov r8, rdx
    parent_open 200, 208, .Lunlink_done
    mov edi, eax
    mov rsi, [rbp-208]
    xor edx, edx
    mov eax, 263
    syscall
    cmp rax, -21                     # EISDIR
    je .Lunlink_directory
    cmp rax, -1                      # EPERM
    jne .Lunlink_done
.Lunlink_directory:
    mov [rbp-248], rax
    mov rdi, [rbp-200]
    mov rsi, [rbp-208]
    mov edx, 0x200                   # AT_REMOVEDIR
    mov eax, 263
    syscall
    cmp rax, -20                     # ENOTDIR
    jne .Lunlink_done
    mov rax, [rbp-248]
    jmp .Lunlink_done
.Lunlink_long:
    mov rax, -36
    jmp .Lunlink_done
.Lunlink_denied:
    mov rax, -13
.Lunlink_done:
    parent_close 200
    leave
    finish rbx

# dir_remove_empty_dir(dir, path) removes an empty directory in a writable Dir, returning
# 1 when removed, 0 when it still holds entries, or a negative errno. Files and symlinks
# return -ENOTDIR and are never unlinked.
.section .text.dir_remove_empty_dir,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4352
    mov r9, rdi
    mov QWORD PTR [rbp-200], -1
    mov rax, 0x100000000
    and rax, r9
    jnz .Lrmdir_denied
    beneath_path .Lrmdir_denied, .Lrmdir_long
    mov rbx, rsp
    mov r8, rdx
    parent_open 200, 208, .Lrmdir_done
    mov edi, eax
    mov rsi, [rbp-208]
    mov edx, 0x200                   # AT_REMOVEDIR
    mov eax, 263
    syscall
    test rax, rax
    jz .Lrmdir_removed
    cmp rax, -39                     # ENOTEMPTY
    je .Lrmdir_not_empty
    cmp rax, -17                     # EEXIST
    je .Lrmdir_not_empty
    jmp .Lrmdir_done
.Lrmdir_removed:
    mov eax, 1
    jmp .Lrmdir_done
.Lrmdir_not_empty:
    xor eax, eax
    jmp .Lrmdir_done
.Lrmdir_long:
    mov rax, -36
    jmp .Lrmdir_done
.Lrmdir_denied:
    mov rax, -13
.Lrmdir_done:
    parent_close 200
    leave
    finish rbx

# file_read_at(file, at, buf) appends one pread at offset at into buf's spare capacity and
# leaves the cursor.
.section .text.file_read_at,"ax"
    mov rax, 0x100000000
    and rax, rdi
    jz .Lpread_denied
    mov edi, edi
    mov r10, rsi
    mov r8, rdx
    mov rsi, [r8]
    add r8, 8
    mov r9, [r8]
    add rsi, r9
    mov rdx, r8
    add rdx, 8
    mov rdx, [rdx]
    sub rdx, r9
    jz .Lpread_full
.Lpread:
    mov eax, 17
    syscall
    cmp rax, -4
    je .Lpread
    test rax, rax
    js .Lpread_done
    add r9, rax
    mov [r8], r9
.Lpread_done:
    finish
.Lpread_denied:
    mov rax, -13
    finish
.Lpread_full:
    mov rax, -28
    finish

# file_write_at(file, at, data) writes all of data from offset at and leaves the cursor; the
# second result is the committed prefix.
.section .text.file_write_at,"ax"
    xor r8d, r8d
    mov rax, 0x600000000
    and rax, rdi
    mov rcx, 0x200000000
    cmp rax, rcx
    jne .Lpwrite_denied
    mov r9, 0x800000000
    and r9, rdi
    mov edi, edi
    mov r10, rsi
    mov rsi, rdx
    add rsi, 8
    mov rcx, [rsi]
    mov rsi, [rdx]
    mov rdx, rcx
    test r9, r9
    jz .Lpwrite_more
    or rcx, rsi
    or rcx, r10
    and ecx, 4095
    jnz .Lpwrite_invalid
.Lpwrite_more:
    xor eax, eax
    test rdx, rdx
    jz .Lpwrite_written
    test r10, r10
    js .Lpwrite_range
    mov eax, 18
    syscall
    cmp rax, -4
    je .Lpwrite_more
    test r9, r9
    jz .Lpwrite_result
    cmp rax, -11
    je .Lpwrite_more
.Lpwrite_result:
    test rax, rax
    js .Lpwrite_written
    jz .Lpwrite_zero
    add r8, rax
    add rsi, rax
    add r10, rax
    sub rdx, rax
    test r9, r9
    jz .Lpwrite_more
    mov rcx, rdx
    and ecx, 4095
    jnz .Lpwrite_zero
    jmp .Lpwrite_more
.Lpwrite_invalid:
    mov rax, -22
    jmp .Lpwrite_written
.Lpwrite_range:
    mov rax, -27
    jmp .Lpwrite_written
.Lpwrite_zero:
    mov rax, -5
    jmp .Lpwrite_written
.Lpwrite_denied:
    mov rax, -13
.Lpwrite_written:
    mov r11, r8
    finish

# file_flock(file, op) applies one advisory flock; 1 once it holds, 0 when another holder
# refuses a non-blocking request.
.section .text.file_flock,"ax"
    mov edi, edi
    mov eax, 73
    syscall
    cmp rax, -11
    je .Lflock_held
    test rax, rax
    js .Lflock_done
    mov eax, 1
.Lflock_done:
    finish
.Lflock_held:
    xor eax, eax
    finish

# file_sync(file) issues one fdatasync on the file.
.section .text.file_sync,"ax"
    mov edi, edi
    mov eax, 75
    syscall
    finish

# dir_sync(dir) opens the granted directory itself for reading, fsyncs it once and closes it.
.section .text.dir_sync,"ax"
    mov edi, edi
    mov rsi, rsp
    sub rsi, 8
    mov QWORD PTR [rsi], 0x2e
    mov edx, 0x90000                 # O_RDONLY | O_DIRECTORY | O_CLOEXEC
    mov eax, 257
    syscall
    test rax, rax
    js .Ldsync_done
    mov r8, rax
    mov edi, eax
    mov eax, 74
    syscall
    mov r9, rax
    mov rdi, r8
    mov eax, 3
    syscall
    mov rax, r9
.Ldsync_done:
    finish

# unix_connect(input, output): input = [dir_handle, name_str, until.tag, until.clock, until.deadline].
# Connects to a single relative socket leaf inside the granted UnixClient directory, authenticates
# SO_PEERCRED.uid == geteuid(), duplicates the fd for WriteHalf, and returns Result[(ReadHalf, WriteHalf), NetError].
.section .text.unix_connect,"ax"
    keep rbx, r15
    push rbp
    mov rbp, rsp
    sub rsp, 192
    mov rbx, rsi
    mov r15, rdi
    mov QWORD PTR [rbp-32], -1
    mov r8, [r15+8]
    mov r9, [r8+8]
    mov r8, [r8]
    test r9, r9
    jz .Luc_denied
    cmp r9, 80
    ja .Luc_denied
    movzx eax, BYTE PTR [r8]
    cmp eax, 46
    jne .Luc_scan_init
    cmp r9, 1
    je .Luc_denied
    cmp r9, 2
    jne .Luc_scan_init
    movzx eax, BYTE PTR [r8+1]
    cmp eax, 46
    je .Luc_denied
.Luc_scan_init:
    mov r10, r8
    mov rcx, r9
.Luc_scan:
    movzx eax, BYTE PTR [r10]
    test eax, eax
    jz .Luc_denied
    cmp eax, 47
    je .Luc_denied
    add r10, 1
    sub rcx, 1
    jnz .Luc_scan
    mov DWORD PTR [rbp-192], 1        # AF_UNIX
    movabs rax, 0x65732f636f72702f    # "/proc/se"
    mov [rbp-190], rax
    movabs rax, 0x00002f64662f666c    # "lf/fd/\0\0"
    mov [rbp-182], rax
    mov eax, [r15]
    lea rsi, [rbp-80]
    mov ecx, 10
.Luc_digits:
    xor edx, edx
    div rcx
    add edx, 48
    mov [rsi], dl
    add rsi, 1
    test rax, rax
    jnz .Luc_digits
    lea rdi, [rbp-176]
    lea r11, [rbp-80]
.Luc_copy_fd:
    sub rsi, 1
    movzx eax, BYTE PTR [rsi]
    mov [rdi], al
    add rdi, 1
    cmp rsi, r11
    jne .Luc_copy_fd
    mov eax, 47
    mov [rdi], al
    add rdi, 1
    mov rcx, r9
    mov rsi, r8
.Luc_copy_name:
    movzx eax, BYTE PTR [rsi]
    mov [rdi], al
    add rsi, 1
    add rdi, 1
    sub rcx, 1
    jnz .Luc_copy_name
    xor eax, eax
    mov [rdi], al
    add rdi, 1
    lea rax, [rbp-192]
    sub rdi, rax
    mov [rbp-40], rdi
    mov edi, 1                        # AF_UNIX
    mov esi, 0x80801                  # SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC
    xor edx, edx
    mov eax, 41                       # socket
    syscall
    test rax, rax
    js .Luc_errno
    mov [rbp-32], rax
.Luc_connect:
    mov rdi, [rbp-32]
    lea rsi, [rbp-192]
    mov rdx, [rbp-40]
    mov eax, 42                       # connect
    syscall
    cmp rax, -4
    je .Luc_connect
    test rax, rax
    jz .Luc_connected
    cmp rax, -115                     # EINPROGRESS
    je .Luc_wait
    cmp rax, -11                      # EAGAIN
    jne .Luc_errno
.Luc_wait:
    mov eax, [rbp-32]
    await_fd 16, 4, .Luc_timeout, .Luc_errno
    mov DWORD PTR [rbp-48], 4
    mov DWORD PTR [rbp-44], 0
    mov rdi, [rbp-32]
    mov esi, 1                        # SOL_SOCKET
    mov edx, 4                        # SO_ERROR
    lea r10, [rbp-44]
    lea r8, [rbp-48]
    mov eax, 55                       # getsockopt
    syscall
    test rax, rax
    js .Luc_errno
    mov eax, [rbp-44]
    test eax, eax
    jz .Luc_connected
    neg rax
    jmp .Luc_errno
.Luc_connected:
    mov DWORD PTR [rbp-48], 12        # sizeof(struct ucred)
    mov rdi, [rbp-32]
    mov esi, 1                        # SOL_SOCKET
    mov edx, 17                       # SO_PEERCRED
    lea r10, [rbp-64]
    lea r8, [rbp-48]
    mov eax, 55                       # getsockopt
    syscall
    test rax, rax
    js .Luc_denied
    mov eax, [rbp-48]
    cmp eax, 12
    jne .Luc_denied
    mov eax, 107                      # geteuid
    syscall
    mov ecx, [rbp-60]                 # ucred.uid
    cmp eax, ecx
    jne .Luc_denied
    mov rdi, [rbp-32]
    mov esi, 1030                     # F_DUPFD_CLOEXEC
    xor edx, edx
    mov eax, 72                       # fcntl
    syscall
    test rax, rax
    js .Luc_errno
    mov r8, 0x100000000
    mov rcx, [rbp-32]
    or rcx, r8
    or rax, r8
    mov [rbx+8], rcx
    mov [rbx+16], rax
    leave
    finish r15, rbx
.Luc_denied:
    mov rax, -13
    jmp .Luc_errno
.Luc_timeout:
    mov rax, -110
.Luc_errno:
    mov r8, rax
    mov rdi, [rbp-32]
    test rdi, rdi
    js .Luc_closed
    mov eax, 3
    syscall
.Luc_closed:
    mov QWORD PTR [rbx], 1
    cmp r8, -13
    je .Luc_e_denied
    cmp r8, -1
    je .Luc_e_denied
    cmp r8, -2
    je .Luc_e_refused
    cmp r8, -111
    je .Luc_e_refused
    cmp r8, -104
    je .Luc_e_reset
    cmp r8, -32
    je .Luc_e_reset
    cmp r8, -107
    je .Luc_e_reset
    cmp r8, -110
    je .Luc_e_timeout
    mov QWORD PTR [rbx+8], 7
    neg r8
    mov [rbx+16], r8
    leave
    finish r15, rbx
.Luc_e_denied:
    mov QWORD PTR [rbx+8], 0
    leave
    finish r15, rbx
.Luc_e_refused:
    mov QWORD PTR [rbx+8], 1
    leave
    finish r15, rbx
.Luc_e_reset:
    mov QWORD PTR [rbx+8], 4
    leave
    finish r15, rbx
.Luc_e_timeout:
    mov QWORD PTR [rbx+8], 5
    leave
    finish r15, rbx

# unix_shutdown_write(input, output): consumes WriteHalf, performs shutdown(fd, SHUT_WR), closes fd.
.section .text.unix_shutdown_write,"ax"
    keep rbx
    mov rbx, rsi
    mov r9, [rdi]
    mov edi, r9d
    mov esi, 1                        # SHUT_WR
    mov eax, 48                       # shutdown
    syscall
    mov r8, rax
    mov edi, r9d
    mov eax, 3                        # close
    syscall
    test r8, r8
    jz .Lusw_ok
    mov QWORD PTR [rbx], 1
    cmp r8, -107
    je .Lusw_reset
    cmp r8, -32
    je .Lusw_reset
    cmp r8, -104
    je .Lusw_reset
    mov QWORD PTR [rbx+8], 7
    neg r8
    mov [rbx+16], r8
    finish rbx
.Lusw_reset:
    mov QWORD PTR [rbx+8], 4
    finish rbx
.Lusw_ok:
    finish rbx

.section .text.exec_minimum_check,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 320
    mov edi, edi
    mov esi, esi
    mov edx, edx
    cmp rdi, 3
    jb .Lmin_bad
    cmp rsi, 3
    jb .Lmin_bad
    cmp rdx, 3
    jb .Lmin_bad
    mov [rbp-8], rdi
    mov [rbp-16], rsi
    mov [rbp-24], rdx
    lea rsi, [rbp-176]
    mov eax, 5                        # fstat(work_fd)
    syscall
    test rax, rax
    js .Lmin_bad
    mov edx, [rbp-152]
    and edx, 0xf000
    cmp edx, 0x4000                   # S_IFDIR
    jne .Lmin_bad
    mov rdi, [rbp-16]
    lea rsi, [rbp-320]
    mov eax, 5                        # fstat(issued_dir_fd)
    syscall
    test rax, rax
    js .Lmin_bad
    mov edx, [rbp-296]
    and edx, 0xf000
    cmp edx, 0x4000                   # S_IFDIR
    jne .Lmin_bad
    mov rax, [rbp-176]                # st_dev
    mov rcx, [rbp-320]
    cmp rax, rcx
    jne .Lmin_bad
    mov rax, [rbp-168]                # st_ino
    mov rcx, [rbp-312]
    cmp rax, rcx
    jne .Lmin_bad
    mov rdi, [rbp-24]
    mov esi, 3                        # F_GETFL
    xor edx, edx
    mov eax, 72                       # fcntl
    syscall
    test rax, rax
    js .Lmin_bad
    mov edx, eax
    and edx, 3                        # O_ACCMODE == O_RDONLY
    test edx, edx
    jne .Lmin_bad
    mov eax, 1
    leave
    finish
.Lmin_bad:
    xor eax, eax
    leave
    finish

# The native status is a site pointer shifted left eight bits and a cause
# code. Only the entry continuation consumes it, after unwinding has ended.
.section .text.uncaught,"ax"
    mov r8, rdx
    shr r8, 8
    and edx, 255
    cmp edx, 255
    je .Lcause_exit
    xor r9d, r9d
    xor ebx, ebx
    xor ebp, ebp
    sub rsp, 64
    .macro cause last, word, size
    cmp edx, \last
    ja .Lnext\@
    movabs rax, \word
    .if \size > 8
    mov QWORD PTR [rsp+8], 101
    .endif
    mov edx, \size
    jmp .Lcause_word
.Lnext\@:
    .endm
    cause 1, 0x776f6c667265764f, 8    # Overflow
    cause 2, 0x6d6954664f74754f, 9    # OutOfTime
    cause 3, 0x73646e756f42, 6        # Bounds
    mov eax, STATE
    mov rax, [rax+FAIL_TEXT]          # native.FAIL_TEXT
    cmp edx, 4
    jne .Lnot_unwrap
    test rax, rax
    je .Lplain_unwrap
    mov r9, [rax]
    mov r10, [rax+8]
.Lplain_unwrap:
    cause 4, 0x706172776e55, 6        # Unwrap
.Lnot_unwrap:
    cmp edx, 5
    jne .Lnot_fail
    test rax, rax
    je .Lplain_fail
    mov rsi, [rax]
    mov rdx, [rax+8]
    jmp .Lcause_write
.Lplain_fail:
    mov eax, 0x6c696146               # Fail
.Lcause_four:
    mov edx, 4
    jmp .Lcause_word
.Lnot_fail:
    cmp edx, 6
    jne .Lother_cause
    # Fail("assert"). Only the uncaught continuation reads the detail, whose length
    # is at native.ASSERTION and text 64 bytes on.
    movabs rax, 0x292274726573
    mov [rsp+8], rax
    movabs rax, 0x736122286c696146
    mov edx, 14
    mov r9d, ASSERTION_TEXT
    mov r10, [r9-64]
    jmp .Lcause_word
.Lother_cause:
    cause 7, 0x7974696361706143, 8    # Capacity
    cause 8, 0x6e6f697369766944, 8    # Division
    cause 9, 0x6b63617453, 5          # Stack
    ud2
.Lcause_word:
    mov [rsp], rax
    mov rsi, rsp
# Writes the rdx bytes at rsi, then goes on with the step ebx counts.
.Lcause_write:
    test rdx, rdx
    je .Lcause_next
    mov edi, 2
    mov eax, 1
    syscall
    cmp rax, -4
    je .Lcause_write
    test rax, rax
    jle .Lcause_exit
    add rsi, rax
    sub rdx, rax
    jmp .Lcause_write
.Lcause_next:
    test r8, r8
    je .Lcause_detail
    add ebx, 1
    cmp ebx, 2
    je .Lplace_file
    ja .Lplace_numbers
    # A place holds the bytes back to its file's name, the line and the column
    # (member.put_site). ebp counts the numbers read, the name's length second.
    mov rsi, r8
.Lplace_number:
    xor eax, eax
    xor ecx, ecx
.Lplace_byte:
    movzx edx, BYTE PTR [rsi]
    add rsi, 1
    mov edi, edx
    and edi, 127
    shl rdi, cl
    or rax, rdi
    add ecx, 7
    cmp edx, 128
    jae .Lplace_byte
    add ebp, 1
    cmp ebp, 2
    je .Lplace_length
    ja .Lplace_position
    mov r14, rsi
    mov rsi, r8
    sub rsi, rax
    jmp .Lplace_number
.Lplace_length:
    mov r12, rsi
    mov r13, rax
    mov rsi, r14
    jmp .Lplace_number
.Lplace_position:
    cmp ebp, 4
    je .Lplace_text
    mov r14, rax
    jmp .Lplace_number
.Lplace_text:
    # ":line:column" and a newline, written from the end of the stack buffer.
    lea r15, [rsp+64]
    test r9, r9
    jne .Lplace_line                 # the detail supplies the newline
    mov edx, 10
    sub r15, 1
    mov [r15], dl
.Lplace_line:
    test r14, r14
    je .Lplace_at                    # no line: the name is the whole place
.Lplace_decimal:
    mov ecx, 10
.Lplace_digit:
    xor edx, edx
    div rcx
    add edx, 48
    sub r15, 1
    mov [r15], dl
    test rax, rax
    jne .Lplace_digit
    mov edx, 58
    sub r15, 1
    mov [r15], dl
    mov rax, r14
    add ebp, 1
    cmp ebp, 5
    je .Lplace_decimal
.Lplace_at:
    mov eax, 0x20746120              # " at "
    jmp .Lcause_four
.Lplace_file:
    mov rsi, r12
    mov rdx, r13
    jmp .Lcause_write
.Lplace_numbers:
    mov rsi, r15
    lea rdx, [rsp+64]
    sub rdx, r15
    xor r8d, r8d
    jmp .Lcause_write
.Lcause_detail:
    test r9, r9
    je .Lcause_exit
    mov rsi, r9
    mov rdx, r10
    xor r9d, r9d
    jmp .Lcause_write
.Lcause_exit:
    mov edi, 101
    mov eax, 231
    syscall

# Private test entry only. The launcher installs its held directory at 8.
# Restore close-on-exec before any test code can run, then check the pin.
.section .text.fixture_dir,"ax"
    mov r8, rdi
    mov r9, rsi
    mov edi, 8
    mov esi, 2                     # F_SETFD
    mov edx, 1                     # FD_CLOEXEC
    mov eax, 72
    syscall
    test rax, rax
    jnz .Lfixture_refuse
    push rbp
    mov rbp, rsp
    sub rsp, 144
    mov rsi, rsp
    mov eax, 5                     # fstat
    syscall
    test rax, rax
    jnz .Lfixture_refuse
    cmp [rbp-144], r8
    jne .Lfixture_refuse
    cmp [rbp-136], r9
    jne .Lfixture_refuse
    mov rax, [rbp-128]             # st_nlink
    test rax, rax
    jz .Lfixture_refuse
    mov edx, [rbp-120]             # st_mode
    and edx, 0xf000
    cmp edx, 0x4000
    jne .Lfixture_refuse
    leave
    mov eax, 8
    finish
.Lfixture_refuse:
    mov edi, 103
    mov eax, 231
    syscall

# host_random(buf): fill buf.data[0..buf.cap] via getrandom and set buf.len = buf.cap.
# Caller enforces cap > 0 before calling. Returns status 5 on OS failure.
.section .text.host_random,"ax"
    keep r12
    mov r8, rdi
    mov r9, [r8]
    mov r10, [r8+16]
    xor r12d, r12d
.Lrand_loop:
    mov rdi, r9
    add rdi, r12
    mov rsi, r10
    sub rsi, r12
    xor edx, edx
    mov eax, 318                      # getrandom
    syscall
    cmp rax, -4                       # EINTR
    je .Lrand_loop
    test rax, rax
    jle .Lrand_err
    add r12, rax
    cmp r12, r10
    jb .Lrand_loop
    mov [r8+8], r10
    xor eax, eax
    finish r12
.Lrand_err:
    xor eax, eax
    mov edx, 5
    restore r12
    ret

# dir_windows_backed(dir_handle, out_buf, tag_hdr):
# - When tag_hdr != 0: readlink("/run/wsl/virtiofs/<tag>", out_buf, 4096), returning byte count or 0.
# - When tag_hdr == 0: fstatfs(fd); returns -errno on failure, 0 on ext4/xfs/tmpfs fast path or
#   missing procfs/mountinfo match, or the matching /proc/self/mountinfo line length (> 0) in out_buf.
.section .text.dir_windows_backed,"ax"
    keep rbx, r12, r13, r15
    push rbp
    mov rbp, rsp
    sub rsp, 4800
    test rdx, rdx
    jz .Lwsl_stat
    # readlink("/run/wsl/virtiofs/<tag>", out_buf, 4096)
    mov r13, rsi
    mov r8, [rdx]
    mov r9, [rdx+8]
    test r9, r9
    jz .Lwsl_zero
    cmp r9, 128
    ja .Lwsl_zero
    movabs rax, 0x6c73772f6e75722f    # "/run/wsl"
    mov [rbp-192], rax
    movabs rax, 0x666f69747269762f    # "/virtiof"
    mov [rbp-184], rax
    mov eax, 115                      # 's'
    mov [rbp-176], al
    mov eax, 47                       # '/'
    mov [rbp-175], al
    lea rdi, [rbp-174]
    mov rsi, r8
    mov rcx, r9
.Lwsl_tag_copy:
    movzx eax, BYTE PTR [rsi]
    test eax, eax
    jz .Lwsl_zero
    cmp eax, 47
    je .Lwsl_zero
    mov [rdi], al
    add rsi, 1
    add rdi, 1
    sub rcx, 1
    jnz .Lwsl_tag_copy
    xor eax, eax
    mov [rdi], al
    mov rdi, -100                     # AT_FDCWD
    lea rsi, [rbp-192]
    mov rdx, r13
    mov r10d, 4096
    mov eax, 267                      # readlinkat
    syscall
    test rax, rax
    jle .Lwsl_zero
    leave
    finish r15, r13, r12, rbx
.Lwsl_stat:
    mov r12d, edi
    mov r13, rsi
    mov edi, r12d
    lea rsi, [rbp-128]
    mov eax, 138                      # fstatfs
    syscall
    test rax, rax
    js .Lwsl_ret
    mov rax, [rbp-128]                # f_type
    mov ecx, 0xef53                   # EXT4_SUPER_MAGIC
    cmp rax, rcx
    je .Lwsl_zero
    mov ecx, 0x58465342               # XFS_SUPER_MAGIC
    cmp rax, rcx
    je .Lwsl_zero
    mov ecx, 0x01021994               # TMPFS_MAGIC
    cmp rax, rcx
    je .Lwsl_zero
    # Open /proc/self/fdinfo/<fd>
    movabs rax, 0x65732f636f72702f    # "/proc/se"
    mov [rbp-192], rax
    movabs rax, 0x666e6964662f666c    # "lf/fdinf"
    mov [rbp-184], rax
    mov eax, 111                      # 'o'
    mov [rbp-176], al
    mov eax, 47                       # '/'
    mov [rbp-175], al
    mov eax, r12d
    lea rsi, [rbp-160]
    mov ecx, 10
.Lwsl_digits:
    xor edx, edx
    div rcx
    add edx, 48
    mov [rsi], dl
    add rsi, 1
    test rax, rax
    jnz .Lwsl_digits
    lea rdi, [rbp-174]
    lea r11, [rbp-160]
.Lwsl_copy_fd:
    sub rsi, 1
    movzx eax, BYTE PTR [rsi]
    mov [rdi], al
    add rdi, 1
    cmp rsi, r11
    jne .Lwsl_copy_fd
    xor eax, eax
    mov [rdi], al
    mov rdi, -100
    lea rsi, [rbp-192]
    mov edx, 0x80000                  # O_RDONLY | O_CLOEXEC
    xor r10d, r10d
    mov eax, 257                      # openat
    syscall
    test rax, rax
    js .Lwsl_zero
    mov r12, rax
    mov edi, r12d
    lea rsi, [rbp-704]
    mov edx, 511
    xor eax, eax                      # read
    syscall
    mov r14, rax
    mov edi, r12d
    mov eax, 3                        # close
    syscall
    test r14, r14
    jle .Lwsl_zero
    # Find "mnt_id:" at start of a line in fdinfo buffer
    lea r8, [rbp-704]
    mov r9, r8
    add r9, r14
.Lwsl_fdi_line:
    mov rax, r9
    sub rax, r8
    cmp rax, 7
    jb .Lwsl_zero
    mov eax, DWORD PTR [r8]
    mov ecx, 0x5f746e6d               # "mnt_"
    cmp eax, ecx
    jne .Lwsl_fdi_skip
    movzx eax, BYTE PTR [r8+4]
    cmp eax, 105                      # 'i'
    jne .Lwsl_fdi_skip
    movzx eax, BYTE PTR [r8+5]
    cmp eax, 100                      # 'd'
    jne .Lwsl_fdi_skip
    movzx eax, BYTE PTR [r8+6]
    cmp eax, 58                       # ':'
    je .Lwsl_fdi_found
.Lwsl_fdi_skip:
    cmp r8, r9
    jae .Lwsl_zero
    movzx eax, BYTE PTR [r8]
    add r8, 1
    cmp eax, 10
    jne .Lwsl_fdi_skip
    jmp .Lwsl_fdi_line
.Lwsl_fdi_found:
    add r8, 7
.Lwsl_fdi_ws:
    cmp r8, r9
    jae .Lwsl_zero
    movzx eax, BYTE PTR [r8]
    cmp eax, 32
    je .Lwsl_fdi_ws_next
    cmp eax, 9
    jne .Lwsl_fdi_id
.Lwsl_fdi_ws_next:
    add r8, 1
    jmp .Lwsl_fdi_ws
.Lwsl_fdi_id:
    mov r14, r8                       # id_ptr
.Lwsl_fdi_id_end:
    cmp r8, r9
    jae .Lwsl_fdi_id_done
    movzx eax, BYTE PTR [r8]
    cmp eax, 32
    jbe .Lwsl_fdi_id_done
    add r8, 1
    jmp .Lwsl_fdi_id_end
.Lwsl_fdi_id_done:
    mov r15, r8
    sub r15, r14                      # id_len
    test r15, r15
    jz .Lwsl_zero
    # Open /proc/self/mountinfo
    movabs rax, 0x65732f636f72702f    # "/proc/se"
    mov [rbp-192], rax
    movabs rax, 0x746e756f6d2f666c    # "lf/mount"
    mov [rbp-184], rax
    movabs rax, 0x000000006f666e69    # "info\0"
    mov [rbp-176], rax
    mov rdi, -100
    lea rsi, [rbp-192]
    mov edx, 0x80000
    xor r10d, r10d
    mov eax, 257
    syscall
    test rax, rax
    js .Lwsl_zero
    mov r12, rax
    xor ebx, ebx                      # out_buf line len
.Lwsl_mi_read:
    mov edi, r12d
    lea rsi, [rbp-4800]
    mov edx, 4096
    xor eax, eax                      # read
    syscall
    test rax, rax
    js .Lwsl_mi_close_zero
    jz .Lwsl_mi_eof
    lea r8, [rbp-4800]
    mov r9, r8
    add r9, rax
.Lwsl_mi_byte:
    cmp r8, r9
    jae .Lwsl_mi_read
    movzx eax, BYTE PTR [r8]
    add r8, 1
    cmp eax, 10
    je .Lwsl_mi_check
    cmp rbx, 4096
    jae .Lwsl_mi_byte
    mov rcx, r13
    add rcx, rbx
    mov [rcx], al
    add rbx, 1
    jmp .Lwsl_mi_byte
.Lwsl_mi_check:
    cmp rbx, r15
    jbe .Lwsl_mi_reset
    mov rcx, r13
    add rcx, r15
    movzx eax, BYTE PTR [rcx]
    cmp eax, 32
    jne .Lwsl_mi_reset
    xor ecx, ecx
.Lwsl_mi_cmp:
    cmp rcx, r15
    jae .Lwsl_mi_match
    mov r10, r13
    add r10, rcx
    movzx eax, BYTE PTR [r10]
    mov r11, r14
    add r11, rcx
    movzx edx, BYTE PTR [r11]
    cmp eax, edx
    jne .Lwsl_mi_reset
    add rcx, 1
    jmp .Lwsl_mi_cmp
.Lwsl_mi_reset:
    xor ebx, ebx
    jmp .Lwsl_mi_byte
.Lwsl_mi_eof:
    cmp rbx, r15
    jbe .Lwsl_mi_close_zero
    mov rcx, r13
    add rcx, r15
    movzx eax, BYTE PTR [rcx]
    cmp eax, 32
    jne .Lwsl_mi_close_zero
    xor ecx, ecx
.Lwsl_mi_eof_cmp:
    cmp rcx, r15
    jae .Lwsl_mi_match
    mov r10, r13
    add r10, rcx
    movzx eax, BYTE PTR [r10]
    mov r11, r14
    add r11, rcx
    movzx edx, BYTE PTR [r11]
    cmp eax, edx
    jne .Lwsl_mi_close_zero
    add rcx, 1
    jmp .Lwsl_mi_eof_cmp
.Lwsl_mi_match:
    mov edi, r12d
    mov eax, 3
    syscall
    mov rax, rbx
    leave
    finish r15, r13, r12, rbx
.Lwsl_mi_close_zero:
    mov edi, r12d
    mov eax, 3
    syscall
.Lwsl_zero:
    xor eax, eax
.Lwsl_ret:
    leave
    finish r15, r13, r12, rbx

.macro idg_put8 val
    movabs rax, \val
    mov [rdi], rax
    add rdi, 8
.endm

.macro idg_put1 byte
    mov eax, \byte
    mov [rdi], al
    add rdi, 1
.endm

.macro idg_copy
.Lidg_cp\@:
    test rcx, rcx
    jz .Lidg_cp_done\@
    movzx eax, BYTE PTR [rsi]
    mov [rdi], al
    add rsi, 1
    add rdi, 1
    sub rcx, 1
    jmp .Lidg_cp\@
.Lidg_cp_done\@:
.endm

# installed_dir_grant(path_string, rights) opens a read-only InstalledDir grant
# beneath the running executable's verified installation root (launch.md:218-247).
# Never consults cwd, argv, or env; refuses with stderr + exit 103 before main.
.section .text.installed_dir_grant,"ax"
    keep r12, r13, r15
    push rbp
    mov rbp, rsp
    sub rsp, 21504
    mov r12, [rdi]
    mov r13, [rdi+8]
    mov [rbp-8], r12
    mov [rbp-16], r13
    mov [rbp-24], rsi
    mov QWORD PTR [rbp-32], 0
    mov QWORD PTR [rbp-40], -1

    # Validate path: "." or /-separated non-empty components, none "." or "..", not absolute, no NUL.
    test r13, r13
    jz .Lidg_bad_path
    mov ecx, 4096
    cmp r13, rcx
    jae .Lidg_bad_path
    cmp r13, 1
    jne .Lidg_val_multi
    movzx eax, BYTE PTR [r12]
    cmp eax, 46
    jne .Lidg_val_multi
    lea rdi, [rbp-8576]
    idg_put1 46
    idg_put1 0
    jmp .Lidg_resolve_exe

.Lidg_val_multi:
    movzx eax, BYTE PTR [r12]
    cmp eax, 47
    je .Lidg_bad_path
    xor ecx, ecx
    xor r8d, r8d
    lea rdi, [rbp-8576]
.Lidg_val_loop:
    cmp rcx, r13
    jae .Lidg_val_end
    mov r10, r12
    add r10, rcx
    movzx eax, BYTE PTR [r10]
    test eax, eax
    jz .Lidg_bad_path
    mov [rdi], al
    add rdi, 1
    cmp eax, 47
    jne .Lidg_val_next
    mov rdx, rcx
    sub rdx, r8
    test rdx, rdx
    jz .Lidg_bad_path
    cmp rdx, 1
    jne .Lidg_val_chk2
    mov r10, r12
    add r10, r8
    movzx eax, BYTE PTR [r10]
    cmp eax, 46
    je .Lidg_bad_path
    jmp .Lidg_val_sep_ok
.Lidg_val_chk2:
    cmp rdx, 2
    jne .Lidg_val_sep_ok
    mov r10, r12
    add r10, r8
    movzx eax, BYTE PTR [r10]
    cmp eax, 46
    jne .Lidg_val_sep_ok
    movzx eax, BYTE PTR [r10+1]
    cmp eax, 46
    je .Lidg_bad_path
.Lidg_val_sep_ok:
    mov r8, rcx
    add r8, 1
.Lidg_val_next:
    add rcx, 1
    jmp .Lidg_val_loop

.Lidg_val_end:
    mov rdx, r13
    sub rdx, r8
    test rdx, rdx
    jz .Lidg_bad_path
    cmp rdx, 1
    jne .Lidg_val_end2
    mov r10, r12
    add r10, r8
    movzx eax, BYTE PTR [r10]
    cmp eax, 46
    je .Lidg_bad_path
    jmp .Lidg_val_done
.Lidg_val_end2:
    cmp rdx, 2
    jne .Lidg_val_done
    mov r10, r12
    add r10, r8
    movzx eax, BYTE PTR [r10]
    cmp eax, 46
    jne .Lidg_val_done
    movzx eax, BYTE PTR [r10+1]
    cmp eax, 46
    je .Lidg_bad_path
.Lidg_val_done:
    xor eax, eax
    mov [rdi], al

.Lidg_resolve_exe:
    # Build "/proc/self/exe\0" on stack.
    lea rdi, [rbp-384]
    idg_put8 0x65732f636f72702f
    idg_put1 108
    idg_put1 102
    idg_put1 47
    idg_put1 101
    idg_put1 120
    idg_put1 101
    idg_put1 0

    # stat("/proc/self/exe") -> running image (st_dev, st_ino).
    mov rdi, -100
    lea rsi, [rbp-384]
    lea rdx, [rbp-208]
    xor r10d, r10d
    mov eax, 262
    syscall
    test rax, rax
    js .Lidg_no_root

    # readlinkat(AT_FDCWD, "/proc/self/exe", exe_buf, 4096).
    mov rdi, -100
    lea rsi, [rbp-384]
    lea rdx, [rbp-4480]
    mov r10d, 4096
    mov eax, 267
    syscall
    test rax, rax
    jle .Lidg_no_root
    mov ecx, 4096
    cmp rax, rcx
    jae .Lidg_no_root
    mov r8, rax
    lea rdi, [rbp-4480]
    movzx eax, BYTE PTR [rdi]
    cmp eax, 47
    jne .Lidg_no_root
    mov r10, rdi
    add r10, r8
    xor eax, eax
    mov [r10], al

    # Scan backwards for last '/'.
    mov rcx, r8
    sub rcx, 1
.Lidg_slash_loop:
    mov r10, rdi
    add r10, rcx
    movzx eax, BYTE PTR [r10]
    cmp eax, 47
    je .Lidg_slash_found
    test rcx, rcx
    jz .Lidg_no_root
    sub rcx, 1
    jmp .Lidg_slash_loop

.Lidg_slash_found:
    mov r9, rcx
    mov rdx, r9
    add rdx, 1
    cmp rdx, r8
    jae .Lidg_no_root
    mov r15, rdi
    add r15, rdx
    test r9, r9
    jnz .Lidg_root_subdir
    mov QWORD PTR [rbp-32], 1
    lea rsi, [rbp-368]
    mov eax, 47
    mov [rsi], al
    xor eax, eax
    mov [rsi+1], al
    jmp .Lidg_open_root

.Lidg_root_subdir:
    mov [rbp-32], r9
    mov r10, rdi
    add r10, r9
    xor eax, eax
    mov [r10], al
    lea rsi, [rbp-4480]

.Lidg_open_root:
    mov QWORD PTR [rbp-64], 0x290000
    mov QWORD PTR [rbp-56], 0
    mov QWORD PTR [rbp-48], 4
    mov rdi, -100
    lea rdx, [rbp-64]
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Lidg_no_root
    mov [rbp-40], rax

    # Verify root still holds the exact running executable (st_dev, st_ino), no symlink follow.
    mov rdi, rax
    mov rsi, r15
    lea rdx, [rbp-352]
    mov r10d, 256
    mov eax, 262
    syscall
    test rax, rax
    jnz .Lidg_no_root
    mov rax, [rbp-352]
    mov rdx, [rbp-208]
    cmp rax, rdx
    jne .Lidg_no_root
    mov rax, [rbp-344]
    mov rdx, [rbp-200]
    cmp rax, rdx
    jne .Lidg_no_root

    # Open target beneath root_fd with RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS.
    mov QWORD PTR [rbp-64], 0x290000
    mov QWORD PTR [rbp-56], 0
    mov QWORD PTR [rbp-48], 12
    mov rdi, [rbp-40]
    lea rsi, [rbp-8576]
    lea rdx, [rbp-64]
    mov r10d, 24
    mov eax, 437
    syscall
    mov r15, rax

    mov rdi, [rbp-40]
    mov eax, 3
    syscall
    mov QWORD PTR [rbp-40], -1

    test r15, r15
    js .Lidg_open_err
    mov rax, r15
    mov rdx, [rbp-24]
    or rax, rdx
    leave
    finish r15, r13, r12

.Lidg_bad_path:
    mov QWORD PTR [rbp-32], 0
    xor ebx, ebx
    jmp .Lidg_refuse

.Lidg_no_root:
    mov QWORD PTR [rbp-32], 0
    mov ebx, 1
    jmp .Lidg_refuse

.Lidg_open_err:
    cmp r15, -2
    je .Lidg_err_enoent
    cmp r15, -40
    je .Lidg_err_symlink
    cmp r15, -18
    je .Lidg_err_symlink
    cmp r15, -20
    je .Lidg_err_enotdir
    mov ebx, 5
    jmp .Lidg_refuse
.Lidg_err_enoent:
    mov ebx, 2
    jmp .Lidg_refuse
.Lidg_err_symlink:
    mov ebx, 3
    jmp .Lidg_refuse
.Lidg_err_enotdir:
    mov ebx, 4

.Lidg_refuse:
    mov rdi, [rbp-40]
    test rdi, rdi
    js .Lidg_fmt
    mov eax, 3
    syscall
    mov QWORD PTR [rbp-40], -1

.Lidg_fmt:
    lea rdi, [rbp-21504]
    idg_put8 0x7261747320746f6e
    idg_put8 0x736e69203a646574
    idg_put8 0x642064656c6c6174
    idg_put8 0x79726f7463657269
    idg_put8 0x6020746e61726720
    mov rsi, [rbp-8]
    mov rcx, [rbp-16]
    mov edx, 4096
    cmp rcx, rdx
    jbe .Lidg_path1_ok
    mov rcx, rdx
.Lidg_path1_ok:
    idg_copy
    idg_put1 96
    idg_put1 32
    idg_put1 40
    mov r8, [rbp-32]
    test r8, r8
    jnz .Lidg_fmt_has_root
    idg_put1 47
    jmp .Lidg_fmt_join

.Lidg_fmt_has_root:
    lea rsi, [rbp-4480]
    mov rcx, r8
    idg_copy

.Lidg_fmt_join:
    mov rsi, [rbp-8]
    mov rcx, [rbp-16]
    test rcx, rcx
    jz .Lidg_fmt_close
    cmp rcx, 1
    jne .Lidg_fmt_append_path
    movzx eax, BYTE PTR [rsi]
    cmp eax, 46
    je .Lidg_fmt_close
.Lidg_fmt_append_path:
    cmp r8, 1
    jbe .Lidg_fmt_no_sep
    idg_put1 47
    jmp .Lidg_fmt_copy_path2
.Lidg_fmt_no_sep:
    movzx eax, BYTE PTR [rsi]
    cmp eax, 47
    jne .Lidg_fmt_copy_path2
    add rsi, 1
    sub rcx, 1
.Lidg_fmt_copy_path2:
    mov edx, 4096
    cmp rcx, rdx
    jbe .Lidg_path2_ok
    mov rcx, rdx
.Lidg_path2_ok:
    idg_copy

.Lidg_fmt_close:
    idg_put1 41
    idg_put1 58
    idg_put1 32
    test ebx, ebx
    jz .Lidg_msg_bad_path
    cmp ebx, 1
    je .Lidg_msg_no_root
    cmp ebx, 2
    je .Lidg_msg_enoent
    cmp ebx, 3
    je .Lidg_msg_symlink
    cmp ebx, 4
    je .Lidg_msg_enotdir

    idg_put8 0x6f20746f6e6e6163
    idg_put8 0x65726964206e6570
    idg_put8 0x65622079726f7463
    idg_put8 0x687420687461656e
    idg_put8 0x6c6174736e692065
    idg_put8 0x72206e6f6974616c
    idg_put1 111
    idg_put1 111
    idg_put1 116
    jmp .Lidg_msg_nl

.Lidg_msg_bad_path:
    idg_put8 0x6174736e69206e61
    idg_put8 0x7269642064656c6c
    idg_put8 0x672079726f746365
    idg_put8 0x6d616e20746e6172
    idg_put8 0x6176206f6e207365
    idg_put8 0x687461702064696c
    jmp .Lidg_msg_nl

.Lidg_msg_no_root:
    idg_put8 0x74736e6920656874
    idg_put8 0x6e6f6974616c6c61
    idg_put8 0x736920746f6f7220
    idg_put8 0x6c696176616e7520
    idg_put8 0x6874203a656c6261
    idg_put8 0x6e696e6e75722065
    idg_put8 0x206567616d692067
    idg_put8 0x65676e6f6c206f6e
    idg_put8 0x69207365696c2072
    idg_put8 0x6e6920737469206e
    idg_put8 0x6974616c6c617473
    idg_put1 111
    idg_put1 110
    jmp .Lidg_msg_nl

.Lidg_msg_enoent:
    idg_put8 0x726f746365726964
    idg_put8 0x6e2073656f642079
    idg_put8 0x747369786520746f
    idg_put8 0x687461656e656220
    idg_put8 0x736e692065687420
    idg_put8 0x6f6974616c6c6174
    idg_put1 110
    idg_put1 32
    idg_put1 114
    idg_put1 111
    idg_put1 111
    idg_put1 116
    jmp .Lidg_msg_nl

.Lidg_msg_symlink:
    idg_put8 0x742073657661656c
    idg_put8 0x6174736e69206568
    idg_put8 0x206e6f6974616c6c
    idg_put8 0x206867756f726874
    idg_put8 0x6c6f626d79732061
    idg_put1 105
    idg_put1 99
    idg_put1 32
    idg_put1 108
    idg_put1 105
    idg_put1 110
    idg_put1 107
    jmp .Lidg_msg_nl

.Lidg_msg_enotdir:
    idg_put8 0x6120746f6e207369
    idg_put8 0x6f74636572696420
    idg_put8 0x61656e6562207972
    idg_put8 0x6920656874206874
    idg_put8 0x74616c6c6174736e
    idg_put8 0x69207361206e6f69
    idg_put8 0x64656c6c6174736e

.Lidg_msg_nl:
    idg_put1 10
    lea r13, [rbp-21504]
    mov r12, rdi
    sub r12, r13
.Lidg_write_loop:
    test r12, r12
    jz .Lidg_exit
    mov edi, 2
    mov rsi, r13
    mov rdx, r12
    mov eax, 1
    syscall
    cmp rax, -4
    je .Lidg_write_loop
    test rax, rax
    jle .Lidg_exit
    add r13, rax
    sub r12, rax
    jmp .Lidg_write_loop
.Lidg_exit:
    mov edi, 103
    mov eax, 231
    syscall

# dir_create_private(dir, path) atomically creates an owner-only (0600) write-only
# file beneath a writable Dir (O_CREAT|O_EXCL, 0600). O_EXCL never follows a final link.
.section .text.dir_create_private,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4128
    mov r9, 0x100000000
    and r9, rdi
    test r9, r9
    jnz .Lcp_denied
    mov edi, edi
    mov QWORD PTR [rbp-24], 0x800c1  # O_CLOEXEC | O_WRONLY | O_CREAT | O_EXCL
    mov QWORD PTR [rbp-16], 384      # 0600, subject to umask
    mov QWORD PTR [rbp-8], 10        # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    beneath_path .Lcp_denied, .Lcp_long
    mov rdx, rbp
    sub rdx, 24
    mov r10d, 24
    open_beneath
    test rax, rax
    js .Lcp_done
    mov rdx, 0x200000000
    or rax, rdx
.Lcp_done:
    leave
    finish rbx
.Lcp_denied:
    mov rax, -13
    leave
    finish rbx
.Lcp_long:
    mov rax, -36
    leave
    finish rbx

# dir_create_readonly(dir, path) atomically creates a read-only (0444, subject to
# umask) write-only handle beneath a writable Dir. O_EXCL never follows a final link.
.section .text.dir_create_readonly,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4128
    mov r9, 0x100000000
    and r9, rdi
    test r9, r9
    jnz .Lcr_denied
    mov edi, edi
    mov QWORD PTR [rbp-24], 0x800c1  # O_CLOEXEC | O_WRONLY | O_CREAT | O_EXCL
    mov QWORD PTR [rbp-16], 292      # 0444, subject to umask
    mov QWORD PTR [rbp-8], 10        # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS
    beneath_path .Lcr_denied, .Lcr_long
    mov rdx, rbp
    sub rdx, 24
    mov r10d, 24
    open_beneath
    test rax, rax
    js .Lcr_done
    mov rdx, 0x200000000
    or rax, rdx
.Lcr_done:
    leave
    finish rbx
.Lcr_denied:
    mov rax, -13
    leave
    finish rbx
.Lcr_long:
    mov rax, -36
    leave
    finish rbx

# poll([{fd: 0, events: POLLIN}], 1, 0). HUP and errors also count as ready.
.section .text.stdin_ready,"ax"
    keep rbx
    mov rbx, 0x100000000
    push rbx
    mov rdi, rsp
    mov esi, 1
    xor edx, edx
    mov eax, 7
    syscall
    pop rbx
    finish rbx

.section .text.stdin_terminal,"ax"
    sub rsp, 72
    xor edi, edi
    mov esi, 0x5401
    mov rdx, rsp
    mov eax, 16
    syscall
    add rsp, 72
    test rax, rax
    mov eax, 1
    jz 1f
    xor eax, eax
1:  finish

.ifndef PREPARED_RUN
# HIRSEL_UNITS_V01 multi-core worker dispatch (Tasks + Cores via launcher-shell).
.section .text.parallel_borrow_ptr,"ax"
    mov rax, rdi
    finish

.section .text.parallel_leave,"ax"
    xor eax, eax
    finish

.section .text.parallel_cpus,"ax"
    mov ecx, STATE
    mov rax, [rcx + PAR_CPUS]
    cmp rax, 2
    jae .Lcpus_ret
    mov eax, 1
.Lcpus_ret:
    finish

.section .text.parallel_init,"ax"
    cmp rdi, 1
    jb .Linit_zero
    cmp rdi, 32
    ja .Linit_zero
    test rsi, rsi
    jz .Linit_zero
    mov ecx, STATE
    mov [rcx + PAR_CPUS], rdi
    mov [rcx + PAR_HOOK], rsi
    mov rax, rdi
    finish
.Linit_zero:
    xor eax, eax
    finish

# work_hook(op, text) hands the operation, text and length to the launcher,
# which reads a limit of 1 as a note rather than a dispatch.
.section .text.work_hook,"ax"
    mov ecx, STATE
    mov r9, [rcx + PAR_HOOK]
    test r9, r9
    jz .Lwork_done
    push rbx
    mov rcx, [rsi + 8]
    mov rdx, [rsi]
    mov rsi, rdi
    mov edi, 1
    call r9
    pop rbx
.Lwork_done:
    xor eax, eax
    finish

# cpu_hook(which) reads the CPU clock of the process (2) or of this thread (3) in
# nanoseconds. Any other clock, or a failed read, is 0.
.section .text.cpu_hook,"ax"
    lea rax, [rdi - 2]
    cmp rax, 1
    ja .Lcpu_none
    sub rsp, 24
    mov rsi, rsp
    mov eax, 228
    syscall
    test rax, rax
    jnz .Lcpu_failed
    mov rax, [rsp]
    imul rax, rax, 1000000000
    add rax, [rsp + 8]
    add rsp, 24
    finish
.Lcpu_failed:
    add rsp, 24
.Lcpu_none:
    xor eax, eax
    finish

.section .text.status_hook,"ax"
    mov r9, [rdi]
    mov edi, -100
    sub rsp, 24
    mov rax, 0x65732f636f72702f       # "/proc/self/status"
    mov [rsp], rax
    mov rax, 0x75746174732f666c
    mov [rsp + 8], rax
    mov QWORD PTR [rsp + 16], 0x73
    mov rsi, rsp
    mov edx, 0x80000
    xor r10d, r10d
    mov eax, 257
    syscall
    add rsp, 24
    test rax, rax
    js .Lstatus_none
    mov rdi, rax
    mov rsi, [r9]
    mov rdx, [r9 + 8]
    xor eax, eax
    syscall
    mov r9, rax
    mov eax, 3
    syscall
    mov rax, r9
    test rax, rax
    jns .Lstatus_done
.Lstatus_none:
    xor eax, eax
.Lstatus_done:
    finish

# Per-thread instructions:u, with enabled and running time as in the launcher trace.
# A descriptor and a reading are both biased by one so zero means unavailable.
.section .text.thread_hook,"ax"
    test rdi, rdi
    jnz .Lthread_existing
    sub rsp, 96
    xor eax, eax
    .irp offset, 0, 16, 24, 48, 56, 64, 72, 80, 88
    mov [rsp + \offset], rax
    .endr
    mov DWORD PTR [rsp + 4], 96
    mov QWORD PTR [rsp + 8], 1
    mov QWORD PTR [rsp + 32], 3
    mov QWORD PTR [rsp + 40], 0x60
    mov rdi, rsp
    xor esi, esi
    mov rdx, -1
    mov r10, -1
    mov r8d, 8
    mov eax, 298
    syscall
    add rsp, 96
    test rax, rax
    js .Lthread_none
    inc rax
    finish
.Lthread_existing:
    cmp edi, 1
    lea rdi, [rsi - 1]
    jne .Lthread_close
    sub rsp, 24
    mov rsi, rsp
    mov edx, 24
    xor eax, eax
    syscall
    cmp rax, 24
    jne .Lthread_failed
    mov rax, [rsp + 16]
    test rax, rax
    jz .Lthread_failed
    cmp rax, [rsp + 8]
    jne .Lthread_failed
    mov rax, [rsp]
    inc rax
    add rsp, 24
    finish
.Lthread_failed:
    add rsp, 24
    jmp .Lthread_none
.Lthread_close:
    mov eax, 3
    syscall
.Lthread_none:
    xor eax, eax
    finish

.section .text.parallel_dispatch,"ax"
    mov ecx, STATE
    mov r8, [rcx + PAR_CPUS]
    mov r9, [rcx + PAR_HOOK]
    test r9, r9
    jz .Ldisp_err_fast
    mov r10, [rcx + MT_FLAG]
    test r10, r10
    jnz .Ldisp_err_fast
    cmp rdx, 2
    jb .Ldisp_err_fast
    cmp rdx, r8
    ja .Ldisp_err_fast
    cmp rdx, 32
    ja .Ldisp_err_fast
    push rbp
    mov rbp, rsp
    push rbx
    push r14
    push r15
    sub rsp, 648
    mov [rbp - 32], r12
    mov [rbp - 40], r13
    mov rax, [rdi]
    mov [rbp - 48], rax
    mov [rbp - 56], rdx
    mov r14, r9
    mov rax, [rsi]
    mov [rbp - 96], rax
    mov rax, [rsi + 8]
    mov [rbp - 88], rax
    mov [rbp - 104], rdx
    lea rax, [rbp - 616]
    mov [rbp - 80], rax
    mov rsi, rdx
    shl rsi, 12
    mov [rbp - 72], rsi
    xor edi, edi
    mov edx, 3
    mov r10d, 0x22
    movabs r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    movabs rcx, -4096
    cmp rax, rcx
    ja .Ldisp_mmap_fail
    mov [rbp - 64], rax
    mov rbx, rax
    mov ecx, STATE
    xor eax, eax
    mov rax, qword ptr fs:[rax]
    mov [rcx + BOOT_TID], rax
    mov rdx, [rbp - 56]
    mov [rcx + MT_WORKERS], rdx
    xor r12, r12
    lea r13, [rbp - 616]
    xor eax, eax
.Ldisp_init_loop:
    cmp r12, rdx
    jae .Ldisp_init_done
    mov [rcx + 8*r12 + WORKER_TIDS], rax
    mov r8, r12
    shl r8, 12
    add r8, rbx
    mov r10, r8
    shr r10, 12
    and r10, 63
    or r10, 0xc0
    shl r10, 56
    mov [r8 + EPOCH], r10
    mov [rcx + 8*r12 + WORKER_STATES], r8
    mov r9, r12
    shl r9, 4
    mov [r13 + r9], rax
    mov [r13 + r9 + 8], rax
    add r12, 1
    jmp .Ldisp_init_loop
.Ldisp_init_done:
    mov qword ptr [rcx + MT_FLAG], 1
    # The stack floor is the calling thread's. A worker has a stack of its own.
    mov rax, [rcx + STACK_FLOOR]
    mov [rbp - 624], rax
    mov qword ptr [rcx + STACK_FLOOR], 0
    # So are its open cause list, the flags beside it and the text of its last failure. What a
    # worker allocates is gone once it is joined, so none of it may reach the list or the text.
    mov rax, [rcx + CAUSE_CHAIN]
    mov [rbp - 632], rax
    mov qword ptr [rcx + CAUSE_CHAIN], 0
    mov rax, [rcx + CAUSE_CHAIN + 8]
    mov [rbp - 648], rax
    mov rax, [rcx + FAIL_TEXT]
    mov [rbp - 640], rax
    mov qword ptr [rcx + FAIL_TEXT], 0
    mov rdi, rdx
    shl rdi, 15
    add rdi, 352
    mov rsi, rdx
    lea rax, [rip + .Lpar_root]
    mov rdx, rax
    lea rcx, [rbp - 104]
    mov rax, r14
    call rax
    movzx r15d, al
    mov ecx, STATE
    mov rax, [rbp - 624]
    mov [rcx + STACK_FLOOR], rax
    mov rax, [rbp - 632]
    mov [rcx + CAUSE_CHAIN], rax
    mov rax, [rbp - 648]
    mov [rcx + CAUSE_CHAIN + 8], rax
    mov rax, [rbp - 640]
    mov [rcx + FAIL_TEXT], rax
    mov qword ptr [rcx + MT_FLAG], 0
    mov qword ptr [rcx + MT_WORKERS], 0
    mov r14, [rbp - 56]
    xor r12, r12
    xor eax, eax
.Ldisp_clean_loop:
    cmp r12, r14
    jae .Ldisp_clean_done
    mov ecx, STATE
    mov [rcx + 8*r12 + WORKER_TIDS], rax
    mov [rcx + 8*r12 + WORKER_STATES], rax
    mov r8, r12
    shl r8, 12
    add r8, rbx
    mov r13, [r8 + WORKER_CHUNKS]
.Ldisp_chunk_loop:
    test r13, r13
    jz .Ldisp_chunk_done
    mov rdi, r13
    mov rsi, [r13 + 8]
    mov r13, [r13]
    mov eax, 11
    syscall
    jmp .Ldisp_chunk_loop
.Ldisp_chunk_done:
    # What the worker still had in mappings of its own, linked by native_heap.s.
    mov r13, [r8 + WORKER_MAPS]
.Ldisp_map_loop:
    test r13, r13
    jz .Ldisp_map_done
    mov rdi, r13
    mov rsi, [r13]
    mov r13, [r13 + rsi - 16]
    mov eax, 11
    syscall
    jmp .Ldisp_map_loop
.Ldisp_map_done:
    add r12, 1
    xor eax, eax
    jmp .Ldisp_clean_loop
.Ldisp_clean_done:
    mov rdi, rbx
    mov rsi, [rbp - 72]
    mov eax, 11
    syscall
    test r15, r15
    jnz .Ldisp_unmap_results
    mov ecx, STATE
    mov r8, [rcx + EPOCH]
    mov r9, [rbp - 48]
    mov r9, [r9]
    lea r13, [rbp - 616]
    xor r12, r12
.Ldisp_pub_loop:
    cmp r12, r14
    jae .Ldisp_ok
    mov rcx, r12
    shl rcx, 4
    mov rax, [r13 + rcx]
    mov rdx, [r13 + rcx + 8]
    test rax, rax
    jz .Ldisp_pub_next
    mov r10, [rax - 16]
    or r10, r8
    mov [rax - 16], r10
    mov r11, [r9 + 8*r12]
    mov [r11], rax
    mov [r11 + 8], rdx
    mov [r11 + 16], rdx
.Ldisp_pub_next:
    add r12, 1
    jmp .Ldisp_pub_loop
.Ldisp_ok:
    xor eax, eax
    jmp .Ldisp_epilogue
.Ldisp_unmap_results:
    lea r13, [rbp - 616]
    xor r12, r12
.Ldisp_unmap_loop:
    cmp r12, r14
    jae .Ldisp_mmap_fail
    mov rcx, r12
    shl rcx, 4
    mov rdi, [r13 + rcx]
    test rdi, rdi
    jz .Ldisp_unmap_next
    sub rdi, 32
    mov rsi, [rdi]
    mov eax, 11
    syscall
.Ldisp_unmap_next:
    add r12, 1
    jmp .Ldisp_unmap_loop
.Ldisp_mmap_fail:
    movabs rax, 0x8000000000000000
.Ldisp_epilogue:
    mov r12, [rbp - 32]
    mov r13, [rbp - 40]
    add rsp, 648
    pop r15
    pop r14
    pop rbx
    leave
    finish
.Ldisp_err_fast:
    movabs rax, 0x8000000000000000
    finish

.Lpar_root:
    push rbp
    mov rbp, rsp
    push rbx
    push r14
    push r15
    sub rsp, 648
    mov [rbp - 32], r12
    mov [rbp - 40], r13
    mov [rbp - 48], rdi
    mov [rbp - 56], rsi
    mov [rbp - 64], rdx
    mov [rbp - 72], rcx
    mov [rbp - 80], r8
    lea rdi, [rbp - 240]
    xor ecx, ecx
    xor eax, eax
.Lroot_zentry:
    cmp ecx, 20
    jae .Lroot_fentry
    mov [rdi + 8*rcx], rax
    add ecx, 1
    jmp .Lroot_zentry
.Lroot_fentry:
    lea rax, [rip + .Lpar_bridge]
    mov [rbp - 240], rax
    mov qword ptr [rbp - 224], 24
    mov qword ptr [rbp - 216], 8
    mov qword ptr [rbp - 208], 24
    mov qword ptr [rbp - 192], 16
    mov qword ptr [rbp - 184], 8
    mov qword ptr [rbp - 176], 16
    mov qword ptr [rbp - 160], 24
    mov qword ptr [rbp - 120], 16
    mov r13, [rbp - 72]
    mov r14, [r13]
    xor r12, r12
    xor r15, r15
.Lroot_spawn:
    cmp r12, r14
    jae .Lroot_join_start
    mov [rbp - 304], r12
    mov rax, [r13 + 8]
    mov [rbp - 296], rax
    mov rax, [r13 + 16]
    mov [rbp - 288], rax
    lea rdi, [rbp - 272]
    mov rsi, [rbp - 48]
    mov rdx, [rbp - 56]
    mov rcx, [rbp - 64]
    mov r8d, 8192
    lea r9, [rbp - 304]
    lea rax, [rbp - 240]
    mov [rsp], rax
    mov rax, r12
    add rax, 1
    mov [rsp + 8], rax
    mov rax, [rbp - 80]
    mov rax, [rax]
    call rax
    mov rax, [rbp - 272]
    test rax, rax
    jz .Lroot_spawn_fail
    movzx edx, byte ptr [rbp - 248]
    test edx, edx
    jnz .Lroot_spawn_fail
    mov [rbp + 8*r12 - 560], rax
    add r12, 1
    jmp .Lroot_spawn
.Lroot_spawn_fail:
    mov eax, 1
    jmp .Lroot_ret
.Lroot_join_start:
    mov rbx, [r13 + 24]
    xor r12, r12
.Lroot_join:
    cmp r12, r14
    jae .Lroot_done
    lea rdi, [rbp - 272]
    mov rsi, [rbp - 48]
    mov rdx, [rbp + 8*r12 - 560]
    mov rcx, r12
    shl rcx, 4
    add rcx, rbx
    mov r8, r12
    add r8, 1
    mov rax, [rbp - 80]
    mov rax, [rax + 8]
    call rax
    mov rdi, [rbp - 264]
    test rdi, rdi
    jz .Lroot_no_causes
    mov rax, [rbp - 80]
    mov rax, [rax + 88]
    call rax
.Lroot_no_causes:
    movzx eax, byte ptr [rbp - 272]
    movzx edx, byte ptr [rbp - 256]
    or eax, edx
    test eax, eax
    jz .Lroot_join_next
    mov r15d, 1
.Lroot_join_next:
    add r12, 1
    jmp .Lroot_join
.Lroot_done:
    mov rax, r15
.Lroot_ret:
    mov r12, [rbp - 32]
    mov r13, [rbp - 40]
    add rsp, 648
    pop r15
    pop r14
    pop rbx
    leave
    ret

.Lpar_bridge:
    push rbp
    mov rbp, rsp
    push rbx
    push r14
    push r15
    sub rsp, 72
    mov [rbp - 32], r12
    mov [rbp - 40], r13
    mov r12, [rdx]
    mov [rbp - 64], r12
    mov rax, [rdx + 8]
    mov [rbp - 56], rax
    mov rax, [rdx + 16]
    mov [rbp - 48], rax
    mov [rbp - 72], rsi
    xor eax, eax
    mov rax, qword ptr fs:[rax]
    mov ecx, STATE
    mov [rcx + 8*r12 + WORKER_TIDS], rax
    lea rdi, [rbp - 56]
    mov rsi, r12
    call .+5
    test rdx, rdx
    jnz .Lbridge_fail
    mov r13, [rbp - 72]
    mov r14, [rax]
    mov r15, [rax + 8]
    test r15, r15
    jz .Lbridge_empty
    # A mapping that this worker alone holds changes hands. Anything else is copied, and the join
    # frees what the worker had.
    mov ecx, 0x400000
    cmp r14, rcx
    jb .Lbridge_copy
    movzx ecx, byte ptr [r14 - 16]
    cmp ecx, 255
    jne .Lbridge_copy
    movzx ecx, byte ptr [r14 - 9]
    cmp ecx, 192
    jb .Lbridge_copy
    mov rax, [r14 - 24]
    cmp rax, 1
    jne .Lbridge_copy
    lea rdi, [r14 - 32]
    add rdi, [rdi]
    mov rdx, [rdi - 16]
    mov r8, [rdi - 8]
    xor eax, eax
    mov [rdi - 16], rax
    mov [rdi - 8], rax
    test rdx, rdx
    jz .Lbridge_last
    mov rax, [rdx]
    mov [rdx + rax - 8], r8
.Lbridge_last:
    test r8, r8
    jz .Lbridge_first
    mov rax, [r8]
    mov [r8 + rax - 16], rdx
    jmp .Lbridge_give
.Lbridge_first:
    mov ecx, STATE
    mov rcx, [rcx + 8*r12 + WORKER_STATES]
    mov [rcx + WORKER_MAPS], rdx
.Lbridge_give:
    xor eax, eax
    mov qword ptr [r14 - 16], 255
    mov [r14 - 8], rax
    mov [r13], r14
    mov [r13 + 8], r15
    jmp .Lbridge_free_ret
.Lbridge_copy:
    mov rsi, r15
    add rsi, 4127
    and rsi, -4096
    mov rbx, rsi
    xor edi, edi
    mov edx, 3
    mov r10d, 0x22
    movabs r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    movabs rcx, -4096
    cmp rax, rcx
    ja .Lbridge_fail
    mov [rax], rbx
    xor edx, edx
    # The caller of the dispatch is the one owner of what a worker hands back.
    mov qword ptr [rax + 8], 1
    mov qword ptr [rax + 16], 255
    mov [rax + 24], rdx
    lea rdi, [rax + 32]
    mov [r13], rdi
    mov [r13 + 8], r15
    mov rsi, r14
    mov rcx, r15
    jmp .Lbridge_cp_chk
.Lbridge_cp_word:
    mov rdx, [rsi]
    mov [rdi], rdx
    add rsi, 8
    add rdi, 8
.Lbridge_cp_chk:
    sub rcx, 8
    jae .Lbridge_cp_word
    add rcx, 8
    jz .Lbridge_free_ret
.Lbridge_cp_byte:
    movzx edx, byte ptr [rsi]
    mov [rdi], dl
    add rsi, 1
    add rdi, 1
    sub rcx, 1
    jnz .Lbridge_cp_byte
    jmp .Lbridge_free_ret
.Lbridge_empty:
    xor eax, eax
    mov [r13], rax
    mov [r13 + 8], rax
.Lbridge_free_ret:
    xor ebx, ebx
    jmp .Lbridge_cleanup
.Lbridge_fail:
    mov ebx, 1
.Lbridge_cleanup:
    mov r12, [rbp - 64]
    mov ecx, STATE
    xor eax, eax
    mov [rcx + 8*r12 + WORKER_TIDS], rax
    mov rax, rbx
    mov r12, [rbp - 32]
    mov r13, [rbp - 40]
    add rsp, 72
    pop r15
    pop r14
    pop rbx
    leave
    ret
.endif

# Proc owns a pid and pidfd. Neither is a terminal master. Both admission
# paths accept Streams only, for which resize returns Other(ENOTTY).
.section .text.exec_resize,"ax"
    mov QWORD PTR [rsi], 1
    add rsi, 8
    mov QWORD PTR [rsi], 3
    add rsi, 8
    mov QWORD PTR [rsi], 25
    finish

# 0/1 is final, 2 transfers (/proc fd, st_dev) for ext4 option lookup.
.section .text.zero_extension,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 144
    mov r8, rsi
    mov edi, edi
    mov rsi, rsp
    mov eax, 138
    syscall
    test rax, rax
    js .Lze_done
    mov rcx, [rsp]
    mov eax, 1
    cmp rcx, 0x01021994
    je .Lze_done
    xor eax, eax
    cmp rcx, 0xef53
    jne .Lze_done
    mov eax, 5
    syscall
    test rax, rax
    js .Lze_done
    mov r9, [rsp]
    mov rax, 0x636f72702f
    mov [rsp], rax
    mov rdi, -100
    mov edx, 0x290000
    xor r10d, r10d
    mov eax, 257
    syscall
    test rax, rax
    js .Lze_unavailable
    mov [r8], rax
    add r8, 8
    mov [r8], r9
    mov eax, 2
    jmp .Lze_done
.Lze_unavailable:
    xor eax, eax
.Lze_done:
    leave
    finish

# Bits 33 and 34 are writable and append. Linux pwrite honours O_APPEND.
.section .text.file_zero_at,"ax"
    mov rax, 0x600000000
    and rax, rdi
    mov rcx, 0x200000000
    cmp rax, rcx
    jne .Lzero_denied
    mov r9, 0x800000000
    and r9, rdi
    jz .Lzero_checked
    mov rcx, rsi
    or rcx, rdx
    and ecx, 4095
    jnz .Lzero_invalid
.Lzero_checked:
    mov r10, rsi
    add rsi, rdx
    jc .Lzero_range
    js .Lzero_range
    xor eax, eax
    test rdx, rdx
    jz .Lzero_done
    mov edi, edi
    mov r8, rdx
    sub rsp, 8192
    mov rsi, rsp
    add rsi, 4095
    and rsi, -4096
    mov ecx, 512
.Lzero_fill:
    mov [rsi], rax
    add rsi, 8
    sub rcx, 1
    jnz .Lzero_fill
    sub rsi, 4096
.Lzero_more:
    mov edx, 4096
    cmp r8, rdx
    jae .Lzero_issue
    mov rdx, r8
.Lzero_issue:
    mov eax, 18
    syscall
    cmp rax, -4
    je .Lzero_issue
    test r9, r9
    jz .Lzero_result
    cmp rax, -11
    je .Lzero_issue
    test rax, rax
    js .Lzero_release
    cmp rax, rdx
    jne .Lzero_short
.Lzero_result:
    test rax, rax
    js .Lzero_release
    jz .Lzero_short
    add r10, rax
    sub r8, rax
    jnz .Lzero_more
    xor eax, eax
.Lzero_release:
    add rsp, 8192
.Lzero_done:
    finish
.Lzero_invalid:
    mov rax, -22
    finish
.Lzero_short:
    mov rax, -5
    jmp .Lzero_release
.Lzero_range:
    mov rax, -27
    finish
.Lzero_denied:
    mov rax, -13
    finish

# file_write_behind(handle, at, len) starts writing [at, at + len) to the device, then waits for
# [0, at). It skips an empty range, since a zero length means the rest of the file. ENOSYS is
# ignored only if a call that cannot report a file's error also returns it.
.section .text.file_write_behind,"ax"
    mov rax, 0x200000000
    test rdi, rax
    jz .Lbehind_denied
    mov r8, rsi
    add rsi, rdx
    jc .Lbehind_range
    js .Lbehind_range
    mov rsi, r8
    mov edi, edi
    test rdx, rdx
    jz .Lbehind_wait
    mov r10d, 2  # SYNC_FILE_RANGE_WRITE
    mov eax, 277
    syscall
    test rax, rax
    js .Lbehind_error
.Lbehind_wait:
    xor eax, eax
    test r8, r8
    jz .Lbehind_done
    xor esi, esi
    mov rdx, r8
    mov r10d, 7  # SYNC_FILE_RANGE_WAIT_BEFORE | WRITE | WAIT_AFTER
    mov eax, 277
    syscall
    test rax, rax
    js .Lbehind_error
.Lbehind_done:
    finish
.Lbehind_error:
    cmp rax, -38
    jne .Lbehind_done
    xor esi, esi
    mov edx, 1
    xor r10d, r10d
    mov eax, 277
    syscall
    cmp rax, -38
    mov eax, 0
    je .Lbehind_done
    mov rax, -38
    finish
.Lbehind_range:
    mov rax, -27
    finish
.Lbehind_denied:
    mov rax, -13
    finish

.section .text.wall_ms,"ax"
    sub rsp, 16
    xor edi, edi
    mov rsi, rsp
    mov eax, 228
    syscall
    test rax, rax
    js .Lwall_error
    mov rax, [rsp+8]
    xor edx, edx
    mov ecx, 1000000
    div rcx
    mov rcx, [rsp]
    mov edx, 1000
    imul rcx, rdx
    add rax, rcx
    add rsp, 16
    finish
.Lwall_error:
    add rsp, 16
    mov edx, 5
    ret

.macro clock_member clock
    sub rsp, 16
    mov edi, \clock
    mov rsi, rsp
    mov eax, 228
    syscall
    test rax, rax
    js .Lclock_error\@
    mov rax, [rsp]
    mov ecx, 1000000000
    imul rax, rcx
    mov rcx, [rsp+8]
    add rax, rcx
    add rsp, 16
    finish
.Lclock_error\@:
    add rsp, 16
    mov edx, 5
    ret
.endm

.section .text.boot_ns,"ax"
    clock_member 7                 # CLOCK_BOOTTIME

.section .text.thread_cpu_ns,"ax"
    clock_member 3                 # CLOCK_THREAD_CPUTIME_ID

# Store files hold private state, so its programs start under umask 077.
.section .text.private_umask,"ax"
    mov edi, 63
    mov eax, 95
    syscall
    finish

.section .text.exec_policy,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 176
    mov rbx, rdi
    mov QWORD PTR [rbp-24], 0xa0900
    mov QWORD PTR [rbp-16], 0
    mov QWORD PTR [rbp-8], 0
    mov rdi, -100
    test rdx, rdx
    jz .Lpolicy_open
    mov rdi, rdx
    mov QWORD PTR [rbp-8], 12         # RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS
.Lpolicy_open:
    lea rdx, [rbp-24]
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Lpolicy_failed
    mov r8, rax
    mov rdi, rax
    mov rsi, rsp
    mov eax, 5
    syscall
    test rax, rax
    js .Lpolicy_close
    mov rdx, [rbp-152]
    mov [rbx+24], rdx
    and edx, 0xf000
    cmp edx, 0x8000
    jne .Lpolicy_close
    mov rsi, [rbp-128]
    xor edi, edi
    mov edx, 1
    mov r10d, 2
    xor r9d, r9d
    mov eax, 9
    syscall
    test rax, rax
    js .Lpolicy_close
    mov [rbx], rax
    mov [rbx+8], rsi
    mov rdi, r8
    mov eax, 3
    syscall
    mov eax, 1
    leave
    finish rbx
.Lpolicy_close:
    mov rdi, r8
    mov eax, 3
    syscall
.Lpolicy_failed:
    xor eax, eax
    leave
    finish rbx

# exec_root(dir, list) writes the directory's path and a slash into a list
# with room for 4097 bytes. It returns zero when the path is unavailable.
.section .text.exec_root,"ax"
    push rbp
    mov rbp, rsp
    sub rsp, 64
    mov r8, rsi
    mov r9, [rsi]
    mov rax, rdi
    lea rsi, [rbp-8]
    xor edx, edx
    mov [rsi], dl
    mov ecx, 10
.Lexec_root_digits:
    xor edx, edx
    div rcx
    add edx, 48
    sub rsi, 1
    mov [rsi], dl
    test rax, rax
    jnz .Lexec_root_digits
    sub rsi, 14
    movabs rax, 0x65732f636f72702f    # "/proc/se"
    mov [rsi], rax
    movabs rax, 0x2f64662f666c6573    # "self/fd/"
    mov [rsi+6], rax
    mov rdi, -100
    mov rdx, r9
    mov r10d, 4096
    mov eax, 267
    syscall
    test rax, rax
    jle .Lexec_root_failed
    mov ecx, 4096
    cmp rax, rcx
    jae .Lexec_root_failed
    movzx ecx, BYTE PTR [r9]
    cmp ecx, 47
    jne .Lexec_root_failed
    mov rsi, r9
    add rsi, rax
    sub rsi, 1
    movzx ecx, BYTE PTR [rsi]
    cmp ecx, 47
    je .Lexec_root_done
    mov ecx, 47
    mov [rsi+1], cl
    add rax, 1
.Lexec_root_done:
    mov [r8+8], rax
    mov eax, 1
    leave
    finish
.Lexec_root_failed:
    xor eax, eax
    leave
    finish

# Replace each selected path by a private descriptor in a read-only
# copy of the profile table. The scheduler may already own low descriptors.
.macro bind_open
    mov [rbp-40], r10
    mov rdi, [rbp-32]
    lea rdx, [rbp-64]
    mov r10d, 24
    mov eax, 437
    syscall
    mov r10, [rbp-40]
.endm
.section .text.exec_bind,"ax"
    keep rbx, r15
    push rbp
    mov rbp, rsp
    sub rsp, 64
    mov rbx, [rdi+24]
    mov rsi, [rdi+32]
    mov [rbp-8], rsi
    mov rax, [rdi+40]
    mov QWORD PTR [rbp-32], -100
    mov QWORD PTR [rbp-56], 0
    mov QWORD PTR [rbp-48], 0
    test rax, rax
    jz .Lbind_map
    mov [rbp-32], rax
    mov QWORD PTR [rbp-48], 12        # RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS
.Lbind_map:
    xor edi, edi
    mov edx, 3
    mov r10d, 0x22
    mov r8, -1
    xor r9d, r9d
    mov eax, 9
    syscall
    test rax, rax
    js .Lbind_error
    mov [rbp-16], rax
    mov r15, [rbx+8]
    mov [rax+8], r15
    mov rbx, [rbx]
    lea r9, [rax+24]
    mov [rax], r9
    mov r10, r9
    mov ecx, 56
    imul rcx, r15
    add r10, rcx
.Lbind_profile:
    mov rax, [rbx]
    mov [r9], rax
    mov rsi, [rbx+8]
    mov QWORD PTR [rbp-64], 0xa0900
    bind_open
    cmp rax, 3
    jl .Lbind_error
    mov [r9+8], rax
    .irp off,16,24,32,40
    mov rax, [rbx+\off]
    mov [r9+\off], rax
    .endr
    mov [r9+48], r10
    mov rax, [rbx+48]
    mov r8, [rax+8]
    mov [r10+8], r8
    mov rax, [rax]
    mov [rbp-24], rax
    lea rax, [r10+24]
    mov [r10], rax
    mov r10, rax
.Lbind_dir:
    mov rax, [rbp-24]
    mov rcx, [rax]
    mov [r10], rcx
    mov rsi, [rax+8]
    add rax, 16
    mov [rbp-24], rax
    mov QWORD PTR [rbp-64], 0x290000
    bind_open
    cmp rax, 3
    jl .Lbind_error
    mov [r10+8], rax
    add r10, 16
    sub r8, 1
    jnz .Lbind_dir
    add rbx, 56
    add r9, 56
    sub r15, 1
    jnz .Lbind_profile
    mov rdi, [rbp-16]
    mov rsi, [rbp-8]
    mov edx, 1
    mov eax, 10
    syscall
    test rax, rax
    js .Lbind_error
    mov rax, [rbp-16]
    leave
    finish r15, rbx
.Lbind_error:
    mov edi, 103
    mov eax, 231
    syscall

# dir_create(path) creates the missing end of a writable grant and opens it. The nearest
# existing ancestor opens as named. Below it each component is made with mode 0700 and opened
# relative to its parent, so none may be a symlink or "..". A failure returns its errno.
.section .text.dir_create,"ax"
    keep rbx
    push rbp
    mov rbp, rsp
    sub rsp, 4128
    mov rsi, [rdi]
    add rdi, 8
    mov rcx, [rdi]
    cmp rcx, 4096
    jae .Lcreate_long
    mov rdx, rsp
.Lcreate_copy:
    test rcx, rcx
    jz .Lcreate_copied
    movzx eax, BYTE PTR [rsi]
    mov [rdx], al
    add rsi, 1
    add rdx, 1
    sub rcx, 1
    jmp .Lcreate_copy
.Lcreate_copied:
    xor eax, eax
    mov [rdx], al
    mov r9, rdx                       # end of the path
    mov rbx, rdx                      # start of the missing part
.Lcreate_back:
    cmp rbx, rsp
    je .Lcreate_here
    mov r8, rbx
    sub r8, 1
    movzx eax, BYTE PTR [r8]
    cmp eax, 47
    jne .Lcreate_name
    mov rbx, r8
    jmp .Lcreate_back
.Lcreate_name:
    cmp rbx, rsp
    je .Lcreate_here
    mov r8, rbx
    sub r8, 1
    movzx eax, BYTE PTR [r8]
    cmp eax, 47
    je .Lcreate_ancestor
    mov rbx, r8
    jmp .Lcreate_name
.Lcreate_ancestor:
    movzx r8d, BYTE PTR [rbx]
    xor eax, eax
    mov [rbx], al
    mov rdi, -100
    mov rsi, rsp
    mov edx, 0x290000                 # O_PATH | O_DIRECTORY | O_CLOEXEC
    xor r10d, r10d
    mov eax, 257
    syscall
    mov [rbx], r8b
    cmp rax, -2
    je .Lcreate_back
    jmp .Lcreate_opened
.Lcreate_here:
    mov eax, 46
    mov [rbp-16], rax
    mov rdi, -100
    lea rsi, [rbp-16]
    mov edx, 0x290000
    xor r10d, r10d
    mov eax, 257
    syscall
.Lcreate_opened:
    test rax, rax
    js .Lcreate_done
    mov [rbp-8], rax
.Lcreate_walk:
    cmp rbx, r9
    je .Lcreate_last
    movzx eax, BYTE PTR [rbx]
    cmp eax, 47
    jne .Lcreate_component
    add rbx, 1
    jmp .Lcreate_walk
.Lcreate_component:
    mov r8, rbx
.Lcreate_scan:
    cmp r8, r9
    je .Lcreate_scanned
    movzx eax, BYTE PTR [r8]
    cmp eax, 47
    je .Lcreate_scanned
    add r8, 1
    jmp .Lcreate_scan
.Lcreate_scanned:
    movzx eax, BYTE PTR [r8]
    mov [rbp-16], rax                 # the separator to restore
    xor eax, eax
    mov [r8], al
    movzx eax, BYTE PTR [rbx]
    cmp eax, 46
    jne .Lcreate_make
    mov rdx, rbx
    add rdx, 1
    movzx eax, BYTE PTR [rdx]
    test eax, eax
    jz .Lcreate_next
    cmp eax, 46
    jne .Lcreate_make
    add rdx, 1
    movzx eax, BYTE PTR [rdx]
    test eax, eax
    jnz .Lcreate_make
    mov r10, -22
    jmp .Lcreate_close
.Lcreate_make:
    mov rdi, [rbp-8]
    mov rsi, rbx
    mov edx, 448
    mov eax, 258
    syscall
    mov r10, rax
    test rax, rax
    jz .Lcreate_enter
    cmp rax, -17
    jne .Lcreate_close
.Lcreate_enter:
    mov rdi, [rbp-8]
    mov rsi, rbx
    mov edx, 0x2b0000                 # the same, with O_NOFOLLOW
    xor r10d, r10d
    mov eax, 257
    syscall
    mov r10, rax
.Lcreate_close:
    mov rdi, [rbp-8]
    mov eax, 3
    syscall
    mov [rbp-8], r10
    mov rax, r10
    test rax, rax
    js .Lcreate_done
.Lcreate_next:
    mov rax, [rbp-16]
    mov [r8], al
    mov rbx, r8
    jmp .Lcreate_walk
.Lcreate_last:
    mov rax, [rbp-8]
    jmp .Lcreate_done
.Lcreate_long:
    mov rax, -36
.Lcreate_done:
    leave
    finish rbx

# dir_overlaps(dir, root, up) compares two open directories, the second one climbed `up`
# levels first. It returns 1 when one is the other or lies above it, 0 when neither does, or an
# errno. Each step up is found by identity, so no link or name decides.
.macro up_stat fd, count
    mov rcx, \count
    cmp rcx, 1365
    jae .Loverlap_deep
    lea rsi, [rsp+256]
    mov rdx, rsi
    mov eax, 46
    mov [rdx], al
    add rdx, 1
    mov eax, 0x2e2e2f                 # "/.."
.Lup\@:
    test rcx, rcx
    jz .Lup_end\@
    mov [rdx], eax
    add rdx, 3
    sub rcx, 1
    jmp .Lup\@
.Lup_end\@:
    xor eax, eax
    mov [rdx], al
    mov rdi, \fd
    mov edx, 0x800                    # AT_NO_AUTOMOUNT
    mov r10d, 0x1100                  # STATX_INO | STATX_MNT_ID
    mov r8, rsp
    mov eax, 332
    syscall
    test rax, rax
    js .Loverlap_done
    mov ecx, 0x1100
    and ecx, [rsp]
    cmp ecx, 0x1100
    jne .Loverlap_unknown
.endm
.section .text.dir_overlaps,"ax"
    keep rbx, r12, r13, r15
    push rbp
    mov rbp, rsp
    sub rsp, 4416
    mov rbx, rdi
    mov r13, rsi
    mov r15, rdx
    xor r12d, r12d
    mov [rbp-8], r12
.Loverlap_pass:
    up_stat r13, r15
    mov rax, [rsp+136]                # device
    mov [rbp-16], rax
    mov rax, [rsp+32]                 # inode
    mov [rbp-24], rax
    mov QWORD PTR [rbp-32], -1
.Loverlap_step:
    up_stat rbx, r12
    mov rax, [rsp+136]
    mov rcx, [rsp+32]
    mov rdx, [rsp+144]                # mount
    cmp rax, [rbp-16]
    jne .Loverlap_other
    cmp rcx, [rbp-24]
    je .Loverlap_found
.Loverlap_other:
    cmp rdx, [rbp-32]
    jne .Loverlap_up
    cmp rax, [rbp-40]
    jne .Loverlap_up
    cmp rcx, [rbp-48]
    je .Loverlap_top
.Loverlap_up:
    mov [rbp-32], rdx
    mov [rbp-40], rax
    mov [rbp-48], rcx
    add r12, 1
    jmp .Loverlap_step
.Loverlap_top:
    mov rax, [rbp-8]
    test rax, rax
    jnz .Loverlap_clear
    mov QWORD PTR [rbp-8], 1
    mov rax, rbx
    mov rbx, r13
    mov r13, rax
    mov r12, r15
    xor r15d, r15d
    jmp .Loverlap_pass
.Loverlap_clear:
    xor eax, eax
    jmp .Loverlap_done
.Loverlap_found:
    mov eax, 1
    jmp .Loverlap_done
.Loverlap_deep:
    mov rax, -36
    jmp .Loverlap_done
.Loverlap_unknown:
    mov rax, -95
.Loverlap_done:
    leave
    finish r15, r13, r12, rbx
