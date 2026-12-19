.intel_syntax noprefix
.section .text.start,"ax",@progbits
.globl _start
_start:
    mov rdi, [rsp]
    lea rsi, [rsp + 8]
.ifndef PUBLICATION
    push rdi
    push rsi
    call prepared_boot_toolchain
    pop rsi
    pop rdi
.endif
    call .Lmain
    ud2
.ifdef LAUNCHER_SHELL
.Lmain:
    movabs rbx, 0x1122334455667788
.Lpatch_pool_end:
    sub rsp, 8
    mov edi, edi
    mov r12, rsi
    .byte 0xe9, 0, 0, 0, 0
.Lpatch_code_end:
.else
.Lmain:
    lea rbx, [rip + .Lpool]
    sub rsp, 8
    mov edi, edi
    mov r12, rsi
.include "program.s"
.endif

.ifdef PUBLICATION
.include "dir-view-x86_64.s"
.include "prepared_proof.s"
.else
.section .text.seal,"ax",@progbits
.Lseal:
    push rsi
    mov rsi, rdi
    mov rdi, rsp
    call prepared_seal_run
    add rsp, 8
    ret

.section .text.issue,"ax",@progbits
.Lissue:
    xor eax, eax
    jmp .Lstart_child
.Ltest:
    mov eax, 1
.Lstart_child:
    sub rsp, 40
    mov [rsp], rax
    mov [rsp + 8], rdx
    mov [rsp + 16], rcx
    mov [rsp + 24], r8
    mov [rsp + 32], r9
    mov r8, rdi
    mov rdi, rsi
    mov esi, 1030
    mov edx, 3
    mov eax, 72
    syscall
    test rax, rax
    js .Ldup_error
    cmp qword ptr [rsp], 0
    mov [rsp], rax
    mov rsi, r8
    mov rdi, rsp
    jne .Ltest_child
    call prepared_issue_run
    jmp .Lissued
.Ltest_child:
    call prepared_issue_test
.Lissued:
    add rsp, 40
    ret
.Ldup_error:
    neg rax
    mov qword ptr [r8], 1
    mov qword ptr [r8 + 8], 3
    mov [r8 + 16], rax
    xor edx, edx
    add rsp, 40
    ret

.Lopen_fixture:
    xchg rdi, rsi
    jmp prepared_open_fixture

.Ltest_fixture:
    cmp qword ptr [r9 + 8], 4
    jne .Ltf_denied
    push rbx
    sub rsp, 64
    mov rbx, rdi
    mov r10, [r9]
    mov rax, [r10]
    mov [rsp + 8], rax
    mov rax, [r10 + 8]
    mov [rsp + 16], rax
    mov [rsp + 24], rdx
    mov [rsp + 32], rcx
    mov [rsp + 40], r8
    mov rax, [r10 + 16]
    mov [rsp + 48], rax
    mov rax, [r10 + 24]
    mov [rsp + 56], rax
    mov rdi, rsi
    mov esi, 1030
    mov edx, 3
    mov eax, 72
    syscall
    test rax, rax
    js .Ltf_dup_err
    mov [rsp], rax
    mov rdi, rsp
    mov rsi, rbx
    call prepared_issue_test_fixture
    add rsp, 64
    pop rbx
    ret
.Ltf_dup_err:
    neg rax
    mov qword ptr [rbx], 1
    mov qword ptr [rbx + 8], 3
    mov [rbx + 16], rax
    mov qword ptr [rbx + 24], 0
    xor edx, edx
    add rsp, 64
    pop rbx
    ret
.Ltf_denied:
    mov qword ptr [rdi], 1
    mov qword ptr [rdi + 8], 0
    mov qword ptr [rdi + 16], 0
    mov qword ptr [rdi + 24], 0
    xor edx, edx
    ret

.Lopen_installed_file:
    jmp prepared_open_installed_file

.Linstalled_dir_path:
    jmp prepared_installed_dir_path

