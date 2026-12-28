#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct str { char *data; uint64_t len; };

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 1;
    for (uint64_t k = 0; k < n; k++) {
        uint64_t seed = sum, used = 1024 * sizeof(struct str);
        struct str *xs = malloc(used);
        for (uint64_t i = 0; i < 1024; i++) {
            uint64_t len = 5 + ((seed ^ i) & 15);
            used += len;
            if (used > 1048576) return 3;
            xs[i] = (struct str){malloc(len), len};
            memcpy(xs[i].data, "abcdefghijklmnopqrstuvwxyz", len);
        }
        for (uint64_t i = 0; i < 1024; i++) sum = sum * 31 + xs[i].len;
        for (uint64_t i = 0; i < 1024; i++) free(xs[i].data);
        free(xs);
    }
    printf("%lu\n", sum);
}
