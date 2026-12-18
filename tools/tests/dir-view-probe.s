.set DIR_VIEW_TEST_HOOK, 1
.include "dir-view-x86_64.s"
.include "linux-x86_64.s"
.include "prepared_proof.s"
.section .text.probe,"ax",@progbits
.macro wrap name, routine
.globl \name
\name:
    push rbx
    push r15
    sub rsp, 8
    call \routine
    add rsp, 8
    pop r15
    pop rbx
    ret
.endm
wrap probe_dir_grant, .text.dir_grant
wrap probe_dir_open, .text.dir_open
wrap probe_file_read, .text.file_read
wrap probe_file_write, .text.file_write
wrap probe_file_close, .text.file_close
wrap probe_proof_root, .Lproof_root
wrap probe_proof_dir, .Lproof_dir
wrap probe_proof_regular, .Lproof_regular
