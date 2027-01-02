#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <signal.h>
#include <time.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>
#include <assert.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdatomic.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>
#include "held.c"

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
typedef struct { uint8_t kind; Word causes; } TryJoin;
typedef struct { bool caught; Word site; } Catch;
extern Allocation hirsel_core_alloc(Word, Word, Word, Word, Word, bool, uint8_t);
extern void hirsel_core_free_value(Word, Word, Word);
extern void hirsel_core_finalizer_begin(Word, Word, Word);
extern void hirsel_core_finalizer_end(Word, Word, Word);
extern void hirsel_core_refunds_drain(Word);
typedef struct { Word kind, limit; } Grant;
extern Grant hirsel_core_byte_grant(Word, Word);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Outcome hirsel_core_clock_idle(Word, Word, Word);
extern Outcome hirsel_core_clock_advance_to(Word, Word, Word, Word);
extern Outcome hirsel_core_host_wait_until(Word, Word, Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Outcome hirsel_core_provide_dir(Word, Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);
typedef struct { char *data; Word len, cap; } Buffer;
typedef struct { Outcome outcome; Word inode; } StatOutcome;
extern StatOutcome hirsel_core_host_stat(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern UnitSpawn hirsel_core_spawn_unit_on(Word, Word, Word, Word, Word *, const Unit *, Word);
extern uint32_t hirsel_core_cores_available(Word);
extern Allocation hirsel_core_cores_split(Word, Word, uint32_t);
extern void hirsel_core_cores_drop(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern TryJoin hirsel_core_try_join(Word, Word, Word *);
extern uint8_t hirsel_core_task_drop(Word, Word);
extern void hirsel_core_cancel(Word, Word);
extern bool hirsel_core_direct_yield(Word);
typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { uint8_t kind, status; } Transfer;
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern Transfer hirsel_core_send(Word, Word, const Word *, Word);
extern Transfer hirsel_core_receive(Word, Word, Word *, Word);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);
extern Channel hirsel_core_conn_new(Word, Word, Word, const Word *, Word, Word);
extern Transfer hirsel_core_conn_send(Word, Word, const Word *, Word, bool);
typedef struct { Word kind, available; } Received;
extern Received hirsel_core_conn_receive(Word, Word, Word *, Word, bool);
extern void hirsel_core_client_drop(Word, Word);
extern uint8_t hirsel_core_inbox_drop(Word, Word);
extern Outcome hirsel_core_host_shared_receive(Word, Word, Word, Word);
extern Word __real_hirsel_core_shared_poll(Word, Word);
extern Word hirsel_core_io_wait(Word, Word, Word, Word, Word, Word, bool);
extern Word hirsel_core_provider_pin(Word, Word);
extern void hirsel_core_provider_unpin(Word);
extern int __real_pthread_create(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
extern int __real_pthread_join(pthread_t, void **);

extern bool hirsel_core_step_enter(Word, Word, Word);
extern Word hirsel_core_step_remaining(Word);
extern uint8_t hirsel_core_work_steps(Word, Word, Word, Word, Word);
extern Catch hirsel_core_step_catch(Word);
extern void hirsel_core_step_leave(Word);
extern void hirsel_core_causes_drop(Word);
extern uint8_t hirsel_core_foreign_call(Word, Word *, Word *, Word *, Word);
extern void hirsel_core_before_block(Word);
static unsigned width, refuse;
static atomic_uint created, joined, denied;
static void (*on_denied)(void);
static bool together;
static pthread_t initial_thread;
static const Word pool_reach = 1UL << 61;
static pthread_t threads[8];
static pthread_barrier_t ready;
static const Layout words = {{8, 8, 8, 0}, {8, 8, 8, 0}};

// A new thread runs only once it is recorded.
static pthread_mutex_t recording = PTHREAD_MUTEX_INITIALIZER;
typedef struct { void *(*body)(void *); void *arg; } Start;
static void *recorded(void *p) {
    Start s = *(Start *)p;
    free(p);
    pthread_mutex_lock(&recording);
    pthread_mutex_unlock(&recording);
    return s.body(s.arg);
}

int __wrap_pthread_create(pthread_t *id, const pthread_attr_t *attr, void *(*start)(void *), void *arg) {
    if (refuse && created + 1 == refuse) {
        ++denied;
        if (together) pthread_barrier_wait(&ready);
        if (on_denied) on_denied();
        return EAGAIN;
    }
    assert(created < width);
    Start *s = malloc(sizeof *s);
    assert(s);
    *s = (Start){start, arg};
    pthread_mutex_lock(&recording);
    int rc = __real_pthread_create(id, attr, recorded, s);
    if (!rc) threads[created++] = *id;
    pthread_mutex_unlock(&recording);
    if (rc) free(s);
    return rc;
}

int __wrap_pthread_join(pthread_t id, void **out) {
    int rc = __real_pthread_join(id, out);
    if (!rc) ++joined;
    return rc;
}

// A plain channel stays in one unit. These cross units.
static Channel conn_open(Word ctx) {
    static const Word rows[] = {8, 0, 0};
    Channel c = hirsel_core_conn_new(ctx, 1, 0, rows, 8, 0);
    assert(c.sender && c.receiver && !c.status);
    return c;
}

static void conn_put(Word ctx, Channel c, Word value) {
    Transfer r = hirsel_core_conn_send(ctx, c.sender, &value, 0, true);
    assert(!r.kind && !r.status);
}

static Word conn_take(Word ctx, Channel c) {
    Word value = 0;
    assert(!hirsel_core_conn_receive(ctx, c.receiver, &value, 0, true).kind);
    return value;
}

static void conn_close(Word ctx, Channel c) {
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
}

static Word launch(Word ctx, Body body, Word input, Word budget) {
    Unit unit = {.bridge=body, .layout=words, .input={8}, .output={8}};
    UnitSpawn s = hirsel_core_spawn_unit(ctx, 10, budget, &input, &unit, 0);
    assert(s.task && !s.status && created && !joined);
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
    Grant grant = hirsel_core_byte_grant(ctx, 1);
    assert(grant.kind == 1 && grant.limit == 65536);
    Word tasks[4];
    for (unsigned i = 0; i < width; ++i) tasks[i] = launch(ctx, identify, *input, 4096);
    Word mask = 0;
    for (unsigned i = 0; i < width; ++i) mask |= collect(ctx, tasks[i]);
    assert(mask == (1u << width) - 1);
    *result = mask;
    return 0;
}

// The publisher cannot help drain its queue while inside the barrier.
// Each burst must bring every other worker back into service.
static uint8_t bursts(Word ctx, Word *result, Word *input) {
    Word tasks[4];
    for (unsigned round = 0; round < 16; ++round) {
        for (unsigned i = 1; i < width; ++i) tasks[i] = launch(ctx, identify, *input, 4096);
        assert(!identify(ctx, result, input));
        for (unsigned i = 1; i < width; ++i) *result |= collect(ctx, tasks[i]);
        assert(*result == (1u << width) - 1);
    }
    return 0;
}

static uint8_t exercise(Word ctx, Word config, Word out) {
    assert(config && out && !joined && !created);
    assert(pthread_equal(initial_thread, pthread_self()));
    Grant root = hirsel_core_byte_grant(ctx, 1);
    assert(root.kind == 0 && root.limit == 1048576);
    assert(hirsel_core_limit_enter(ctx, 8192).ptr);
    Grant bound = hirsel_core_byte_grant(ctx, 1);
    assert(bound.kind == 2 && bound.limit == 8192);
    Grant outer = hirsel_core_byte_grant(ctx, 0);
    assert(outer.kind == root.kind && outer.limit == root.limit);
    hirsel_core_limit_exit(ctx);
    Word n = width;
    // The first unit can come from an ordinary child of the root.
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &n, batch, words, 0);
    assert(s.task && !s.status);
    Grant funded = hirsel_core_byte_grant(ctx, 1);
    assert(funded.kind == root.kind && funded.limit == root.limit);
    Word mask = collect(ctx, s.task);
    assert(!joined);
    // Joining nested units must make progress even with a single worker.
    assert(collect(ctx, launch(ctx, batch, n, 65536)) == mask);
    assert(collect(ctx, launch(ctx, bursts, n, 65536)) == mask);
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

static Word owned[2], traded[2];

static void meet(void) {
    int rc = pthread_barrier_wait(&ready);
    assert(!rc || rc == PTHREAD_BARRIER_SERIAL_THREAD);
}

static Word retired[4][24];
static Word live_blocks[4][10];

// Cross each warm boundary without suspending. The first page always lies
// beyond the largest prefix a stack can retain.
static __attribute__((noinline)) uint8_t sparse_frame(Word ctx, Word *result, Word *input) {
    (void)ctx;
    volatile unsigned char frame[(2 << 20) + 4096];
    __asm__ volatile("" : "=m"(frame));
    frame[0] = (unsigned char)(*input + 1);
    Word top = ((Word)frame + sizeof frame + 4095) & ~4095UL;
    for (Word distance = 4096; distance < sizeof frame; distance *= 2)
        frame[top - distance - (Word)frame] = 0x5a;
    mark_held((void *)frame);
    *result = (Word)&frame[0];
    return 0;
}

static uint8_t leave_charge(Word ctx, Word *result, Word *input) {
    Word grant = 64 + *input;
    assert(budget(ctx) == grant);
    assert(!sparse_frame(ctx, result, input));
    Allocation a = hirsel_core_alloc(ctx, 0, 64, 8, 64, false, 0);
    assert(a.ptr && budget(ctx) == grant - 64);
    for (unsigned j = 0; j < 8; ++j) {
        assert(!((Word *)a.ptr)[j]);
        ((Word *)a.ptr)[j] = grant + j;
    }
    *result = a.ptr;
    return 0;
}

static void unit_refunds(Word ctx) {
    hirsel_core_refunds_drain(ctx);
    Word before = budget(ctx), held[16];
    for (Word wave = 0; wave < 4; ++wave) {
        for (Word i = 0; i < 16; ++i) {
            Word n = wave * 16 + i;
            held[i] = collect(ctx, launch(ctx, leave_charge, n, 64 + n));
            assert(budget(ctx) == before - 64 * (i + 1));
        }
        for (Word i = 16; i-- > 0;) {
            for (unsigned j = 0; j < 8; ++j)
                assert(((Word *)held[i])[j] == 64 + wave * 16 + i + j);
            hirsel_core_free_value(ctx, held[i], 64);
            hirsel_core_refunds_drain(ctx);
            assert(budget(ctx) == before - 64 * i);
        }
    }
}

enum { BURST = 48, WAVES = 8 };
static atomic_uint burst[4];

// Hold every stack of a wave until all are dirty. The units then finish back to
// back, so a worker has to pass on many stacks at once.
static uint8_t burst_frame(Word ctx, Word *result, Word *input) {
    assert(!sparse_frame(ctx, result, input));
    atomic_fetch_add(&burst[*input], 1);
    while (atomic_load(&burst[*input]) < BURST) assert(hirsel_core_direct_yield(ctx));
    return 0;
}

static uint8_t cache_turns(Word ctx, Word *result, Word *input) {
    Word initial = budget(ctx);
    meet();
    for (Word round = 0; round < 24; ++round) {
        Word *blocks = live_blocks[*input], n = (4096ul << (round % 6)) - 128;
        for (unsigned i = 0; i < 10; ++i) {
            Allocation a = hirsel_core_alloc(ctx, 0, n, 8, n, false, 0);
            assert(a.ptr);
            blocks[i] = a.ptr;
            Word *p = (Word *)a.ptr;
            for (Word j = 0; j < n / 8; ++j) assert(!p[j]);
            memset(p, *input * 10 + i + 1, n);
        }
        // Hold every allocation through the overlap check. Raw unmap/remap
        // can give the next size class a different base on the same pages.
        meet();
        for (unsigned i = 0; i < 10; ++i) {
            Word a = blocks[i];
            for (unsigned j = 0; j < 40; ++j) {
                if (j == *input * 10 + i) continue;
                Word b = live_blocks[j / 10][j % 10];
                assert(a + n <= b || b + n <= a);
            }
            assert(*(unsigned char *)(a + n - 1) == *input * 10 + i + 1);
        }
        meet();
        for (unsigned i = 0; i < 10; ++i) hirsel_core_free_value(ctx, blocks[i], n);
        meet();
        Spawn s = hirsel_core_spawn(ctx, 10, 4096, &round, sparse_frame, words, 0);
        assert(s.task && !s.status);
        retired[*input][round] = collect(ctx, s.task);
        assert(budget(ctx) == initial);
    }
    for (Word wave = 0; wave < WAVES; ++wave) {
        Word units[BURST];
        atomic_store(&burst[*input], 0);
        for (unsigned i = 0; i < BURST; ++i) units[i] = launch(ctx, burst_frame, *input, 4096);
        for (unsigned i = 0; i < BURST; ++i) assert(collect(ctx, units[i]));
    }
    *result = *input;
    return 0;
}

static uint8_t cache_burst(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word tasks[4];
    for (Word i = 0; i < 4; ++i) tasks[i] = launch(ctx, cache_turns, i, 2 << 20);
    for (Word i = 0; i < 4; ++i) assert(collect(ctx, tasks[i]) == i);
    return 0;
}

static void cache_teardown(Word *input) {
    width = input[35] = 4;
    created = joined = 0;
    assert(!pthread_barrier_init(&ready, NULL, width));
    assert(!hirsel_core_os_run(input, 0, cache_burst));
    assert(created && created == joined);
    assert(!pthread_barrier_destroy(&ready));
    for (unsigned i = 0; i < width; ++i)
        for (unsigned j = 0; j < 24; ++j)
            assert(retired[i][j] && !still_held((void *)retired[i][j]));
}

static void trade(Word ctx, Word i) {
    Allocation a = hirsel_core_alloc(ctx, 0, 64, 8, 64, false, 0);
    assert(a.ptr && budget(ctx) == 192);
    traded[i] = a.ptr;
    meet();
}

// Each unit finalizes a resource another task created, and frees the other finalizer's block.
static uint8_t finalize(Word ctx, Word *result, Word *input) {
    Word i = *input, before = budget(ctx), slot[7];
    meet();
    hirsel_core_finalizer_begin(ctx, owned[i], (Word)slot);
    assert(budget(ctx) == 256);
    trade(ctx, i);
    hirsel_core_free_value(ctx, traded[!i], 64);
    meet();
    hirsel_core_refunds_drain(ctx);
    assert(budget(ctx) == 256);
    trade(ctx, i);
    if (i) hirsel_core_free_value(ctx, traded[0], 64);
    hirsel_core_finalizer_end(ctx, owned[i], (Word)slot);
    if (!i) hirsel_core_free_value(ctx, traded[1], 64);
    assert(budget(ctx) == before);
    *result = 1;
    return 0;
}

static uint8_t finalizers(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Word before = budget(ctx);
    for (unsigned round = 0; round < 64; ++round) {
        Word tasks[2];
        for (Word i = 0; i < 2; ++i) {
            Word args[] = {16, 8, 24, 256};
            Outcome r = hirsel_core_host_io(ctx, 239, 0, (Word)args, 0, 7);
            assert(r.value && !r.error && !r.status);
            owned[i] = r.value;
        }
        for (Word i = 0; i < 2; ++i) tasks[i] = launch(ctx, finalize, i, 4096);
        for (Word i = 0; i < 2; ++i) assert(collect(ctx, tasks[i]) == 1);
        for (Word i = 0; i < 2; ++i) assert(!hirsel_core_host_io(ctx, 239, 0, (Word)(Word[]){owned[i], 24}, 1, 7).error);
        hirsel_core_refunds_drain(ctx);
        assert(budget(ctx) == before);
    }
    return 0;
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

// A list's header: 32 bytes without a charge, marked so that reuse while it is held shows.
static Word header_new(Word ctx, Word mark) {
    Allocation a = hirsel_core_alloc(ctx, 0, 32, 8, 0, false, 0);
    assert(a.ptr);
    for (int i = 0; i < 4; ++i) {
        assert(!((Word *)a.ptr)[i]);
        ((Word *)a.ptr)[i] = mark;
    }
    return a.ptr;
}

static void header_free(Word ctx, Word header, Word mark) {
    for (int i = 0; i < 4; ++i) assert(((Word *)header)[i] == mark);
    hirsel_core_free_value(ctx, header, 0);
}

static Word lent[80];

// Sleeps holding headers and frees them once cancelled. Its canceller frees the lent one.
static uint8_t parked_with_headers(Word ctx, Word *result, Word *input) {
    Word held[40], mark = *input + 1;
    for (int i = 0; i < 40; ++i) held[i] = header_new(ctx, mark);
    lent[*input] = header_new(ctx, mark);
    uint8_t status = parked(ctx, result, input);
    for (int i = 0; i < 40; ++i) header_free(ctx, held[i], mark);
    return status;
}

static uint8_t ordinary(Word ctx, Word *result, Word *input) {
    (void)ctx;
    assert(*input == 37);
    *result = (Word)pthread_self();
    return 0;
}

static Outcome completion(Word ctx, uint8_t mode, Word *args) {
    Outcome r = hirsel_core_host_io(ctx, 255, 0, (Word)args, mode, 11);
    assert(!r.status && !r.error);
    return r;
}

static uint8_t metered_entry(Word ctx, Word *result, Word *input) {
    uint8_t status = hirsel_core_work_steps(ctx, 1, 0, 0, 876);
    if (status) return status;
    assert(*input == 16);
    *result = 42;
    return 0;
}

static void completion_credit(Word ctx, Word n) {
    Word initial = budget(ctx), answer = 0, capacity = 1;
    Unit unit = {.bridge=metered_entry, .layout=words, .input={8}, .output={8}};
    Word bound1[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound1, n));
    Word set = completion(ctx, 0, &capacity).written;
    UnitSpawn child = hirsel_core_spawn_unit(ctx, 10, 1024, &n, &unit, 11);
    assert(child.task && !child.status);
    Word add[] = {set, child.task};
    assert(!completion(ctx, 1, add).written);
    assert(hirsel_core_step_remaining(ctx) == n - n / 2);
    Word take[] = {set, 0, 0, 0, 0, (Word)&answer};
    Outcome r = completion(ctx, 5, take);
    assert(!take[0]);
    if (n == 1) {
        assert(r.value == 1 && r.written && !answer);
        hirsel_core_causes_drop(r.written);
    } else {
        assert(!r.value && !r.written && answer == 42);
    }
    Word remaining = n == 1 ? 1 : n - 1;
    assert(hirsel_core_step_remaining(ctx) == remaining);
    assert(!completion(ctx, 7, (Word *)set).value);
    assert(hirsel_core_step_remaining(ctx) == remaining);
    hirsel_core_step_leave(ctx);
    assert(budget(ctx) == initial);
}

static uint8_t placement(Word ctx, Word config, Word out) {
    (void)out;
    ++entries;
    assert(!created && !joined && pthread_equal(pthread_self(), initial_thread));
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
    Outcome limited = hirsel_core_host_io(ctx, 98, 10, 3, 1, 11);
    assert(!limited.error && !limited.status && limited.value != 10);
    assert(hirsel_core_host_io(ctx, 98, limited.value, 0, 0, 11).value == 3);
    for (unsigned bit = 0; bit < 32; ++bit) {
        args[0] = limited.value ^ ((Word)1 << bit);
        assert(cores(ctx, root, 3, (Word)args).error == 1 && !created);
    }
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

    completion_credit(ctx, 16);
    completion_credit(ctx, 1);

    Allocation parent = hirsel_core_cores_split(ctx, root, 1);
    assert(parent.ptr && !parent.requested && !hirsel_core_cores_available(root));
    r = cores(ctx, parent.ptr, 1, 1);
    assert(r.value && !r.error && budget(ctx) == initial - 128);
    Word child = r.value;
    unit.bridge = exclusive;
    args[0] = limited.value;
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
    Word until[] = {s.task, 0, 1, 3, 0, (Word)&owner};
    r = completion(ctx, 6, until);
    assert(r.value == 5 && until[0] == s.task && !hirsel_core_cores_available(root));
    Word cap = 1;
    Word set = completion(ctx, 0, &cap).written;
    Word add[] = {set, s.task}, remove[] = {set, 0};
    assert(!completion(ctx, 1, add).written);
    assert(completion(ctx, 2, remove).written == s.task);
    assert(completion(ctx, 1, add).written == 1 && !hirsel_core_cores_available(root));
    assert(completion(ctx, 4, &set).value == 3);
    assert(completion(ctx, 2, (Word[]){set, 1}).written == s.task);
    assert(!completion(ctx, 7, (Word *)set).value && !hirsel_core_cores_available(root));
    TryJoin j = hirsel_core_try_join(ctx, s.task, &owner);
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
            created = joined = 0;
            expected = counts[i];
            input[38] = expected + 1;
            assert(!run_cores(input, network) && entries == i + 1);
            assert(created == (expected == 1 ? 4 : 0) && created == joined);
        }
        assert(created && created == joined);
    }
}

static uint8_t echo(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    return 0;
}

static uint8_t short_entry(Word ctx, Word config, Word out) {
    (void)ctx; (void)config; (void)out;
    assert(!created && pthread_equal(initial_thread, pthread_self()));
    ++entries;
    return 0;
}

static unsigned early;

static uint8_t held(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    meet();
    return 0;
}

static uint8_t fresh_values(Word ctx, Word *result, Word *input) {
    Word n = input[0], grant = input[1];
    assert(budget(ctx) == grant);
    Grant outer = hirsel_core_byte_grant(ctx, 0);
    assert(outer.kind == 1 && outer.limit == grant);
    for (Word j = 0; j < n; ++j) {
        assert(result[j] == 0);
        result[j] = grant + j;
    }
    assert(input[0] == n && input[1] == grant);
    return 0;
}

static uint8_t pass_charge(Word ctx, Word *result, Word *input) {
    if (*input > 0) {
        *result = collect(ctx, launch(ctx, pass_charge, *input - 1, budget(ctx) / 2));
    } else {
        Allocation a = hirsel_core_alloc(ctx, 0, 64, 8, 64, false, 0);
        assert(a.ptr);
        *result = a.ptr;
    }
    return 0;
}

// Units that follow one another leave workers of a wide pool without a thread.
static uint8_t one_by_one(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    for (Word i = 0; i < 64; ++i) assert(collect(ctx, launch(ctx, echo, i, 4096)) == i);
    Word before = budget(ctx);
    Word held[16];
    for (Word i = 0; i < 16; ++i) {
        held[i] = collect(ctx, launch(ctx, pass_charge, i % 4, 4096));
        *(Word *)held[i] = i;
        assert(budget(ctx) == before - (i + 1) * 64);
    }
    for (Word i = 16; i-- > 0;) {
        assert(*(Word *)held[i] == i);
        hirsel_core_free_value(ctx, held[i], 64);
        hirsel_core_refunds_drain(ctx);
        assert(budget(ctx) == before - i * 64);
    }
    for (Word n = 1; n <= 9; ++n) {
        for (Word m = 2; m <= 9; ++m) {
            Word grant = 1024 + n * 10 + m, input[9] = {n, grant}, result[9] = {0};
            Word in = m * sizeof(Word), out_size = n * sizeof(Word);
            Unit unit = {.bridge=fresh_values, .layout={{in, 8, in, 0}, {out_size, 8, out_size, 0}},
                         .input={in}, .output={out_size}};
            UnitSpawn child = hirsel_core_spawn_unit(ctx, 10, grant, input, &unit, 0);
            assert(child.task && !child.status);
            Join join = hirsel_core_join(ctx, child.task, result, 0);
            assert(!join.kind && !join.status && budget(ctx) == before);
            for (Word j = 0; j < n; ++j) assert(result[j] == grant + j);
        }
    }
    return 0;
}

static uint8_t first_unit(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    assert(created == early);
    // The width counts the CPUs of the start, not those of the first unit.
    cpu_set_t one;
    CPU_ZERO(&one);
    CPU_SET(sched_getcpu(), &one);
    assert(!sched_setaffinity(0, sizeof one, &one));
    // The barrier needs a thread for each worker, and a wider pool would start
    // one more for the last unit.
    Word tasks[8], n = width - early;
    for (unsigned i = 0; i < n; ++i) tasks[i] = launch(ctx, held, 0, 4096);
    Word last = launch(ctx, echo, 9, 4096);
    meet();
    for (unsigned i = 0; i < n; ++i) collect(ctx, tasks[i]);
    assert(collect(ctx, last) == 9 && created == width);
    return 0;
}

static void startup(void) {
    Word params[] = {9, 0, 12, 0};
    Word input[40] = {1048576, [5]=1 << 9, [7]=(Word)params, [8]=1};
    // A run that spawns no unit starts no thread, whatever its width.
    Word widths[] = {0, 1, 8};
    for (unsigned i = 0; i < 6; ++i) {
        input[35] = widths[i % 3];
        input[5] = 1 << 9 | (i < 3 ? 0 : pool_reach);
        assert(!hirsel_core_os_run(input, 0, short_entry) && entries == i + 1 && !created && !joined);
    }
    width = input[35] = 8;
    assert(!hirsel_core_os_run(input, 0, one_by_one) && created < width && created == joined);
    // Limit this law's inherited affinity on hosts with large CPU sets.
    cpu_set_t old, limited;
    assert(!sched_getaffinity(0, sizeof old, &old));
    CPU_ZERO(&limited);
    unsigned count = 0;
    for (int i = 0; i < CPU_SETSIZE && count < 4; ++i) {
        if (CPU_ISSET(i, &old)) { CPU_SET(i, &limited); ++count; }
    }
    uint8_t modes[] = {0, 1, 2};
    input[5] |= pool_reach | (1 << 12);
    input[8] = 2;
    input[35] = 0;
    input[36] = (Word)modes;
    for (unsigned n = 0; n <= 3; ++n) {
        unsigned lanes = n == 0 ? 0 : n - 1;
        assert(count && !sched_setaffinity(0, sizeof limited, &limited));
        // The interface in mode 1 starts a thread of its own. The one in
        // mode 2 takes the initial thread, so the root starts another.
        early = lanes;
        width = (count > lanes ? count - lanes : 1) + early;
        input[37] = n;
        created = joined = 0;
        assert(!pthread_barrier_init(&ready, NULL, width - early + 1));
        assert(!hirsel_core_os_run(input, 0, first_unit) && created && created == joined);
        assert(!pthread_barrier_destroy(&ready));
    }
    assert(!sched_setaffinity(0, sizeof old, &old));
}

static Word caller(Word *args) {
    (void)args;
    return (Word)pthread_self();
}

// Before its first unit a root makes its own calls, whatever the pool's width.
// The worker pool outlives its units, so a root that has joined every one
// still takes a helper.
static uint8_t pooled_call(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word call[6] = {(Word)caller, [4]=1UL << 8}, args[2] = {0}, thread;
    assert(!hirsel_core_foreign_call(ctx, call, args, &thread, 0));
    assert(pthread_equal((pthread_t)thread, initial_thread) && !created);
    assert(collect(ctx, launch(ctx, echo, 9, 4096)) == 9);
    assert(!hirsel_core_foreign_call(ctx, call, args, &thread, 0));
    assert(!pthread_equal((pthread_t)thread, initial_thread) && !pthread_equal((pthread_t)thread, pthread_self()));
    return 0;
}

static void foreign_calls(void) {
    Word params[] = {9, 0, 12, 0};
    Word input[40] = {1048576, [5]=(1 << 9) | (1 << 12), [7]=(Word)params, [8]=2};
    for (unsigned requested = 0; requested <= 2; ++requested) {
        width = (requested ? requested : 2) + 4;
        input[35] = requested;
        created = joined = 0;
        assert(!hirsel_core_os_run(input, 0, pooled_call) && created && created == joined);
    }
}

static uint8_t stepped(Word ctx, Word *result, Word *input) {
    Word bound2[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound2, 65539));
    assert(!hirsel_core_work_steps(ctx, 65536, 0, 0, 311));
    assert(hirsel_core_direct_yield(ctx) && hirsel_core_step_remaining(ctx) == 3);
    assert(!hirsel_core_work_steps(ctx, 3, 0, 0, 312));
    assert(hirsel_core_work_steps(ctx, 1, 0, 0, 313) == 1);
    Catch p = hirsel_core_step_catch(ctx);
    assert(p.caught && p.site == 313);
    *result = *input;
    return 0;
}

