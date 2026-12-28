#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t tag, len; union { uint64_t n; char *s; } u; } Val;
static uint64_t val_num(Val v) { return v.tag == 1 ? v.u.n : v.tag == 2 ? v.len : 0; }
static void drop_val(Val v) { if (v.tag == 2) free(v.u.s); }

int main(int argc, char **argv) {
    (void)argc;
    uint64_t n = strtoull(argv[1], 0, 10);
    Val *slots = malloc(17 * sizeof(Val));
    slots[0] = (Val){2, 4, {.s = strdup("seed")}};
    for (uint64_t i = 1; i < 17; i++) slots[i] = (Val){1, 0, {.n = i * 7 + 3}};
    for (uint64_t i = 0; i < n; i++) {
        uint64_t idx = 1 + (i & 15);
        Val old = slots[idx];
        uint64_t x = val_num(old) * 31 + i;
        drop_val(old);
        slots[idx] = (Val){1, 0, {.n = x}};
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < 17; i++) { sum = sum * 31 + val_num(slots[i]); drop_val(slots[i]); }
    free(slots);
    printf("%llu\n", (unsigned long long)sum);
}
