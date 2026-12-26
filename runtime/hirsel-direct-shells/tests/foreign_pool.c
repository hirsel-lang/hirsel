#define _GNU_SOURCE
#include <assert.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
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
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Word hirsel_core_io_wait(Word, Word, Word, Word, Word, Word, bool);

static pthread_mutex_t mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t changed = PTHREAD_COND_INITIALIZER;
static pthread_t threads[8];
static atomic_uint created, joined, released;
static unsigned active, entered, submitted;
static unsigned calls[10], order[6], permits;
static Word objects[2], handle;
static Word release(Word *);
static Word kind[] = {(Word)release, 1};

extern int __real_pthread_create(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
extern int __real_pthread_join(pthread_t, void **);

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
    Start *s = malloc(sizeof *s);
    assert(s);
    *s = (Start){start, arg};
    pthread_mutex_lock(&recording);
    assert(created < 8);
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
    Word descriptor[6] = {(Word)work, [4]=1UL << 8};
    Word args[4] = {*input, 0, handle, 0};
    Word params[4] = {0, 0, (Word)kind, 3};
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
    Word owner[6] = {(Word)make, [3]=(Word)kind}, arg[] = {(Word)&objects[0], 0};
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
static bool napping, cleanup, wired;
static atomic_bool awake;
// A thread kept busy through the nap spends all of its 200 ms.
#if defined(__SANITIZE_ADDRESS__) || defined(__SANITIZE_THREAD__)
enum { IDLE_NANOS = 100000000 };
#else
enum { IDLE_NANOS = 20000000 };
#endif
static int wire[2], custody[2];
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
    Word params[2] = {(Word)awake_kind, 3}, args[2] = {*input, 0};
    Word descriptor[6] = {(Word)nap, (Word)params, 1, 0, 1UL << 8};
    uint8_t status = hirsel_core_foreign_call(ctx, descriptor, args, result, 73);
    uint64_t late = nanos(CLOCK_MONOTONIC) - ended;
    assert(!status && *result == 42 && late < 50000000);
    awake = true;
    return 0;
}

// The sleeper's C call is running, so its cancellation stays pending and
// the release waits for its handle. Neither wait may keep a thread busy.
static uint8_t releaser(Word ctx, Word *result, Word *input) {
    Word waiting[6] = {(Word)await_nap, [4]=1UL << 8};
    assert(!hirsel_core_foreign_call(ctx, waiting, NULL, result, 74));
    assert(!awake);
    hirsel_core_cancel(ctx, *input);
    if (cleanup) {
        Word paths[2] = {0, 0};
        hirsel_core_foreign_cleanup(ctx, (Word)&handle, (Word)paths, 2);
    } else {
        Word params[2] = {(Word)awake_kind, 3}, args[2] = {handle, 0};
        Word descriptor[6] = {(Word)freed, (Word)params, 1, 0, 1UL << 8 | 1UL << 16};
        assert(!hirsel_core_foreign_call(ctx, descriptor, args, result, 75));
    }
    assert(awake && released == 1);
    return 0;
}

static Word next(Word *args) { return args[0] + 1; }

static uint8_t repeated(Word ctx, Word *result, Word *input) {
    Word descriptor[6] = {(Word)next, [4]=1UL << 8};
    uint8_t status = 0;
    for (Word i = 0; !status && i < *input; ++i) {
        Word args[2] = {i, 0};
        status = hirsel_core_foreign_call(ctx, descriptor, args, result, 76);
        assert(status || *result == i + 1);
    }
    return status;
}

static uint8_t dozing(Word, Word *, Word *);

