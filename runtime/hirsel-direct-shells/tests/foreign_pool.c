#define _GNU_SOURCE
#include <assert.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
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
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_foreign_call(Word, Word *, Word *, Word *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern void hirsel_core_foreign_cleanup(Word, Word, Word, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);

static pthread_mutex_t mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t changed = PTHREAD_COND_INITIALIZER;
static pthread_t threads[8];
static unsigned created, joined, released, active, entered, submitted;
static unsigned calls[10], order[6], permits;
static Word objects[2], handle;
static Word release(Word *);
static Word kind[] = {(Word)release, 1};

extern int __real_pthread_create(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
extern int __real_pthread_join(pthread_t, void **);

int __wrap_pthread_create(pthread_t *id, const pthread_attr_t *attr, void *(*start)(void *), void *arg) {
    assert(created < 8);
    int rc = __real_pthread_create(id, attr, start, arg);
    if (!rc) threads[created++] = *id;
    return rc;
}

int __wrap_pthread_join(pthread_t id, void **out) {
    int rc = __real_pthread_join(id, out);
    if (!rc) ++joined;
    return rc;
}

static Word work(Word *args) {
    unsigned id = args[0];
    pthread_mutex_lock(&mutex);
    assert(id && id < 10 && ++calls[id] == 1);
    assert(++active <= 4 && entered < 6);
    order[entered++] = id;
    pthread_cond_broadcast(&changed);
    while (id <= 4 && !permits) pthread_cond_wait(&changed, &mutex);
    if (id <= 4) --permits;
    --active;
    pthread_mutex_unlock(&mutex);
    return id == 6 ? (Word)&objects[1] : 100 + id;
}

static uint8_t call(Word ctx, Word *result, Word *input) {
    Word descriptor[5] = {(Word)work, [4]=1UL << 8};
    Word args[4] = {*input, 0, handle, 0};
    Word params[4] = {0, 0, (Word)kind, 0};
    if (*input == 5) {
        descriptor[1] = (Word)params;
        descriptor[2] = 2;
    }
    if (*input == 5 || *input == 6) descriptor[3] = (Word)kind;
    ++submitted;
    *result = 777;
    uint8_t status = hirsel_core_foreign_call(ctx, descriptor, args, result, 71);
    if (status) assert(status == 1 && *result == 777);
    return status;
}

static void join_call(Word ctx, Word task, unsigned id, bool cancelled) {
    Word result;
    Join j = hirsel_core_join(ctx, task, &result, 72);
    assert(!j.status && j.kind == (cancelled ? 2 : 0));
    if (cancelled) {
        assert(j.causes && ((Word *)j.causes)[3] == 71);
        hirsel_core_causes_drop(j.causes);
    } else assert(!j.causes && result == (id == 6 ? 2 : 100 + id));
}

static Word make(Word *args) { return args[0]; }

static Word release(Word *args) {
    assert(released < 2 && created == 4 && !joined);
    assert(args[1] == (Word)&objects[1 - released]);
    unsigned i = 0;
    while (i < 4 && !pthread_equal(pthread_self(), threads[i])) ++i;
    assert(i < 4);
    ++released;
    return 0;
}

static uint8_t exercise(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Word owner[5] = {(Word)make, [3]=(Word)kind}, arg[] = {(Word)&objects[0], 0};
    assert(!hirsel_core_foreign_call(ctx, owner, arg, &handle, 70) && handle == 1 && !created);
    Value word = {8,8,8,0};
    Word tasks[10];
    for (Word i = 1; i <= 9; i++) {
        Spawn s = hirsel_core_spawn(ctx, 10, 65536, &i, call, (Layout){word,word}, 0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
        while (submitted < i) assert(hirsel_core_direct_yield(ctx));
        if (i == 4) {
            pthread_mutex_lock(&mutex);
            while (entered < 4) pthread_cond_wait(&changed, &mutex);
            assert(active == 4 && created == 4);
            pthread_mutex_unlock(&mutex);
        }
    }

    // Unlink the first, middle and last queued calls before freeing any worker.
    for (unsigned i = 5; i <= 9; i += 2) {
        hirsel_core_cancel(ctx, tasks[i]);
        join_call(ctx, tasks[i], i, true);
    }
    // A call already executing in C keeps its loans until delivery.
    hirsel_core_cancel(ctx, tasks[2]);
    pthread_mutex_lock(&mutex);
    assert(active == 4 && entered == 4 && !calls[5] && !calls[7] && !calls[9]);
    permits = 1;
    pthread_cond_broadcast(&changed);
    while (entered < 6) pthread_cond_wait(&changed, &mutex);
    assert(order[4] == 6 && order[5] == 8);
    permits = 3;
    pthread_cond_broadcast(&changed);
    pthread_mutex_unlock(&mutex);
    for (unsigned i = 1; i <= 8; i++) {
        if (i <= 4 || !(i & 1)) join_call(ctx, tasks[i], i, false);
    }
    assert(!active && !joined && !released);
    return 0;
}

static const Layout words = {{8,8,8,0}, {8,8,8,0}};
static bool napping, awake, cleanup;
static uint64_t ended;

static uint64_t nanos(clockid_t clock) {
    struct timespec t;
    assert(!clock_gettime(clock, &t));
    return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}

static Word nap(Word *args) {
    (void)args;
    pthread_mutex_lock(&mutex);
    napping = true;
    pthread_cond_broadcast(&changed);
    pthread_mutex_unlock(&mutex);
    struct timespec t = {.tv_nsec=200000000};
    assert(!nanosleep(&t, NULL));
    ended = nanos(CLOCK_MONOTONIC);
    return 42;
}

static Word await_nap(Word *args) {
    (void)args;
    pthread_mutex_lock(&mutex);
    while (!napping) pthread_cond_wait(&changed, &mutex);
    pthread_mutex_unlock(&mutex);
    return 0;
}

static Word freed(Word *args) {
    assert(args[1] == (Word)&objects[0] && awake);
    ++released;
    return 0;
}

static Word awake_kind[] = {(Word)freed, 1};

static uint8_t sleeper(Word ctx, Word *result, Word *input) {
    Word params[2] = {(Word)awake_kind, 0}, args[2] = {*input, 0};
    Word descriptor[5] = {(Word)nap, (Word)params, 1, 0, 1UL << 8};
    uint8_t status = hirsel_core_foreign_call(ctx, descriptor, args, result, 73);
    uint64_t late = nanos(CLOCK_MONOTONIC) - ended;
    assert(!status && *result == 42 && late < 50000000);
    awake = true;
    return 0;
}

// The sleeper's C call is running, so its cancellation stays pending and
// the release waits for its handle. Neither wait may keep a thread busy.
static uint8_t releaser(Word ctx, Word *result, Word *input) {
    Word waiting[5] = {(Word)await_nap, [4]=1UL << 8};
    assert(!hirsel_core_foreign_call(ctx, waiting, NULL, result, 74));
    assert(!awake);
    hirsel_core_cancel(ctx, *input);
    if (cleanup) {
        Word paths[2] = {0, 0};
        hirsel_core_foreign_cleanup(ctx, (Word)&handle, (Word)paths, 2);
    } else {
        Word params[2] = {(Word)awake_kind, 0}, args[2] = {handle, 0};
        Word descriptor[5] = {(Word)freed, (Word)params, 1, 0, 1UL << 8 | 1UL << 16};
        assert(!hirsel_core_foreign_call(ctx, descriptor, args, result, 75));
    }
    assert(awake && released == 1);
    return 0;
}

static Word next(Word *args) { return args[0] + 1; }

static uint8_t repeated(Word ctx, Word *result, Word *input) {
    Word descriptor[5] = {(Word)next, [4]=1UL << 8};
    uint8_t status = 0;
    for (Word i = 0; !status && i < *input; ++i) {
        Word args[2] = {i, 0};
        status = hirsel_core_foreign_call(ctx, descriptor, args, result, 76);
        assert(status || *result == i + 1);
    }
    return status;
}

static uint8_t parked(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Word owner[5] = {(Word)make, [3]=(Word)awake_kind}, arg[] = {(Word)&objects[0], 0};
    assert(!hirsel_core_foreign_call(ctx, owner, arg, &handle, 70));
    Word result;
    uint64_t cpu = nanos(CLOCK_PROCESS_CPUTIME_ID);
    assert(!sleeper(ctx, &result, &handle));
    assert(nanos(CLOCK_PROCESS_CPUTIME_ID) - cpu < 20000000);

    napping = awake = false;
    cpu = nanos(CLOCK_PROCESS_CPUTIME_ID);
    Spawn nap_task = hirsel_core_spawn(ctx, 10, 65536, &handle, sleeper, words, 0);
    Spawn release_task = hirsel_core_spawn(ctx, 10, 65536, &nap_task.task, releaser, words, 0);
    assert(nap_task.task && release_task.task);
    Join j = hirsel_core_join(ctx, release_task.task, &result, 0);
    assert(!j.kind && !j.status);
    j = hirsel_core_join(ctx, nap_task.task, &result, 0);
    assert(!j.status && !j.kind && result == 42);
    assert(nanos(CLOCK_PROCESS_CPUTIME_ID) - cpu < 20000000);

    // Completions and cancellations race waiters that are about to park.
    Unit unit = {.bridge=repeated, .layout=words, .input={8}, .output={8}};
    Word tasks[6], count = 2000;
    for (unsigned i = 0; i < 6; ++i) {
        tasks[i] = i < 3 ? hirsel_core_spawn(ctx, 10, 65536, &count, repeated, words, 0).task
                         : hirsel_core_spawn_unit(ctx, 10, 65536, &count, &unit, 0).task;
        assert(tasks[i]);
    }
    assert(!repeated(ctx, &result, &count) && result == count);
    for (unsigned i = 0; i < 6; ++i) {
        j = hirsel_core_join(ctx, tasks[i], &result, 0);
        assert(!j.kind && !j.status && result == count);
    }
    count = UINTPTR_MAX;
    for (unsigned round = 0; round < 100; ++round) {
        for (unsigned i = 0; i < 6; ++i) {
            tasks[i] = hirsel_core_spawn_unit(ctx, 10, 65536, &count, &unit, 0).task;
            assert(tasks[i]);
        }
        Word turns = round;
        assert(!repeated(ctx, &result, &turns));
        for (unsigned i = 0; i < 6; ++i) {
            hirsel_core_cancel(ctx, tasks[i]);
            j = hirsel_core_join(ctx, tasks[i], &result, 0);
            assert(j.kind == 2 && !j.status);
            hirsel_core_causes_drop(j.causes);
        }
    }
    return 0;
}

static Word stack_size(Word *args) {
    (void)args;
    pthread_attr_t attr;
    size_t size;
    assert(!pthread_getattr_np(pthread_self(), &attr) && !pthread_attr_getstacksize(&attr, &size));
    assert(!pthread_attr_destroy(&attr));
    return size;
}

static uint8_t configured(Word ctx, Word config, Word out) {
    (void)config, (void)out;
    // The configured pool starts before main.
    assert(created == 1);
    Word descriptor[5] = {(Word)stack_size, [4]=1UL << 8}, args[1] = {0}, size;
    assert(!hirsel_core_foreign_call(ctx, descriptor, args, &size, 73));
    assert(size > (4 << 20) - 65536 && size < (4 << 20) + 65536);
    ++entered;
    return 0;
}

static void settings(Word *input) {
    const char *text[] = {"--hirsel-set=host.foreign.helper_width=1",
        "--hirsel-set=host.foreign.helper_stack=4194304"};
    Word argv[] = {(Word)text[0], strlen(text[0]), (Word)text[1], strlen(text[1])};
    input[1] = (Word)argv;
    input[2] = 2;
    created = joined = entered = 0;
    assert(!hirsel_core_os_run(input, 0, configured) && created == joined);
    created = 0;
    // No host funds this stack, so the run is refused before main.
    argv[2] = (Word)"--hirsel-set=host.foreign.helper_stack=9223372036854775807";
    argv[3] = strlen((char *)argv[2]);
    assert(hirsel_core_os_run(input, 0, configured) == 103 && entered == 1 && !created);
}

int main(void) {
    Word params[] = {9,0,12,0};
    Word input[40] = {1048576, [5]=(1 << 9) | (1 << 12), [7]=(Word)params, [8]=2};
    // First, before libc can reuse a larger stack.
    settings(input);
    input[1] = input[2] = 0;
    for (int i = 0; i < 2; i++) {
        created = joined = released = submitted = entered = 0;
        memset(calls, 0, sizeof calls);
        assert(!hirsel_core_os_run(input, 0, exercise));
        assert(created == 4 && joined == 4 && released == 2 && entered == 6);
        assert(!calls[5] && !calls[7] && !calls[9]);
    }
    alarm(120);
    for (int i = 0; i < 2; i++) {
        created = joined = released = 0;
        napping = awake = false;
        cleanup = i;
        input[35] = i ? 2 : 0;
        assert(!hirsel_core_os_run(input, 0, parked));
        assert(created == 6 && joined == 6 && released == 1);
    }
    puts("Foreign helper limit, FIFO cancellation, reuse, parking, release and joins passed");
}
