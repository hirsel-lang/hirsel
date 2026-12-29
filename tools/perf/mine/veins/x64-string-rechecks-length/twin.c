#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { const char *data; size_t len; } Name;
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), acc = 17;
    Name names[] = {{"r",1}, {"id",2}, {"t",1}, {"s",1}, {"si",2}, {"r",1}, {"t",1}, {"s",1}};
    for (uint64_t i = 0; i < n; ++i) {
        Name a = names[i & 7], b = names[(acc >> 8) & 7];
        int equal = a.len == b.len && memcmp(a.data, b.data, a.len) == 0;
        acc = acc * 31 + (equal ^ i);
    }
    printf("%llu\n", (unsigned long long)acc);
}