static Word monotonic(void) {
    struct timespec ts;
    assert(!clock_gettime(CLOCK_MONOTONIC, &ts));
    return (Word)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

extern Transfer hirsel_core_receive_until(Word, Word, Word *, uint8_t, Word, Word, Word);

enum { WAITERS = 1000 };
static Channel blocked[WAITERS + 1];
static Word next_at;

static uint8_t wait_channel(Word ctx, Word *result, Word *input) {
    Word index = *input, value;
    Transfer r = hirsel_core_receive_until(ctx, blocked[index].receiver, &value,
                                          index == WAITERS, 3, next_at, 0);
    assert(!r.status);
    if (index == WAITERS) {
        assert(r.kind == 1 && monotonic() >= next_at);
    } else {
        assert(!r.kind && value == index);
    }
    *result = index;
    return 0;
}

static uint8_t short_deadlines(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    int saved = prctl(PR_GET_TIMERSLACK), fds[2];
    assert(saved > 0 && !pipe(fds));
    const int slack[] = {1, 73000};
    const Word delays[] = {0, 10000, 25000, 100000, 250000};
    for (unsigned i = 0; i < sizeof slack / sizeof *slack; ++i) {
        assert(!prctl(PR_SET_TIMERSLACK, (unsigned long)slack[i]));
        for (unsigned j = 0; j < sizeof delays / sizeof *delays; ++j) {
            Word at = monotonic() + delays[j];
            Outcome r = hirsel_core_host_wait_until(ctx, 3, at, 0);
            assert(!r.error && !r.status && monotonic() >= at);
            assert(prctl(PR_GET_TIMERSLACK) == slack[i]);
            at = monotonic() + delays[j];
            assert(!hirsel_core_io_wait(ctx, fds[0], 1, 0, at, 0, false));
            assert(monotonic() >= at && prctl(PR_GET_TIMERSLACK) == slack[i]);
        }
    }
    assert(!prctl(PR_SET_TIMERSLACK, (unsigned long)saved));
    assert(!close(fds[0]) && !close(fds[1]));
    return 0;
}

static uint8_t one_deadline(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word tasks[WAITERS + 1];
    for (Word i = 0; i <= WAITERS; ++i) {
        blocked[i] = hirsel_core_channel_new(ctx, 1, words.input, 0);
        assert(blocked[i].receiver);
        if (i == WAITERS) next_at = monotonic() + 100000000;
        Spawn s = hirsel_core_spawn(ctx, 10, 4096, &i, wait_channel, words, 0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
        assert(hirsel_core_direct_yield(ctx));
    }
    // With no runnable task, the dispatcher's first entry must give the deadline.
    assert(*(Word *)(ctx + 160) == tasks[WAITERS]);
    assert(collect(ctx, tasks[WAITERS]) == WAITERS);
    for (Word i = WAITERS; i > 0; --i) {
        Word index = i - 1;
        Transfer r = hirsel_core_send(ctx, blocked[index].sender, &index, 0);
        assert(r.kind == 1 && !r.status);
        assert(collect(ctx, tasks[index]) == index);
    }
    for (Word i = 0; i <= WAITERS; ++i) {
        hirsel_core_sender_drop(blocked[i].sender);
        assert(!hirsel_core_receiver_drop(ctx, blocked[i].receiver));
    }
    return 0;
}

static Word due[WAITERS], woken[WAITERS];
static unsigned expired;

static uint8_t wait_due(Word ctx, Word *result, Word *input) {
    Word index = *input, value;
    Transfer r = hirsel_core_receive_until(ctx, blocked[index].receiver, &value, 1, 3, due[index], 0);
    assert(!r.status);
    if (r.kind == 1) {
        assert(monotonic() >= due[index]);
        woken[expired++] = index;
    } else {
        assert(value == index);
    }
    *result = index;
    return 0;
}

// Deadlines wake their tasks in order, and equal ones in the order they were set,
// whatever that order is and whichever others a message answered first.
static uint8_t many_deadlines(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word tasks[WAITERS];
    bool early = false;
    for (Word lead = 50000000; !early; lead *= 4) {
        Word start = monotonic() + lead;
        unsigned answered = 0;
        expired = 0;
        for (Word i = 0; i < WAITERS; ++i) {
            blocked[i] = hirsel_core_channel_new(ctx, 1, words.input, 0);
            assert(blocked[i].receiver);
            due[i] = start + i * 377 % WAITERS / 8 * 80000;
            Spawn s = hirsel_core_spawn(ctx, 10, 4096, &i, wait_due, words, 0);
            assert(s.task && !s.status);
            tasks[i] = s.task;
            assert(hirsel_core_direct_yield(ctx));
        }
        for (Word i = 0; i < WAITERS; i += 3, ++answered) {
            Transfer r = hirsel_core_send(ctx, blocked[i].sender, &i, 0);
            assert(r.kind == 1 && !r.status);
        }
        early = monotonic() < start;
        for (Word i = 0; i < WAITERS; ++i) {
            assert(collect(ctx, tasks[i]) == i);
            hirsel_core_sender_drop(blocked[i].sender);
            assert(!hirsel_core_receiver_drop(ctx, blocked[i].receiver));
        }
        if (early) {
            assert(expired == WAITERS - answered);
            for (unsigned i = 1; i < expired; ++i) {
                Word a = woken[i - 1], b = woken[i];
                assert(due[a] < due[b] || (due[a] == due[b] && a < b));
            }
        }
    }
    return 0;
}

static const Word stuck = 20000000000;
static atomic_uint occupied, computing, completed, in_time;
static Word lead, expires, cancel_at;
static unsigned timer_case;

static uint8_t hold_worker(Word ctx, Word *result, Word *input) {
    (void)ctx;
    atomic_store(*input ? &computing : &occupied, 1);
    while (atomic_load(*input ? &completed : &computing) < (unsigned)(1 + (*input && timer_case == 2))) {
        assert(monotonic() < expires + stuck);
        sched_yield();
    }
    *result = *input;
    return 0;
}

static uint8_t wait_for_clock(Word ctx, Word *result, Word *input) {
    Word at = *input;
    Outcome r = hirsel_core_host_io(ctx, 248, 3, at, 0, 0);
    Word stamp = monotonic();
    assert(!r.status && (!r.error || r.error == 7));
    if (!r.error) assert(stamp >= at);
    if (at == expires || timer_case == 2) {
        assert(!atomic_load(&in_time) || stamp < cancel_at + 1000000000);
        assert(atomic_fetch_add(&completed, 1) <= (unsigned)(timer_case == 2));
    }
    *result = r.error;
    return 0;
}

// Whether `t` was seen parked. A timer that comes `due` first may have ended the
// wait already; a wait without one passes 0.
static bool await_park(Word t, Word due) {
    Word limit = monotonic() + stuck;
    while (!(__atomic_load_n((Word *)(t + 192), __ATOMIC_ACQUIRE) & (1UL << 19))) {
        if (due && monotonic() >= due) return false;
        assert(monotonic() < limit);
        sched_yield();
    }
    return true;
}

// Hold one worker until the other has parked the timers and entered compute.
// The first worker must then be able to fire or withdraw the second's timers.
// A run that does not get there before the first timer comes due is repeated with
// a longer lead.
static uint8_t timer_ownership(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    occupied = computing = completed = in_time = 0;
    cancel_at = monotonic() + lead;
    expires = cancel_at + (timer_case == 1 ? 3000000000UL : 0);
    Word hold = launch(ctx, hold_worker, 0, 4096);
    while (!atomic_load(&occupied)) sched_yield();
    Word sleeper = launch(ctx, wait_for_clock, expires, 4096);
    bool parked = await_park(sleeper, cancel_at);
    Word alarm_task = 0;
    if (timer_case) {
        alarm_task = launch(ctx, wait_for_clock, cancel_at + (timer_case == 2 ? 20000000 : 0), 4096);
        parked = await_park(alarm_task, cancel_at) && parked;
    }
    Word cpu = launch(ctx, hold_worker, 1, 4096);
    while (!atomic_load(&computing)) sched_yield();
    parked = parked && monotonic() < cancel_at;
    atomic_store(&in_time, parked);
    if (timer_case == 1) {
        assert(!collect(ctx, alarm_task));
        hirsel_core_cancel(ctx, sleeper);
    } else if (timer_case == 2) {
        while (monotonic() < expires) sched_yield();
        hirsel_core_cancel(ctx, sleeper);
        assert(!collect(ctx, alarm_task));
    }
    Word error = collect(ctx, sleeper);
    if (parked && timer_case != 2) assert(error == (timer_case == 1 ? 7 : 0));
    assert(!collect(ctx, hold) && collect(ctx, cpu) == 1 && completed == (unsigned)(1 + (timer_case == 2)));
    return 0;
}

static uint8_t timed(Word ctx, Word *result, Word *input) {
    Word at = monotonic() + (8 - *input) * 1000000;
    Outcome r = hirsel_core_host_io(ctx, 248, 3, at, 0, 0);
    assert(!r.status && !r.error && monotonic() >= at);
    *result = *input;
    return 0;
}

static uint8_t virtual_wait(Word ctx, Word *result, Word *input) {
    Outcome r = hirsel_core_host_io(ctx, 248, *input, 73, 0, 0);
    assert(!r.status && r.error == 7);
    *result = r.error;
    return 0;
}

static uint8_t contention(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word before = budget(ctx), tasks[80];
    atomic_store(&started, 0);
    atomic_store(&released, 0);
    for (unsigned i = 0; i < 80; ++i) tasks[i] = launch(ctx, parked_with_headers, i, 4096);
    while (atomic_load(&started) != 80) { if (!hirsel_core_direct_yield(ctx)) sched_yield(); }
    // With one worker this overflows the injection inbox before any
    // cancelled helper runs. Every handle must still finish exactly once.
    for (unsigned i = 0; i < 80; ++i) hirsel_core_cancel(ctx, tasks[i]);
    for (unsigned i = 0; i < 80; ++i) header_free(ctx, lent[i], i + 1);
    for (unsigned i = 0; i < 80; ++i) assert(collect(ctx, tasks[i]) == i);
    assert(atomic_load(&released) == 80 && budget(ctx) == before);
    for (unsigned i = 0; i < 8; ++i) tasks[i] = launch(ctx, timed, i, 4096);
    for (unsigned i = 0; i < 8; ++i) assert(collect(ctx, tasks[i]) == i);
    assert(collect(ctx, launch(ctx, stepped, 42, 65536)) == 42 && budget(ctx) == before);
    Outcome clock = hirsel_core_provide_clock(ctx, 0, 0, 0);
    assert(!clock.status && clock.value && clock.written);
    for (unsigned i = 0; i < 80; ++i) tasks[i] = launch(ctx, virtual_wait, clock.value, 4096);
    Outcome next = hirsel_core_clock_idle(ctx, clock.written, 0);
    assert(!next.status && next.written && next.value == 73);
    for (unsigned i = 0; i < 80; ++i) hirsel_core_cancel(ctx, tasks[i]);
    // Idle must wait for the other units to retire their timers before any join.
    next = hirsel_core_clock_idle(ctx, clock.written, 0);
    assert(!next.status && !next.written);
    for (unsigned i = 0; i < 80; ++i) assert(collect(ctx, tasks[i]) == 7);
    return 0;
}

enum { CLOCKS = 24, SLEEPERS = 3 };
static struct { Word value, hand; } clocks[CLOCKS];
static Word directory;

static uint8_t drive(Word ctx, Word *result, Word *input) {
    for (;;) {
        Outcome next = hirsel_core_clock_idle(ctx, clocks[*input].hand, 0);
        assert(!next.status);
        if (!next.written) break;
        assert(!hirsel_core_clock_advance_to(ctx, clocks[*input].hand, next.value, 0).status);
    }
    *result = 0;
    return 0;
}

static uint8_t calls_at_deadlines(Word ctx, Word *result, Word *input) {
    Word clock = *input % CLOCKS, sleeper = *input / CLOCKS;
    for (Word at = 1 + sleeper; at <= 12; at += SLEEPERS) {
        Outcome r = hirsel_core_host_wait_until(ctx, clocks[clock].value, at, 0);
        assert(!r.status && !r.error);
    }
    // Only an advanced clock lets this call reach the port.
    Buffer path = {"x", 1, 0};
    StatOutcome r = hirsel_core_host_stat(ctx, 46, directory, &path, 0, 0);
    assert(!r.outcome.status && r.outcome.error);
    *result = 0;
    return 0;
}

static uint8_t forever(Word ctx, Word *result, Word *input) {
    Outcome r = hirsel_core_host_wait_until(ctx, clocks[*input].value, UINT64_MAX, 0);
    assert(!r.status && r.error == 7);
    *result = r.error;
    return 0;
}

static uint8_t closes(Word ctx, Word *result, Word *input) {
    hirsel_core_hostfile_drop(ctx, clocks[*input].hand);
    *result = 0;
    return 0;
}

static uint8_t idle_once(Word ctx, Word *result, Word *input) {
    Outcome next = hirsel_core_clock_idle(ctx, clocks[*input].hand, 0);
    assert(!next.status);
    *result = 0;
    return 0;
}

static unsigned serve(Word ctx, Word port) {
    for (unsigned calls = 0;; ++calls) {
        Outcome call = hirsel_core_port_next(ctx, port, 0);
        assert(!call.status && !call.error);
        if (!call.written) return calls;
        Outcome r = hirsel_core_port_reply(ctx, port, call.value, 1, 1, 0, 0, 0, 0, 0, 0);
        assert(!r.status && !r.error);
    }
}

// A port ends exactly when no idle hand can still reach a pending deadline.
// Ending early loses calls. A timer counted after it retired, or after its
// hand closed, keeps the port open forever.
static uint8_t deadlines(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Outcome dir = hirsel_core_provide_dir(ctx, 16384, 0);
    assert(dir.value && dir.written);
    directory = dir.value;
    for (unsigned round = 0; round < 8; ++round) {
        Word sleepers[CLOCKS * SLEEPERS], drivers[CLOCKS];
        for (unsigned i = 0; i < CLOCKS; ++i) {
            Outcome clock = hirsel_core_provide_clock(ctx, 0, 0, 0);
            assert(clock.value && clock.written);
            clocks[i].value = clock.value;
            clocks[i].hand = clock.written;
            drivers[i] = launch(ctx, drive, i, 4096);
        }
        for (unsigned i = 0; i < CLOCKS * SLEEPERS; ++i) sleepers[i] = launch(ctx, calls_at_deadlines, i, 4096);
        assert(serve(ctx, dir.written) == CLOCKS * SLEEPERS);
        for (unsigned i = 0; i < CLOCKS * SLEEPERS; ++i) collect(ctx, sleepers[i]);
        for (unsigned i = 0; i < CLOCKS; ++i) collect(ctx, drivers[i]);

        // Idle entry and exit, closing and cancelled timers race on every clock.
        Word waits[CLOCKS], idles[CLOCKS], drops[CLOCKS];
        for (unsigned i = 0; i < CLOCKS; ++i) {
            waits[i] = launch(ctx, forever, i, 4096);
            idles[i] = launch(ctx, idle_once, i, 4096);
        }
        for (unsigned i = 0; i < CLOCKS; ++i) {
            drops[i] = launch(ctx, closes, i, 4096);
            if (i & 1) hirsel_core_cancel(ctx, waits[i]);
        }
        assert(!serve(ctx, dir.written));
        for (unsigned i = 0; i < CLOCKS; ++i) {
            hirsel_core_cancel(ctx, waits[i]);
            assert(collect(ctx, waits[i]) == 7);
            collect(ctx, idles[i]);
            collect(ctx, drops[i]);
        }
        assert(!serve(ctx, dir.written));
    }
    hirsel_core_hostfile_drop(ctx, dir.written);
    return 0;
}

enum { EXCHANGES = 20000, TICKS = 200 };
static Channel request, reply;
static bool connected;
static atomic_int sleeping[2];

static void put(Word ctx, Channel c, Word value) {
    if (connected) conn_put(ctx, c, value);
    else assert(hirsel_core_send(ctx, c.sender, &value, 0).kind == 1);
}

static Word take(Word ctx, Channel c) {
    Word value;
    if (connected) return conn_take(ctx, c);
    assert(hirsel_core_receive(ctx, c.receiver, &value, 0).kind == 1);
    return value;
}

static uint8_t answer(Word ctx, Word *result, Word *input) {
    for (Word i = 0; i < *input; ++i) {
        assert(take(ctx, request) == i);
        put(ctx, reply, i);
    }
    *result = 0;
    return 0;
}

static uint8_t ask(Word ctx, Word *result, Word *input) {
    for (Word i = 0; i < *input; ++i) {
        put(ctx, request, i);
        assert(take(ctx, reply) == i);
    }
    *result = 0;
    return 0;
}

static uint8_t siblings(Word ctx, Word *result, Word *input) {
    Spawn s = hirsel_core_spawn(ctx, 10, 16384, input, answer, words, 0);
    assert(s.task && !s.status && !ask(ctx, result, input));
    return collect(ctx, s.task);
}

static uint8_t ticks(Word ctx, Word *result, Word *input) {
    atomic_store(&sleeping[*input], gettid());
    for (Word at = 1 + *input; at <= TICKS; ++at) {
        Outcome r = hirsel_core_host_wait_until(ctx, clocks[0].value, at, 0);
        assert(!r.status && !r.error);
    }
    *result = 0;
    return 0;
}

static Word place(Word ctx, Word cores, Body body, Word input) {
    Unit unit = {.bridge=body, .layout=words, .input={8}, .output={8}};
    UnitSpawn s = cores ? hirsel_core_spawn_unit_on(ctx, 10, cores, 65536, &input, &unit, 0)
                        : hirsel_core_spawn_unit(ctx, 10, 65536, &input, &unit, 0);
    assert(s.task && !s.status);
    return s.task;
}

// How often a thread has blocked. A spurious wake of a parked one adds a block.
static unsigned long blocks(int tid, bool parked) {
    char path[64], line[128], state = 0;
    unsigned long count = 0;
    do {
        snprintf(path, sizeof path, "/proc/self/task/%d/status", tid);
        FILE *f = fopen(path, "r");
        assert(f);
        while (fgets(line, sizeof line, f)) {
            sscanf(line, "State: %c", &state);
            sscanf(line, "voluntary_ctxt_switches: %lu", &count);
        }
        fclose(f);
    } while (parked && state != 'S' && !sched_yield());
    return count;
}

static uint8_t dedicated(Word ctx, Word config, Word out) {
    (void)out;
    Word root = hirsel_core_entry_grant(config, 23, 0), sleepers[2];
    Outcome clock = hirsel_core_provide_clock(ctx, 0, 0, 0);
    assert(root && clock.value && clock.written);
    clocks[0].value = clock.value;
    clocks[0].hand = clock.written;
    request = hirsel_core_channel_new(ctx, 1, words.input, 0);
    reply = hirsel_core_channel_new(ctx, 1, words.input, 0);
    assert(request.sender && reply.sender);
    connected = false;
    int idle[3] = {getpid()};
    for (unsigned i = 0; i < 2; ++i) {
        atomic_store(&sleeping[i], 0);
        sleepers[i] = place(ctx, root, ticks, i);
        while (!(idle[i + 1] = atomic_load(&sleeping[i]))) sched_yield();
    }
    unsigned long before = 0, after = 0;
    for (unsigned i = 0; i < 3; ++i) before += blocks(idle[i], i != 0);
    // A send between tasks of one unit concerns no other thread. The initial
    // thread hands the root to the pool at the join and then sleeps.
    collect(ctx, place(ctx, root, siblings, EXCHANGES));
    for (unsigned i = 0; i < 3; ++i) after += blocks(idle[i], false);
    assert(after - before < 64);
    hirsel_core_sender_drop(request.sender);
    hirsel_core_sender_drop(reply.sender);
    assert(!hirsel_core_receiver_drop(ctx, request.receiver) && !hirsel_core_receiver_drop(ctx, reply.receiver));

    request = conn_open(ctx);
    reply = conn_open(ctx);
    connected = true;
    // Both sides park for nearly every value, so one lost wake hangs here.
    for (unsigned pooled = 0; pooled < 2; ++pooled) {
        Word other = place(ctx, pooled ? 0 : root, answer, EXCHANGES);
        collect(ctx, place(ctx, root, ask, EXCHANGES));
        collect(ctx, other);
    }

    // Only the clock's hand can wake these units, once for each tick.
    Word done, hand = 0;
    assert(!drive(ctx, &done, &hand));
    for (unsigned i = 0; i < 2; ++i) collect(ctx, sleepers[i]);
    conn_close(ctx, request);
    conn_close(ctx, reply);
    return 0;
}

static void dedicated_wakes(void) {
    Word params[] = {9, 0, 2, 0, 23, 0};
    Word input[40] = {1048576, [5]=(1 << 9) | 4 | (1 << 23), [7]=(Word)params, [8]=3, [38]=4 + 1};
    for (unsigned requested = 1; requested <= 2; ++requested) {
        width = requested + 6;
        input[35] = requested;
        created = joined = 0;
        assert(!hirsel_core_os_run(input, 0, dedicated) && created && created == joined);
    }
}

enum { OPEN, ARMED, HELD, ASKED };
static atomic_int gate, heard;

// Holds one poll, after its unit has cleared the pending word, until another
// thread has had time to look for work.
Word __wrap_hirsel_core_shared_poll(Word ctx, Word pass) {
    int armed = ARMED;
    if (atomic_compare_exchange_strong(&gate, &armed, HELD)) {
        while (atomic_load(&gate) == HELD) sched_yield();
        assert(!usleep(20000));
    }
    return __real_hirsel_core_shared_poll(ctx, pass);
}

static void await_hold(void) {
    while (atomic_load(&gate) != HELD) sched_yield();
    atomic_store(&gate, ASKED);
}

static uint8_t told(Word ctx, Word *result, Word *input) {
    Word cross[] = {8, 0, 0};
    Channel local = hirsel_core_conn_new(ctx, 1, 16, cross, 8, 0);
    Channel notes = hirsel_core_channel_new(ctx, 1, words.input, 0);
    Outcome set = hirsel_core_host_shared_receive(ctx, notes.sender, 77, 0);
    assert(local.sender && notes.sender && set.value && !set.error);
    Word watch[] = {local.receiver, 1};
    assert(!hirsel_core_host_io(ctx, 221, set.value, (Word)watch, 21, 0).error);
    assert(!hirsel_core_conn_send(ctx, local.sender, input, 0, false).kind);
    // Only the held poll can end this wait.
    atomic_store(&gate, ARMED);
    assert(hirsel_core_receive(ctx, notes.receiver, result, 0).kind == 1 && *result == 77);
    atomic_store(&heard, 1);
    assert(!hirsel_core_host_io(ctx, 221, set.value, (Word)watch, 23, 0).error);
    hirsel_core_client_drop(ctx, local.sender);
    hirsel_core_sender_drop(notes.sender);
    assert(!hirsel_core_inbox_drop(ctx, local.receiver) && !hirsel_core_receiver_drop(ctx, notes.receiver));
    return 0;
}

static uint8_t idles(Word ctx, Word *result, Word *input) {
    await_hold();
    Outcome next = hirsel_core_clock_idle(ctx, clocks[0].hand, 0);
    assert(!next.status && !next.written && atomic_load(&heard));
    *result = *input;
    return 0;
}

// A poll about to wake a task is work. Neither an idling hand nor, for a unit
// with a thread of its own, the sleeping pool may take the run for quiet.
static uint8_t held_polls(Word ctx, Word config, Word out) {
    (void)out;
    Word root = hirsel_core_entry_grant(config, 23, 0);
    Outcome clock = hirsel_core_provide_clock(ctx, 0, 0, 0);
    assert(root && clock.value && clock.written);
    clocks[0].hand = clock.written;
    atomic_store(&heard, 0);
    Word waiter = place(ctx, 0, told, 5);
    collect(ctx, place(ctx, 0, idles, 0));
    assert(collect(ctx, waiter) == 77);
    waiter = place(ctx, root, told, 5);
    await_hold();
    assert(collect(ctx, waiter) == 77);
    return 0;
}

static Word tripwire, tripwire_size;
static int wire[2];
static atomic_int tripped;

// A quiet scan reads whether a sleeping task's wait has ended only in its last
// pass, after it has read every newer task. The descriptor becomes ready at that
// moment, and the poller has time to retire the wait before the scan goes on.
static void trip(int sig, siginfo_t *info, void *context) {
    (void)context;
    if ((Word)info->si_addr - tripwire >= tripwire_size) {
        signal(sig, SIG_DFL);
        return;
    }
    if (mprotect((void *)tripwire, tripwire_size, PROT_READ | PROT_WRITE)) abort();
    if (!atomic_exchange(&tripped, 1)) {
        if (write(wire[1], "x", 1) != 1) abort();
        usleep(50000);
    }
}

static uint8_t reads_then_calls(Word ctx, Word *result, Word *input) {
    for (unsigned tries = 0; !atomic_load(&tripped); ++tries) {
        assert(tries < 30);
        // The server parks first, while no descriptor holds its port open.
        assert(!usleep(20000));
        struct timespec now;
        assert(!clock_gettime(CLOCK_MONOTONIC, &now));
        Word deadline = ((Word)now.tv_sec + 1) * 1000000000 + (Word)now.tv_nsec;
        assert(!mprotect((void *)tripwire, tripwire_size, PROT_NONE));
        hirsel_core_io_wait(ctx, (Word)wire[0], 1, 0, deadline, 0, false);
    }
    // A server told too early to end looks once more for a call. This one is later.
    assert(!usleep(20000));
    Buffer path = {"x", 1, 0};
    StatOutcome r = hirsel_core_host_stat(ctx, 46, directory, &path, 0, 0);
    assert(!r.outcome.status && r.outcome.error);
    *result = *input;
    return 0;
}

// Sleeps with the frames below its padding at one place in their pages for one
// `*input`, and moved up by as much as `*input` grows.
static uint8_t perched(Word ctx, Word *result, Word *input) {
    Word top = (Word)__builtin_alloca(16);
    volatile char *pad = __builtin_alloca(tripwire_size + ((top - *input) & (tripwire_size - 1)));
    pad[0] = 1;
    Outcome r = hirsel_core_host_wait_until(ctx, clocks[0].value, UINT64_MAX, 0);
    assert(!r.status && r.error == 7 && pad[0] == 1);
    *result = r.error;
    return 0;
}

// The ticket of the clock's only wait, once its task has parked. Its
// timer is at word 2, and word 9 says whether the wait has ended.
static Word *parked_ticket(Word ctx, Word cell) {
    Outcome next = hirsel_core_clock_idle(ctx, clocks[0].hand, 0);
    assert(!next.status && next.written == 1 && next.value == UINT64_MAX);
    return (Word *)((Word *)cell)[12] - 2;
}

// A server hears the end only if no task can still call it. The last descriptor
// wait may end while the scan runs, and its task is then about to call.
static uint8_t last_descriptor(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    tripwire_size = (Word)sysconf(_SC_PAGESIZE);
    Outcome clock = hirsel_core_provide_clock(ctx, 0, 0, 0);
    assert(clock.value && clock.written);
    clocks[0].value = clock.value;
    clocks[0].hand = clock.written;
    Word cell = hirsel_core_provider_pin(ctx, clock.value);
    assert(cell);
    Word sleeper = place(ctx, 0, perched, 0);
    Word *ticket = parked_ticket(ctx, cell), *word = ticket - 128;
    while (word < ticket + 128 && (word[0] || word[1] != ((Word)ticket | 1) || word[2] != UINT64_MAX)) ++word;
    assert(word < ticket + 128);
    // Every pass reads the wait word. A page boundary between it and the ticket's
    // word leaves the last pass alone on the tripwire.
    Word split = (Word)(word > ticket ? word : ticket + 9) & ~15UL;
    long apart = word - ticket;
    hirsel_core_cancel(ctx, sleeper);
    assert(collect(ctx, sleeper) == 7);
    // The scan reads the oldest task last.
    sleeper = place(ctx, 0, perched, -split);
    ticket = parked_ticket(ctx, cell);
    hirsel_core_provider_unpin(cell);
    tripwire = (Word)(ticket + 9) & ~(tripwire_size - 1);
    assert(((Word)(ticket + apart) & ~(tripwire_size - 1)) != tripwire);
    Outcome dir = hirsel_core_provide_dir(ctx, 16384, 0);
    assert(dir.value && dir.written && !pipe(wire));
    directory = dir.value;
    atomic_store(&tripped, 0);
    struct sigaction caught = {.sa_sigaction=trip, .sa_flags=SA_SIGINFO | SA_ONSTACK}, prior;
    assert(!sigaction(SIGSEGV, &caught, &prior));
    Word caller = place(ctx, 0, reads_then_calls, 5);
    assert(serve(ctx, dir.written) == 1);
    assert(collect(ctx, caller) == 5);
    hirsel_core_cancel(ctx, sleeper);
    assert(collect(ctx, sleeper) == 7);
    assert(!sigaction(SIGSEGV, &prior, NULL) && !close(wire[0]) && !close(wire[1]));
    hirsel_core_hostfile_drop(ctx, dir.written);
    return 0;
}

static void quiet_runs(void) {
    Word params[] = {9, 0, 2, 0, 23, 0};
    Word input[40] = {1048576, [5]=(1 << 9) | 4 | (1 << 23), [7]=(Word)params, [8]=3, [35]=2, [38]=1 + 1};
    width = 3;
    created = joined = 0;
    assert(!hirsel_core_os_run(input, 0, held_polls) && created && created == joined);
    // Without shared queues no unit polls, so the scan makes a single pass.
    Word plain[] = {9, 0, 2, 0};
    input[0] = 8388608;
    input[5] = (1 << 9) | 4;
    input[7] = (Word)plain;
    input[8] = 2;
    input[38] = 0;
    created = joined = 0;
    assert(!hirsel_core_os_run(input, 0, last_descriptor) && created && created == joined);
}

static void *starve(void *input) {
    pthread_barrier_wait(&ready);
    pthread_barrier_wait(&ready);
    hirsel_core_os_run(input, 0, short_entry);
    return NULL;
}

// Two hosts start their first runs when no mapping is left, so neither has
// kernel state to share.
static void starved(Word *input) {
    pthread_t other;
    struct rlimit limit = {1, 1};
    assert(!__real_pthread_create(&other, NULL, starve, input));
    pthread_barrier_wait(&ready);
    assert(!setrlimit(RLIMIT_AS, &limit));
    if (mmap(NULL, 4096, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0) != MAP_FAILED) _exit(77);
    pthread_barrier_wait(&ready);
    hirsel_core_os_run(input, 0, short_entry);
}

// A required thread or mapping that the host refuses stops a run with one line.
static void refused(Word *input, Entry entry, const char *reason) {
    int fds[2], status;
    assert(!pipe(fds));
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        alarm(30);
        assert(dup2(fds[1], 2) == 2);
        created = joined = 0;
        if (entry) hirsel_core_os_run(input, 0, entry);
        else starved(input);
        _exit(0);
    }
    close(fds[1]);
    char text[96] = {0};
    size_t n = 0;
    for (ssize_t rc; (rc = read(fds[0], text + n, sizeof text - 1 - n)) > 0;) n += rc;
    close(fds[0]);
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status));
    if (!entry && WEXITSTATUS(status) == 77) {
        puts("RLIMIT_AS is not enforced here, first mapping refusal not run");
        return;
    }
    assert(WEXITSTATUS(status) == 102 && !strcmp(text, reason));
}

