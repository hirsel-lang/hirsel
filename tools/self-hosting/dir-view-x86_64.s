# Private Linux x86-64 run-local DirView registry (9849 / dev loop).
# Ordinary Dir words (bit 63 == 0) are never accepted as DirView designations.
# Rights live only in private .bss; zero rights bits or fd bits appear in Dir words.
.intel_syntax noprefix

.equ DV_CAP, 256
.equ DV_ENTRY_BYTES, 24
.equ DV_TABLE_BYTES, 6144        # 256 * 24

# openat2 flags
.equ DV_O_DIR, 0x290000          # O_PATH | O_DIRECTORY | O_CLOEXEC
.equ DV_O_SUBDIR, 0x2b0000       # O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
.equ DV_O_CREATE_EXEC, 0xa00c1   # O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC
.equ DV_RESOLVE_STRICT, 0x0e     # RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS | RESOLVE_NO_SYMLINKS

# fstat mode verification
.equ DV_MODE_MASK, 0xffff        # S_IFMT | 07777
.equ DV_MODE_REG_0700, 0x81c0    # S_IFREG | 0700

.section .bss.dir_view,"aw",@nobits
.align 8
dv_next_id:
    .zero 8
dv_table:
    .zero DV_TABLE_BYTES
.ifdef DIR_VIEW_TEST_HOOK
.globl dir_view_test_fchmod
.hidden dir_view_test_fchmod
dir_view_test_fchmod:
    .zero 8
.endif

.section .text.dir_view,"ax",@progbits

# Internal: resolve rdi = Dir word.
# Returns CF=1 on failure. On CF=0:
#   eax = fd (32-bit), r10 = eff_ro (0/1), r11 = eff_rights (0..15), r9 = generation.
# Clobbers rax, rcx, r9, r10, r11.
dv_resolve:
    mov rax, rdi
    test rax, rax
    jns .Ldv_res_fail            # bit 63 (DYNAMIC_GRANT) must be 1
    mov r10, rdi
    shr r10, 62
    and r10d, 1                  # word_ro (bit 62 = DIR_READ_ONLY)
    shl rax, 2
    shr rax, 2                   # id = dir & 0x3fffffffffffffff
    test rax, rax
    jz .Ldv_res_fail
    mov rcx, [rip + dv_next_id]
    cmp rax, rcx
    ja .Ldv_res_fail
    cmp rax, DV_CAP
    ja .Ldv_res_fail
    mov r9, rax
    sub r9, 1
    lea rcx, [r9 + r9*2]
    shl rcx, 3                   # (id - 1) * 24
    lea r9, [rip + dv_table]
    add r9, rcx
    cmp [r9], rax                # verify stored id == id
    jne .Ldv_res_fail
    mov rcx, [r9 + 8]            # fd_and_flags
    mov r9, [r9 + 16]            # generation
    mov eax, ecx                 # fd (zero-extended)
    mov r11, rcx
    shr r11, 32
    and r11d, 1                  # entry_ro
    or r10, r11                  # eff_ro = entry_ro | word_ro
    mov r11, rcx
    shr r11, 40
    and r11d, 0xff               # stored rights
    test r10, r10
    jz .Ldv_res_ok
    and r11d, 3                  # read-only strips create_executable (4) & create_link (8)
.Ldv_res_ok:
    clc
    ret
.Ldv_res_fail:
    stc
    ret

# Internal: allocate entry (edi = fd, rsi = ro (0/1), rdx = rights (0..15), rcx = gen (0 => use id)).
# Returns CF=1 on full, CF=0 with rax = guest Dir word.
# Clobbers rax, r8, r9, r10.
dv_alloc:
    mov rax, [rip + dv_next_id]
    cmp rax, DV_CAP
    jae .Ldv_alloc_full
    lea r8, [rax + 1]            # id = next_id + 1
    mov [rip + dv_next_id], r8
    lea r9, [rax + rax*2]
    shl r9, 3
    lea r10, [rip + dv_table]
    add r10, r9
    mov [r10], r8                # entry.id
    mov eax, edi                 # fd
    mov r9, rsi
    shl r9, 32
    or rax, r9                   # | (ro << 32)
    mov r9, rdx
    shl r9, 40
    or rax, r9                   # | (rights << 40)
    mov [r10 + 8], rax           # entry.fd_and_flags
    test rcx, rcx
    jnz .Ldv_alloc_gen
    mov rcx, r8