.Lissue_installed:
    cmp qword ptr [r9 + 8], 5
    jne .Lii_denied
    mov rax, rsi
    shr rax, 32
    cmp eax, 1
    jne .Lii_denied
    mov eax, esi
    cmp eax, 3
    jb .Lii_denied
    push rbx
    sub rsp, 80
    mov rbx, rdi
    mov [rsp + 8], rdx
    mov [rsp + 16], rcx
    mov [rsp + 24], r8
    mov r10, [r9]
    mov rax, [r10]
    mov [rsp + 32], rax
    mov rax, [r10 + 8]
    mov [rsp + 40], rax
    mov rax, [r10 + 16]
    mov [rsp + 48], rax
    mov rax, [r10 + 24]
    mov [rsp + 56], rax
    mov rax, [r10 + 32]
    mov [rsp + 64], rax
    mov edi, esi
    mov esi, 1030
    mov edx, 3
    mov eax, 72
    syscall
    test rax, rax
    js .Lii_dup_err
    mov [rsp], rax
    mov rdi, rsp
    mov rsi, rbx
    call prepared_issue_installed
    add rsp, 80
    pop rbx
    ret
.Lii_dup_err:
    neg rax
    mov qword ptr [rbx], 1
    mov qword ptr [rbx + 8], 3
    mov [rbx + 16], rax
    xor edx, edx
    add rsp, 80
    pop rbx
    ret
.Lii_denied:
    mov qword ptr [rdi], 1
    mov qword ptr [rdi + 8], 0
    mov qword ptr [rdi + 16], 0
    xor edx, edx
    ret

.Lissue_libexec:
    cmp qword ptr [r9 + 8], 4
    jne .Lil_denied
    mov rax, rsi
    shr rax, 32
    cmp eax, 1
    jne .Lil_denied
    mov eax, esi
    cmp eax, 3
    jb .Lil_denied
    push rbx
    sub rsp, 64
    mov rbx, rdi
    mov [rsp + 8], rdx
    mov [rsp + 16], rcx
    mov [rsp + 24], r8
    mov r10, [r9]
    mov rax, [r10]
    mov [rsp + 32], rax
    mov rax, [r10 + 8]
    mov [rsp + 40], rax
    mov rax, [r10 + 16]
    mov [rsp + 48], rax
    mov rax, [r10 + 24]
    mov [rsp + 56], rax
    mov edi, esi
    mov esi, 1030
    mov edx, 3
    mov eax, 72
    syscall
    test rax, rax
    js .Lil_dup_err
    mov [rsp], rax
    mov rdi, rsp
    mov rsi, rbx
    call prepared_issue_libexec
    add rsp, 64
    pop rbx
    ret
.Lil_dup_err:
    neg rax
    mov qword ptr [rbx], 1
    mov qword ptr [rbx + 8], 3
    mov [rbx + 16], rax
    xor edx, edx
    add rsp, 64
    pop rbx
    ret
.Lil_denied:
    mov qword ptr [rdi], 1
    mov qword ptr [rdi + 8], 0
    mov qword ptr [rdi + 16], 0
    xor edx, edx
    ret

.Lopen_readonly_dir:
    xchg rdi, rsi
    jmp prepared_open_readonly_dir

.Lstat_dir:
    jmp prepared_stat_dir

.Lopen_default_store:
    jmp prepared_open_default_store

.Lissue_piped:
    cmp qword ptr [r9 + 8], 2
    jne .Lip_denied
    mov rax, [r8 + 8]
    cmp rax, 67108864
    ja .Lip_denied
    push rbx
    sub rsp, 64
    mov rbx, rdi
    mov r10, [r9]
    mov rax, [r10]
    mov [rsp + 8], rax
    mov rax, [r10 + 8]
    mov [rsp + 16], rax
    mov [rsp + 24], rdx
    mov [rsp + 32], rcx
    mov rax, [r8]
    mov [rsp + 40], rax
    mov rax, [r8 + 8]
    mov [rsp + 48], rax
    mov rdi, rsi
    mov esi, 1030
    mov edx, 3
    mov eax, 72
    syscall
    test rax, rax
    js .Lip_dup_err
    mov [rsp], rax
    mov rdi, rsp
    mov rsi, rbx
    call prepared_issue_piped
    add rsp, 64
    pop rbx
    ret
