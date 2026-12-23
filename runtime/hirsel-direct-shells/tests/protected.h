// The op 254 records of README.md.
#pragma once
#include "tls_api.h"

typedef struct { uint8_t *data; Word len, cap; } View;
typedef uint8_t (*Kernel)(const View *);
typedef struct { uint8_t layout[32]; Word len; const char *role; uint32_t role_len, issuer, mode, zero; } Input;
typedef struct { uint8_t layout[32]; Word at, len; const char *rights; uint32_t rights_len, zero; Word parents; } Output;
typedef struct {
    uint32_t version, record, inputs, outputs, updated, zero;
    Word witness, scratch, disclosed, stage, steps, per, block;
    uint8_t contract[32], implementation[32];
    Kernel entry;
    const Input *input;
    const Output *output;
    const Word *variants;
    Word variant_count;
} Row;
typedef struct { Word count; const Row *rows; } Table;
typedef struct { const void *a; Word a_len; const void *b; Word b_len, n; const char *uses; Word uses_len, random; } Operands;
_Static_assert(sizeof(Row) == 184 && sizeof(Input) == 64 && sizeof(Output) == 72 && sizeof(Operands) == 64, "layout");

#define ANY UINT64_MAX
#define NONE UINT32_MAX
#define ACCESS "d0ccaa295eb6e351ac0401d5cab7d727883e7c69d9bee2e264e603f5ac130568"
#define REFRESH "eca2d4acad9a94bf205d4f7c7985011e03e93856148511781bc53980b7264587"
#define SOURCE "2b39f857cb970253a5f08d0a2ff39d4d2af664944dfa5f94adaea681f3584fd8"

static void hex(uint8_t *out, const char *text) {
    for (int i = 0; i < 32; i++) assert(sscanf(text + 2 * i, "%2hhx", out + i) == 1);
}
