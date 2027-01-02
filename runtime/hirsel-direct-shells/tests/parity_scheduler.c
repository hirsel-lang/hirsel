// Parity regression probe for scheduler laws:
// - 06-F1 (FAIL-15): deadlocked runs exit 102 with `run stop: Deadlock\n`,
//   and `--sim` deadlocks (single-unit and two-unit mutual connection wait)
//   exit 102 with `run stop: SimDeadlock\n`.
// - 06-F2 (FAIL-15): virtual Net listeners/sockets and socket halves cannot
//   cross a unit boundary (`run stop: UnitSocket\n`, exit 102).
// - 06-F3 (CONC-9): items remaining in a dropped channel are cleaned
//   last-published-first (LIFO), including across ring wrap-around.
// - A worker that goes idle while the root tears down never reads the freed
//   poller.
#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <pthread.h>
#include <semaphore.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef uint8_t (*Clean)(Word, Word);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { uint8_t kind, status; } Transfer;
typedef struct { Word first, second; } Pair;

extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern Transfer hirsel_core_send(Word, Word, Word *, Word);
extern Transfer hirsel_core_receive(Word, Word, Word *, Word);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);
extern Channel hirsel_core_conn_new(Word, Word, Word, Word *, Word, Word);
extern Transfer hirsel_core_conn_send(Word, Word, Word *, Word, bool);
extern Pair hirsel_core_conn_receive(Word, Word, Word *, Word, bool);
extern void hirsel_core_client_drop(Word, Word);
extern uint8_t hirsel_core_inbox_drop(Word, Word);
extern Word hirsel_core_io_wait(Word, Word, Word, Word, Word, Word, bool);

static Word run_grants[] = {9, 0, 2, 0};
static Word run_input[64];
static bool staged;

static void init_input(void) {
    memset(run_input, 0, sizeof run_input);
    run_input[0] = 64u << 20;
    run_input[5] = 512;
    run_input[7] = (Word)run_grants;
    run_input[8] = 1;
    if (staged) {
        // Put the root on a pool of two workers.
        run_input[5] |= 4;
        run_input[8] = 2;
        run_input[35] = 2;
    }
}

// A case that hangs dies by SIGALRM, so its parent names it.
#define CASE_SECONDS 60

static void expect_stop(const char *name, Entry fn, bool sim, const char *want_err) {
    int pipefd[2];
    assert(pipe(pipefd) == 0);
    pid_t pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        alarm(CASE_SECONDS);
        close(pipefd[0]);
        assert(dup2(pipefd[1], STDERR_FILENO) >= 0);
        close(pipefd[1]);
        if (sim) {
            assert(setenv("HIRSEL_TEST_SIM_SEED", "1", 1) == 0);
        } else {
            unsetenv("HIRSEL_TEST_SIM_SEED");
        }
        init_input();
        uint8_t rc = hirsel_core_os_run(run_input, 0, fn);
        _exit((int)rc);
    }
    close(pipefd[1]);
    char buf[256];
    size_t used = 0;
    while (used + 1 < sizeof buf) {
        ssize_t n = read(pipefd[0], buf + used, sizeof buf - 1 - used);
        if (n <= 0) break;
        used += (size_t)n;
    }
    buf[used] = '\0';
    close(pipefd[0]);
    int status = 0;
    assert(waitpid(pid, &status, 0) == pid);
    if (!WIFEXITED(status) || WEXITSTATUS(status) != 102 || strcmp(buf, want_err) != 0) {
        fprintf(stderr, "%s: expected exit 102 and [%s], got exited=%d code=%d sig=%d stderr=[%s]\n",
                name, want_err, WIFEXITED(status),
                WIFEXITED(status) ? WEXITSTATUS(status) : -1,
                WIFSIGNALED(status) ? WTERMSIG(status) : 0, buf);
        abort();
    }
}

// --- 06-F1: Deadlock detection (native + --sim) ---

static uint8_t deadroot_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Value v = {8, 8, 8, 0};
    Channel ch = hirsel_core_channel_new(ctx, 1, v, 0);
    assert(ch.sender && ch.receiver);
    Word dst = 0;
    (void)hirsel_core_receive(ctx, ch.receiver, &dst, 0);
    return 0;
}