static void unmapped(void) {
#ifdef __SANITIZE_ADDRESS__
    puts("AddressSanitizer needs mappings of its own, first mapping refusal not run");
    return;
#endif
    Word input[40] = {1048576};
    assert(!pthread_barrier_init(&ready, NULL, 2));
    for (unsigned i = 0; i < 32; ++i) refused(input, NULL, "run stop: HostMemory\n");
    assert(!pthread_barrier_destroy(&ready));
}

// No address space holds this block.
static uint8_t hoard(Word ctx, Word *result, Word *input) {
    (void)result; (void)input;
    pthread_barrier_wait(&ready);
    hirsel_core_alloc(ctx, 0, 1UL << 60, 8, 0, false, 0);
    return 0;
}

static uint8_t refused_blocks(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word tasks[2];
    for (unsigned i = 0; i < 2; ++i) tasks[i] = place(ctx, 0, hoard, 0);
    for (unsigned i = 0; i < 2; ++i) collect(ctx, tasks[i]);
    return 0;
}

static uint8_t refused_call(Word ctx, Word config, Word out) {
    Word call[6] = {(Word)caller, [4]=1UL << 8}, args[2] = {0}, thread;
    (void)config; (void)out;
    collect(ctx, launch(ctx, echo, 9, 4096));
    return hirsel_core_foreign_call(ctx, call, args, &thread, 0);
}

