#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdatomic.h>
#include <string.h>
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
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { Word kind, causes; } Pair;
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern UnitSpawn hirsel_core_spawn_unit_on(Word, Word, Word, Word, Word *, const Unit *, Word);
extern uint32_t hirsel_core_cores_available(Word);
extern Allocation hirsel_core_cores_split(Word, Word, uint32_t);
extern void hirsel_core_cores_drop(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Pair hirsel_core_try_join(Word, Word, Word *);
extern uint8_t hirsel_core_task_drop(Word, Word);
extern void hirsel_core_cancel(Word, Word);
extern bool hirsel_core_direct_yield(Word);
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

static unsigned entries;
static Word expected;
static atomic_uint started, released;

static Word budget(Word ctx) {
    Allocation r = hirsel_core_limit_enter(ctx, UINT64_MAX);
    assert(!r.ptr && r.requested == UINT64_MAX);
    return r.available;
}

static Outcome cores(Word ctx, Word handle, uint8_t mode, Word operand) {
    return hirsel_core_host_io(ctx, 249, handle, operand, mode, 11);
}

static uint8_t exclusive(Word ctx, Word *result, Word *input) {
    pthread_t owner = pthread_self();
    assert(cores(ctx, *input, 0, 0).error == 1); // Cannot cross into this unit.
    for (int i = 0; i < 4; ++i) {
        assert(hirsel_core_direct_yield(ctx));
        assert(pthread_equal(owner, pthread_self()));
    }
    *result = (Word)owner;
    return 0;
}

static uint8_t parked(Word ctx, Word *result, Word *input) {
    atomic_fetch_add(&started, 1);
    Outcome r = hirsel_core_host_io(ctx, 248, 3, UINT64_MAX, 0, 12);
    assert(!r.status && r.error == 7);
    *result = *input;
    atomic_fetch_add(&released, 1);
    return 0;
}

static uint8_t ordinary(Word ctx, Word *result, Word *input) {
    (void)ctx;
    assert(*input == 37);
    *result = (Word)pthread_self();
    return 0;
}

static uint8_t placement(Word ctx, Word config, Word out) {
    (void)out;
    ++entries;
    Word root = hirsel_core_entry_grant(config, 23, 0);
    assert(root && hirsel_core_cores_available(root) == expected);
    Outcome r = cores(ctx, root, 0, 0);
    assert(r.value == expected && !r.status && !r.error);
    assert(cores(ctx, 10, 0, 0).error == 1);
    assert(cores(ctx, root, 2, 0).error == 1);
    assert(cores(ctx, root, 1, 1UL << 32).error == 1);
    assert(cores(ctx, root, 4, 0).error == 1);
    Word initial = budget(ctx);
    Word input = 37;
    Unit unit = {.bridge=ordinary, .layout=words, .input={8}, .output={8}};
    Word args[] = {10, 4096, (Word)&input, (Word)&unit};
    if (!expected) {
        r = cores(ctx, root, 3, (Word)args);
        assert(!r.value && r.error == 1 && !r.written && !r.status);
        assert(!created && input == 37 && budget(ctx) == initial);
        return 0;
    }
    if (expected != 1) return 0;

    assert(hirsel_core_limit_enter(ctx, 63).ptr);
    r = cores(ctx, root, 1, 0);
    assert(!r.value && r.error == 64 && r.written == 63 && budget(ctx) == 63);
    hirsel_core_limit_exit(ctx);
    r = cores(ctx, root, 1, 0);
    assert(r.value && !r.error && budget(ctx) == initial - 64);
    assert(!cores(ctx, r.value, 2, 0).error && budget(ctx) == initial);
    assert(cores(ctx, r.value, 2, 0).error == 1);
    r = cores(ctx, root, 1, 2);
    assert(!r.value && r.error == 2 && r.written == 1);
    assert(hirsel_core_cores_available(root) == 1 && budget(ctx) == initial);

    // Check admission order with a real sequence whose content costs 16.
    Word row[] = {0, 0, 1, 1};
    Word seq[] = {(Word)"preserved", 9, 0};
    Unit bytes = {.bridge=ordinary, .layout={{24,8,24,0},{8,8,8,0}},
                  .input={24,(Word)row,1}, .output={8}};
    assert(hirsel_core_limit_enter(ctx, 302).ptr);
    UnitSpawn s = hirsel_core_spawn_unit_on(ctx, 10, root, 7, seq, &bytes, 1);
    assert(!s.task && !s.status && s.requested == 303 && s.available == 302);
    assert(budget(ctx) == 302 && hirsel_core_cores_available(root) == 1);
    hirsel_core_limit_exit(ctx);
    s = hirsel_core_spawn_unit_on(ctx, 10, root, 7, seq, &bytes, 1);
    assert(!s.task && !s.status && s.requested == 16 && s.available == 7);
    assert(seq[1] == 9 && !seq[2] && !memcmp((void *)seq[0], "preserved", 9));
    assert(!created && budget(ctx) == initial && hirsel_core_cores_available(root) == 1);
    args[0] = 3;
    assert(cores(ctx, root, 3, (Word)args).error == 1 && !created);
    args[0] = 10;
    args[2] = 0;
    assert(cores(ctx, root, 3, (Word)args).error == 1 && !created);
    assert(budget(ctx) == initial && hirsel_core_cores_available(root) == 1);

    // One ordinary worker can dispatch a second unit while its first sleeps.
    atomic_store(&started, 0);
    atomic_store(&released, 0);
    Unit sleeper = {.bridge=parked, .layout=words, .input={8}, .output={8}};
    UnitSpawn sleeping = hirsel_core_spawn_unit(ctx, 10, 4096, &input, &sleeper, 1);
    assert(sleeping.task && !sleeping.status && created == 1);
    while (!atomic_load(&started)) sched_yield();
    s = hirsel_core_spawn_unit(ctx, 10, 4096, &input, &unit, 1);
    assert(s.task && !s.status && pthread_equal((pthread_t)collect(ctx, s.task), threads[0]));
    assert(!atomic_load(&released));
    hirsel_core_cancel(ctx, sleeping.task);
    assert(collect(ctx, sleeping.task) == input && atomic_load(&released) == 1);

    Allocation parent = hirsel_core_cores_split(ctx, root, 1);
    assert(parent.ptr && !parent.requested && !hirsel_core_cores_available(root));
    r = cores(ctx, parent.ptr, 1, 1);
    assert(r.value && !r.error && budget(ctx) == initial - 128);
    Word child = r.value;
    unit.bridge = exclusive;
    args[2] = (Word)&root;
    r = cores(ctx, child, 3, (Word)args);
    assert(r.value && !r.status && !r.error && created == 2);
    assert(!hirsel_core_cores_available(child));
    Word balance = budget(ctx);
    s = hirsel_core_spawn_unit_on(ctx, 10, child, UINT64_MAX, seq, &bytes, 1);
    assert(!s.task && !s.status && s.requested == 1 && !s.available);
    assert(!memcmp((void *)seq[0], "preserved", 9) && created == 2 && budget(ctx) == balance);
    assert(!cores(ctx, child, 2, 0).error && cores(ctx, child, 0, 0).error == 1);
    assert(!hirsel_core_cores_available(parent.ptr));
    Word owner = collect(ctx, r.value);
    assert(pthread_equal((pthread_t)owner, threads[1]) && !pthread_equal((pthread_t)owner, threads[0]));
    assert(joined == 1 && hirsel_core_cores_available(parent.ptr) == 1);
    assert(!hirsel_core_cores_available(root));
    hirsel_core_cores_drop(ctx, parent.ptr);
    assert(hirsel_core_cores_available(root) == 1 && budget(ctx) == initial);

    s = hirsel_core_spawn_unit_on(ctx, 10, root, 4096, &input, &sleeper, 1);
    assert(s.task && !s.status && created == 3);
    while (atomic_load(&started) < 2) sched_yield();
    Pair j = hirsel_core_try_join(ctx, s.task, &owner);
    assert(j.kind == 3 && !hirsel_core_cores_available(root));
    hirsel_core_cancel(ctx, s.task);
    do { j = hirsel_core_try_join(ctx, s.task, &owner); } while (j.kind == 3);
    assert(!j.kind && !j.causes && owner == input && joined == 2);
    assert(hirsel_core_cores_available(root) == 1 && budget(ctx) == initial);

    parent = hirsel_core_cores_split(ctx, root, 1);
    s = hirsel_core_spawn_unit_on(ctx, 10, parent.ptr, 4096, &input, &sleeper, 1);
    assert(s.task && !s.status && created == 4);
    while (atomic_load(&started) < 3) sched_yield();
    hirsel_core_cores_drop(ctx, parent.ptr);
    assert(!hirsel_core_cores_available(root));
    assert(!hirsel_core_task_drop(ctx, s.task) && joined == 3 && atomic_load(&released) == 3);
    assert(hirsel_core_cores_available(root) == 1 && budget(ctx) == initial);
    return 0;
}

static uint8_t run_cores(Word *input, int network) {
    return network ? hirsel_core_os_run(input, 0, placement)
                   : hirsel_core_os_run_with_units(input, 0, 0, placement, false);
}

static void core_grants(void) {
    Word params[] = {9, 0, 2, 0, 23, 0, 23, 0};
    Word mask = (1 << 9) | 4 | (1 << 23);
    Word input[40] = {1048576, [5]=mask, [7]=(Word)params, [8]=3, [35]=1};
    width = 4;
    for (int network = 0; network <= 1; ++network) {
        entries = created = joined = 0;
        input[38] = 0;
        assert(run_cores(input, network) == 103);
        input[38] = (1UL << 32) + 1;
        assert(run_cores(input, network) == 103);
        input[38] = 2;
        input[8] = 4;
        assert(run_cores(input, network) == 103);
        input[8] = 2;
        assert(run_cores(input, network) == 103);
        input[8] = 3;
        input[5] = mask ^ (1 << 23);
        assert(run_cores(input, network) == 103 && !entries && !created);
        input[5] = mask;
        Word counts[] = {0, 3, UINT32_MAX, 1};
        for (unsigned i = 0; i < 4; ++i) {
            expected = counts[i];
            input[38] = expected + 1;
            assert(!run_cores(input, network) && entries == i + 1);
        }
        assert(created == width && joined == width);
    }
}

int main(void) {
    core_grants();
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
    puts("Direct Cores admission, placement, cancellation, lease refunds, unit worker counts, nested joins, reuse, teardown and invalid widths passed");
}
