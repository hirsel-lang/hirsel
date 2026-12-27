#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { int present; uint32_t row[79]; } Slot;
typedef struct { Slot slots[8]; uint32_t word; } State;

static void visit(State *s, uint64_t n) {
    for (uint64_t i = 0; i < n; i++) {
        Slot *slot = &s->slots[i % 8];
        if (slot->present)
            s->word = ((s->word << 3) | (s->word >> 29)) ^ slot->row[i % 79];
    }
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    State s = {.word = 17};
    for (uint32_t i = 0; i < 8; i++) {
        s.slots[i].present = 1;
        for (int j = 0; j < 79; j++) s.slots[i].row[j] = i;
    }
    visit(&s, n);
    printf("%u\n", s.word);
}