static uint8_t recv_worker(Word ctx, Word *res, Word *arg) {
    (void)res;
    Word dst = 0;
    (void)hirsel_core_receive(ctx, *arg, &dst, 0);
    return 0;
}

static uint8_t dead1_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Value v = {8, 8, 8, 0};
    Channel ch = hirsel_core_channel_new(ctx, 1, v, 0);
    assert(ch.sender && ch.receiver);
    Layout lay = {{8, 8, 8, 0}, {8, 8, 8, 0}};
    Word rx = ch.receiver;
    Spawn sp = hirsel_core_spawn(ctx, 10, 65536, &rx, recv_worker, lay, 0);
    assert(sp.task);
    Word res = 0;
    (void)hirsel_core_join(ctx, sp.task, &res, 0);
    return 0;
}

static uint8_t deadsend_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Value v = {8, 8, 8, 0};
    Channel ch = hirsel_core_channel_new(ctx, 1, v, 0);
    assert(ch.sender && ch.receiver);
    Word val = 1;
    Transfer t1 = hirsel_core_send(ctx, ch.sender, &val, 0);
    assert(t1.kind == 1 && t1.status == 0);
    val = 2;
    (void)hirsel_core_send(ctx, ch.sender, &val, 0);
    return 0;
}

static Word client_row[] = {0, 1, 0, 0};
static Word client_cross[] = {8, (Word)client_row, 1};
static Word plain_cross[] = {8, 0, 0};

static uint8_t two_unit_peer(Word ctx, Word *res, Word *arg) {
    (void)res;
    Word c1 = *arg;
    Channel ch2 = hirsel_core_conn_new(ctx, 1, 64, plain_cross, 8, 0);
    assert(ch2.sender && ch2.receiver);
    Word c2 = ch2.sender;
    Transfer t = hirsel_core_conn_send(ctx, c1, &c2, 0, true);
    assert(!t.status && !t.kind);
    Word dst = 0;
    (void)hirsel_core_conn_receive(ctx, ch2.receiver, &dst, 0, true);
    hirsel_core_client_drop(ctx, c1);
    (void)hirsel_core_inbox_drop(ctx, ch2.receiver);
    return 0;
}

static uint8_t two_unit_sim_deadlock_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Channel ch1 = hirsel_core_conn_new(ctx, 1, 128, client_cross, 8, 0);
    assert(ch1.sender && ch1.receiver);
    Unit unit = {
        .bridge = two_unit_peer,
        .adapter = 0,
        .layout = {{8, 8, 8, 0}, {8, 8, 8, 0}},
        .input = {8, (Word)client_row, 1, 0, 0},
        .output = {8, 0, 0, 0, 0},
    };
    Word c1 = ch1.sender;
    UnitSpawn sp = hirsel_core_spawn_unit(ctx, 10, 65536, &c1, &unit, 0);
    assert(sp.task && sp.status == 0);
    Word c2 = 0;
    Pair r = hirsel_core_conn_receive(ctx, ch1.receiver, &c2, 0, true);
    assert(!r.first && !r.second && c2 != 0);
    Word never = 0;
    (void)hirsel_core_conn_receive(ctx, ch1.receiver, &never, 0, true);
    hirsel_core_client_drop(ctx, c2);
    Word res = 0;
    (void)hirsel_core_join(ctx, sp.task, &res, 0);
    (void)hirsel_core_inbox_drop(ctx, ch1.receiver);
    return 0;
}

static uint8_t live_sender(Word ctx, Word *res, Word *arg) {
    (void)res;
    Word v = 42;
    Transfer t = hirsel_core_send(ctx, *arg, &v, 0);
    assert(t.kind == 1 && t.status == 0);
    hirsel_core_sender_drop(*arg);
    return 0;
}