static uint8_t parked(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Word owner[6] = {(Word)make, [3]=(Word)awake_kind}, arg[] = {(Word)&objects[0], 0};
    assert(!hirsel_core_foreign_call(ctx, owner, arg, &handle, 70));
    Word result;
    uint64_t cpu = nanos(CLOCK_PROCESS_CPUTIME_ID);
    assert(!sleeper(ctx, &result, &handle));
    assert(nanos(CLOCK_PROCESS_CPUTIME_ID) - cpu < IDLE_NANOS);

    napping = awake = false;
    cpu = nanos(CLOCK_PROCESS_CPUTIME_ID);
    Spawn nap_task = hirsel_core_spawn(ctx, 10, 65536, &handle, sleeper, words, 0);
    Spawn release_task = hirsel_core_spawn(ctx, 10, 65536, &nap_task.task, releaser, words, 0);
    assert(nap_task.task && release_task.task);
    Join j = hirsel_core_join(ctx, release_task.task, &result, 0);
    assert(!j.kind && !j.status);
    j = hirsel_core_join(ctx, nap_task.task, &result, 0);
    assert(!j.status && !j.kind && result == 42);
    assert(nanos(CLOCK_PROCESS_CPUTIME_ID) - cpu < IDLE_NANOS);

    // Completions and cancellations race waiters that are about to park. Without
    // units, a socket that stays quiet makes the one dispatcher park on the reactor.
    Unit unit = {.bridge=repeated, .layout=words, .input={8}, .output={8}};
    Word tasks[6], count = 2000, quiet = 0;
    if (wired) {
        quiet = hirsel_core_spawn(ctx, 10, 65536, &(Word){1}, dozing, words, 0).task;
        assert(quiet);
    }
    for (unsigned i = 0; i < 6; ++i) {
        tasks[i] = i < 3 || wired ? hirsel_core_spawn(ctx, 10, 65536, &count, repeated, words, 0).task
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
            tasks[i] = wired ? hirsel_core_spawn(ctx, 10, 65536, &count, repeated, words, 0).task
                             : hirsel_core_spawn_unit(ctx, 10, 65536, &count, &unit, 0).task;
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
    if (wired) {
        assert(write(wire[1], "w", 1) == 1);
        j = hirsel_core_join(ctx, quiet, &result, 0);
        assert(!j.kind && !j.status);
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
    Word descriptor[6] = {(Word)stack_size, [4]=1UL << 8}, args[1] = {0}, size;
    assert(!hirsel_core_foreign_call(ctx, descriptor, args, &size, 73));
    assert(size > (4 << 20) - 65536 && size < (4 << 20) + 65536);
    ++entered;
    return 0;
}

static pthread_t initial;
static atomic_bool asleep, woke;
static pid_t kept;

static Word caller(Word *args) {
    (void)args;
    return (Word)pthread_self();
}

static bool on_helper(pthread_t id, unsigned first) {
    assert(created >= first + 4);
    for (unsigned i = first; i < first + 4; ++i) if (pthread_equal(id, threads[i])) return true;
    return false;
}

static void round_up(void) {
#if defined(__x86_64__)
    uint32_t mode;
    __asm__ volatile("stmxcsr %0" : "=m"(mode));
    mode = (mode & ~0x6000u) | 0x4000;
    __asm__ volatile("ldmxcsr %0" : : "m"(mode));
#else
    uint64_t mode = 1 << 22;
    __asm__ volatile("msr fpcr, %0; isb" : : "r"(mode));
#endif
}

// The frame needs most of the 8 MiB that a helper would have offered.
static Word deep(Word *args) {
    volatile unsigned char frame[7 << 20];
    for (size_t i = 0; i < sizeof frame; i += 4096) frame[i] = (unsigned char)args[0];
    assert(frame[4096] == (unsigned char)args[0] && pthread_equal(pthread_self(), initial));
    round_up();
    return 0xfff4000000000001;
}

static Word cancel_inside(Word *args) {
    atomic_store((_Atomic uint8_t *)(args[0] + 176), 1);
    return 5;
}

static Word freed_inside(Word *args) {
    assert(args[1] == (Word)&objects[0] && pthread_equal(pthread_self(), initial));
    ++released;
    return 0;
}

static Word inside_kind[] = {(Word)freed_inside, 1};

static Word keep_child(Word *args) {
    (void)args;
    int ready[2];
    char byte;
    assert(!pipe(ready));
    pid_t pid = fork();
    if (!pid) {
        if (prctl(PR_SET_PDEATHSIG, SIGKILL) || write(ready[1], "r", 1) != 1) _exit(1);
        _exit(read(custody[0], &byte, 1) != 1);
    }
    assert(pid > 0 && read(ready[0], &byte, 1) == 1);
    close(ready[0]);
    close(ready[1]);
    return (Word)pid;
}

// C keeps its thread until the sibling has run again.
static Word await_sibling(Word *args) {
    if (args[0]) assert(write(wire[1], "w", 1) == 1);
    for (unsigned i = 0; !atomic_load(&woke) && i < 10000; ++i) usleep(1000);
    assert(atomic_load(&woke));
    return (Word)pthread_self();
}

static uint8_t dozing(Word ctx, Word *result, Word *input) {
    atomic_store(&asleep, true);
    if (*input) {
        char byte;
        hirsel_core_io_wait(ctx, wire[0], 1, 0, UINT64_MAX, 0, false);
        assert(recv(wire[0], &byte, 1, MSG_DONTWAIT) == 1);
    } else {
        Outcome r = hirsel_core_host_io(ctx, 248, 3, nanos(CLOCK_MONOTONIC) + 20000000, 0, 0);
        assert(!r.status && !r.error);
    }
    atomic_store(&woke, true);
    *result = 0;
    return 0;
}

static pthread_t issue(Word ctx, Word (*body)(Word *), Word arg, Word lane) {
    Word descriptor[6] = {(Word)body, [4]=1UL << 8, [5]=lane}, args[2] = {arg, 0}, result;
    assert(!hirsel_core_foreign_call(ctx, descriptor, args, &result, 77));
    return (pthread_t)result;
}

static uint8_t solitary(Word ctx, Word config, Word out) {
    (void)config, (void)out;
    Word result, args[2] = {7, 0}, floating[6] = {(Word)deep, [4]=2 | 1UL << 8};
    assert(!hirsel_core_foreign_call(ctx, floating, args, &result, 77));
    volatile double one = 1, tiny = 0x1p-60;
    assert(result == 0x7ff8000000000000 && one + tiny == 1);

    // A request made while C runs waits for the next cancellation point. The
    // release is not one.
    Word owner[6] = {(Word)make, [3]=(Word)inside_kind, [4]=1UL << 8}, arg[2] = {(Word)&objects[0], 0};
    assert(!hirsel_core_foreign_call(ctx, owner, arg, &handle, 77));
    assert(issue(ctx, cancel_inside, ctx, 0) == (pthread_t)5);
    Word refused[6] = {(Word)keep_child, [4]=1UL << 8};
    assert(hirsel_core_foreign_call(ctx, refused, args, &result, 77) == 1);
    Word *causes = (Word *)(ctx + 200);
    hirsel_core_causes_drop(*causes);
    *causes = 0;
    Word params[2] = {(Word)inside_kind, 3}, taken[2] = {handle, 0};
    Word dispose[6] = {(Word)freed_inside, (Word)params, 1, 0, 1UL << 8 | 1UL << 16};
    assert(!hirsel_core_foreign_call(ctx, dispose, taken, &result, 77) && released == 1);
    atomic_store((_Atomic uint8_t *)(ctx + 176), 0);

    kept = (pid_t)issue(ctx, keep_child, 0, 0);
    assert(!created);
    for (Word socket = 0; socket < 2; ++socket) {
        atomic_store(&asleep, false);
        atomic_store(&woke, false);
        Word task = hirsel_core_spawn(ctx, 10, 65536, &socket, dozing, words, 0).task;
        while (!atomic_load(&asleep)) assert(hirsel_core_direct_yield(ctx));
        assert(!atomic_load(&woke));
        assert(on_helper(issue(ctx, await_sibling, socket, 0), 0));
        Join j = hirsel_core_join(ctx, task, &result, 0);
        assert(!j.kind && !j.status);
        assert(pthread_equal(issue(ctx, caller, 0, 0), initial));
    }
    return 0;
}

static Word pinned_release(Word *args) {
    assert(args[1] == (Word)&objects[0] && pthread_equal(pthread_self(), threads[0]));
    ++released;
    return 0;
}

static Word pinned_kind[] = {(Word)pinned_release, 1 | 1UL << 32};

static uint8_t own_lane(Word ctx, Word config, Word out) {
    (void)config, (void)out;
    Word owner[6] = {(Word)make, [3]=(Word)pinned_kind, [4]=1UL << 8, [5]=1};
    Word args[2] = {(Word)&objects[0], 0}, result;
    assert(!hirsel_core_foreign_call(ctx, owner, args, &handle, 77) && created == 1);
    assert(pthread_equal(issue(ctx, caller, 0, 1), threads[0]));
    assert(pthread_equal(issue(ctx, caller, 0, 0), initial) && created == 1);
    Word params[2] = {(Word)pinned_kind, 3}, taken[2] = {handle, 0};
    Word dispose[6] = {(Word)pinned_release, (Word)params, 1, 0, 1UL << 8 | 1UL << 16, 1};
    assert(!hirsel_core_foreign_call(ctx, dispose, taken, &result, 77) && released == 1);
    // A Dir param with a non-zero kind slot must follow ForeignParam.mode (Dir),
    // never mark_handles' handle branch (which would dereference a missing owner).
    Word dir_param[2] = {(Word)pinned_kind, 1};
    Word dir_call[6] = {(Word)caller, (Word)dir_param, 1, 0, 0, 0};
    Word bad_dir[2] = {0, 0};
    assert(hirsel_core_foreign_call(ctx, dir_call, bad_dir, &result, 78) == 1);
    Word *dir_causes = (Word *)(ctx + 200);
    assert(*dir_causes);
    hirsel_core_causes_drop(*dir_causes);
    *dir_causes = 0;
    // This one is released at the run's end.
    assert(!hirsel_core_foreign_call(ctx, owner, args, &handle, 77));
    return 0;
}

static uint8_t initial_lane(Word ctx, Word config, Word out) {
    (void)config, (void)out;
    assert(created == 1 && pthread_equal(pthread_self(), threads[0]));
    assert(pthread_equal(issue(ctx, caller, 0, 1), initial));
    assert(on_helper(issue(ctx, caller, 0, 0), 1) && created == 5);
    return 0;
}

static Word linger(Word *args) {
    (void)args;
    // Nothing else may take a signal that arrives before the wait.
    assert(!created);
    sigset_t stop, open;
    sigemptyset(&stop);
    sigaddset(&stop, SIGTERM);
    assert(!pthread_sigmask(SIG_BLOCK, &stop, &open));
    for (;;) {
        assert(write(custody[1], "p", 1) == 1);
        sigsuspend(&open);
    }
}

static uint8_t lingering(Word ctx, Word config, Word out) {
    (void)config, (void)out;
    issue(ctx, linger, 0, 0);
    return 0;
}

static void alone(void) {
    Word params[] = {9,0,12,0,2,0,8,0};
    Word input[40] = {1048576, [5]=(1 << 9) | (1 << 12) | 4, [7]=(Word)params, [8]=3};
    initial = pthread_self();
    assert(!pipe(custody) && !socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, wire));
    created = joined = released = 0;
    // Four helpers and the poller of the socket wait.
    assert(!hirsel_core_os_run(input, 0, solitary) && created == 5 && joined == 5 && released == 1);
    // The child asked to die with the thread that made it.
    int status;
    assert(write(custody[1], "x", 1) == 1);
    assert(waitpid(kept, &status, 0) == kept && !status);

    uint8_t mode = 1;
    input[36] = (Word)&mode;
    input[37] = 1;
    created = joined = released = 0;
    assert(!hirsel_core_os_run(input, 0, own_lane) && created == 1 && joined == 1 && released == 2);
    mode = 2;
    created = joined = 0;
    assert(!hirsel_core_os_run(input, 0, initial_lane) && created == 5 && joined == 5);

    // The first signal is a request. The second ends the process inside C.
    input[36] = input[37] = 0;
    input[5] |= 1 << 8;
    input[8] = 4;
    created = 0;
    pid_t pid = fork();
    if (!pid) {
        alarm(60);
        hirsel_core_os_run(input, 0, lingering);
        _exit(1);
    }
    char byte;
    for (int i = 0; i < 2; ++i) assert(read(custody[0], &byte, 1) == 1 && !kill(pid, SIGTERM));
    assert(waitpid(pid, &status, 0) == pid && WIFSIGNALED(status) && WTERMSIG(status) == SIGTERM);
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
    alone();
    for (int i = 0; i < 3; i++) {
        created = joined = released = 0;
        napping = awake = false;
        cleanup = i == 1;
        wired = i == 2;
        input[35] = cleanup ? 2 : 0;
        assert(!hirsel_core_os_run(input, 0, parked));
        assert(created == joined && (wired || created == 6) && released == 1);
    }
    puts("Foreign helper limit, FIFO cancellation, reuse, parking, release, solitary calls and joins passed");
}