static uint8_t refused_unit(Word ctx, Word config, Word out) {
    (void)out;
    place(ctx, hirsel_core_entry_grant(config, 23, 0), echo, 9);
    return 0;
}

static uint8_t lend(Word ctx, Word *result, Word *input) {
    Unit unit = {.bridge=echo, .layout=words, .input={8}, .output={8}};
    while (created < 2) sched_yield();
    assert(hirsel_core_spawn_unit_on(ctx, 10, *input, 4096, result, &unit, 0).task);
    return 0;
}

static uint8_t refused_units(Word ctx, Word config, Word out) {
    (void)out;
    Word root = hirsel_core_entry_grant(config, 23, 0), tasks[2];
    for (unsigned i = 0; i < 2; ++i) tasks[i] = place(ctx, 0, lend, hirsel_core_cores_split(ctx, root, 1).ptr);
    for (unsigned i = 0; i < 2; ++i) collect(ctx, tasks[i]);
    return 0;
}

static atomic_uint inside, let_go, called, runner;
static unsigned allowed;
static bool lifted;

static uint8_t occupy(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    runner = gettid();
    ++inside;
    while (!let_go) sched_yield();
    return 0;
}

static uint8_t announce(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    ++called;
    return 0;
}

// Every worker with a thread stays inside a unit while more units get ready.
static uint8_t scarce(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word busy[4], tasks[8];
    for (unsigned i = 0; i < allowed; ++i) {
        busy[i] = launch(ctx, occupy, i, 4096);
        while (inside != i + 1) sched_yield();
    }
    assert(created == allowed);
    unsigned before = denied;
    for (unsigned i = 0; i < 8; ++i) {
        tasks[i] = launch(ctx, announce, i, 4096);
        // One attempt for each wake, however long the shortage lasts.
        assert(denied == before + i + 1 && created == allowed && !called);
    }
    if (lifted) {
        refuse = 0;
        Word last = launch(ctx, announce, 8, 4096);
        while (called != 9) sched_yield();
        assert(created > allowed && collect(ctx, last) == 8);
    }
    let_go = 1;
    for (unsigned i = 0; i < 8; ++i) assert(collect(ctx, tasks[i]) == i);
    for (unsigned i = 0; i < allowed; ++i) assert(collect(ctx, busy[i]) == i);
    assert(called == 8u + lifted);
    return 0;
}