.Ldv_alloc_gen:
    mov [r10 + 16], rcx          # entry.generation
    mov rax, 0x8000000000000000  # DYNAMIC_GRANT
    or rax, r8                   # | id
    mov r9, rsi
    shl r9, 62
    or rax, r9                   # | (ro << 62)
    clc
    ret
.Ldv_alloc_full:
    stc
    ret

# Internal: validate relative path (rdi = src, rsi = len, rdx = dst [4096]).
# Rejects empty, NUL, ".", "..", empty segments, len >= 4096.
# Returns eax = 0 ok, -13 denied, -36 too long.
dv_copy_relpath:
    test rsi, rsi
    jz .Ldv_rp_denied
    cmp rsi, 4096
    jae .Ldv_rp_long
    xor r10d, r10d               # component state: 0=empty, 1=".", 2="..", 3=ordinary
.Ldv_rp_loop:
    test rsi, rsi
    jz .Ldv_rp_end
    movzx eax, BYTE PTR [rdi]
    test eax, eax
    jz .Ldv_rp_denied
    mov [rdx], al
    add rdi, 1
    add rdx, 1
    sub rsi, 1
    cmp eax, 47                  # '/'
    je .Ldv_rp_slash
    cmp eax, 46                  # '.'
    jne .Ldv_rp_ord
    cmp r10d, 3
    je .Ldv_rp_loop
    add r10d, 1
    jmp .Ldv_rp_loop
.Ldv_rp_ord:
    mov r10d, 3
    jmp .Ldv_rp_loop
.Ldv_rp_slash:
    cmp r10d, 3
    jb .Ldv_rp_denied
    xor r10d, r10d
    jmp .Ldv_rp_loop
.Ldv_rp_end:
    cmp r10d, 3
    jb .Ldv_rp_denied
    mov BYTE PTR [rdx], 0
    xor eax, eax
    ret
.Ldv_rp_long:
    mov rax, -36
    ret
.Ldv_rp_denied:
    mov rax, -13
    ret

# dir_view_grant(path_ptr: rdi, path_len: rsi, read_only: rdx, rights: rcx, out_word: r8) -> rax
.globl dir_view_grant
.hidden dir_view_grant
.type dir_view_grant,@function
dir_view_grant:
    push rbp
    mov rbp, rsp
    push rbx
    push r12
    push r13
    push r14
    sub rsp, 4128
    mov QWORD PTR [r8], 0
    mov r12, rdx                 # read_only
    mov r13, rcx                 # rights
    mov r14, r8                  # out_word
    cmp r12, 1
    ja .Ldv_gr_denied
    cmp r13, 16
    jae .Ldv_gr_denied
    test r12, r12
    jz .Ldv_gr_path
    test r13, 12                 # read-only cannot hold create_executable or create_link
    jnz .Ldv_gr_denied
.Ldv_gr_path:
    test rsi, rsi
    jz .Ldv_gr_denied
    cmp rsi, 4096
    jae .Ldv_gr_long
    cmp QWORD PTR [rip + dv_next_id], DV_CAP
    jae .Ldv_gr_nomem
    mov rbx, rsp                 # dst buffer
    mov rcx, rsi
.Ldv_gr_copy:
    movzx eax, BYTE PTR [rdi]
    test eax, eax
    jz .Ldv_gr_denied
    mov [rbx], al
    add rdi, 1
    add rbx, 1
    sub rcx, 1
    jnz .Ldv_gr_copy
    mov BYTE PTR [rbx], 0
    lea rdx, [rsp + 4096]
    mov QWORD PTR [rdx], DV_O_DIR
    mov QWORD PTR [rdx + 8], 0
    mov QWORD PTR [rdx + 16], 0
    mov rdi, -100                # AT_FDCWD
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437                 # openat2
    syscall
    test rax, rax
    js .Ldv_gr_ret
    mov edi, eax
    mov rsi, r12
    mov rdx, r13
    xor ecx, ecx                 # gen = id
    call dv_alloc
    jc .Ldv_gr_close_nomem
    mov [r14], rax
    xor eax, eax
    jmp .Ldv_gr_ret
