#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#ifdef __x86_64__
#include "held.c"
#endif

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, uint8_t *);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
extern uint8_t hirsel_core_os_run_with_sources(Word *, Word, Word, Entry);
extern uint8_t hirsel_core_os_run_with_units(Word *, Word, Word, Entry, bool);
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Allocation hirsel_core_alloc(Word, Word, Word, Word, Word, bool, uint8_t);
extern Allocation hirsel_core_alloc_private_bytes(Word, Word, Word, bool);
extern Word hirsel_core_context_new(Word);
extern void hirsel_core_context_free(Word);
extern void hirsel_core_task_bind(Word);
extern void hirsel_core_refunds_drain(Word);
extern void hirsel_core_free(Word, Word);
extern Word hirsel_core_region_open(Word);
extern Allocation hirsel_core_region_alloc(Word, Word, Word, Word, Word, bool);
extern void hirsel_core_region_lower_charge(Word, Word, Word, Word);
extern void hirsel_core_region_close(Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern uint8_t hirsel_core_check_cancel(Word, Word);
extern void hirsel_core_memory_checkpoint(const char *, Word);
extern void hirsel_core_memory_point(const char *, Word, Word);
extern void hirsel_core_memory_cache(const char *, Word, Word, Word, Word);
extern const char *hirsel_core_memory_report(Word *);
extern uint8_t hirsel_core_write_memory_report(const char *);
extern Word hirsel_core_peak_charge(void);

static Word checks, matches, rounds;
static bool worker;
static atomic_bool published;
static const Word bound = 33554432;

static Word allocate(Word ctx, Word n) {
    Allocation a = hirsel_core_alloc(ctx, 0, n, 8, n, false, 0);
    assert(a.ptr);
    return a.ptr;
}

static uint8_t child(Word ctx, Word *result, Word *count) {
    *result = allocate(ctx, 64);
    for (Word i = 0; i < *count; i++) assert(!hirsel_core_check_cancel(ctx, 1));
    return 0;
}

static uint8_t unit_child(Word ctx, Word *result, Word *count) {
    while (!atomic_load(&published)) {}
    return child(ctx, result, count);
}

static void launch(Word ctx, Word budget, Word count) {
    Value word = {8, 8, 8, 0};
    Word task;
    if (worker && budget == bound) {
        Unit unit = {.bridge = unit_child, .layout = {word, word}, .input = {8}, .output = {8}};
        atomic_store(&published, false);
        UnitSpawn s = hirsel_core_spawn_unit(ctx, 0, budget, &count, &unit, 2);
        assert(s.task && !s.status);
        task = s.task;
        atomic_store(&published, true);
    } else {
        Spawn s = hirsel_core_spawn(ctx, 0, budget, &count, child, (Layout){word, word}, 2);
        assert(s.task && !s.status);
        task = s.task;
    }
    Word ptr = 0;
    Join j = hirsel_core_join(ctx, task, &ptr, 3);
    assert(!j.kind && !j.status && ptr);
    hirsel_core_free(ptr, 64);
}

static uint8_t regions(Word ctx, Word config, uint8_t *out) {
    assert(config && out);
    Word r = hirsel_core_region_open(ctx);
    Word first = hirsel_core_region_alloc(ctx, r, 17, 8, 24, false).ptr;
    assert(first && hirsel_core_region_alloc(ctx, r, 17, 8, 24, false).ptr == first + 24);
    assert(hirsel_core_region_alloc(ctx, r, 16, 8, 16, false).ptr == first + 48);
    assert(hirsel_core_region_alloc(ctx, r, 4000, 8, 4000, false).ptr == first + 64);
    hirsel_core_memory_checkpoint("tail", 4);
    hirsel_core_region_close(r);
    hirsel_core_memory_checkpoint("refund", 6);

    r = hirsel_core_region_open(ctx);
    first = hirsel_core_region_alloc(ctx, r, 3, 1, 8, false).ptr;
    assert(first && hirsel_core_limit_enter(ctx, 24).ptr);
    Allocation refused = hirsel_core_region_alloc(ctx, r, 25, 16, 32, false);
    assert(!refused.ptr && refused.requested == 32 && refused.available == 24);
    Word wide = hirsel_core_region_alloc(ctx, r, 17, 16, 24, false).ptr;
    assert(wide == ((first + 3 + 15) & ~(Word)15));
    *(uint8_t *)(wide + 16) = 93;
    hirsel_core_limit_exit(ctx);
    hirsel_core_region_lower_charge(r, 1, 24, 8);
    assert(hirsel_core_region_alloc(ctx, r, 0, 8, 0, false).ptr == wide + 32);
    assert(*(uint8_t *)(wide + 16) == 93);
    assert(((Word *)r)[7] == wide + 40 - first);
    assert(((Word *)r)[12] == 4096 - (wide + 40 - first));
    hirsel_core_region_close(r);

    // Independent tails contribute to total slack until each region closes.
    Word a = hirsel_core_region_open(ctx), b = hirsel_core_region_open(ctx);
    assert(hirsel_core_region_alloc(ctx, a, 17, 8, 24, false).ptr);
    assert(hirsel_core_region_alloc(ctx, a, 17, 8, 24, false).ptr);
    hirsel_core_memory_checkpoint("reuse", 5);
    assert(hirsel_core_region_alloc(ctx, a, 16, 8, 16, false).ptr);
    assert(hirsel_core_region_alloc(ctx, b, 4000, 8, 4000, false).ptr);
    hirsel_core_memory_checkpoint("refill", 6);
    hirsel_core_region_close(a);
    hirsel_core_memory_checkpoint("one", 3);
    hirsel_core_region_close(b);
    return 0;
}

enum { WORKERS = 4, BATCH = 24, SLOTS = 3 * BATCH };
static Word blocks[SLOTS];
static const Word sizes[] = {224, 256, 512}, prices[] = {224, 240, 512};

static void *remote_drop(void *arg) {
    for (Word i = (Word)arg; i < SLOTS; i += WORKERS)
        hirsel_core_free(blocks[i], prices[i % 3]);
    return NULL;
}

static void return_batch(void) {
    pthread_t workers[WORKERS];
    for (Word i = 0; i < WORKERS; ++i)
        assert(!pthread_create(&workers[i], NULL, remote_drop, (void *)i));
    for (Word i = 0; i < WORKERS; ++i) assert(!pthread_join(workers[i], NULL));
}

static void fill_batch(Word ctx) {
    for (Word i = 0; i < SLOTS; ++i) {
        Word n = sizes[i % 3];
        blocks[i] = hirsel_core_alloc_private_bytes(ctx, n, prices[i % 3], false).ptr;
        assert(blocks[i] && !(blocks[i] & 31));
        memset((void *)blocks[i], 0x55, n);
    }
}

static void retired_batch(void) {
    Word ctx = hirsel_core_context_new(65536);
    hirsel_core_task_bind(ctx);
    fill_batch(ctx);
#ifdef __x86_64__
    for (Word i = 0; i < SLOTS; ++i) mark_held((void *)blocks[i]);
#endif
    hirsel_core_context_free(ctx);
    for (Word i = 0; i < SLOTS; ++i)
        assert(*(uint8_t *)(blocks[i] + sizes[i % 3] - 1) == 0x55);
    return_batch();
#ifdef __x86_64__
    for (Word i = 0; i < SLOTS; ++i) assert(!still_held((void *)blocks[i]));
#endif
}

static uint8_t slabs(Word ctx, Word config, uint8_t *out) {
    assert(config && out);
    // Five UDP rows cost 240 logical bytes with a 16-byte physical header.
    assert(hirsel_core_limit_enter(ctx, 239).ptr);
    Allocation fail = hirsel_core_alloc(ctx, 0, 256, 32, 240, false, 0);
    assert(!fail.ptr && fail.requested == 240 && fail.available == 239);
    fail = hirsel_core_alloc(ctx, 0, 512, 32, 1, true, 0);
    assert(!fail.ptr && fail.requested == UINT64_MAX && fail.available == 239);
    hirsel_core_limit_exit(ctx);
    fill_batch(ctx);
    hirsel_core_memory_checkpoint("live", 4);
    return_batch();
    hirsel_core_memory_checkpoint("returned", 8);
    hirsel_core_refunds_drain(ctx);
    hirsel_core_memory_checkpoint("credited", 8);
    Word reused[SLOTS];
    for (Word i = 0; i < SLOTS; ++i) {
        Word n = sizes[i % 3];
        Word p = hirsel_core_alloc(ctx, 0, n, 32, prices[i % 3], false, 0).ptr;
        Word j = i % 3;
        while (j < SLOTS && blocks[j] != p) j += 3;
        assert(p && j < SLOTS);
        blocks[j] = 0;
        for (Word k = 0; k < n; ++k) assert(!*(uint8_t *)(p + k));
        reused[i] = p;
    }
    for (Word i = 0; i < SLOTS; ++i) hirsel_core_free(reused[i], prices[i % 3]);
    for (Word n = 224; n <= 513; ++n) {
        Word alignment = n == 513 ? 4096 : 32;
        Word p = hirsel_core_alloc(ctx, 0, n, alignment, n, false, 0).ptr;
        assert(p && !(p & (alignment - 1)));
        memset((void *)p, 0xa5, n);
        hirsel_core_free(p, n);
    }
    return 0;
}

static void point(const char *name, Word count) {
    hirsel_core_memory_point(name, strlen(name), count);
}

static void cache(const char *name, Word bytes, Word capped, Word cap) {
    hirsel_core_memory_cache(name, strlen(name), bytes, capped, cap);
}

// More intervals than the kernel numbers, each holding one block.
enum { HELD = 70 };

static uint8_t points(Word ctx, Word config, uint8_t *out) {
    assert(config && out && !getenv("HIRSEL_MEMORY_REPORT"));
    point("empty", 0);
    Word kept = allocate(ctx, 32);
    point("kept", 1);
    for (Word i = 0; i < rounds; i++) hirsel_core_free(allocate(ctx, 1024), 1024);
    cache("rows \"new\"", 7, 0, 0);
    cache("blocks", 40, 1, 4096);
    cache("blocks", 48, 1, 4096);
    point("churned", 2);
    Word large = allocate(ctx, 3000000);
    point("large", 3);
    hirsel_core_free(large, 3000000);
    hirsel_core_free(allocate(ctx, 3000000), 3000000);
    hirsel_core_free(kept, 32);
    point("freed", 4);
    fill_batch(ctx);
    point("batch", 5);
    return_batch();
    point("returned", 6);
    hirsel_core_refunds_drain(ctx);
    Word row[HELD];
    for (Word i = 0; i < HELD; i++) {
        row[i] = allocate(ctx, 48);
        point("held", i);
    }
    for (Word i = 0; i < HELD; i++) hirsel_core_free(row[i], 48);
    point("released", 7);
    allocate(ctx, 48);
    point("last", 8);
    return 0;
}

static uint8_t entry(Word ctx, Word config, uint8_t *out) {
    assert(config);
    assert(hirsel_core_limit_enter(ctx, 4096).ptr);
    Word kept = allocate(ctx, 32);
    for (Word i = 0; i < rounds; i++) {
        Word temp = allocate(ctx, 1024);
        if (!i) hirsel_core_memory_checkpoint("allocated", 9);
        hirsel_core_free(temp, 1024);
    }
    hirsel_core_memory_checkpoint("freed", 5);
    hirsel_core_limit_exit(ctx);
    launch(ctx, bound - 1, 2);
    for (Word i = 0; i < matches; i++) launch(ctx, bound, checks);
    for (Word i = 0; i < checks; i++) assert(!hirsel_core_check_cancel(ctx, 4));
    hirsel_core_free(kept, 32);
    if (!rounds) { out[0] = 2; out[1] = 23; }
    return 0;
}

#ifdef __x86_64__
extern uint8_t hirsel_core_tape_run(Word *, Entry) __attribute__((weak));

// A recording shell starts only a program that brings a recording descriptor
// and a grant. It refuses a launch that asks for a report, so an unmarked case
// selects a spawn that never happens, which adds no phase and ends in 105.
static uint8_t recorded(Word *input, Entry body) {
    static const uint8_t tasks[16] = {9};
    Word stack[] = {1, (Word)"observation", 0, 0};
    Word held = (Word)stack;
    Word descriptor[32] = {0x3633303043455248, (Word)&held};
    bool asks = input[5] >> 63;
    input[5] |= 1UL << 58 | 1UL << 9;
    input[7] = (Word)tasks;
    input[8] = 1;
    input[39] = (Word)descriptor;
    if (!asks) return hirsel_core_os_run(input, 0, body);
    assert(hirsel_core_os_run(input, 0, body) == 103);
    input[5] &= ~(1UL << 63);
    assert(!setenv("HIRSEL_LOGICAL_CHARGE_MARK", "1", 1));
    assert(hirsel_core_os_run(input, 0, body) == 105);
    return 0;
}
#endif

int main(int argc, char **argv) {
    assert(argc == 6);
    worker = !strcmp(argv[1], "units");
    checks = strtoul(argv[2], NULL, 10);
    matches = strtoul(argv[3], NULL, 10);
    rounds = strtoul(argv[4], NULL, 10);
    Word input[64] = {1UL << 27};
    if (!getenv("HIRSEL_LOGICAL_CHARGE_MARK") && strcmp(argv[1], "points")) {
        input[5] = 1UL << 63;
        input[39] = (Word)argv[5];
    }
    if (getenv("HIRSEL_TEST_EXITS")) input[5] |= 1UL << 58;
    uint8_t status;
    bool region_test = !strcmp(argv[1], "regions");
    bool slab_test = !strcmp(argv[1], "slabs");
    bool point_test = !strcmp(argv[1], "points");
#ifdef __x86_64__
    if (hirsel_core_tape_run && point_test) return recorded(input, points);
#endif
    if (point_test) return hirsel_core_os_run_with_sources(input, 0, 0, points);
#ifdef __x86_64__
    if (hirsel_core_tape_run) {
        if (slab_test) retired_batch();
        status = recorded(input, region_test ? regions : slab_test ? slabs : entry);
    } else
#endif
    if (region_test) status = hirsel_core_os_run(input, 0, regions);
    else if (slab_test) {
        retired_batch();
        status = hirsel_core_os_run(input, 0, slabs);
    }
    else if (!strcmp(argv[1], "network")) status = hirsel_core_os_run(input, 0, entry);
    else if (worker) status = hirsel_core_os_run_with_units(input, 0, 0, entry, false);
    else status = hirsel_core_os_run_with_sources(input, 0, 0, entry);
    Word len;
    const char *report = hirsel_core_memory_report(&len);
    if (region_test) assert(hirsel_core_peak_charge() == 288 + 64 + 4000);
    else if (slab_test) assert(hirsel_core_peak_charge() == 288 + BATCH * (224 + 240 + 512));
    else assert(hirsel_core_peak_charge() > bound);
    assert(fwrite(report, 1, len, stdout) == len);
    uint8_t written = hirsel_core_write_memory_report(argv[5]);
    return status ? status : written;
}
