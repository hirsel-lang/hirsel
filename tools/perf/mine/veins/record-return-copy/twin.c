#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t count, values[47]; } Record;

static Record refresh(const Record *previous, uint64_t delta) {
    Record m = *previous;
    if (m.count == 0) return m;
    for (uint64_t i = 0; i < m.count; i++) m.values[i] += delta;
    return m;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Record row = {0};
    uint64_t total = 0;
    for (uint64_t i = 0; i < n; i++) {
        row.count = i % 48;
        row.values[i % 47] = i;
        Record changed = refresh(&row, i);
        total = total * 31 + changed.values[i % 47];
    }
    printf("%llu\n", (unsigned long long)total);
}
