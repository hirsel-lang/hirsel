	.intel_syntax noprefix
	.text
	mov rcx, qword ptr [rdi + 8]
	mov rdi, qword ptr [rdi]
	xor eax, eax
.Lloop:
	cmp rax, rcx
	je .Ldone
	cmp byte ptr [rdi + rax], sil
	je .Ldone
	lea rax, [rax + 1]
	jne .Lloop
.Ldone:
	xor edx, edx
	ret