// Posts while the refused start still holds the only wake reservation, and
// keeps its own worker until another one has run the unit.
static uint8_t post_behind(Word ctx, Word *result, Word *input) {
    *result = *input;
    ++inside;
    while (let_go != 2) sched_yield();
    Word task = launch(ctx, announce, 1, 4096);
    let_go = 3;
    while (called != 2) sched_yield();
    return collect(ctx, task) != 1;
}

// The host is still refusing a thread when a worker runs out of units and parks.
static void park_behind(void) {
    on_denied = NULL;
    let_go = 1;
    while (called != 1) sched_yield();
    blocks(runner, true);
    let_go = 2;
    while (let_go != 3) sched_yield();
}

static uint8_t overtaken(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word first = launch(ctx, occupy, 5, 4096);
    while (inside != 1) sched_yield();
    Word second = launch(ctx, post_behind, 6, 65536);
    while (inside != 2) sched_yield();
    on_denied = park_behind;
    Word third = launch(ctx, announce, 7, 4096);
    assert(denied && created == 2);
    // Joining a unit would wake a worker.
    while (called != 2) sched_yield();
    assert(collect(ctx, first) == 5 && collect(ctx, second) == 6 && collect(ctx, third) == 7);
    return 0;
}

static void shortages(void) {
    Word params[] = {9, 0};
    Word input[40] = {1048576, [5]=1 << 9, [7]=(Word)params, [8]=1, [35]=4};
    width = 4;
    for (allowed = 1; allowed < width; ++allowed) {
        for (unsigned i = 0; i < 2; ++i) {
            lifted = i;
            created = joined = denied = inside = let_go = called = 0;
            refuse = allowed + 1;
            assert(!hirsel_core_os_run(input, 0, scarce) && (created > allowed) == lifted && created == joined);
        }
    }
    refuse = 3;
    alarm(30);
    for (unsigned i = 0; i < 32; ++i) {
        created = joined = denied = inside = let_go = called = 0;
        assert(!hirsel_core_os_run(input, 0, overtaken) && created == 2 && created == joined);
    }
    alarm(0);
    refuse = 0;
}

static void refusals(void) {
    Word params[] = {9, 0, 12, 0, 23, 0};
    uint8_t initial = 2;
    Word input[40] = {1048576, [5]=(1 << 9) | (1 << 12) | (1 << 23), [7]=(Word)params, [8]=3, [35]=4, [38]=4 + 1};
    width = 4;
    refuse = 1;
    refused(input, one_by_one, "workers (4 requested): pthread_create 11\n");
    refused(input, refused_unit, "workers (1 requested): pthread_create 11\n");
    input[35] = 1;
    refuse = 2;
    refused(input, refused_call, "foreign helpers: errno 11\n");
    // Both units are refused before either can report it.
    assert(!pthread_barrier_init(&ready, NULL, 2));
    input[35] = 2;
    refuse = 3;
    together = true;
    for (unsigned i = 0; i < 32; ++i) refused(input, refused_units, "workers (1 requested): pthread_create 11\n");
    together = false;
    refuse = 0;
    for (unsigned i = 0; i < 32; ++i) refused(input, refused_blocks, "run stop: HostMemory\n");
    assert(!pthread_barrier_destroy(&ready));
    input[36] = (Word)&initial;
    input[37] = refuse = 1;
    refused(input, short_entry, "workers (1 requested): pthread_create 11\n");
    refuse = 0;
}