.Ldv_gr_close_nomem:
    mov eax, 3                   # close(edi)
    syscall
.Ldv_gr_nomem:
    mov rax, -12
    jmp .Ldv_gr_ret
.Ldv_gr_long:
    mov rax, -36
    jmp .Ldv_gr_ret
.Ldv_gr_denied:
    mov rax, -13
.Ldv_gr_ret:
    add rsp, 4128
    pop r14
    pop r13
    pop r12
    pop rbx
    pop rbp
    xor edx, edx
    ret
.size dir_view_grant, .-dir_view_grant

# dir_view_create_executable(dir: rdi, name_ptr: rsi, name_len: rdx, out_file: rcx, out_written: r8) -> rax
.globl dir_view_create_executable
.hidden dir_view_create_executable
.type dir_view_create_executable,@function
dir_view_create_executable:
    push rbp
    mov rbp, rsp
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 1208                # 1024 name + 144 stat + 24 open_how + pad (aligned)
    mov QWORD PTR [rcx], 0
    mov QWORD PTR [r8], 0
    mov r12, rsi                 # name_ptr
    mov r13, rdx                 # name_len
    mov r14, rcx                 # out_file
    mov r15, r8                  # out_written
    call dv_resolve
    jc .Ldv_ce_denied
    test r10, r10                # must be writable
    jnz .Ldv_ce_denied
    test r11d, 4                 # must hold create_executable (bit 2)
    jz .Ldv_ce_denied
    mov ebx, eax                 # parent dir fd
    # Validate single Component: 1 <= len <= 1023, no NUL, no '/', not ".", not ".."
    test r13, r13
    jz .Ldv_ce_denied
    cmp r13, 1023
    ja .Ldv_ce_denied
    cmp r13, 1
    jne .Ldv_ce_chk_dotdot
    cmp BYTE PTR [r12], 46
    je .Ldv_ce_denied
    jmp .Ldv_ce_copy_init
.Ldv_ce_chk_dotdot:
    cmp r13, 2
    jne .Ldv_ce_copy_init
    cmp BYTE PTR [r12], 46
    jne .Ldv_ce_copy_init
    cmp BYTE PTR [r12 + 1], 46
    je .Ldv_ce_denied
.Ldv_ce_copy_init:
    mov rdi, r12
    mov rsi, rsp                 # name buf [0..1024)
    mov rcx, r13
.Ldv_ce_copy:
    movzx eax, BYTE PTR [rdi]
    test eax, eax
    jz .Ldv_ce_denied
    cmp eax, 47                  # '/'
    je .Ldv_ce_denied
    mov [rsi], al
    add rdi, 1
    add rsi, 1
    sub rcx, 1
    jnz .Ldv_ce_copy
    mov BYTE PTR [rsi], 0
    # openat2(parent_fd, name, O_WRONLY|O_CREAT|O_EXCL|O_NOFOLLOW|O_CLOEXEC, 0600, strict)
    lea rdx, [rsp + 1168]        # open_how
    mov QWORD PTR [rdx], DV_O_CREATE_EXEC
    mov QWORD PTR [rdx + 8], 0600
    mov QWORD PTR [rdx + 16], DV_RESOLVE_STRICT
    mov edi, ebx
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Ldv_ce_ret               # failed before creation: written stays 0
    mov r12d, eax                # new_fd
    # fchmod(new_fd, 0700)
.ifdef DIR_VIEW_TEST_HOOK
    mov rax, [rip + dir_view_test_fchmod]
    test rax, rax
    jz .Ldv_ce_real_fchmod
    mov edi, r12d
    call rax
    jmp .Ldv_ce_after_fchmod
.Ldv_ce_real_fchmod:
.endif
    mov edi, r12d
    mov esi, 0700
    mov eax, 91                  # fchmod
    syscall
.Ldv_ce_after_fchmod:
    test rax, rax
    js .Ldv_ce_created_fail
    # fstat(new_fd, &st) and verify (st_mode & 0xffff) == (S_IFREG | 0700)
    mov edi, r12d
    lea rsi, [rsp + 1024]        # struct stat (144 bytes)
    mov eax, 5                   # fstat
    syscall
    test rax, rax
    js .Ldv_ce_created_fail
    mov eax, DWORD PTR [rsp + 1024 + 24]
    and eax, DV_MODE_MASK
    cmp eax, DV_MODE_REG_0700
    jne .Ldv_ce_created_denied
    # Return write-only HostFile: fd | (1 << 33)
    mov eax, r12d
    mov rcx, 0x200000000
    or rax, rcx
    mov [r14], rax
    xor eax, eax
    jmp .Ldv_ce_ret
