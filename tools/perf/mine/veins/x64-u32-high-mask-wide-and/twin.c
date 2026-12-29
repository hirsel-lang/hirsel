#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t a = 0xff112233u, b = 0xee445566u;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t step = (uint32_t)i;
        a = ((a & 0xff00ff00u) + step) & 0xff00ff00u ^ (a & 0xff000000u) ^ step;
        b = ((b & 0xff00ff00u) + step) & 0xff00ff00u ^ (b & 0xff000000u) ^ step;
    }
    printf("%lu\n", (unsigned long)((uint64_t)a + (uint64_t)b));
}
