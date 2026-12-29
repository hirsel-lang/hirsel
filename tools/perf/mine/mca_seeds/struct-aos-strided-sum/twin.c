#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t id; uint32_t weight; uint32_t score; uint64_t flags; } Item;

__attribute__((noinline)) static uint64_t kernel(const Item *items, uint64_t len, uint64_t reps) {
    uint64_t sum = 0;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            sum += (uint64_t)items[i].weight * (uint64_t)items[i].score;
        }
    }
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    Item items[256];
    for (uint64_t i = 0; i < 256; i++) {
        items[i] = (Item){ i, (uint32_t)(i * 3 + 1), (uint32_t)(i * 7 + 5), i & 15 };
    }
    printf("%llu\n", (unsigned long long)kernel(items, 256, n));
}