.Ldv_ce_created_denied:
    mov rax, -13
.Ldv_ce_created_fail:
    mov r13, rax                 # save -errno
    mov edi, r12d
    mov eax, 3                   # close(new_fd); never unlink by name
    syscall
    mov QWORD PTR [r15], 1       # written = 1 (CreatedFailed)
    mov rax, r13
    jmp .Ldv_ce_ret
.Ldv_ce_denied:
    mov rax, -13
.Ldv_ce_ret:
    add rsp, 1208
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    pop rbp
    xor edx, edx
    ret
.size dir_view_create_executable, .-dir_view_create_executable

# Internal: copy one component rdi[0..rsi) to rdx with a NUL terminator.
# CF=1 when it is empty, over 1023 bytes, ".", "..", or holds NUL or '/'.
# Clobbers rax, rcx, rdi, rdx.
dv_component:
    test rsi, rsi
    jz .Ldv_cm_fail
    cmp rsi, 1023
    ja .Ldv_cm_fail
    cmp rsi, 2
    ja .Ldv_cm_copy_init
    cmp BYTE PTR [rdi], 46
    jne .Ldv_cm_copy_init
    cmp rsi, 1
    je .Ldv_cm_fail
    cmp BYTE PTR [rdi + 1], 46
    je .Ldv_cm_fail
.Ldv_cm_copy_init:
    mov rcx, rsi
.Ldv_cm_copy:
    movzx eax, BYTE PTR [rdi]
    test eax, eax
    jz .Ldv_cm_fail
    cmp eax, 47
    je .Ldv_cm_fail
    mov [rdx], al
    add rdi, 1
    add rdx, 1
    sub rcx, 1
    jnz .Ldv_cm_copy
    mov BYTE PTR [rdx], 0
    clc
    ret
.Ldv_cm_fail:
    stc
    ret

# dir_view_replace_executable(dir: rdi, from_ptr: rsi, from_len: rdx, to_ptr: rcx, to_len: r8) -> rax
# Renames `from` over `to` in one directory. `from` must be a regular 0700 file,
# the only kind dir_view_create_executable leaves behind; symlinks are not followed.
.globl dir_view_replace_executable
.hidden dir_view_replace_executable
.type dir_view_replace_executable,@function
dir_view_replace_executable:
    push rbp
    mov rbp, rsp
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 2200                # 1024 from + 1024 to + 144 stat + pad (aligned)
    mov r12, rsi                 # from_ptr
    mov r13, rdx                 # from_len
    mov r14, rcx                 # to_ptr
    mov r15, r8                  # to_len
    call dv_resolve
    jc .Ldv_rx_denied
    test r10, r10                # must be writable
    jnz .Ldv_rx_denied
    test r11d, 4                 # must hold create_executable (bit 2)
    jz .Ldv_rx_denied
    mov ebx, eax                 # dir fd
    mov rdi, r12
    mov rsi, r13
    mov rdx, rsp
    call dv_component
    jc .Ldv_rx_denied
    mov rdi, r14
    mov rsi, r15
    lea rdx, [rsp + 1024]
    call dv_component
    jc .Ldv_rx_denied
    # newfstatat(fd, from, &st, AT_SYMLINK_NOFOLLOW) and require S_IFREG | 0700
    mov edi, ebx
    mov rsi, rsp
    lea rdx, [rsp + 2048]
    mov r10d, 0x100
    mov eax, 262
    syscall
    test rax, rax
    js .Ldv_rx_ret
    mov eax, DWORD PTR [rsp + 2048 + 24]
    and eax, DV_MODE_MASK
    cmp eax, DV_MODE_REG_0700
    jne .Ldv_rx_denied
    # renameat2(fd, from, fd, to, 0)
    mov edi, ebx
    mov rsi, rsp
    mov edx, ebx
    lea r10, [rsp + 1024]
    xor r8d, r8d
    mov eax, 316
    syscall
    jmp .Ldv_rx_ret
