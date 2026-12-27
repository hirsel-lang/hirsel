root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))

.PHONY: check
check: peer hirsel
	./hirsel check | cmp - $(root)expected.txt
	./peer check | cmp - $(root)expected.txt

peer: $(root)peer.c
	gcc -O3 -DNDEBUG -march=x86-64-v3 -std=c17 -Wall -Wextra -Werror $< -o $@