enum { TIMER_BURST = 96 };
static Word burst_deadline;
static atomic_uint burst_done;
static atomic_uint burst_hold_ready;
static Word burst_order[TIMER_BURST];

static uint8_t burst_hold(Word ctx, Word *result, Word *input) {
    (void)ctx;
    atomic_fetch_add(&burst_hold_ready, 1);
    while (atomic_load(&burst_done) < TIMER_BURST) {
        assert(monotonic() < burst_deadline + stuck);
        sched_yield();
    }
    *result = *input;
    return 0;
}

static uint8_t burst_timer_unit(Word ctx, Word *result, Word *input) {
    Word deadline = burst_deadline + (width == 1 ? *input % 3 * 10000 : 0);
    Outcome r = hirsel_core_host_io(ctx, 248, 3, deadline, 0, 0);
    Word now = monotonic();
    assert(!r.status && (!r.error || r.error == 7));
    if (!r.error) assert(now >= deadline);
    if (width == 1 && !r.error) {
        unsigned i = atomic_fetch_add(&burst_done, 1);
        assert(i < TIMER_BURST);
        burst_order[i] = *input;
    } else if (width != 1) {
        atomic_fetch_add(&burst_done, 1);
    }
    *result = r.error;
    return 0;
}

// Timers that expire together all fire while two of the four workers are held in
// compute until the last one has, even as cancellation withdraws every fourth.
// A run in which not every timer parks before the deadline is repeated likewise.
static uint8_t timer_burst_test(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    atomic_store(&burst_done, 0);
    atomic_store(&burst_hold_ready, 0);
    burst_deadline = monotonic() + lead;
    Word tasks[TIMER_BURST];
    if (width == 1) {
        bool parked = true;
        for (Word i = 0; i < TIMER_BURST; ++i) {
            tasks[i] = launch(ctx, burst_timer_unit, i, 4096);
            parked = await_park(tasks[i], burst_deadline) && parked;
        }
        for (Word i = 0; i < TIMER_BURST; i += 4) hirsel_core_cancel(ctx, tasks[i]);
        parked = parked && monotonic() < burst_deadline;
        for (Word i = 0; i < TIMER_BURST; ++i) {
            Word err = collect(ctx, tasks[i]);
            if (parked) assert(err == (i % 4 == 0 ? 7 : 0));
        }
        if (parked) {
            unsigned n = 0;
            for (Word bucket = 0; bucket < 3; ++bucket) {
                for (Word i = bucket; i < TIMER_BURST; i += 3) {
                    if (i % 4) assert(burst_order[n++] == i);
                }
            }
            assert(n == atomic_load(&burst_done));
        }
        atomic_store(&in_time, parked);
        return 0;
    }
    assert(width == 4);
    Word holders[] = {launch(ctx, burst_hold, 1, 4096), launch(ctx, burst_hold, 2, 4096)};
    while (atomic_load(&burst_hold_ready) < 2) sched_yield();
    for (Word i = 0; i < TIMER_BURST; ++i) {
        tasks[i] = launch(ctx, burst_timer_unit, i, 4096);
    }
    bool parked = true;
    for (Word i = 0; i < TIMER_BURST; ++i) parked = await_park(tasks[i], burst_deadline) && parked;
    // Race early cancellation on every 4th timer right around expiry.
    while (monotonic() + 2000000 < burst_deadline) sched_yield();
    for (Word i = 0; i < TIMER_BURST; i += 4) hirsel_core_cancel(ctx, tasks[i]);
    for (Word i = 0; i < TIMER_BURST; ++i) {
        Word err = collect(ctx, tasks[i]);
        if (i % 4 == 0) assert(err == 0 || err == 7);
        else assert(err == 0);
    }
    assert(collect(ctx, holders[0]) == 1 && collect(ctx, holders[1]) == 2);
    assert(atomic_load(&burst_done) == TIMER_BURST);
    assert(!parked || monotonic() < burst_deadline + 2000000000UL);
    atomic_store(&in_time, parked);
    return 0;
}

enum { GROUPS = 4, CHILDREN = 3, EPOCHS = 48 };
static Channel inbox[GROUPS * CHILDREN];
static atomic_uint progress_at[GROUPS * CHILDREN];
static Word epoch_clock;

static uint8_t epoch_reader(Word ctx, Word *result, Word *input) {
    Word index = *input;
    for (Word r = 1; r <= EPOCHS; ++r) {
        for (Word k = 0; k < 2; ++k) {
            assert(conn_take(ctx, inbox[index]) == 2 * r + k);
        }
        atomic_store(&progress_at[index], r);
        Outcome due = hirsel_core_host_wait_until(ctx, epoch_clock, r, 0);
        assert(!due.status && !due.error);
    }
    *result = index;
    return 0;
}