.Lip_dup_err:
    neg rax
    mov qword ptr [rbx], 1
    mov qword ptr [rbx + 8], 3
    mov [rbx + 16], rax
    mov qword ptr [rbx + 24], 0
    xor edx, edx
    add rsp, 64
    pop rbx
    ret
.Lip_denied:
    mov qword ptr [rdi], 1
    mov qword ptr [rdi + 8], 0
    mov qword ptr [rdi + 16], 0
    mov qword ptr [rdi + 24], 0
    xor edx, edx
    ret

.Lwrite_staged:
    jmp prepared_write_staged

.section .note.GNU-stack,"",@progbits

.section .rodata,"a",@progbits
.Lworkspace:
    .asciz "."
.section .text.output,"ax",@progbits
.Loutput:
    push rdi
    mov r8, rdi
    add r8, 8
    lea rdi, [rip + .Lworkspace]
    mov esi, 1
    xor edx, edx
    mov ecx, 4
    call dir_view_grant
    pop rdi
    mov qword ptr [rdi + 16], 0
    test rax, rax
    jnz .Lview_error
    mov qword ptr [rdi], 0
    xor edx, edx
    ret
.Lview_error:
    mov qword ptr [rdi], 1
    mov qword ptr [rdi + 8], 1
    xor edx, edx
    ret
.Lcreate:
    push rdi
    sub rsp, 16
    mov rcx, rsp
    lea r8, [rsp + 8]
    mov rdi, rsi
    mov rsi, [rdx]
    mov rdx, [rdx + 8]
    call dir_view_create_executable
    pop rcx
    pop r8
    pop rdi
    mov qword ptr [rdi + 16], 0
    mov qword ptr [rdi + 24], 0
    test rax, rax
    jnz .Lcreate_error
    mov qword ptr [rdi], 0
    mov [rdi + 8], rcx
    xor edx, edx
    ret
.Lcreate_error:
    neg rax
    mov qword ptr [rdi], 1
    mov [rdi + 8], r8
    cmp rax, 17
    je .Lcreate_exists
    mov qword ptr [rdi + 16], 4
    mov [rdi + 24], rax
    xor edx, edx
    ret
.Lcreate_exists:
    mov qword ptr [rdi + 16], 2
    xor edx, edx
    ret

.section .text.directory,"ax",@progbits
.Ldescend:
    push rdi
    lea rcx, [rdi + 8]
    mov rdi, rsi
    mov rsi, [rdx]
    mov rdx, [rdx + 8]
    call dir_view_descend
    jmp .Ldirectory_result
.Lrestrict:
    push rdi
    mov rax, rdx
    lea rdx, [rdi + 8]
    mov rdi, rsi
    mov rsi, rax
    call dir_view_restrict
    jmp .Ldirectory_result
.Lreplace:
    push rdi
    mov r9, rcx
    mov rdi, rsi
    mov rsi, [rdx]
    mov rdx, [rdx + 8]
    mov rcx, [r9]
    mov r8, [r9 + 8]
    call dir_view_replace_executable
.Ldirectory_result:
    pop rdi
    mov qword ptr [rdi + 16], 0
    test rax, rax
    jnz .Lview_error
    mov qword ptr [rdi], 0
    xor edx, edx
    ret

.section .bss.generation,"aw",@nobits
.align 8
.equ GEN_LEASE_SLOTS, 8
.equ GEN_LEASE_STRIDE, 48
.Lgen_lease_next:
    .zero 8
.Lgen_leases:
    .zero GEN_LEASE_SLOTS * GEN_LEASE_STRIDE

.section .text.generation_entry,"ax",@progbits
.hidden generation_image
.hidden generation_named
.hidden generation_slot
.hidden generation_compiler
.hidden generation_home
.hidden generation_open
.hidden generation_metadata
.hidden generation_inherit

