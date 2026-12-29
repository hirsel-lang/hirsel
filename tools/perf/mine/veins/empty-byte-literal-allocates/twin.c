#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

struct bytes { uint8_t *data; uint64_t len, cap; };
struct message { uint64_t sequence; struct bytes payload; };

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t total = 0x9e3779b97f4a7c15ULL;
    for (uint64_t i = 0; i < n; ++i) {
        struct message row = {total ^ i, {0}};
        total = ((row.sequence << 13) | (row.sequence >> 51)) + row.payload.len;
        free(row.payload.data);
    }
    printf("%llu\n", (unsigned long long)total);
}
