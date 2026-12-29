// A unit's task queue belongs to the thread that dispatches it. A pinned Initial
// interface moves the root off the initial thread, which then only serves calls. Its
// completions must reach the root's tasks as any other thread's do, while the dispatcher
// parks and wakes their siblings: before units start a pool, and once a worker runs the root.
// Without that interface the initial thread passes wakes to the worker, here for each signal.
#define _GNU_SOURCE
#include <assert.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <time.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word pointer, requested, available; } Allocation;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_foreign_call(Word, Word *, Word *, Word *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Allocation hirsel_core_alloc(Word, Word, Word, Word, Word, bool, uint8_t);
extern void hirsel_core_free(Word, Word);

enum { CALLERS = 6, DOZERS = 6, CALLS = 20000, CANCELS = 2000 };
static const Layout words = {{8,8,8,0}, {8,8,8,0}};
static pthread_t initial;
static atomic_bool finished;
static bool serves, pooled, ended, lane_ready;

static uint64_t nanos(void) {
    struct timespec t;
    assert(!clock_gettime(CLOCK_MONOTONIC, &t));
    return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}

static Word on_initial(Word *args) {
    assert(pthread_equal(pthread_self(), initial));
    return args[0] + 1;
}

static Word elsewhere(Word *args) {
    assert(!pthread_equal(pthread_self(), initial));
    return args[0] + 1;
}

static uint8_t issue(Word ctx, Word lane, Word i, Word *result) {
    if (!lane_ready) lane = 0;
    Word descriptor[6] = {lane ? (Word)on_initial : (Word)elsewhere, [4]=1UL << 8, [5]=lane};
    Word args[2] = {i, 0};
    uint8_t status = hirsel_core_foreign_call(ctx, descriptor, args, result, 1);
    assert(status || *result == i + 1);
    return status;
}

// The odd callers also wait for helper threads.
static uint8_t caller(Word ctx, Word *result, Word *input) {
    for (Word i = 0; i < CALLS; ++i) {
        uint8_t status = issue(ctx, !(*input & 1) || i & 1, i, result);
        if (status) return status;
    }
    return 0;
}

// Deadlines enter and leave the queue in changing order, as a stop watcher's do.
static uint8_t dozer(Word ctx, Word *result, Word *input) {
    Word naps = 0, step = *input;
    while (!atomic_load(&finished)) {
        step = step * 1103515245 + 12345;
        uint64_t until = nanos() + (step >> 16) % 40000;
        Outcome r = hirsel_core_host_io(ctx, 248, 3, until, 0, 0);
        assert(!r.status && !r.error && nanos() >= until);
        ++naps;
    }
    *result = naps;
    return 0;
}

static uint8_t idle(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    return 0;
}

static Word start(Word ctx, Body body, Word input) {
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &input, body, words, 0);
    assert(s.task && !s.status);
    return s.task;
}

static uint8_t root(Word ctx, Word config, Word out) {
    (void)config, (void)out;
    assert(!pthread_equal(pthread_self(), initial) == serves);
    Word result, callers[CALLERS], dozers[DOZERS];
    if (serves && !pooled) {
        assert(!issue(ctx, 1, 0, &result) && result == 1);
    }
    if (pooled) {
        Unit unit = {.bridge=idle, .layout=words, .input={8}, .output={8}};
        Word input = 7;
        UnitSpawn u = hirsel_core_spawn_unit(ctx, 10, 65536, &input, &unit, 0);
        assert(u.task && !u.status);
        Join j = hirsel_core_join(ctx, u.task, &result, 0);
        assert(!j.kind && !j.status && result == 7);
    }
    for (Word i = 0; i < DOZERS; ++i) dozers[i] = start(ctx, dozer, i + 1);
    for (Word i = 0; i < CALLERS; ++i) callers[i] = start(ctx, caller, i);
    if (serves && !pooled) {
        for (Word i = 0; i < 64; ++i) hirsel_core_direct_yield(ctx);
        lane_ready = false;
        Allocation blocks[8];
        for (Word i = 0; i < 8; ++i) {
            blocks[i] = hirsel_core_alloc(ctx, 0, 65536, 16, 1, false, 0);
            assert(blocks[i].pointer);
        }
        for (Word i = 0; i < 8; ++i) hirsel_core_free(blocks[i].pointer, 1);
    }
    // Withdraws calls that are queued, running or already answered.
    for (Word i = 0; i < CANCELS; ++i) {
        Word task = start(ctx, caller, 0);
        for (Word turns = i % 4; turns; --turns) hirsel_core_direct_yield(ctx);
        hirsel_core_cancel(ctx, task);
        Join j = hirsel_core_join(ctx, task, &result, 0);
        assert(j.kind == 2 && !j.status);
        hirsel_core_causes_drop(j.causes);
    }
    for (Word i = 0; i < CALLERS; ++i) {
        Join j = hirsel_core_join(ctx, callers[i], &result, 0);
        assert(!j.kind && !j.status && result == CALLS);
    }
    atomic_store(&finished, true);
    for (Word i = 0; i < DOZERS; ++i) {
        Join j = hirsel_core_join(ctx, dozers[i], &result, 0);
        assert(!j.kind && !j.status && result);
    }
    ended = true;
    return 0;
}

static void interrupted(int signal) {
    (void)signal;
}

static void *interrupt(void *unused) {
    while (!atomic_load(&finished)) {
        assert(!pthread_kill(initial, SIGUSR1));
        nanosleep(&(struct timespec){0, 1000}, NULL);
    }
    return unused;
}

int main(int argc, char **argv) {
    (void)argv;
    // A lost wake leaves the run parked.
    alarm(60);
    initial = pthread_self();
    uint8_t lanes[] = {2};
    Word grants[] = {9,0, 12,0, 2,0};
    Word input[40] = {16 << 20, [5]=1 << 9 | 1 << 12 | 1 << 2, [7]=(Word)grants, [8]=3,
        [35]=2, [36]=(Word)lanes};
    struct sigaction quiet = {.sa_handler=interrupted};
    assert(!sigaction(SIGUSR1, &quiet, NULL));
    for (int i = argc - 1; i < 3; ++i) {
        pthread_t sender;
        serves = i < 2;
        pooled = i > 0;
        lane_ready = serves;
        bool sender_started = !serves;
        input[37] = serves;
        atomic_store(&finished, false);
        ended = false;
        // A damaged queue can look empty, which ends the run before its root.
        if (sender_started) assert(!pthread_create(&sender, NULL, interrupt, NULL));
        assert(!hirsel_core_os_run(input, 0, root) && ended);
        if (sender_started) assert(!pthread_join(sender, NULL));
    }
    puts("The initial thread wakes the root's tasks only through their dispatcher");
}