.Ldv_rx_denied:
    mov rax, -13
.Ldv_rx_ret:
    add rsp, 2200
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    pop rbp
    xor edx, edx
    ret
.size dir_view_replace_executable, .-dir_view_replace_executable

# dir_view_restrict(dir: rdi, subset: rsi, out_dir: rdx) -> rax
.globl dir_view_restrict
.hidden dir_view_restrict
.type dir_view_restrict,@function
dir_view_restrict:
    push r12
    push r13
    mov QWORD PTR [rdx], 0
    mov r12, rsi                 # subset
    mov r13, rdx                 # out_dir
    call dv_resolve
    jc .Ldv_rs_denied
    cmp r12, 16
    jae .Ldv_rs_denied
    mov rcx, r12
    not r11
    test rcx, r11                # subset & ~eff_rights == 0
    jnz .Ldv_rs_denied
    mov edi, eax                 # same fd
    mov rsi, r10                 # eff_ro
    mov rdx, r12                 # subset
    mov rcx, r9                  # same generation
    call dv_alloc
    jc .Ldv_rs_nomem
    mov [r13], rax
    xor eax, eax
    jmp .Ldv_rs_ret
.Ldv_rs_nomem:
    mov rax, -12
    jmp .Ldv_rs_ret
.Ldv_rs_denied:
    mov rax, -13
.Ldv_rs_ret:
    pop r13
    pop r12
    xor edx, edx
    ret
.size dir_view_restrict, .-dir_view_restrict

# dir_view_descend(dir: rdi, path_ptr: rsi, path_len: rdx, out_dir: rcx) -> rax
.globl dir_view_descend
.hidden dir_view_descend
.type dir_view_descend,@function
dir_view_descend:
    push rbp
    mov rbp, rsp
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 4136
    mov QWORD PTR [rcx], 0
    mov r12, rsi                 # path_ptr
    mov r13, rdx                 # path_len
    mov r14, rcx                 # out_dir
    call dv_resolve
    jc .Ldv_ds_denied
    mov ebx, eax                 # parent fd
    mov r15, r10                 # eff_ro
    mov [rsp + 4120], r11        # eff_rights
    mov [rsp + 4128], r9         # generation
    cmp QWORD PTR [rip + dv_next_id], DV_CAP
    jae .Ldv_ds_nomem
    mov rdi, r12
    mov rsi, r13
    mov rdx, rsp
    call dv_copy_relpath
    test rax, rax
    js .Ldv_ds_ret
    lea rdx, [rsp + 4096]
    mov QWORD PTR [rdx], DV_O_SUBDIR
    mov QWORD PTR [rdx + 8], 0
    mov QWORD PTR [rdx + 16], DV_RESOLVE_STRICT
    mov edi, ebx
    mov rsi, rsp
    mov r10d, 24
    mov eax, 437
    syscall
    test rax, rax
    js .Ldv_ds_ret
    mov edi, eax                 # child fd
    mov rsi, r15                 # eff_ro
    mov rdx, [rsp + 4120]        # eff_rights
    mov rcx, [rsp + 4128]        # generation
    call dv_alloc
    jc .Ldv_ds_close_nomem
    mov [r14], rax
    xor eax, eax
    jmp .Ldv_ds_ret
.Ldv_ds_close_nomem:
    mov eax, 3
    syscall
.Ldv_ds_nomem:
    mov rax, -12
    jmp .Ldv_ds_ret
.Ldv_ds_denied:
    mov rax, -13
.Ldv_ds_ret:
    add rsp, 4136
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    pop rbp
    xor edx, edx
    ret
.size dir_view_descend, .-dir_view_descend

# dir_view_open_fd(dir: rdi) -> rax (fd | (ro << 32) for dir_open, or -13)
.globl dir_view_open_fd
.hidden dir_view_open_fd
.type dir_view_open_fd,@function
dir_view_open_fd:
    call dv_resolve
    jc .Ldv_of_denied
    shl r10, 32
    or rax, r10
    xor edx, edx
    ret
.Ldv_of_denied:
    mov rax, -13
    xor edx, edx
    ret
.size dir_view_open_fd, .-dir_view_open_fd

.section .note.GNU-stack,"",@progbits
