#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint32_t tag, at; } Json;
static int is_true(const Json *v) { return v->tag == 2; }
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), len = (uint64_t)argc * 4, sum = 0;
    Json *items = calloc(len, sizeof(Json));
    items[0] = items[4] = items[7] = (Json){2, 0}; items[1].tag = 1;
    items[2].tag = 3; items[5].tag = 4; items[6].tag = 5;
    for (uint64_t i = 0; i < n; i++) {
        __asm__ volatile("" ::: "memory");
        for (uint64_t j = 0; j < len; j++) {
            sum *= 31;
            if (is_true(&items[j])) sum++;
        }
    }
    printf("%lu\n", sum);
}