static uint8_t live_control_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Value v = {8, 8, 8, 0};
    Channel ch = hirsel_core_channel_new(ctx, 1, v, 0);
    assert(ch.sender && ch.receiver);
    Layout lay = {{8, 8, 8, 0}, {8, 8, 8, 0}};
    Word tx = ch.sender;
    Spawn sp = hirsel_core_spawn(ctx, 10, 65536, &tx, live_sender, lay, 0);
    assert(sp.task);
    Word dst = 0;
    Transfer r = hirsel_core_receive(ctx, ch.receiver, &dst, 0);
    assert(r.kind == 1 && dst == 42);
    Word res = 0;
    Join j = hirsel_core_join(ctx, sp.task, &res, 0);
    assert(j.kind == 0 && j.status == 0);
    assert(hirsel_core_receiver_drop(ctx, ch.receiver) == 0);
    return 0;
}

// A task that gathers answers resumes behind the siblings that are ready to answer.
static unsigned answered;

static uint8_t answer(Word ctx, Word *res, Word *arg) {
    ++answered;
    return live_sender(ctx, res, arg);
}

static uint8_t gather(Word ctx, Word *res, Word *arg) {
    (void)res;
    (void)arg;
    Value v = {8, 8, 8, 0};
    Layout lay = {{8, 8, 8, 0}, {8, 8, 8, 0}};
    Channel ch[4];
    Spawn sp[4];
    for (int i = 0; i < 4; ++i) {
        ch[i] = hirsel_core_channel_new(ctx, 1, v, 0);
        assert(ch[i].sender && ch[i].receiver);
        Word tx = ch[i].sender;
        sp[i] = hirsel_core_spawn(ctx, 10, 65536, &tx, answer, lay, 0);
        assert(sp[i].task);
    }
    for (int i = 0; i < 4; ++i) {
        Word got = 0;
        Transfer r = hirsel_core_receive(ctx, ch[i].receiver, &got, 0);
        assert(r.kind == 1 && got == 42 && answered == 4);
    }
    for (int i = 0; i < 4; ++i) {
        Word out = 0;
        Join j = hirsel_core_join(ctx, sp[i].task, &out, 0);
        assert(!j.kind && !j.status);
        assert(!hirsel_core_receiver_drop(ctx, ch[i].receiver));
    }
    return 0;
}

static uint8_t gather_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Layout lay = {{8, 8, 8, 0}, {8, 8, 8, 0}};
    Word arg = 0, res = 0;
    Spawn sp = hirsel_core_spawn(ctx, 10, 1048576, &arg, gather, lay, 0);
    assert(sp.task);
    Join j = hirsel_core_join(ctx, sp.task, &res, 0);
    assert(!j.kind && !j.status);
    return 0;
}

// --- 06-F2: Virtual listener / socket half crossing into another unit ---

static Word sock_row[] = {0, 4, 0, 0};

static uint8_t discard_unit(Word ctx, Word *arg, Word *res) {
    (void)ctx;
    (void)arg;
    (void)res;
    return 0;
}

static uint8_t cross_virtual_listener_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Unit unit = {
        .bridge = discard_unit,
        .adapter = 0,
        .layout = {{8, 8, 8, 0}, {8, 8, 8, 0}},
        .input = {8, (Word)sock_row, 1, 0, 0},
        .output = {8, 0, 0, 0, 0},
    };
    // Virtual Net listener handle has bit 63 set.
    Word vlistener = ((Word)1 << 63) | 7;
    (void)hirsel_core_spawn_unit(ctx, 10, 0, &vlistener, &unit, 0);
    return 0;
}

static uint8_t cross_socket_half_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Unit unit = {
        .bridge = discard_unit,
        .adapter = 0,
        .layout = {{8, 8, 8, 0}, {8, 8, 8, 0}},
        .input = {8, (Word)sock_row, 1, 0, 0},
        .output = {8, 0, 0, 0, 0},
    };
    // Socket read half has low bits == 1.
    Word half = 5;
    (void)hirsel_core_spawn_unit(ctx, 10, 0, &half, &unit, 0);
    return 0;
}

// --- 06-F3: CONC-9 channel drop order (LIFO + wrap-around) ---

static Word drop_log[16];
static size_t drop_count;

static bool record_drop(Word ctx, Word ptr, Word cursor, Word work) {
    (void)ctx;
    (void)cursor;
    (void)work;
    assert(drop_count < 16);
    drop_log[drop_count++] = *(Word *)ptr;
    return true;
}