static uint8_t indexed_readers(Word ctx, Word *result, Word *input) {
    Word tasks[CHILDREN];
    for (Word i = 0; i < CHILDREN; ++i) {
        Word index = *input * CHILDREN + i;
        Spawn s = hirsel_core_spawn(ctx, 10, 8192, &index, epoch_reader, words, 0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
    }
    for (Word i = 0; i < CHILDREN; ++i)
        assert(collect(ctx, tasks[i]) == *input * CHILDREN + i);
    *result = *input;
    return 0;
}

// Each second send races the transition back to a blocked child. A quiet
// answer requires every message consumed and the next deadline published.
static uint8_t indexed_idle(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word tasks[GROUPS];
    Outcome clock = hirsel_core_provide_clock(ctx, 0, 0, 0);
    assert(!clock.status && clock.value && clock.written);
    epoch_clock = clock.value;
    for (Word i = 0; i < GROUPS * CHILDREN; ++i) {
        inbox[i] = conn_open(ctx);
        atomic_store(&progress_at[i], 0);
    }
    for (Word i = 0; i < GROUPS; ++i) tasks[i] = launch(ctx, indexed_readers, i, 65536);
    for (Word r = 1; r <= EPOCHS; ++r) {
        for (Word k = 0; k < 2; ++k) {
            for (Word i = 0; i < GROUPS * CHILDREN; ++i) {
                Word index = (i * 5 + r) % (GROUPS * CHILDREN), value = 2 * r + k;
                conn_put(ctx, inbox[index], value);
            }
        }
        Outcome next = hirsel_core_clock_idle(ctx, clock.written, 0);
        assert(!next.status && next.written && next.value == r);
        for (Word i = 0; i < GROUPS * CHILDREN; ++i) assert(atomic_load(&progress_at[i]) == r);
        assert(!hirsel_core_clock_advance_to(ctx, clock.written, r, 0).status);
    }
    for (Word i = 0; i < GROUPS; ++i) assert(collect(ctx, tasks[i]) == i);
    for (Word i = 0; i < GROUPS * CHILDREN; ++i) {
        conn_close(ctx, inbox[i]);
    }
    return 0;
}

enum { RING_UNITS = 4, RING_ROUNDS = 12, RING_HOPS = 200, FAIR_SIBLINGS = 8, FAIR_MAX = 4000 };
static Channel ring_ch[RING_UNITS];
static Channel fair_ab, fair_ba, fair_ready;
static Channel replies[2];
static atomic_uint reply_order;
static Channel pre_req, pre_rep;
static Channel flush_ch[3];
static atomic_uint fair_fifo_done, fair_ping_rounds, fair_rounds_at_fifo, fair_held;
static atomic_uint flush_started, first_sibling_round;

static uint8_t flush_peer(Word ctx, Word *result, Word *input) {
    Word i = *input, v = 0;
    assert((v = conn_take(ctx, flush_ch[i])) == 99 + i);
    atomic_fetch_add(&flush_started, 1);
    *result = v;
    return 0;
}

static uint8_t pre_handoff_peer(Word ctx, Word *result, Word *input) {
    (void)input;
    Word v = 1;
    conn_put(ctx, pre_req, v);
    assert((v = conn_take(ctx, pre_rep)) == 2);
    *result = 42;
    return 0;
}

static uint8_t ring_relay(Word ctx, Word *result, Word *input) {
    Word idx = *input;
    Word total = RING_ROUNDS * RING_HOPS;
    for (Word r = 0; r < total; ++r) {
        Word v = 0;
        v = conn_take(ctx, ring_ch[idx]);
        assert(v == r * RING_UNITS + idx);
        Word next_v = v + 1;
        conn_put(ctx, ring_ch[(idx + 1) % RING_UNITS], next_v);
    }
    *result = idx;
    return 0;
}

static uint8_t wait_reply(Word ctx, Word *result, Word *input) {
    Word i = *input % 2, v = i;
    conn_put(ctx, fair_ready, v);
    assert((v = conn_take(ctx, replies[i])) == i);
    *result = atomic_fetch_add(&reply_order, 1);
    if (*input >= 2) conn_put(ctx, fair_ready, i);
    return 0;
}

static uint8_t fair_pong(Word ctx, Word *result, Word *input) {
    (void)input;
    for (;;) {
        Word v = 0;
        v = conn_take(ctx, fair_ab);
        conn_put(ctx, fair_ba, v);
        if (v == UINT64_MAX) break;
    }
    *result = 0;
    return 0;
}

static uint8_t fair_ping(Word ctx, Word *result, Word *input) {
    (void)input;
    for (Word r = 1; r <= FAIR_MAX; ++r) {
        Word v = r;
        conn_put(ctx, fair_ab, v);
        assert((v = conn_take(ctx, fair_ba)) == r);
        if (r == 1) {
            Word go = 1;
            conn_put(ctx, fair_ready, go);
        }
        atomic_store(&fair_ping_rounds, (unsigned)r);
        if (atomic_load(&fair_fifo_done) == FAIR_SIBLINGS) break;
    }
    Word stop = UINT64_MAX;
    conn_put(ctx, fair_ab, stop);
    assert((stop = conn_take(ctx, fair_ba)) == UINT64_MAX);
    *result = 0;
    return 0;
}

static uint8_t fair_hold(Word ctx, Word *result, Word *input) {
    (void)ctx;
    Word limit = monotonic() + 20000000000UL;
    atomic_fetch_add(&fair_held, 1);
    while (atomic_load(&fair_fifo_done) < FAIR_SIBLINGS) {
        assert(monotonic() < limit);
        sched_yield();
    }
    *result = *input;
    return 0;
}

static uint8_t fair_sibling(Word ctx, Word *result, Word *input) {
    unsigned unseen = FAIR_MAX;
    atomic_compare_exchange_strong(&first_sibling_round, &unseen, atomic_load(&fair_ping_rounds));
    for (int i = 0; i < 3; ++i) hirsel_core_direct_yield(ctx);
    unsigned done = atomic_fetch_add(&fair_fifo_done, 1) + 1;
    if (done == FAIR_SIBLINGS) {
        atomic_store(&fair_rounds_at_fifo, atomic_load(&fair_ping_rounds));
    }
    *result = *input;
    return 0;
}

enum { PAIR_ROUNDS = 1000, HANDOFF_CAPACITY = 256 };
static Channel pair_ch[4], pair_go[4], third_ch;
static atomic_uint pair_turns, third_waits, third_most, third_served;

static void settle(Word ctx, Word task) {
    while (!await_park(task, 1)) hirsel_core_direct_yield(ctx);
}

// Each channel starts with one item, so every send waits for the other side.
static uint8_t pair_unit(Word ctx, Word *result, Word *input) {
    Word u = *input, v = 0;
    v = conn_take(ctx, pair_go[u]);
    for (Word r = 1; r <= PAIR_ROUNDS; ++r) {
        atomic_fetch_add(&pair_turns, 1);
        for (Word step = 0; step < 2; ++step) {
            if ((step ^ u) & 1) {
                assert((v = conn_take(ctx, pair_ch[u ^ 1])) == r - 1);
                continue;
            }
            conn_put(ctx, pair_ch[u], r);
            if (u == 0 && atomic_exchange(&third_waits, 0)) {
                v = atomic_load(&pair_turns);
                conn_put(ctx, third_ch, v);
            }
        }
    }
    v = UINT64_MAX;
    if (u == 0) conn_put(ctx, third_ch, v);
    *result = u;
    return 0;
}

static uint8_t third_unit(Word ctx, Word *result, Word *input) {
    for (;;) {
        Word v = 0;
        atomic_store(&third_waits, 1);
        v = conn_take(ctx, third_ch);
        if (v == UINT64_MAX) break;
        unsigned waited = atomic_load(&pair_turns) - (unsigned)v;
        if (waited > atomic_load(&third_most)) atomic_store(&third_most, waited);
        atomic_fetch_add(&third_served, 1);
    }
    *result = *input;
    return 0;
}

// Two pairs whose senders always run the unit they woke last next. A third unit
// has at most the 3 others ahead of it, so 3 turns in order and 3 + 1 turns out
// of order pass it, after the turn that woke it.
static void handoff_bound(Word ctx) {
    Word tasks[5];
    atomic_store(&pair_turns, 0);
    atomic_store(&third_most, 0);
    atomic_store(&third_served, 0);
    third_ch = conn_open(ctx);
    for (Word i = 0; i < 4; ++i) {
        Word v = 0;
        pair_ch[i] = conn_open(ctx);
        pair_go[i] = conn_open(ctx);
        conn_put(ctx, pair_ch[i], v);
    }
    tasks[4] = launch(ctx, third_unit, 4, 4096);
    for (Word i = 0; i < 4; ++i) tasks[i] = launch(ctx, pair_unit, i, 8192);
    for (Word i = 0; i < 5; ++i) settle(ctx, tasks[i]);
    // Start them all in one turn. A worker with queued units makes no handoffs.
    for (Word i = 0; i < 4; ++i) conn_put(ctx, pair_go[i], i);
    for (Word i = 0; i < 5; ++i) assert(collect(ctx, tasks[i]) == i);
    assert(atomic_load(&third_served) > 1 && atomic_load(&third_most) <= 1 + 3 + 3 + 1);
    conn_close(ctx, third_ch);
    for (Word i = 0; i < 4; ++i) {
        conn_close(ctx, pair_ch[i]);
        conn_close(ctx, pair_go[i]);
    }
}

static Channel order_ch[HANDOFF_CAPACITY], order_full;
static atomic_uint order_held, order_go, order_started, order_at[HANDOFF_CAPACITY];

static uint8_t sibling_send(Word ctx, Word *result, Word *input) {
    assert(hirsel_core_send(ctx, order_full.sender, input, 0).kind == 1);
    *result = *input;
    return 0;
}

static uint8_t order_hold(Word ctx, Word *result, Word *input) {
    (void)ctx;
    atomic_fetch_add(&order_held, 1);
    while (atomic_load(&order_go) < *input) sched_yield();
    *result = *input;
    return 0;
}

static uint8_t order_peer(Word ctx, Word *result, Word *input) {
    Word v = 0;
    v = conn_take(ctx, order_ch[*input]);
    atomic_store(&order_at[*input], atomic_fetch_add(&order_started, 1));
    *result = v;
    return 0;
}

static uint8_t order_rest(Word ctx, Word *result, Word *input) {
    Word v = 0;
    for (Word i = *input; i < HANDOFF_CAPACITY; ++i) conn_put(ctx, order_ch[i], i);
    atomic_store(&order_go, 1);
    while (width > 1 && atomic_load(&order_started) != HANDOFF_CAPACITY) sched_yield();
    assert(hirsel_core_receive(ctx, order_full.receiver, &v, 0).kind == 1);
    *result = *input;
    return 0;
}

// The caller wakes n units and waits for room, so the last of them is to run
// next, unless the wakes filled the FIFO. Its unit then keeps the worker with a
// second task, which wakes the rest. The FIFO is published either way, at one
// worker because it is full. The oldest unit must then start before the last.
static void handoff_order(Word ctx, Word n) {
    Word holders[4], peers[HANDOFF_CAPACITY];
    atomic_store(&order_held, 0);
    atomic_store(&order_go, 0);
    atomic_store(&order_started, 0);
    order_full = hirsel_core_channel_new(ctx, 1, words.input, 0);
    for (Word i = 0; i < HANDOFF_CAPACITY; ++i) {
        order_ch[i] = conn_open(ctx);
        peers[i] = launch(ctx, order_peer, i, 4096);
    }
    for (Word i = 0; i < HANDOFF_CAPACITY; ++i) settle(ctx, peers[i]);
    for (Word i = 1; i < width; ++i) holders[i - 1] = launch(ctx, order_hold, i, 4096);
    while (atomic_load(&order_held) + 1 < width) sched_yield();
    Spawn rest = hirsel_core_spawn(ctx, 10, 8192, &n, order_rest, words, 0);
    assert(rest.task && !rest.status);
    Word v = 0;
    assert(hirsel_core_send(ctx, order_full.sender, &v, 0).kind == 1);
    for (Word i = 0; i < n; ++i) conn_put(ctx, order_ch[i], i);
    assert(hirsel_core_send(ctx, order_full.sender, &v, 0).kind == 1);
    assert(collect(ctx, rest.task) == n);
    for (Word i = 0; i < HANDOFF_CAPACITY; ++i) assert(collect(ctx, peers[i]) == i);
    assert(atomic_load(&order_at[0]) < atomic_load(&order_at[n - 1]));
    atomic_store(&order_go, width);
    for (Word i = 1; i < width; ++i) assert(collect(ctx, holders[i - 1]) == i);
    assert(hirsel_core_receive(ctx, order_full.receiver, &v, 0).kind == 1);
    hirsel_core_sender_drop(order_full.sender);
    assert(!hirsel_core_receiver_drop(ctx, order_full.receiver));
    for (Word i = 0; i < HANDOFF_CAPACITY; ++i) {
        conn_close(ctx, order_ch[i]);
    }
}

static atomic_bool sleeper_woke;

static uint8_t spawn_sleeper(Word ctx, Word *result, Word *input) {
    uint8_t status = timed(ctx, result, input);
    atomic_store(&sleeper_woke, true);
    return status;
}

static uint8_t spawn_leaf(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    return 0;
}

// Each join passes straight to the child and back, which must not keep the only
// free worker from a timer.
static uint8_t spawn_joiner(Word ctx, Word *result, Word *input) {
    Word limit = monotonic() + stuck;
    for (Word i = 0; !atomic_load(&sleeper_woke); ++i) {
        assert(monotonic() < limit);
        assert(collect(ctx, launch(ctx, spawn_leaf, i, 4096)) == i);
    }
    *result = *input;
    return 0;
}

static atomic_uint room_ended;

static uint8_t room_leaf(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    atomic_fetch_add(&room_ended, 1);
    return 0;
}

// An ended child holds only its own record until the join. Each child takes
// three quarters of the room, so a spawn succeeds only when the one before has
// given all of it back.
static uint8_t unjoined_rooms(Word ctx, Word *result, Word *input) {
    Word before = budget(ctx), share = before / 4 * 3, record = 0, tasks[48];
    Unit unit = {.bridge=room_leaf, .layout=words, .input={8}, .output={8}};
    for (unsigned wave = 0; wave < 3; ++wave) {
        atomic_store(&room_ended, 0);
        for (Word i = 0; i < 48; ++i) {
            UnitSpawn s;
            Word end = monotonic() + 5000000000;
            while (!(s = hirsel_core_spawn_unit(ctx, 10, share, &i, &unit, 0)).task) {
                assert(!s.status && s.available < s.requested && monotonic() < end);
                if (!hirsel_core_direct_yield(ctx)) sched_yield();
            }
            tasks[i] = s.task;
            while (atomic_load(&room_ended) <= i) if (!hirsel_core_direct_yield(ctx)) sched_yield();
            if (!record) record = width == 1 ? before - budget(ctx) : 1;
            assert(record < 1024 && (width > 1 || budget(ctx) == before - record * (i + 1)));
        }
        for (Word i = 48; i-- > 0;) assert(collect(ctx, tasks[i]) == i);
        hirsel_core_refunds_drain(ctx);
        assert(budget(ctx) == before);
    }
    *result = *input;
    return 0;
}

// Channel handoffs lose no wake, and a pair that keeps waking each other cannot
// starve ready units. Every other worker is held while the pair runs, so one
// worker must also reach the units queued on its peers. The round count then
// depends on the scheduler alone, never on when the system runs a thread.
static uint8_t handoff_test(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    // Phase 0: root thread sends a wake to a parked pool unit BEFORE the root
    // has ever yielded and been published to the pool. Must never hijack worker
    // 0's private handoffs while worker 0 is sleeping.
    pre_req = conn_open(ctx);
    pre_rep = conn_open(ctx);
    Word pre_peer = launch(ctx, pre_handoff_peer, 0, 4096);
    await_park(pre_peer, 0);
    Word got_pre = 0;
    assert((got_pre = conn_take(ctx, pre_req)) == 1);
    Word rep_pre = 2;
    conn_put(ctx, pre_rep, rep_pre);
    assert(collect(ctx, pre_peer) == 42);
    conn_close(ctx, pre_req);
    conn_close(ctx, pre_rep);
    unit_refunds(ctx);

    assert(collect(ctx, launch(ctx, unjoined_rooms, 5, 65536)) == 5);

    // Cross two publication boundaries and drain while other workers can
    // still be returning unused grants. Each join must restore its own share.
    Word children[2 * HANDOFF_CAPACITY + 1];
    hirsel_core_refunds_drain(ctx);
    Word available = budget(ctx);
    for (Word wave = 0; wave < 6; ++wave) {
        Word n = (1 + wave / 3) * HANDOFF_CAPACITY + wave % 3 - 1;
        for (Word i = 0; i < n; ++i) children[i] = launch(ctx, spawn_leaf, i, 4096 + i);
        for (Word i = n; i-- > 0;) {
            assert(collect(ctx, children[i]) == i);
            if (i % 17 == 0) hirsel_core_refunds_drain(ctx);
        }
        assert(budget(ctx) == available);
    }

    // Cancel in submission order while thieves can still be moving the
    // waiters. All handles must yield the right sibling's result exactly once.
    atomic_store(&started, 0);
    atomic_store(&released, 0);
    for (Word i = 0; i < 2 * HANDOFF_CAPACITY; ++i)
        children[i] = launch(ctx, i % 4 ? spawn_leaf : parked, i, 4096 + i);
    for (Word i = 0; i < 2 * HANDOFF_CAPACITY; i += 4) hirsel_core_cancel(ctx, children[i]);
    for (Word i = 2 * HANDOFF_CAPACITY; i-- > 0;) assert(collect(ctx, children[i]) == i);
    assert(atomic_load(&started) == HANDOFF_CAPACITY / 2);
    assert(atomic_load(&released) == HANDOFF_CAPACITY / 2 && budget(ctx) == available);

    for (unsigned i = 0; i < RING_UNITS; ++i) {
        ring_ch[i] = conn_open(ctx);
    }
    Word relays[RING_UNITS];
    for (Word i = 1; i < RING_UNITS; ++i) {
        relays[i] = launch(ctx, ring_relay, i, 8192);
    }
    for (Word r = 0; r < RING_ROUNDS * RING_HOPS; ++r) {
        Word v = r * RING_UNITS + 1;
        conn_put(ctx, ring_ch[1], v);
        Word got = 0;
        got = conn_take(ctx, ring_ch[0]);
        assert(got == r * RING_UNITS + RING_UNITS);
    }
    for (Word i = 1; i < RING_UNITS; ++i) assert(collect(ctx, relays[i]) == i);
    for (unsigned i = 0; i < RING_UNITS; ++i) {
        conn_close(ctx, ring_ch[i]);
    }

    fair_ab = conn_open(ctx);
    fair_ba = conn_open(ctx);
    fair_ready = conn_open(ctx);
    atomic_store(&fair_fifo_done, 0);
    atomic_store(&first_sibling_round, FAIR_MAX);
    atomic_store(&fair_ping_rounds, 0);
    atomic_store(&fair_rounds_at_fifo, FAIR_MAX);
    atomic_store(&fair_held, 0);
    Word holders[4];
    assert(width <= 5);
    for (Word i = 1; i < width; ++i) holders[i - 1] = launch(ctx, fair_hold, i, 4096);
    while (atomic_load(&fair_held) + 1 < width) sched_yield();
    // The only available worker parks both callers and sends both replies.
    // A second reply must not send the first to a held peer. Repeat so a
    // periodic steal coinciding with the first wake cannot mask a reversal.
    // Waves 2 and 3 use a plain reply word instead of joining. In the
    // final wave a sibling waits for room after both replies. It
    // woke neither caller, so it must not move the second ahead of the first.
    for (unsigned wave = 0; wave < 5; ++wave) {
        Word callers[2];
        atomic_store(&reply_order, 0);
        for (Word i = 0; i < 2; ++i) {
            replies[i] = conn_open(ctx);
            callers[i] = launch(ctx, wait_reply, i + (wave & 2), 4096);
            Word v;
            assert((v = conn_take(ctx, fair_ready)) == i);
            await_park(callers[i], 0);
        }
        Word sibling = 0, v = 7;
        if (wave == 4) {
            order_full = hirsel_core_channel_new(ctx, 1, words.input, 0);
            assert(hirsel_core_send(ctx, order_full.sender, &v, 0).kind == 1);
            Spawn s = hirsel_core_spawn(ctx, 10, 4096, &v, sibling_send, words, 0);
            assert(s.task && !s.status);
            sibling = s.task;
        }
        for (Word i = 0; i < 2; ++i) conn_put(ctx, replies[i], i);
        for (Word i = 0; i < 2; ++i) {
            if (wave & 2) assert(conn_take(ctx, fair_ready) == i);
            assert(collect(ctx, callers[i]) == i);
            conn_close(ctx, replies[i]);
        }
        if (sibling) {
            assert(hirsel_core_receive(ctx, order_full.receiver, &v, 0).kind == 1);
            assert(collect(ctx, sibling) == 7);
            assert(hirsel_core_receive(ctx, order_full.receiver, &v, 0).kind == 1);
            hirsel_core_sender_drop(order_full.sender);
            assert(!hirsel_core_receiver_drop(ctx, order_full.receiver));
        }
    }
    handoff_bound(ctx);
    atomic_store(&sleeper_woke, false);
    Word sleeping = launch(ctx, spawn_sleeper, 7, 4096);
    Word joining = launch(ctx, spawn_joiner, 7, 65536);
    assert(collect(ctx, joining) == 7 && collect(ctx, sleeping) == 7);
    Word pong = launch(ctx, fair_pong, 0, 8192);
    Word ping = launch(ctx, fair_ping, 0, 8192);
    Word go = 0;
    assert((go = conn_take(ctx, fair_ready)) == 1);
    Word siblings[FAIR_SIBLINGS];
    for (Word i = 0; i < FAIR_SIBLINGS; ++i) {
        siblings[i] = launch(ctx, fair_sibling, i, 4096);
    }
    unsigned queued_at = atomic_load(&fair_ping_rounds);
    for (Word i = 0; i < FAIR_SIBLINGS; ++i) assert(collect(ctx, siblings[i]) == i);
    // Each round needs two handoffs. Allow the round in flight at publication.
    assert(atomic_load(&first_sibling_round) <= queued_at + 32 / 2 + 1);
    assert(!collect(ctx, ping) && !collect(ctx, pong));
    for (Word i = 1; i < width; ++i) assert(collect(ctx, holders[i - 1]) == i);
    assert(atomic_load(&fair_fifo_done) == FAIR_SIBLINGS);
    assert(atomic_load(&fair_rounds_at_fifo) < FAIR_MAX / 2);
    conn_close(ctx, fair_ab);
    conn_close(ctx, fair_ba);
    conn_close(ctx, fair_ready);

    handoff_order(ctx, HANDOFF_CAPACITY - 1);
    handoff_order(ctx, HANDOFF_CAPACITY);

    // First exercise a continuing sender across a yield. Then keep it on
    // its stack until every recipient starts, for both a singleton and a
    // burst. Only other workers can make progress in those last two waves.
    for (unsigned wave = 0; width > 1 && wave < 3; ++wave) {
        Word peers[3], n = wave == 2 ? 3 : 1;
        atomic_store(&flush_started, 0);
        for (Word i = 0; i < n; ++i) {
            flush_ch[i] = conn_open(ctx);
            peers[i] = launch(ctx, flush_peer, i, 4096);
        }
        for (Word i = 0; i < n; ++i) await_park(peers[i], 0);
        for (Word i = 0; i < n; ++i) {
            Word v = 99 + i;
            conn_put(ctx, flush_ch[i], v);
        }
        if (wave == 0) hirsel_core_direct_yield(ctx);
        while (atomic_load(&flush_started) != n) sched_yield();
        for (Word i = 0; i < n; ++i) {
            assert(collect(ctx, peers[i]) == 99 + i);
            conn_close(ctx, flush_ch[i]);
        }
    }
    return 0;
}

static unsigned read_fdsize(void) {
    int fd = open("/proc/self/status", O_RDONLY | O_CLOEXEC);
    assert(fd >= 0);
    char buf[4096];
    size_t n = 0;
    for (;;) {
        ssize_t got = read(fd, buf + n, sizeof buf - 1 - n);
        if (got < 0 && errno == EINTR) continue;
        assert(got >= 0);
        if (got == 0 || n + (size_t)got == sizeof buf - 1) {
            n += (size_t)got;
            break;
        }
        n += (size_t)got;
    }
    close(fd);
    buf[n] = '\0';
    const char *p = strstr(buf, "FDSize:\t");
    assert(p);
    return (unsigned)strtoul(p + 8, NULL, 10);
}

static unsigned fd_table_case;

static uint8_t fd_table_worker(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    return 0;
}

static uint8_t fd_table_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    // Before any extra thread starts, the process has not grown its descriptor table.
    unsigned before = read_fdsize();
    assert(!created && before < 1024);
    if (fd_table_case == 2) {
        assert(fcntl(0, F_GETFD) == -1 && errno == EBADF);
    }
    Word task = launch(ctx, fd_table_worker, 42, 4096);
    assert(collect(ctx, task) == 42 && created == 1);
    unsigned after = read_fdsize();
    unsigned open_count = 600;
    if (fd_table_case == 1) {
        assert(after >= 200 && after < 1024);
        open_count = 180;
    } else {
        assert(after >= 1024);
    }
    if (fd_table_case == 2) {
        assert(fcntl(0, F_GETFD) == -1 && errno == EBADF);
        assert(fcntl(1023, F_GETFD) == -1 && errno == EBADF);
    }
    int fds[600];
    for (unsigned i = 0; i < open_count; ++i) {
        fds[i] = open("/dev/null", O_RDONLY | O_CLOEXEC);
        assert(fds[i] >= 0);
    }
    assert(read_fdsize() == after);
    for (unsigned i = 0; i < open_count; ++i) close(fds[i]);
    return 0;
}

