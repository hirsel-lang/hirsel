#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

struct vec { uint32_t *data; uint64_t len, cap; };

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    struct vec *lists = malloc(2 * sizeof *lists);
    for (uint32_t k = 0; k < 2; k++) {
        lists[k] = (struct vec){malloc(8), 2, 2};
        lists[k].data[0] = 2 * k + 1;
    }
    uint32_t x = 0;
    for (uint64_t i = 0; i < n; i++) {
        struct vec ws = lists[i & 1];
        lists[i & 1] = (struct vec){0, 0, 0};
        if (ws.len == 0) abort();
        ws.data[0] ^= x;
        x = ws.data[0] ^ (uint32_t)i;
        free(lists[i & 1].data);
        lists[i & 1] = ws;
    }
    printf("%u\n", x);
}
