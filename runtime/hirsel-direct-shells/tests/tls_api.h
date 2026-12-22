#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { void *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, void *, uint8_t, Word);
extern Outcome hirsel_core_host_connect(Word, Word, uint8_t, Word, Word, uint16_t, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern void hirsel_core_socket_drop(Word, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern Outcome hirsel_core_provide_net(Word, Word, Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern Outcome hirsel_core_call_word(Word, Word, Word, Word);
extern Outcome hirsel_core_call_payload(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_fill(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);

extern Outcome hirsel_core_secret_seal(Word, Buffer *, Buffer *, Word);
extern void hirsel_core_secret_drop(Word, Word);

// Reads verified_name on a write half, and checks that the read half has none.
static inline void named(Word ctx, Word write, const char *name) {
    Buffer b = {0};
    Word args[] = {write, (Word)&b}, read[] = {write - 1, (Word)&b};
    assert(hirsel_core_host_io(ctx, 224, 0, read, 6, 0).error == 1 && !b.data);
    Outcome r = hirsel_core_host_io(ctx, 224, 0, args, 6, 0);
    assert(!r.status && !r.error && r.value == (Word)&b && r.written == b.len);
    assert(b.len == strlen(name) && !b.cap && !memcmp(b.data, name, b.len));
}
