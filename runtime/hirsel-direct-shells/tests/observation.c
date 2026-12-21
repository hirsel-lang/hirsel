#include <assert.h>
#include <stdbool.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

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
extern void hirsel_core_free(Word, Word);
extern Word hirsel_core_region_open(Word);
extern Allocation hirsel_core_region_alloc(Word, Word, Word, Word, Word, bool);
extern void hirsel_core_region_close(Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern uint8_t hirsel_core_check_cancel(Word, Word);
extern void hirsel_core_memory_checkpoint(const char *, Word);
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

int main(int argc, char **argv) {
    assert(argc == 6);
    worker = !strcmp(argv[1], "units");
    checks = strtoul(argv[2], NULL, 10);
    matches = strtoul(argv[3], NULL, 10);
    rounds = strtoul(argv[4], NULL, 10);
    Word input[64] = {1UL << 27};
    if (!getenv("HIRSEL_LOGICAL_CHARGE_MARK")) {
        input[5] = 1UL << 63;
        input[39] = (Word)argv[5];
    }
    uint8_t status;
    bool region_test = !strcmp(argv[1], "regions");
    if (region_test) status = hirsel_core_os_run(input, 0, regions);
    else if (!strcmp(argv[1], "network")) status = hirsel_core_os_run(input, 0, entry);
    else if (worker) status = hirsel_core_os_run_with_units(input, 0, 0, entry, false);
    else status = hirsel_core_os_run_with_sources(input, 0, 0, entry);
    Word len;
    const char *report = hirsel_core_memory_report(&len);
    if (region_test) assert(hirsel_core_peak_charge() == 288 + 64 + 4000);
    else assert(hirsel_core_peak_charge() > bound);
    assert(fwrite(report, 1, len, stdout) == len);
    uint8_t written = hirsel_core_write_memory_report(argv[5]);
    return status ? status : written;
}
