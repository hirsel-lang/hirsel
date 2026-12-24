	.intel_syntax noprefix
	.text
	mov eax, edi
	and esi, 0x7fffffff
	and edx, 0x7fffffff
	add esi, edx
	imul rax, rsi
	xor edx, edx
	ret
