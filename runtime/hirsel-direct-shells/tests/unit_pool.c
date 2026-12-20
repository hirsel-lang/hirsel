#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_os_run_with_units(Word *, Word, Word, Entry, bool);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern int __real_pthread_create(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
extern int __real_pthread_join(pthread_t, void **);

static unsigned width, created, joined;
static pthread_t threads[4];
static pthread_barrier_t ready;
static const Layout words = {{8, 8, 8, 0}, {8, 8, 8, 0}};

int __wrap_pthread_create(pthread_t *id, const pthread_attr_t *attr, void *(*start)(void *), void *arg) {
    assert(created < width);
    int rc = __real_pthread_create(id, attr, start, arg);
    if (!rc) threads[created++] = *id;
    return rc;
}

int __wrap_pthread_join(pthread_t id, void **out) {
    int rc = __real_pthread_join(id, out);
    if (!rc) ++joined;
    return rc;
}

static Word launch(Word ctx, Body body, Word input, Word budget) {
    Unit unit = {.bridge=body, .layout=words, .input={8}, .output={8}};
    UnitSpawn s = hirsel_core_spawn_unit(ctx, 10, budget, &input, &unit, 0);
    assert(s.task && !s.status && created == width && !joined);
    return s.task;
}

static Word collect(Word ctx, Word task) {
    Word result = 0;
    Join j = hirsel_core_join(ctx, task, &result, 0);
    assert(!j.kind && !j.status && !j.causes);
    return result;
}

static uint8_t identify(Word ctx, Word *result, Word *input) {
    (void)ctx;
    assert(*input == width);
    int rc = pthread_barrier_wait(&ready);
    assert(!rc || rc == PTHREAD_BARRIER_SERIAL_THREAD);
    unsigned i = 0;
    while (i < width && !pthread_equal(pthread_self(), threads[i])) ++i;
    assert(i < width);
    *result = 1u << i;
    return 0;
}

static uint8_t batch(Word ctx, Word *result, Word *input) {
    Word tasks[4];
    for (unsigned i = 0; i < width; ++i) tasks[i] = launch(ctx, identify, *input, 4096);
    Word mask = 0;
    for (unsigned i = 0; i < width; ++i) mask |= collect(ctx, tasks[i]);
    assert(mask == (1u << width) - 1);
    *result = mask;
    return 0;
}

static uint8_t exercise(Word ctx, Word config, Word out) {
    assert(config && out && !created && !joined);
    Word n = width;
    // First use from an ordinary child must share the pool with the root.
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &n, batch, words, 0);
    assert(s.task && !s.status);
    Word mask = collect(ctx, s.task);
    assert(!joined);
    // Joining nested units must make progress even with a single worker.
    assert(collect(ctx, launch(ctx, batch, n, 65536)) == mask);
    assert(!joined);
    return 0;
}

int main(void) {
    Word params[] = {9, 0};
    Word input[40] = {1048576, [5]=1 << 9, [7]=(Word)params, [8]=1};
    for (unsigned requested = 0; requested <= 4; ++requested) {
        width = requested ? requested : 2;
        input[35] = requested;
        assert(!pthread_barrier_init(&ready, NULL, width));
        for (int network = 0; network <= 1; ++network) {
            created = joined = 0;
            uint8_t rc = network ? hirsel_core_os_run(input, 0, exercise)
                                 : hirsel_core_os_run_with_units(input, 0, 0, exercise, false);
            assert(!rc && created == width && joined == width);
        }
        assert(!pthread_barrier_destroy(&ready));
    }
    input[35] = 65536;
    assert(hirsel_core_os_run(input, 0, exercise) == 103);
    input[35] = 1;
    input[5] = input[8] = 0;
    assert(hirsel_core_os_run_with_units(input, 0, 0, exercise, false) == 103);
    puts("Direct unit worker counts, nested joins, reuse, teardown and invalid widths passed");
}