static uint8_t channel_drop_order_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Value v = {8, 8, 8, (Word)record_drop};

    // Case 1: [1, 2, 3] in cap-4 ring -> drops 3, 2, 1.
    drop_count = 0;
    Channel ch1 = hirsel_core_channel_new(ctx, 4, v, 0);
    assert(ch1.sender && ch1.receiver);
    for (Word i = 1; i <= 3; i++) {
        Transfer t = hirsel_core_send(ctx, ch1.sender, &i, 0);
        assert(t.kind == 1 && t.status == 0);
    }
    hirsel_core_sender_drop(ch1.sender);
    assert(hirsel_core_receiver_drop(ctx, ch1.receiver) == 0);
    assert(drop_count == 3 && drop_log[0] == 3 && drop_log[1] == 2 && drop_log[2] == 1);

    // Case 2: wrap-around [4, 5, 6] in cap-4 ring -> drops 6, 5, 4.
    drop_count = 0;
    Channel ch2 = hirsel_core_channel_new(ctx, 4, v, 0);
    assert(ch2.sender && ch2.receiver);
    for (Word i = 1; i <= 3; i++) {
        assert(hirsel_core_send(ctx, ch2.sender, &i, 0).kind == 1);
    }
    Word got = 0;
    assert(hirsel_core_receive(ctx, ch2.receiver, &got, 0).kind == 1 && got == 1);
    assert(hirsel_core_receive(ctx, ch2.receiver, &got, 0).kind == 1 && got == 2);
    for (Word i = 4; i <= 6; i++) {
        assert(hirsel_core_send(ctx, ch2.sender, &i, 0).kind == 1);
    }
    assert(hirsel_core_receive(ctx, ch2.receiver, &got, 0).kind == 1 && got == 3);
    hirsel_core_sender_drop(ch2.sender);
    assert(hirsel_core_receiver_drop(ctx, ch2.receiver) == 0);
    assert(drop_count == 3 && drop_log[0] == 6 && drop_log[1] == 5 && drop_log[2] == 4);

    // Case 3: full cap-3 ring [7, 8, 9] -> drops 9, 8, 7.
    drop_count = 0;
    Channel ch3 = hirsel_core_channel_new(ctx, 3, v, 0);
    assert(ch3.sender && ch3.receiver);
    for (Word i = 7; i <= 9; i++) {
        assert(hirsel_core_send(ctx, ch3.sender, &i, 0).kind == 1);
    }
    hirsel_core_sender_drop(ch3.sender);
    assert(hirsel_core_receiver_drop(ctx, ch3.receiver) == 0);
    assert(drop_count == 3 && drop_log[0] == 9 && drop_log[1] == 8 && drop_log[2] == 7);

    return 0;
}

static void expect_ok(const char *name, Entry fn) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        alarm(CASE_SECONDS);
        unsetenv("HIRSEL_TEST_SIM_SEED");
        init_input();
        uint8_t rc = hirsel_core_os_run(run_input, 0, fn);
        _exit((int)rc);
    }
    int status = 0;
    assert(waitpid(pid, &status, 0) == pid);
    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        fprintf(stderr, "%s: expected exit 0, got exited=%d code=%d sig=%d\n",
                name, WIFEXITED(status),
                WIFEXITED(status) ? WEXITSTATUS(status) : -1,
                WIFSIGNALED(status) ? WTERMSIG(status) : 0);
        abort();
    }
}

// --- Teardown with a worker that has yet to go idle ---

// The linker sends the runtime's calls here with --wrap. While `staged` is set,
// the second worker starts late: it first goes idle once the poll thread has
// been joined, or when teardown joins the workers. The scheduler counts a worker
// it has started as awake, and may leave the run's next step to it, so a run that
// needs this worker gets it after a second.
typedef void *(*Start)(void *);
extern int __real_pthread_create(pthread_t *, const pthread_attr_t *, Start, void *);
extern int __real_pthread_join(pthread_t, void **);

static atomic_uint created;
static _Atomic(pthread_t) poll_thread;
static _Atomic(void *) poller;
static Start late_start;
static sem_t late_gate;
static atomic_bool late_done;