static void fd_table_grow(void) {
    struct rlimit base;
    assert(!getrlimit(RLIMIT_NOFILE, &base));
    for (unsigned c = 0; c < 3; ++c) {
        if (c != 1 && base.rlim_max < 1024) continue;
        pid_t child = fork();
        assert(child >= 0);
        if (!child) {
            alarm(30);
            struct rlimit rl = base;
            if (c == 1) {
                rl.rlim_cur = 200;
                rl.rlim_max = 200;
            } else {
                // Start below 1024 so the test also proves growth happens after nofile_raise.
                rl.rlim_cur = 256;
            }
            assert(!setrlimit(RLIMIT_NOFILE, &rl));
            if (c == 2) close(0);
            Word params[] = {9, 0};
            Word input[40] = {1048576, [5]=1 << 9, [7]=(Word)params, [8]=1, [35]=1};
            fd_table_case = c;
            width = 1;
            created = joined = 0;
            assert(!hirsel_core_os_run_with_units(input, 0, 0, fd_table_entry, false));
            assert(created == 1 && joined == 1);
            _exit(0);
        }
        int status = 0;
        assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    }
}

static pthread_t spread_owner;
static atomic_uint spread_away;

static uint8_t spread_compute(Word ctx, Word *result, Word *input) {
    (void)ctx;
    if (!pthread_equal(pthread_self(), spread_owner)) atomic_fetch_add(&spread_away, 1);
    Word end = monotonic() + 20000;
    while (monotonic() < end) {}
    *result = *input;
    return 0;
}

// A worker that takes its units one after another still keeps the rest from idle
// workers while each computes. Too few wait here to fill the handoff budget, so
// only a sleeper that weighs the pace against the queue can share them. Other
// programs can hold every other CPU for a while, so one window is enough.
static uint8_t spread_owner_unit(Word ctx, Word *result, Word *input) {
    enum { UNITS = 16, ROUNDS = 64, WINDOWS = 128 };
    for (unsigned window = 0, shared = 0; shared < ROUNDS / 2; ++window) {
        assert(window < WINDOWS);
        shared = 0;
        for (unsigned r = 0; r < ROUNDS; ++r) {
            Word units[UNITS];
            spread_owner = pthread_self();
            atomic_store(&spread_away, 0);
            for (Word i = 0; i < UNITS; ++i) units[i] = launch(ctx, spread_compute, i, 4096);
            for (Word i = 0; i < UNITS; ++i) assert(collect(ctx, units[i]) == i);
            shared += atomic_load(&spread_away) >= UNITS / 3;
        }
    }
    *result = *input;
    return 0;
}

static uint8_t handoff_spread(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    assert(collect(ctx, launch(ctx, spread_owner_unit, 7, 262144)) == 7);
    return 0;
}

static uint8_t block_pipe_read(Word ctx, Word *result, Word *input) {
    int fd = (int)*input;
    char byte = 0;
    hirsel_core_before_block(ctx);
    ssize_t n = read(fd, &byte, 1);
    assert(n == 1 && byte == 'x');
    *result = 1;
    return 0;
}

static uint8_t noop_unit_body(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    return 0;
}

// A pooled unit sleeps >1ms while two peer units block on host I/O via
// hirsel_core_before_block. Without waking an idle peer to cover the pool
// timer, every remaining worker stays asleep in futex and the run deadlocks.
static uint8_t blocked_timer_driver(Word ctx, Word *result, Word *input) {
    (void)input;
    Word w1 = launch(ctx, noop_unit_body, 1, 65536);
    Word w2 = launch(ctx, noop_unit_body, 2, 65536);
    assert(collect(ctx, w1) == 1 && collect(ctx, w2) == 2);
    Outcome warm = hirsel_core_host_wait_until(ctx, 3, monotonic() + 10000000, 0);
    assert(!warm.status && !warm.error);
    for (unsigned i = 0; i < 8; ++i) {
        int p1[2], p2[2];
        assert(!pipe(p1) && !pipe(p2));
        Word b1 = launch(ctx, block_pipe_read, (Word)p1[0], 65536);
        Word b2 = launch(ctx, block_pipe_read, (Word)p2[0], 65536);
        Outcome r = hirsel_core_host_wait_until(ctx, 3, monotonic() + 25000000, 0);
        assert(!r.status && !r.error);
        assert(write(p1[1], "x", 1) == 1 && write(p2[1], "x", 1) == 1);
        assert(collect(ctx, b1) == 1 && collect(ctx, b2) == 1);
        assert(!close(p1[0]) && !close(p1[1]) && !close(p2[0]) && !close(p2[1]));
    }
    *result = 1;
    return 0;
}

static uint8_t blocked_timer_entry(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    assert(collect(ctx, launch(ctx, blocked_timer_driver, 0, 524288)) == 1);
    return 0;
}

static void blocked_timer_cover(void) {
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        alarm(4);
        Word params[] = {9, 0, 2, 0};
        Word input[40] = {1048576, [5]=(1 << 9) | 4, [7]=(Word)params, [8]=2, [35]=3};
        width = 3;
        created = joined = 0;
        assert(!hirsel_core_os_run_with_units(input, 0, 0, blocked_timer_entry, false));
        assert(created == joined && created > 0);
        _exit(0);
    }
    int status = 0;
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 0);
}

int main(void) {
    initial_thread = pthread_self();
    fd_table_grow();
    blocked_timer_cover();
    unmapped();
    startup();
    core_grants();
    foreign_calls();
    dedicated_wakes();
    quiet_runs();
    shortages();
    refusals();
    Word params[] = {9, 0, 2, 0};
    Word input[40] = {1048576, [5]=(1 << 9) | 4, [7]=(Word)params, [8]=2};
    input[0] = 67108864;
    cache_teardown(input);
    input[35] = 0;
    assert(!hirsel_core_os_run_with_units(input, 0, 0, short_deadlines, false));
    assert(!hirsel_core_os_run_with_units(input, 0, 0, one_deadline, false));
    assert(!hirsel_core_os_run_with_units(input, 0, 0, many_deadlines, false));
    input[0] = 1048576;
    width = input[35] = 2;
    for (timer_case = 0; timer_case < 3; ++timer_case) {
        lead = 100000000;
        for (in_time = 0; !in_time; lead *= 4) {
            created = joined = 0;
            assert(!hirsel_core_os_run(input, 0, timer_ownership));
            assert(created && created == joined);
        }
    }
    assert(!pthread_barrier_init(&ready, NULL, width));
    created = joined = 0;
    assert(!hirsel_core_os_run(input, 0, finalizers));
    assert(created && created == joined && !pthread_barrier_destroy(&ready));
    input[0] = 8388608;
    for (unsigned w = 1; w <= 4; w += 3) {
        width = input[35] = w;
        lead = 40000000;
        for (in_time = 0; !in_time; lead *= 4) {
            created = joined = 0;
            assert(!hirsel_core_os_run(input, 0, timer_burst_test));
            assert(created && created == joined);
        }
        created = joined = 0;
        assert(!hirsel_core_os_run(input, 0, handoff_test));
        assert(created && created == joined);
        created = joined = 0;
        assert(!hirsel_core_os_run(input, 0, indexed_idle));
        assert(created && created == joined);
    }
    created = joined = 0;
    assert(!hirsel_core_os_run(input, 0, handoff_spread));
    assert(created && created == joined);
    input[0] = 1048576;
    for (unsigned requested = 0; requested <= 4; ++requested) {
        width = requested ? requested : 2;
        input[35] = requested;
        assert(!pthread_barrier_init(&ready, NULL, width));
        for (int network = 0; network <= 1; ++network) {
            created = joined = 0;
            uint8_t rc = network ? hirsel_core_os_run(input, 0, exercise)
                                 : hirsel_core_os_run_with_units(input, 0, 0, exercise, false);
            assert(!rc && created && created == joined);
        }
        assert(!pthread_barrier_destroy(&ready));
        created = joined = 0;
        assert(!hirsel_core_os_run(input, 0, contention));
        assert(created && created == joined);
        created = joined = 0;
        assert(!hirsel_core_os_run(input, 0, deadlines));
        assert(created && created == joined);
    }
    input[35] = 65536;
    assert(hirsel_core_os_run(input, 0, exercise) == 103);
    input[35] = 1;
    input[5] = input[8] = 0;
    assert(hirsel_core_os_run_with_units(input, 0, 0, exercise, false) == 103);
    puts("Direct worker startup, affinity, refusal, nested joins, timers, port deadlines, cancellation, step exhaustion, core loans, finalizers, dedicated wakes, held polls and a last descriptor wait passed");
}
