#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), hash = 7;
    unsigned char data[96]; for (size_t i = 0; i < 96; ++i) data[i] = 'a';
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t stop = (i * 17 + hash) & 95, at = 0;
        while (at < 96) {
            unsigned char b = data[at];
            if (at == stop) break;
            if (b == '/' || b == '?' || b == '#') break;
            ++at;
        }
        hash = (hash ^ at) * 1000003;
    }
    printf("%llu\n", (unsigned long long)hash);
}
