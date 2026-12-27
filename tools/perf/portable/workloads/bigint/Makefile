CC = gcc
CFLAGS = -O3 -DNDEBUG -march=x86-64-v3
.PHONY: $(OUT)
$(OUT):
	$(CC) $(CFLAGS) -Ithird_party/libtommath peer/main.c third_party/libtommath/*.c -o $(OUT)
