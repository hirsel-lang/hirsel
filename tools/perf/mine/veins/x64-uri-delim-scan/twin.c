#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), hash = n ^ 7;
    const unsigned char delimiters[] = {'/', '?', '#'};
    unsigned char data[96]; for (size_t i = 0; i < 96; ++i) data[i] = 'a';
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t stop = 64 + (i & 31), pos = 32 + ((hash >> 32) & 63), at = 0;
        data[pos] = delimiters[i % 3];
        while (at < 96) {
            unsigned char b = data[at];
            if (at == stop) break;
            if (b == '/' || b == '?' || b == '#') break;
            ++at;
        }
        data[pos] = 'a';
        hash = (hash ^ at) * 1000003;
    }
    printf("%llu\n", (unsigned long long)hash);
}