.Lgen_io_result:
    pop rdi
    xor edx, edx
    mov [rdi + 16], rdx
    test rax, rax
    js .Lgen_io_err
    mov [rdi], rdx
    mov [rdi + 8], rax
    ret
.Lgen_io_err:
    neg rax
    mov qword ptr [rdi], 1
    cmp rax, 2
    je .Lgen_err_not_found
    cmp rax, 1
    je .Lgen_err_denied
    cmp rax, 13
    je .Lgen_err_denied
    cmp rax, 18
    je .Lgen_err_denied
    cmp rax, 20
    je .Lgen_err_denied
    cmp rax, 40
    je .Lgen_err_denied
    cmp rax, 17
    je .Lgen_err_exists
    cmp rax, 9
    je .Lgen_err_closed
    cmp rax, 32
    je .Lgen_err_closed
    cmp rax, 28
    je .Lgen_err_nospace
    mov qword ptr [rdi + 8], 4
    mov [rdi + 16], rax
    ret
.Lgen_err_not_found:
    mov [rdi + 8], rdx
    ret
.Lgen_err_denied:
    mov qword ptr [rdi + 8], 1
    ret
.Lgen_err_exists:
    mov qword ptr [rdi + 8], 2
    ret
.Lgen_err_closed:
    mov qword ptr [rdi + 8], 3
    ret
.Lgen_err_nospace:
    mov qword ptr [rdi + 8], 5
    ret

.Lgen_image:
    push rdi
    mov rax, [rsi]
    mov rdi, [rax]
    mov rsi, [rax + 8]
    call generation_image
    jmp .Lgen_io_result

.Lgen_named:
    push rdi
    mov rdi, rsi
    call generation_named
    jmp .Lgen_io_result

.Lgen_slot:
    mov rax, [rdi]
    cmp qword ptr [rax + 8], 128
    jb .Lgen_short
    sub rsp, 8
    mov rdi, [rax]
    call generation_slot
    add rsp, 8
    mov eax, 128
    xor edx, edx
    ret

.Lgen_compiler:
    mov rax, [rdi]
    cmp qword ptr [rax + 8], 32
    jb .Lgen_short
    sub rsp, 8
    mov rdi, [rax]
    call generation_compiler
    add rsp, 8
    mov eax, 32
    xor edx, edx
    ret
.Lgen_short:
    xor eax, eax
    xor edx, edx
    ret

.Lgen_home:
    push rdi
    mov rdi, rsi
    call generation_home
    jmp .Lgen_io_result

.Lgen_open:
    push rdi
    mov rdi, rsi
    mov rsi, rdx
    call generation_open
    jmp .Lgen_io_result

.Lgen_dir_meta:
    push rdi
    push rbx
    sub rsp, 40
    mov rbx, [rsi]
    cmp qword ptr [rbx + 8], 3
    jb .Lgen_meta_denied
    mov rdi, rdx
    mov rsi, rsp
    call generation_metadata
    test rax, rax
    jnz .Lgen_dir_meta_done
    mov rdx, [rbx]
    mov rcx, [rsp]
    mov [rdx], rcx
    mov rcx, [rsp + 8]
    mov [rdx + 8], rcx
    mov rcx, [rsp + 16]
    mov [rdx + 16], rcx
.Lgen_dir_meta_done:
    add rsp, 40
    pop rbx
    jmp .Lgen_io_result
.Lgen_meta_denied:
    mov rax, -13
    jmp .Lgen_dir_meta_done

.Lgen_file_meta:
    push rdi
    push rbx
    push r12
    sub rsp, 48
    mov r12, [rsi]
    mov rbx, [rdx]
    cmp qword ptr [rbx + 8], 3
    jb .Lgen_file_meta_denied
    mov rdi, r12
    mov rsi, rsp
    call generation_metadata
    test rax, rax
    jnz .Lgen_file_meta_done
    mov rdx, [rbx]
    mov rcx, [rsp]
    mov [rdx], rcx
    mov rcx, [rsp + 8]
    mov [rdx + 8], rcx
    mov rcx, [rsp + 16]
    mov [rdx + 16], rcx
    lea r8, [rip + .Lgen_leases]
    xor ecx, ecx
