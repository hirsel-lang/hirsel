	.intel_syntax noprefix
	.text
	lea rsi, [rdi - 1]
	xor rdi, rsi
	xor eax, eax
	xor edx, edx
	cmp rsi, rdi
	setb al
	ret
