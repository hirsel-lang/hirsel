#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <ucontext.h>

typedef uintptr_t Word;
typedef struct { const char *name; size_t len; } Name;
typedef struct { Word size; uint8_t digest[32], key[32], raw[262144]; } Frame;
extern Word hirsel_pack_open_pool(Name);
extern long hirsel_core_pool_admit(Word, const void *, size_t, const void *, void *);
extern long hirsel_core_pool_evict(Word, const void *);
extern uint8_t hirsel_core_code_load(Word, const void *, const void *, const void *, uint8_t, Word *, Word *, void *);
extern void hirsel_core_code_drop(Word);
extern Word hirsel_core_pool_pin_pc(Word, void *, Word *);
extern void hirsel_core_pool_unpin(Word);
// A pool's words: next, name length, images, resolver, installed bytes, retired bytes.
enum { POOL_INSTALLED = 4, POOL_LIMIT = 64 << 20 };
// The registry's own lock and head, then the generation directory's lock and head.
extern volatile Word registry[4];
void hirsel_data_decode_component(void *call, void *out) { (void)call; (void)out; assert(0); }

static Word pool, pins[1 << 16];
static unsigned held;
static Frame frame, next;

static Word admit(void) {
    static const uint8_t member[32] = {4}, signature[32] = {5};
    uint8_t key[32];
    Word handle = 0;
    long rc = hirsel_core_pool_admit(pool, frame.raw, frame.size, frame.digest, key);
    if (rc) fprintf(stderr, "pool admission returned %ld with %u pins held\n", rc, held);
    assert(!rc);
    assert(!memcmp(key, frame.key, 32));
    assert(!hirsel_core_code_load(pool, key, member, signature, 0, &handle, NULL, NULL) && handle);
    Word entry = handle + *(Word *)handle;
    hirsel_core_code_drop(handle);
    return entry;
}

static bool pin(Word pc) {
    uint8_t digest[32];
    Word offset, p = hirsel_core_pool_pin_pc(pc, digest, &offset);
    if (p) pins[held++] = p;
    return p;
}

static volatile sig_atomic_t locked, windows;
static volatile Word wanted;

// After every instruction of an eviction: the first time it lets go of the directory,
// another holder of this code pins it.
static void stepped(int signal, siginfo_t *info, void *context) {
    (void)signal;
    (void)info;
    if (registry[2]) locked = 1;
    else if (locked) {
        ++windows;
        pin(wanted);
        ((ucontext_t *)context)->uc_mcontext.gregs[REG_EFL] &= ~0x100L;
    }
}

static long evict_stepped(Word pc) {
    wanted = pc;
    locked = windows = 0;
    __asm__ volatile("pushfq; orq $0x100, (%%rsp); popfq" ::: "cc", "memory");
    long rc = hirsel_core_pool_evict(pool, frame.key);
    __asm__ volatile("pushfq; andq $~0x100, (%%rsp); popfq" ::: "cc", "memory");
    return rc;
}

// Pins and evicts until the pool refuses to keep more, and returns how many it keeps.
static unsigned fill(void) {
    long rc;
    do {
        assert(pin(admit()) && held < sizeof pins / sizeof *pins);
        rc = hirsel_core_pool_evict(pool, frame.key);
        assert(!rc || rc == -ENOMEM);
    } while (!rc);
    hirsel_core_pool_unpin(pins[--held]);
    return held;
}

static uint8_t load(const Frame *f, Word *handle) {
    static const uint8_t member[32] = {4}, signature[32] = {5};
    *handle = 0;
    return hirsel_core_code_load(pool, f->key, member, signature, 0, handle, NULL, NULL);
}

// The pool is one byte too full for `next` beside `frame`. Only an image that was loaded and
// that nothing names makes way.
static void reclaim(void) {
    uint8_t key[32];
    Word handle, *installed = (Word *)pool + POOL_INSTALLED;
    assert(!hirsel_core_pool_admit(pool, next.raw, next.size, next.digest, key));
    Word incoming = *installed;
    assert(incoming && !hirsel_core_pool_evict(pool, next.key) && !*installed);
    assert(!hirsel_core_pool_admit(pool, frame.raw, frame.size, frame.digest, key));
    Word others = POOL_LIMIT - incoming - *installed + 1;
    *installed += others;
    assert(hirsel_core_pool_admit(pool, next.raw, next.size, next.digest, key) == -ENOMEM);
    assert(!load(&frame, &handle) && handle);
    assert(hirsel_core_pool_admit(pool, next.raw, next.size, next.digest, key) == -ENOMEM);
    hirsel_core_code_drop(handle);
    *installed += POOL_LIMIT;
    assert(hirsel_core_pool_admit(pool, next.raw, next.size, next.digest, key) == -ENOMEM);
    assert(!load(&frame, &handle) && handle);
    hirsel_core_code_drop(handle);
    *installed -= POOL_LIMIT;
    assert(!hirsel_core_pool_admit(pool, next.raw, next.size, next.digest, key));
    assert(*installed == others + incoming);
    assert(load(&frame, &handle) == 1 && !handle);
    assert(!load(&next, &handle) && handle);
    hirsel_core_code_drop(handle);
}

int main(void) {
    struct sigaction action = {.sa_sigaction = stepped, .sa_flags = SA_SIGINFO};
    assert(!sigaction(SIGTRAP, &action, NULL));
    pool = hirsel_pack_open_pool((Name){"retire", 6});
    assert(pool && fread(&frame, 1, 72, stdin) == 72 && frame.size <= sizeof frame.raw);
    assert(fread(frame.raw, 1, frame.size, stdin) == frame.size);

    // Pinned code keeps its mapping after eviction, up to the pool's bound.
    unsigned bound = fill();
    assert(bound > 1);

    // One place is free. A pin that arrives while eviction runs takes it or finds no code.
    hirsel_core_pool_unpin(pins[--held]);
    assert(!evict_stepped(admit()) && windows == 1);
    unsigned kept = fill();
    if (kept != bound) fprintf(stderr, "%u evicted generations stay mapped, bound %u\n", kept, bound);
    assert(kept == bound);
    while (held) hirsel_core_pool_unpin(pins[--held]);
    Word pc = admit();
    assert(!hirsel_core_pool_evict(pool, frame.key) && !pin(pc));
    assert(fread(&next, 1, 72, stdin) == 72 && next.size <= sizeof next.raw);
    assert(fread(next.raw, 1, next.size, stdin) == next.size);
    reclaim();
    puts("Pool retirement counts every pinned generation, and admission reclaims only idle ones");
}
