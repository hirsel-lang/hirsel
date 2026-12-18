# The private Direct host lends one of these identities as the environment
# of the scoped inspector. Only the untaped descriptor owner can supply the
# live identity. No guest parameter, table key or numeric mode selects it.
.intel_syntax noprefix
.section .rodata.git_direct,"a",@progbits
.macro scope name
.globl \name
.hidden \name
.type \name,@object
\name: .byte 0
.size \name, 1
.endm
scope git_direct_live
scope git_direct_record
scope git_direct_replay

.section .text.git_direct_query,"ax",@progbits
.globl git_direct_query
.hidden git_direct_query
.hidden git_credential_metadata
.type git_direct_query,@function
git_direct_query:
    # rdi = borrowed file word, rsi = private facts, rdx = host environment.
    lea rax, [rip + git_direct_live]
    cmp rdx, rax
    je .Llive
    lea rax, [rip + git_direct_record]
    cmp rdx, rax
    je .Lrecord
    lea rax, [rip + git_direct_replay]
    cmp rdx, rax
    je .Lreplay
    xor edx, edx
    jmp .Lquery
.Llive:
    mov edx, 1
    jmp .Lquery
.Lrecord:
    mov edx, 2
    jmp .Lquery
.Lreplay:
    mov edx, 3
.Lquery:
    sub rsp, 8
    call git_credential_metadata
    add rsp, 8
    xor edx, edx                  # errno is a value, never Direct propagation
    ret
.size git_direct_query, .-git_direct_query
.section .note.GNU-stack,"",@progbits
