# The x86-64 Linux Direct target shell's startup object.
#
# The pinned link kit links this object with the base Core runtime archive
# into a PIE shell: crt startup, the glibc loader contract, the runtime, and
# the reservations below. A standalone Direct layout appends its own load
# segments and patches only the declared fields; it writes no other byte.
# hirsel_rt_host::native_kit::shell::image::read_shell_image derives the shell's
# TargetShellDescriptor from the linked bytes and refuses a shell whose
# fields carry anything but these initial contents.

# The patchable entry field. Until a layout patches its jump to the
# application entry, the shell refuses to start with HIRSEL_CORE_NOT_STARTED.
	.section .hirsel_host_entry,"axR",@progbits
	.p2align 4
	.globl main
	.type main,@function
main:
	movl $103, %eax
	ret
	.fill 10, 1, 0xcc
	.size main, 16

# The application's writable data reservation, zero until a layout fills it.
# The layout script places it directly after the shell's RELRO.
	.section .hirsel_atom_data,"awR",@progbits
	.p2align 12
	.zero 65536

# The base shell keeps its original surface when assembled on its own.
# The live task build supplies both tables from runtime/hirsel-direct-shells/shell-abi.txt instead.
	.ifndef HIRSEL_TASKS
# The runtime surface the shell exports: one pointer per name in
# .hirsel_host_names, in the same sorted order.
	.section .data.rel.ro.hirsel_host_imports,"awR",@progbits
	.p2align 3
__hirsel_atom_host_imports:
	.quad hirsel_core_main_error
	.quad hirsel_core_os_run_output_streams
	.quad hirsel_core_os_run_without_digest
	.size __hirsel_atom_host_imports, 24

	.section .hirsel_host_names,"R",@progbits
	.ascii "hirsel_core_main_error\0hirsel_core_os_run_output_streams\0hirsel_core_os_run_without_digest"
	.endif

	.section .note.GNU-stack,"",@progbits