.Lgen_find_slot:
    cmp [r8], r12
    je .Lgen_store_slot
    add r8, GEN_LEASE_STRIDE
    inc ecx
    cmp ecx, GEN_LEASE_SLOTS
    jb .Lgen_find_slot
    mov rax, [rip + .Lgen_lease_next]
    mov rcx, rax
    inc rax
    and eax, GEN_LEASE_SLOTS - 1
    mov [rip + .Lgen_lease_next], rax
    imul rcx, rcx, GEN_LEASE_STRIDE
    lea r8, [rip + .Lgen_leases]
    add r8, rcx
.Lgen_store_slot:
    mov [r8], r12
    mov rcx, [rsp]
    mov [r8 + 8], rcx
    mov rcx, [rsp + 8]
    mov [r8 + 16], rcx
    mov rcx, [rsp + 16]
    mov [r8 + 24], rcx
    mov rcx, [rsp + 24]
    mov [r8 + 32], rcx
    mov rcx, [rsp + 32]
    mov [r8 + 40], rcx
    xor eax, eax
.Lgen_file_meta_done:
    add rsp, 48
    pop r12
    pop rbx
    jmp .Lgen_io_result
.Lgen_file_meta_denied:
    mov rax, -13
    jmp .Lgen_file_meta_done

.Lgen_inherit:
    push rdi
    push rbx
    sub rsp, 8
    mov rax, [rsi]
    test rax, rax
    jz .Lgen_inherit_denied
    lea rbx, [rip + .Lgen_leases]
    xor ecx, ecx
.Lgen_inherit_scan:
    cmp [rbx], rax
    je .Lgen_inherit_found
    add rbx, GEN_LEASE_STRIDE
    inc ecx
    cmp ecx, GEN_LEASE_SLOTS
    jb .Lgen_inherit_scan
.Lgen_inherit_denied:
    mov rax, -13
    add rsp, 8
    pop rbx
    jmp .Lgen_io_result
.Lgen_inherit_found:
    mov rdi, rax
    mov rsi, rbx
    call generation_inherit
    mov qword ptr [rbx], 0
    mov qword ptr [rbx + 8], 0
    mov qword ptr [rbx + 16], 0
    mov qword ptr [rbx + 24], 0
    mov qword ptr [rbx + 32], 0
    mov qword ptr [rbx + 40], 0
    add rsp, 8
    pop rbx
    jmp .Lgen_io_result

.ifdef LAUNCHER_SHELL
.section .rodata.compiler_identity,"a",@progbits
.globl generation_compiler_identity
.hidden generation_compiler_identity
generation_compiler_identity:
    .zero 32

.section .rodata.hirsel_launcher_abi,"a",@progbits
.align 8
.globl hirsel_launcher_abi
hirsel_launcher_abi:
    .ascii "HIRSEL_LSH_ABI01"
    .quad 1
    .quad 31
    .quad .Lpatch_pool_end - 8
    .quad .Lpatch_code_end - 4
    .quad generation_compiler_identity
    .quad .Lseal
    .quad .Lissue
    .quad .Ltest
    .quad prepared_time
    .quad .Loutput
    .quad .Lopen_fixture
    .quad .Ltest_fixture
    .quad .Lopen_installed_file
    .quad .Linstalled_dir_path
    .quad .Lissue_installed
    .quad .Lissue_libexec
    .quad prepared_parallelism
    .quad prepared_poll_ready
    .quad .Lopen_readonly_dir
    .quad .Lstat_dir
    .quad .Lopen_default_store
    .quad .Lissue_piped
    .quad .Lwrite_staged
    .quad .Lcreate
    .quad .Lrestrict
    .quad .Ldescend
    .quad .Lreplace
    .quad .Lgen_image
    .quad .Lgen_named
    .quad .Lgen_slot
    .quad .Lgen_compiler
    .quad .Lgen_home
    .quad .Lgen_open
    .quad .Lgen_dir_meta
    .quad .Lgen_file_meta
    .quad .Lgen_inherit
.endif
.endif