static void *late_worker(void *arg) {
    struct timespec at;
    assert(!clock_gettime(CLOCK_REALTIME, &at));
    at.tv_sec += 1;
    while (sem_timedwait(&late_gate, &at) && errno == EINTR) {}
    void *result = late_start(arg);
    atomic_store(&late_done, true);
    return result;
}

int __wrap_pthread_create(pthread_t *id, const pthread_attr_t *attr, Start start, void *arg) {
    unsigned index = staged ? created++ : 0;
    if (index == 1) {
        late_start = start;
        start = late_worker;
    }
    int rc = __real_pthread_create(id, attr, start, arg);
    assert(!staged || !rc);
    if (index == 2) {
        poll_thread = *id;
        poller = arg;
    }
    return rc;
}

int __wrap_pthread_join(pthread_t id, void **out) {
    if (!staged || created != 3) return __real_pthread_join(id, out);
    if (!pthread_equal(id, poll_thread)) {
        assert(!sem_post(&late_gate));
        return __real_pthread_join(id, out);
    }
    int rc = __real_pthread_join(id, out);
    if (!atomic_load(&late_done)) {
        // The poller is about to be unmapped, so a read of it now faults.
        assert(!mprotect(poller, 4096, PROT_NONE));
        assert(!sem_post(&late_gate));
        for (int i = 0; i < 1000 && !atomic_load(&late_done); ++i) usleep(1000);
        assert(!mprotect(poller, 4096, PROT_READ | PROT_WRITE));
    }
    return rc;
}

static uint8_t late_idle_entry(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Unit unit = {
        .bridge = discard_unit,
        .adapter = 0,
        .layout = {{8, 8, 8, 0}, {8, 8, 8, 0}},
        .input = {8, 0, 0, 0, 0},
        .output = {8, 0, 0, 0, 0},
    };
    Word arg = 0, res = 0;
    UnitSpawn sp = hirsel_core_spawn_unit(ctx, 10, 65536, &arg, &unit, 0);
    assert(sp.task && !sp.status);
    Join j = hirsel_core_join(ctx, sp.task, &res, 0);
    assert(!j.kind && !j.status);
    int wire[2];
    assert(!pipe(wire));
    struct timespec now;
    assert(!clock_gettime(CLOCK_MONOTONIC, &now));
    Word deadline = (Word)now.tv_sec * 1000000000 + (Word)now.tv_nsec + 1000000;
    assert(!hirsel_core_io_wait(ctx, (Word)wire[0], 1, 0, deadline, 0, false));
    assert(created == 3);
    close(wire[0]);
    close(wire[1]);
    return 0;
}

int main(void) {
    // 06-F1: Native deadlocks
    expect_stop("deadroot", deadroot_entry, false, "run stop: Deadlock\n");
    expect_stop("dead1", dead1_entry, false, "run stop: Deadlock\n");
    expect_stop("deadsend", deadsend_entry, false, "run stop: Deadlock\n");

    // 06-F1: --sim deadlocks (single-unit + two-unit mutual connection wait)
    expect_stop("sim_deadroot", deadroot_entry, true, "run stop: SimDeadlock\n");
    expect_stop("sim_two_unit", two_unit_sim_deadlock_entry, true, "run stop: SimDeadlock\n");

    // 06-F1: Live control (must not false-positive)
    expect_ok("live_control", live_control_entry);
    expect_ok("gather", gather_entry);

    // 06-F2: Virtual listener & socket half unit crossing
    expect_stop("cross_virtual_listener", cross_virtual_listener_entry, false, "run stop: UnitSocket\n");
    expect_stop("cross_socket_half", cross_socket_half_entry, false, "run stop: UnitSocket\n");

    // 06-F3: CONC-9 channel LIFO drop order
    expect_ok("channel_drop_order", channel_drop_order_entry);

    // Two workers and the poll thread, with the second worker started late.
    assert(!sem_init(&late_gate, 0, 0));
    staged = true;
    expect_ok("late_idle_worker", late_idle_entry);
    staged = false;

    return 0;
}
