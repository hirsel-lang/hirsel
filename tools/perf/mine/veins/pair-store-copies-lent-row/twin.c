// Workloads: scrapchain. The scan reads the row in place, so keeping a pair of its words copies nothing.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint32_t some, cells[1024], at; } Row;
typedef struct { uint32_t some, x, z; } Pair;

__attribute__((noinline)) static uint32_t seek(Row *rows, uint64_t n) {
    Pair to = {0};
    for (uint64_t i = 0; i < n; i++) {
        const Row *o = &rows[i % 8];
        if (o->some) to = (Pair){1, o->at, o->cells[i % 1024]};
    }
    return to.some ? to.x * 100 + to.z : 0;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10);
    Row *rows = calloc(8, sizeof *rows);
    for (uint32_t i = 0; i < 8; i++) {
        rows[i].some = 1, rows[i].at = i + 1;
        for (int j = 0; j < 1024; j++) rows[i].cells[j] = i + 3;
    }
    printf("%u\n", seek(rows, n));
    free(rows);
}
