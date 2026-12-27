CC ?= cc
CFLAGS ?= -O3 -DNDEBUG -march=x86-64-v3
all:
	$(CC) $(CFLAGS) -Ithird_party/libtommath peer-src/main.c third_party/libtommath/*.c -o peer
