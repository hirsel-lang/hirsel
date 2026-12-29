#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

static void flush(uint64_t *used, const uint8_t *stage, uint64_t *hash) {
    if (*used > 2048) abort();
    for (uint64_t j = 0; j < *used; ++j) {
        *hash = *hash * 31 + stage[j];
    }
    *used = 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), used = 0, hash = 7;
    uint8_t stage[2048] = {0};
    for (uint64_t i = 0; i < n; ++i) {
        if (used >= 2048) flush(&used, stage, &hash);
        if (used >= 2048) abort();
        stage[used] = (uint8_t)i;
        ++used;
    }
    flush(&used, stage, &hash);
    printf("%" PRIu64 "\n", hash);
}
