#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word *, uint8_t *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { const char *ptr; Word size, room; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_secret_hmac_sha256(Word, Word, Buffer *, void *, Word);

static int unused;
static uint8_t probe(Word ctx, Word *cfg, uint8_t *out) {
    static const uint8_t expected[2][32] = {
        {0x0d,0xc7,0x2e,0xed,0xa5,0x45,0xd1,0x00,0xc3,0x58,0x6a,0xaa,0xbc,0xd1,0x7e,0x65,
         0x9b,0x6b,0x92,0xaa,0xb5,0xd5,0x96,0xad,0x48,0x48,0x52,0x96,0x54,0xd0,0x6e,0x10},
        {0xdc,0xd7,0xae,0x43,0xbf,0x69,0xb4,0x8c,0x8b,0xa1,0x8f,0xe9,0x07,0x60,0xc3,0x0b,
         0x2e,0xb0,0x33,0x9c,0x39,0x6c,0xdc,0xf9,0x16,0x42,0x5c,0x3f,0x86,0xfb,0xab,0x21}
    };
    assert(write(1, "entered", 7) == 7);
    assert(!getenv("HIRSEL_RECORD_MODE") && !getenv("HIRSEL_RECORD_KEY"));
    const Word *grants = (const Word *)cfg[3];
    assert(cfg[4] == 3 && grants[1] == 3);
    if (!unused) {
        Buffer message = {"fixture", 7, 0};
        for (int i = 0; i < 2; i++) {
            uint8_t mac[32] = {0}, unchanged[32] = {0};
            Outcome r = hirsel_core_secret_hmac_sha256(ctx, grants[2*i], &message, mac, 0);
            if (r.error) {
                assert(r.error == 1 && !r.status && !r.written && !memcmp(mac, unchanged, sizeof mac));
                assert(write(1, ":denied", 7) == 7);
            } else {
                assert(!r.status && !memcmp(mac, expected[i], sizeof mac));
            }
        }
    }
    out[0] = 2;
    out[1] = 8;
    return 0;
}

#define SPAN(text) (Word)(text), sizeof(text) - 1
int main(int argc, char **argv) {
    assert(argc == 2 || argc == 3);
    unused = argc == 3;
    Word stack[] = {1, (Word)argv[1], 0};
    Word held = (Word)stack;
    Word descriptor[32] = {0x3633303043455248UL, (Word)&held, [10] = 0x746572636573UL};
    Word names[] = {SPAN("first"), SPAN("time"), SPAN("second")};
    Word params[] = {11, 0, 2, 0, 11, 0};
    Word secrets[] = {
        SPAN("first"), SPAN("file:fixture.secret"), SPAN("mac"),
        SPAN("second"), SPAN("env:TAPE_FIXTURE"), SPAN("mac"),
    };
    Word input[40] = {
        67108864,
        [5] = (1UL << 58) | 4,
        [6] = 1UL | (2UL << 32),
        [7] = (Word)params, [8] = 3,
        [11] = SPAN("x86_64-unknown-linux-gnu"),
        [16] = (Word)secrets, [17] = 2,
        [39] = (Word)descriptor,
    };
    return hirsel_core_os_run(input, (Word)names, probe);
}
