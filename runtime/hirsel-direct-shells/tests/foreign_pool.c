#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_foreign_call(Word, Word *, Word *, Word *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);

static pthread_mutex_t mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t changed = PTHREAD_COND_INITIALIZER;
static pthread_t threads[4];
static unsigned created, joined, released, active, entered, submitted;
static unsigned calls[10], order[6], permits;
static Word objects[2], handle;
static Word release(Word *);
static Word kind[] = {(Word)release, 1};

extern int __real_pthread_create(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
extern int __real_pthread_join(pthread_t, void **);

int __wrap_pthread_create(pthread_t *id, const pthread_attr_t *attr, void *(*start)(void *), void *arg) {
    assert(created < 4);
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

int main(void) {
    Word params[] = {9,0,12,0};
    Word input[40] = {1048576, [5]=(1 << 9) | (1 << 12), [7]=(Word)params, [8]=2};
    for (int i = 0; i < 2; i++) {
        created = joined = released = submitted = entered = 0;
        memset(calls, 0, sizeof calls);
        assert(!hirsel_core_os_run(input, 0, exercise));
        assert(created == 4 && joined == 4 && released == 2 && entered == 6);
        assert(!calls[5] && !calls[7] && !calls[9]);
    }
    puts("Foreign helper limit, FIFO cancellation, reuse, release and joins passed");
}
