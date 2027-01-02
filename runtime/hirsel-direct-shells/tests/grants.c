#define _XOPEN_SOURCE 700
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>
#include <termios.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { Word first, second; } Pair;
typedef struct { uint8_t kind; Word causes; } TryJoin;
typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { bool transferred; uint8_t status; } Transfer;
typedef struct { uint8_t kind, status; } ReceiveUntil;
typedef struct { uint8_t kind, status; } SendOutcome;
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern Channel hirsel_core_conn_new(Word, Word, Word, Word *, Word, Word);
extern ReceiveUntil hirsel_core_receive_until(Word, Word, Word *, uint8_t, Word, Word, Word);
extern Pair hirsel_core_conn_receive_until(Word, Word, Word *, uint8_t, Word, Word, Word);
extern Transfer hirsel_core_send(Word, Word, Word *, Word);
extern SendOutcome hirsel_core_conn_send(Word, Word, Word *, Word, bool);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);
extern void hirsel_core_client_drop(Word, Word);
extern uint8_t hirsel_core_inbox_drop(Word, Word);
extern TryJoin hirsel_core_try_join(Word, Word, Word *);
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_os_run_with_sources(Word *, Word, Word, Entry);
extern uint8_t hirsel_core_os_run_without_digest(Word *, Word, Word, Entry);
extern uint8_t hirsel_core_foreign_call(Word, Word *, Word *, Word *, Word);
extern Word hirsel_core_causes_take(Word);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern bool hirsel_core_direct_yield(Word);
extern Word hirsel_core_direct_reactor(Word, Word, Word *);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_observers_install(const Word *);
extern void hirsel_core_telemetry_add(uint32_t, Word);

extern Outcome hirsel_core_host_sleep_until(Word, Word, Word, Word);
extern Outcome hirsel_core_host_clock(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_host_wait_until(Word, Word, Word, Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Outcome hirsel_core_clock_idle(Word, Word, Word);
extern Outcome hirsel_core_clock_advance_to(Word, Word, Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern uint8_t hirsel_core_cancel_visible(Word);
typedef struct { Word ptr, requested, available; } Allocation;
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Allocation hirsel_core_resource_alloc(Word, Word, Word, Word, Word);
extern void hirsel_core_finalizer_begin(Word, Word, Word);
extern void hirsel_core_finalizer_end(Word, Word, Word);
extern void hirsel_core_resource_free(Word, Word);
extern Outcome hirsel_core_provide_dir(Word, Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
typedef struct { char *data; Word len, cap; } Buffer;
typedef struct { Outcome outcome; Word inode; } StatOutcome;
extern StatOutcome hirsel_core_host_stat(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);

static unsigned entered, delivered;
static int first, second;
static int stop_ready = -1;
static void add(uint32_t cell, Word amount) {
    assert(cell == 7 && amount == 42);
    delivered++;
}

static void prior_stop(int sig) { (void)sig; }

static void unchanged(void) {
    struct sigaction action;
    assert(!sigaction(SIGINT, NULL, &action) && action.sa_handler == prior_stop);
    assert(!sigaction(SIGTERM, NULL, &action) && action.sa_handler == prior_stop);
}

static uint8_t notify(Word ctx, Word *result, Word *input) {
    (void)ctx;
    assert(!raise((int)*input));
    *result = 1;
    return 0;
}

static uint8_t waiter(Word ctx, Word *result, Word *input) {
    (void)result;
    Outcome held = hirsel_core_host_io(ctx, 29, *input, 0, 0, 17);
    assert(!held.status && !held.error && held.value);
    Outcome wait = hirsel_core_host_io(ctx, 30, held.value, 0, 0, 18);
    assert(wait.status == 1);
    hirsel_core_hostfile_drop(ctx, held.value);
    return wait.status;
}

static Word spawn(Word ctx, Body body, Word arg) {
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 4096, &arg, body, (Layout){word, word}, 1);
    assert(s.task && !s.status);
    return s.task;
}

static uint8_t ignored_int_entry(Word ctx, Word cfg, Word out) {
    (void)out;
    Word process = hirsel_core_entry_grant(cfg, 8, 0);
    assert(process == 9);
    struct sigaction action;
    assert(!sigaction(SIGINT, NULL, &action) && action.sa_handler == SIG_IGN);
    Word pending = spawn(ctx, waiter, process);
    assert(hirsel_core_direct_yield(ctx));
    assert(!raise(SIGINT));
    assert(hirsel_core_direct_yield(ctx));
    hirsel_core_cancel(ctx, pending);
    Word value = 0;
    Join j = hirsel_core_join(ctx, pending, &value, 1);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    Outcome held = hirsel_core_host_io(ctx, 29, process, 0, 0, 2);
    assert(!held.status && !held.error && held.value);
    assert(!raise(SIGTERM));
    Outcome wait = hirsel_core_host_io(ctx, 30, held.value, 0, 0, 3);
    assert(!wait.status && !wait.error);
    hirsel_core_hostfile_drop(ctx, held.value);
    return 0;
}

static uint8_t queue_entry(Word ctx, Word cfg, Word out) {
    (void)out;
    Word process = hirsel_core_entry_grant(cfg, 8, 0);
    assert(hirsel_core_host_io(ctx, 29, 20, 0, 0, 0).error);
    assert(!raise(SIGINT));
    Outcome a = hirsel_core_host_io(ctx, 29, process, 0, 0, 1);
    Outcome early = hirsel_core_host_io(ctx, 30, a.value, 0, 0, 1);
    assert(!early.status && !early.error && early.value == 0);
    Outcome b = hirsel_core_host_io(ctx, 29, process, 0, 0, 2);
    assert(!a.status && !a.error && a.value && !b.status && !b.error && b.value);
    // Regression law (P1-8): host stop handles are unique live tokens, never the fixed sentinel
    // 0xe000000000000000, and bogus/duplicate drops cannot underflow or tear down active handlers.
    assert(a.value != 0xe000000000000000UL && b.value != 0xe000000000000000UL && a.value != b.value);
    assert(hirsel_core_host_io(ctx, 30, 0xe000000000000000UL, 0, 0, 11).error == 1);
    Outcome bad_end = hirsel_core_host_io(ctx, 31, 0xe000000000000000UL, 0, 0, 12);
    assert(bad_end.status != 0);
    hirsel_core_causes_drop(hirsel_core_causes_take(ctx));
    hirsel_core_hostfile_drop(ctx, 0xe000000000000000UL);
    hirsel_core_hostfile_drop(ctx, 0xe000000000000000UL);
    int signals[] = {SIGQUIT, SIGHUP, SIGTERM, SIGINT};
    for (unsigned i = 0; i < 4; ++i) {
        assert(!raise(signals[i]));
        assert(!raise(signals[i]));
    }
    hirsel_core_hostfile_drop(ctx, a.value);
    // Double-dropping `a.value` must be a no-op and leave `b.value`'s active handlers intact.
    hirsel_core_hostfile_drop(ctx, a.value);
    assert(hirsel_core_host_io(ctx, 30, a.value, 0, 0, 13).error == 1);
    assert(hirsel_core_host_io(ctx, 31, a.value, 0, 0, 14).status != 0);
    hirsel_core_causes_drop(hirsel_core_causes_take(ctx));
    for (unsigned i = 0; i < 4; ++i) {
        Outcome got = hirsel_core_host_io(ctx, 30, b.value, 0, 0, 3);
        assert(!got.status && !got.error && got.value == i);
    }
    assert(!raise(SIGINT));
    hirsel_core_hostfile_drop(ctx, b.value);
    Outcome c = hirsel_core_host_io(ctx, 29, process, 0, 0, 4);
    assert(!c.status && !c.error && c.value && !raise(SIGQUIT));
    Outcome got = hirsel_core_host_io(ctx, 30, c.value, 0, 0, 5);
    assert(!got.status && !got.error && got.value == 3);
    hirsel_core_hostfile_drop(ctx, c.value);
    return 0;
}

static uint8_t end_by_entry(Word ctx, Word cfg, Word out) {
    (void)out;
    Word process = hirsel_core_entry_grant(cfg, 8, 0);
    assert(process == 9);
    Outcome held = hirsel_core_host_io(ctx, 29, process, 0, 0, 3);
    assert(!held.status && !held.error && held.value);
    int sig = first;
    assert(!raise(sig));
    Outcome got = hirsel_core_host_io(ctx, 30, held.value, 0, 0, 4);
    assert(!got.status && !got.error && got.value == (sig == SIGINT ? 0 : sig == SIGTERM ? 1 : sig == SIGHUP ? 2 : 3));
    hirsel_core_host_io(ctx, 31, held.value, got.value, 0, 5);
    return 1;
}

static uint8_t ignored_end_by_entry(Word ctx, Word cfg, Word out) {
    (void)out;
    Word process = hirsel_core_entry_grant(cfg, 8, 0);
    assert(process == 9);
    Outcome held = hirsel_core_host_io(ctx, 29, process, 0, 0, 9);
    assert(!held.status && !held.error && held.value);
    hirsel_core_host_io(ctx, 31, held.value, 0, 0, 10);
    return 1;
}

static uint8_t queued_second_stop_entry(Word ctx, Word cfg, Word out) {
    (void)out;
    Word process = hirsel_core_entry_grant(cfg, 8, 0);
    assert(process == 9);
    Outcome held = hirsel_core_host_io(ctx, 29, process, 0, 0, 6);
    assert(!held.status && !held.error && held.value);
    assert(write(stop_ready, "r", 1) == 1);
    Outcome first_stop = hirsel_core_host_io(ctx, 30, held.value, 0, 0, 7);
    assert(!first_stop.status && !first_stop.error && first_stop.value == 0);
    assert(write(stop_ready, "c", 1) == 1);
    struct timespec cleanup = {.tv_sec = 0, .tv_nsec = 5000000};
    while (nanosleep(&cleanup, &cleanup) != 0) {
        assert(errno == EINTR);
    }
    Outcome second_stop = hirsel_core_host_io(ctx, 30, held.value, 0, 0, 8);
    assert(!second_stop.status && !second_stop.error && second_stop.value == 0);
    hirsel_core_hostfile_drop(ctx, held.value);
    return 0;
}

static uint8_t mixed(Word ctx, Word cfg, Word out) {
    (void)out;
    entered++;
    assert(hirsel_core_entry_grant(cfg, 1, 0) == 2);
    assert(hirsel_core_entry_grant(cfg, 2, 0) == 3);
    assert(hirsel_core_entry_grant(cfg, 3, 0) == 4);
    assert(hirsel_core_entry_grant(cfg, 9, 0) == 10);
    Word process = hirsel_core_entry_grant(cfg, 8, 0);
    Word telemetry = hirsel_core_entry_grant(cfg, 19, 0);
    assert(process == 9 && telemetry == 20 && !hirsel_core_entry_grant(cfg, 20, 0));
    assert(!hirsel_core_entry_grant(cfg, 19, 1) && !hirsel_core_entry_grant(cfg, 8, 1));
    assert(hirsel_core_host_io(ctx, 29, telemetry, 0, 0, 0).error);
    hirsel_core_telemetry_add(7, 42);

    Word pending = spawn(ctx, waiter, process);
    assert(hirsel_core_direct_yield(ctx));
    hirsel_core_cancel(ctx, pending);
    Word value = 0;
    Join j = hirsel_core_join(ctx, pending, &value, 1);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);

    Word task = 0;
    Outcome held = hirsel_core_host_io(ctx, 29, process, 0, 0, 2);
    assert(!held.status && !held.error && held.value);
    if (first == SIGINT) assert(!raise(first));
    else task = spawn(ctx, notify, first);
    Outcome wait = hirsel_core_host_io(ctx, 30, held.value, 0, 0, 3);
    assert(!wait.status && !wait.error);
    if (task) {
        j = hirsel_core_join(ctx, task, &value, 2);
        assert(!j.status && !j.kind && value == 1);
    }
    hirsel_core_hostfile_drop(ctx, held.value);
    if (second) assert(!raise(second));
    return 0;
}

static uint8_t marker(Word ctx, Word cfg, Word out) {
    (void)out;
    entered++;
    unchanged();
    assert(hirsel_core_entry_grant(cfg, 19, 0) == 20);
    assert(!hirsel_core_entry_grant(cfg, 8, 0));
    assert(hirsel_core_host_io(ctx, 29, 9, 0, 0, 0).error);
    // Regression law (P1-8): without Process grant, forged sentinel cannot read/terminate/drop stops.
    assert(hirsel_core_host_io(ctx, 30, 0xe000000000000000UL, 0, 0, 15).error == 1);
    assert(hirsel_core_host_io(ctx, 31, 0xe000000000000000UL, 0, 0, 16).status != 0);
    hirsel_core_causes_drop(hirsel_core_causes_take(ctx));
    hirsel_core_hostfile_drop(ctx, 0xe000000000000000UL);
    hirsel_core_hostfile_drop(ctx, 0xe000000000000002UL);
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    assert(!dir || dir > 20);
    return 0;
}

// The sourced launcher binds Stdin beside Stdout.
static uint8_t piped(Word ctx, Word cfg, Word out) {
    (void)out;
    entered++;
    assert(hirsel_core_entry_grant(cfg, 6, 0) == 7);
    Word stdout_handle = hirsel_core_entry_grant(cfg, 4, 0);
    if (!stdout_handle) return 0;
    Word text[2] = {(Word)"ok", 2};
    Outcome w = hirsel_core_host_io(ctx, 12, stdout_handle, (Word)text, 0, 0);
    assert(stdout_handle == 5 && !w.status && !w.error && w.written == 2);
    return 0;
}

static unsigned foreign_entries, foreign_calls;

static Word add_one(Word *args) {
    foreign_calls++;
    return args[0] + 1;
}

static uint8_t foreign_entry(Word ctx, Word cfg, Word out) {
    (void)out;
    foreign_entries++;
    assert(hirsel_core_entry_grant(cfg, 9, 0) == 10);
    assert(hirsel_core_entry_grant(cfg, 12, 0) == 13);
    assert(!hirsel_core_entry_grant(cfg, 12, 1));
    Word call[6] = {(Word)add_one}, args[2] = {41}, result = 0;
    assert(!hirsel_core_foreign_call(ctx, call, args, &result, 7) && result == 42);
    call[4] = 1UL << 8; // waiting call
    result = 0;
    assert(!hirsel_core_foreign_call(ctx, call, args, &result, 8) && result == 42);
    return 0;
}

static uint8_t tasks_only(Word ctx, Word cfg, Word out) {
    (void)out;
    assert(!hirsel_core_entry_grant(cfg, 12, 0));
    Word call[6] = {(Word)add_one}, args[2] = {41}, result = 99;
    assert(hirsel_core_foreign_call(ctx, call, args, &result, 9) == 1 && result == 99);
    Word cause = hirsel_core_causes_take(ctx);
    assert(cause && ((Word *)cause)[3] == 9);
    hirsel_core_causes_drop(cause);
    return 0;
}

static void foreign_grants(void) {
    const Word tasks = 1UL << 9, foreign = 1UL << 12;
    Word params[][2] = {{9, 0}, {12, 0}, {12, 0}};
    Word input[40] = {1048576, [5] = tasks | foreign, [7] = (Word)params, [8] = 2};
    assert(!hirsel_core_os_run_without_digest(input, 0, 0, foreign_entry));
    assert(!hirsel_core_os_run(input, 0, foreign_entry));
    assert(foreign_entries == 2 && foreign_calls == 4);
    for (Word count = 1; count <= 3; count++) {
        input[8] = count;
        input[5] = tasks | (count == 2 ? 1UL << 11 : foreign);
        assert(hirsel_core_os_run_without_digest(input, 0, 0, foreign_entry) == 103);
        assert(hirsel_core_os_run(input, 0, foreign_entry) == 103);
    }
    input[8] = 2;
    input[5] = tasks | foreign | (1UL << 62);
    assert(hirsel_core_os_run(input, 0, foreign_entry) == 103);
    input[8] = 1;
    input[5] = tasks;
    assert(!hirsel_core_os_run_without_digest(input, 0, 0, tasks_only));
    assert(!hirsel_core_os_run(input, 0, tasks_only));
    assert(foreign_entries == 2 && foreign_calls == 4);
}

static Word nanos(clockid_t clock) {
    struct timespec ts;
    assert(!clock_gettime(clock, &ts));
    return (Word)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

static unsigned ran;

static uint8_t timer(Word ctx, Word *result, Word *input) {
    Outcome r = hirsel_core_host_io(ctx, 248, *input, 73, 0, 17);
    if (!r.status) {
        assert(!r.error && !hirsel_core_causes_take(ctx));
        *result = hirsel_core_host_clock(ctx, 11, *input, 0, 0, 0).value;
        ++ran;
    }
    return r.status;
}

static uint8_t abort_wait(Word ctx, Word *result, Word *input) {
    Outcome r = hirsel_core_host_io(ctx, 248, *input, UINT64_MAX, 0, 17);
    assert(!r.status && r.error == 7 && hirsel_core_cancel_visible(ctx));
    Allocation a = hirsel_core_resource_alloc(ctx, 8, 8, 8, 0);
    assert(a.ptr);
    Word slot[7];
    hirsel_core_finalizer_begin(ctx, a.ptr, (Word)slot);
    r = hirsel_core_host_wait_until(ctx, *input, 0, 18);
    assert(!r.status && !r.error && !hirsel_core_cancel_visible(ctx));
    hirsel_core_finalizer_end(ctx, a.ptr, (Word)slot);
    hirsel_core_resource_free(a.ptr, 8);
    r = hirsel_core_host_wait_until(ctx, *input, 0, 18);
    assert(!r.status && r.error == 7 && !hirsel_core_causes_take(ctx));
    *result = r.error;
    return 0;
}

static uint8_t cancel_sleep(Word ctx, Word *result, Word *input) {
    (void)result;
    assert(hirsel_core_host_sleep_until(ctx, *input, UINT64_MAX, 19).status == 1);
    hirsel_core_causes_drop(hirsel_core_causes_take(ctx));
    return hirsel_core_host_clock(ctx, 11, *input, 0, 0, 19).status;
}

static uint8_t tick(Word ctx, Word *result, Word *input) {
    Outcome r = hirsel_core_host_sleep_until(ctx, 3, *input, 20);
    assert(!r.status && !r.error);
    *result = ++ran;
    return 0;
}

static void check_epoch(Word ctx, Word clock, Word expected) {
    Outcome r = hirsel_core_host_clock(ctx, 12, clock, 0, 0, 0);
    assert(!r.status && !r.error && !r.written && r.value == expected);
}

static void check_bounds(Word cause, Word site) {
    assert(cause && ((Word *)cause)[2] == (1UL << 63) + 1 && ((Word *)cause)[3] == site);
    hirsel_core_causes_drop(cause);
}

typedef struct { Word receiver, clock, kind; bool connection; } Timed;

static uint8_t timed_receive(Word ctx, Word *result, Word *input) {
    Timed *t = (Timed *)*input;
    if (t->connection) {
        Pair r = hirsel_core_conn_receive_until(ctx, t->receiver, result, 1, t->clock, 73, 21);
        t->kind = r.first;
        return 0;
    }
    ReceiveUntil r = hirsel_core_receive_until(ctx, t->receiver, result, 1, t->clock, 73, 21);
    t->kind = r.kind;
    return r.status;
}

static void timed_channel(Word ctx, bool connection) {
    Word cross[] = {8, 0, 0}, value = 0, message = 123;
    Channel c = connection ? hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0)
                           : hirsel_core_channel_new(ctx, 1, (Value){8, 8, 8, 0}, 0);
    assert(c.sender && c.receiver && !c.status);
    assert(hirsel_core_limit_enter(ctx, 16384).ptr);
    Outcome clock = hirsel_core_provide_clock(ctx, 42, 900, 0);
    assert(clock.value && clock.written);
    Timed t = {c.receiver, clock.value, UINT64_MAX, connection};
    hirsel_core_hostfile_drop(ctx, clock.written);
    Word task = spawn(ctx, timed_receive, (Word)&t);
    assert(hirsel_core_direct_yield(ctx) && hirsel_core_try_join(ctx, task, &value).kind == 3);
    if (connection) {
        SendOutcome sent = hirsel_core_conn_send(ctx, c.sender, &message, 0, false);
        assert(!sent.status && sent.kind == 0);
    } else {
        Transfer sent = hirsel_core_send(ctx, c.sender, &message, 0);
        assert(!sent.status && sent.transferred);
    }
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && !j.causes && !t.kind && value == message);

    // An Until on a withdrawn clock has passed, so the open empty queue answers Empty.
    task = spawn(ctx, timed_receive, (Word)&t);
    assert(hirsel_core_direct_yield(ctx) && hirsel_core_try_join(ctx, task, &value).kind == 3);
    hirsel_core_limit_exit(ctx);
    j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && !j.causes && t.kind == (connection ? 3 : 1));
    if (connection) {
        hirsel_core_client_drop(ctx, c.sender);
        assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    } else {
        hirsel_core_sender_drop(c.sender);
        assert(!hirsel_core_receiver_drop(ctx, c.receiver));
    }
}

static uint8_t supplied(Word ctx, Word config, Word out) {
    (void)out;
    assert(!hirsel_core_entry_grant(config, 2, 0));
    check_epoch(ctx, 3, 0);
    assert(hirsel_core_host_clock(ctx, 11, 3, 0, 0, 0).error == 1);
    assert(hirsel_core_host_io(ctx, 248, 3, 0, 0, 0).error == 1);
    Outcome clock = hirsel_core_provide_clock(ctx, 42, 900, 0);
    assert(clock.value && clock.written && !clock.status && !clock.error);
    check_epoch(ctx, clock.value, 0);
    Word task = spawn(ctx, timer, clock.value);
    Outcome next = hirsel_core_clock_idle(ctx, clock.written, 0);
    assert(!next.status && next.written == 1 && next.value == 73 && !ran);
    // A timer without an active driver cannot prevent port quiescence.
    Outcome dir = hirsel_core_provide_dir(ctx, 256, 0);
    assert(dir.written);
    Outcome empty = hirsel_core_port_next(ctx, dir.written, 0);
    assert(!empty.value && !empty.status && !empty.written && !empty.error && !ran);
    hirsel_core_hostfile_drop(ctx, dir.written);
    assert(!hirsel_core_clock_advance_to(ctx, clock.written, 72, 0).status);
    assert(hirsel_core_direct_yield(ctx) && !ran);
    assert(!hirsel_core_clock_advance_to(ctx, clock.written, 73, 0).status);
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && !j.causes && value == 73 && ran == 1);
    assert(!hirsel_core_clock_idle(ctx, clock.written, 0).written);

    task = spawn(ctx, abort_wait, clock.value);
    assert(hirsel_core_clock_idle(ctx, clock.written, 0).value == UINT64_MAX);
    hirsel_core_cancel(ctx, task);
    assert(!hirsel_core_clock_idle(ctx, clock.written, 0).written);
    j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && !j.causes && value == 7);
    task = spawn(ctx, abort_wait, clock.value);
    assert(hirsel_core_clock_idle(ctx, clock.written, 0).value == UINT64_MAX);
    hirsel_core_hostfile_drop(ctx, clock.written);
    assert(hirsel_core_direct_yield(ctx) && hirsel_core_try_join(ctx, task, &value).kind == 3);
    hirsel_core_cancel(ctx, task);
    j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && !j.causes && value == 7);

    assert(hirsel_core_limit_enter(ctx, 8192).ptr);
    clock = hirsel_core_provide_clock(ctx, 42, 900, 0);
    task = spawn(ctx, timer, clock.value);
    assert(hirsel_core_clock_idle(ctx, clock.written, 0).value == 73);
    hirsel_core_limit_exit(ctx);
    j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && j.kind == 1 && j.causes && ran == 1);
    check_bounds(j.causes, 17);
    assert(hirsel_core_host_wait_until(ctx, clock.value, 73, 22).status == 1);
    check_bounds(hirsel_core_causes_take(ctx), 22);
    hirsel_core_hostfile_drop(ctx, clock.written);
    timed_channel(ctx, false);
    timed_channel(ctx, true);
    ran = 0;
    return 0;
}

static uint8_t idle(Word ctx, Word config, Word out) {
    (void)out;
    Word clock = hirsel_core_entry_grant(config, 2, 0);
    assert(clock == 3);
    check_epoch(ctx, clock, 1);
    check_epoch(ctx, 10, 0);
    check_epoch(ctx, clock, 1);
    Word cpu = nanos(CLOCK_PROCESS_CPUTIME_ID), start = nanos(CLOCK_MONOTONIC);
    Outcome r = hirsel_core_host_sleep_until(ctx, clock, start + 250000000, 1);
    Word elapsed = nanos(CLOCK_MONOTONIC) - start;
    cpu = nanos(CLOCK_PROCESS_CPUTIME_ID) - cpu;
    printf("sleep_until wall=%lu ns cpu=%lu ns\n", elapsed, cpu);
    assert(!r.status && !r.error && elapsed >= 250000000 && cpu < elapsed / 4);
    assert(hirsel_core_host_io(ctx, 248, 10, 0, 0, 0).error == 1);
    assert(hirsel_core_host_io(ctx, 248, clock, 0, 1, 0).error == 1);
    assert(!hirsel_core_causes_take(ctx));

    Word value = 0;
    for (unsigned typed = 0; typed <= 1; ++typed) {
        Word task = spawn(ctx, typed ? abort_wait : cancel_sleep, clock);
        assert(hirsel_core_direct_yield(ctx));
        hirsel_core_cancel(ctx, task);
        Join j = hirsel_core_join(ctx, task, &value, 1);
        assert(!j.status);
        if (typed) assert(!j.kind && !j.causes && value == 7);
        else {
            assert(j.kind == 2 && j.causes);
            hirsel_core_causes_drop(j.causes);
        }
    }

    // Both runnable work and an earlier timer must finish during this wait.
    Word now = nanos(CLOCK_MONOTONIC);
    Word first_task = spawn(ctx, tick, now), later_task = spawn(ctx, tick, now + 5000000);
    r = hirsel_core_host_io(ctx, 248, clock, now + 50000000, 0, 1);
    assert(!r.status && !r.error && ran == 2 && nanos(CLOCK_MONOTONIC) >= now + 50000000);
    assert(!hirsel_core_join(ctx, first_task, &value, 1).kind && value == 1);
    assert(!hirsel_core_join(ctx, later_task, &value, 1).kind && value == 2);
    return 0;
}

static int feed, flags;

static uint8_t read_input(Word ctx, Word *result, Word *input) {
    char bytes[] = "x!";
    Word buf[] = {(Word)bytes, 1, 2};
    Word until[] = {(Word)buf, 3, *input};
    Outcome r = hirsel_core_host_io(ctx, 32, 7, *input ? (Word)until : (Word)buf, !!*input, 30);
    assert(!r.status && !r.value && !r.written && buf[1] == 1 && !strcmp(bytes, "x!"));
    assert(fcntl(0, F_GETFL) == flags);
    *result = r.error;
    return 0;
}

static uint8_t interrupt_input(Word ctx, Word *result, Word *input) {
    Word snapshot[6];
    assert(!hirsel_core_direct_reactor(ctx, 3, snapshot));
    assert(snapshot[2] == 0 && snapshot[4] > snapshot[5]);
    assert(fcntl(0, F_GETFL) == flags);
    hirsel_core_cancel(ctx, *input);
    *result = 1;
    return 0;
}

static Word completed(Word ctx, Word task) {
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 0);
    assert(!j.status && !j.kind && !j.causes);
    return value;
}

static bool stop_on_submit;
extern Word __real_hirsel_core_reactor_submit(Word, Word, Word, Word, Word, Word, Word);
Word __wrap_hirsel_core_reactor_submit(Word r, Word token, Word action, Word fd, Word data, Word len, Word aux) {
    if (stop_on_submit) {
        stop_on_submit = false;
        assert(!raise(SIGTERM));
        assert(!raise(SIGINT));
    }
    return __real_hirsel_core_reactor_submit(r, token, action, fd, data, len, aux);
}

static uint8_t stopped(Word ctx, Word *result, Word *input) {
    Outcome held = hirsel_core_host_io(ctx, 29, *input, 0, 0, 16);
    assert(!held.status && !held.error && held.value);
    Outcome wait = hirsel_core_host_io(ctx, 30, held.value, 0, 0, 17);
    hirsel_core_hostfile_drop(ctx, held.value);
    assert(!wait.status && !wait.error);
    *result = wait.value;
    return 0;
}

static uint8_t stop_during_registration(Word ctx, Word cfg, Word out) {
    (void)out;
    Word process = hirsel_core_entry_grant(cfg, 8, 0);
    Word a = spawn(ctx, stopped, process);
    assert(hirsel_core_direct_yield(ctx));
    // The first task is parked. Interrupt the second between its check and its watch.
    stop_on_submit = true;
    Word b = spawn(ctx, stopped, process);
    assert(hirsel_core_direct_yield(ctx) && !stop_on_submit);
    Word left = completed(ctx, a), right = completed(ctx, b);
    assert((left == 1 && right == 0) || (left == 0 && right == 1));
    return 0;
}

static uint8_t one_byte(Word ctx, Word *result, Word *input) {
    char byte = 0;
    Word buf[] = {(Word)&byte, 0, 1};
    Word until[] = {(Word)buf, *input, UINT64_MAX};
    Outcome r = hirsel_core_host_io(ctx, 32, 7, (Word)until, 1, 0);
    assert(!r.status && !r.error && r.value == 1 && r.written == 1 && buf[1] == 1);
    *result = byte;
    return 0;
}

typedef struct { Word port, clock; } Served;

// Answers each call at supplied time 73 until the port has nothing left to await.
static uint8_t timed_server(Word ctx, Word *result, Word *input) {
    Served *s = (Served *)*input;
    *result = 0;
    for (;;) {
        Outcome call = hirsel_core_port_next(ctx, s->port, 0);
        assert(!call.status && !call.error);
        if (!call.written) return 0;
        Outcome r = hirsel_core_host_sleep_until(ctx, s->clock, 73, 0);
        assert(!r.status && !r.error);
        r = hirsel_core_port_reply(ctx, s->port, call.value, 1, 1, 0, 0, 0, 0, 0, 0);
        assert(!r.status && !r.error);
        ++*result;
    }
}

static uint8_t served_stat(Word ctx, Word *result, Word *dir) {
    Buffer path = {"x", 1, 0};
    StatOutcome r = hirsel_core_host_stat(ctx, 46, *dir, &path, 0, 0);
    assert(!r.outcome.status);
    *result = r.outcome.error;
    return 0;
}

static void stays_idle(Word ctx) {
    Word cpu = nanos(CLOCK_PROCESS_CPUTIME_ID), start = nanos(CLOCK_MONOTONIC);
    Outcome r = hirsel_core_host_sleep_until(ctx, 3, start + 100000000, 1);
    Word elapsed = nanos(CLOCK_MONOTONIC) - start;
    cpu = nanos(CLOCK_PROCESS_CPUTIME_ID) - cpu;
    printf("served waits wall=%lu ns cpu=%lu ns\n", elapsed, cpu);
    assert(!r.status && !r.error && cpu < elapsed / 4);
}

// A pending read keeps the run live. Meanwhile an empty port, a supplied clock and an
// unanswered call must each sleep, then wake on their own event.
static uint8_t served_waits(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Outcome clock = hirsel_core_provide_clock(ctx, 42, 900, 0), dir = hirsel_core_provide_dir(ctx, 4096, 0);
    assert(clock.written && dir.written);
    Served served = {dir.written, clock.value};
    Word reader = spawn(ctx, one_byte, 3), server = spawn(ctx, timed_server, (Word)&served), value;
    stays_idle(ctx);
    Word client = spawn(ctx, served_stat, dir.value);
    stays_idle(ctx);
    assert(hirsel_core_try_join(ctx, client, &value).kind == 3);
    assert(!hirsel_core_clock_advance_to(ctx, clock.written, 73, 0).status);
    assert(completed(ctx, client) == 1);
    stays_idle(ctx);
    assert(hirsel_core_try_join(ctx, server, &value).kind == 3);
    assert(write(feed, "r", 1) == 1 && completed(ctx, reader) == 'r');
    // The last descriptor wait has retired, so the server learns no call can come.
    assert(completed(ctx, server) == 1);
    hirsel_core_hostfile_drop(ctx, dir.written);
    hirsel_core_hostfile_drop(ctx, clock.written);
    return 0;
}

static Word uses[] = {(Word)"mac", 3, 0};

static uint8_t read_secret(Word ctx, Word *result, Word *input) {
    (void)input;
    Outcome r = hirsel_core_host_io(ctx, 182, 7, (Word)uses, 0, 0);
    assert(!r.status && !r.value && !r.written);
    *result = r.error;
    return 0;
}

static void cancelled_prompt(Word ctx, bool yield_before_cancel) {
    struct termios saved = {0}, quiet = {0}, restored = {0};
    assert(!tcgetattr(0, &saved) && (saved.c_lflag & ECHO));
    Word task = spawn(ctx, read_secret, 0);
    assert(hirsel_core_direct_yield(ctx));
    assert(!tcgetattr(0, &quiet) && !(quiet.c_lflag & ECHO));
    assert(hirsel_core_host_io(ctx, 182, 7, (Word)uses, 0, 0).error == 2);
    Word normal = spawn(ctx, one_byte, 3);
    assert(write(feed, "private", 7) == 7);
    // Cancel with input either still pending in the pty or already readable.
    if (yield_before_cancel) assert(hirsel_core_direct_yield(ctx));
    hirsel_core_cancel(ctx, task);
    assert(completed(ctx, task) == 7);
    assert(!tcgetattr(0, &restored) && !memcmp(&saved, &restored, sizeof saved));
    assert(write(feed, "z\n", 2) == 2);
    assert(completed(ctx, normal) == 'z');
}

static uint8_t cancel_secret(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    cancelled_prompt(ctx, true);
    cancelled_prompt(ctx, false);
    return 0;
}

static uint8_t cancelled_read(Word ctx, Word *result, Word *input) {
    (void)result;
    char byte = '!';
    Word buf[] = {(Word)&byte, 0, 1}, until[] = {(Word)buf, 3, UINT64_MAX};
    Outcome r = *input == 2 ? hirsel_core_host_io(ctx, 182, 7, (Word)uses, 0, 0)
                            : hirsel_core_host_io(ctx, 32, 7, *input ? (Word)until : (Word)buf, *input, 0);
    assert(r.status == 1 && !buf[1] && byte == '!');
    return r.status;
}

static uint8_t stdin_waits(Word ctx, Word cfg, Word out) {
    (void)out;
    assert(hirsel_core_entry_grant(cfg, 6, 0) == 7);
    for (unsigned i = 0; i < 3; ++i) {
        Word deadline = !i ? 0 : i == 1 ? UINT64_MAX : nanos(CLOCK_MONOTONIC) + 5000000;
        Word reader = spawn(ctx, read_input, deadline);
        assert(hirsel_core_direct_yield(ctx));
        if (i < 2) {
            assert(hirsel_core_host_io(ctx, 182, 7, (Word)uses, 0, 0).error == 2);
            assert(completed(ctx, spawn(ctx, interrupt_input, reader)) == 1);
        }
        assert(completed(ctx, reader) == (i < 2 ? 1 : 2));
        if (i == 2) assert(nanos(CLOCK_MONOTONIC) >= deadline);

        char byte = (char)('a' + i), data[] = "x!";
        Word buf[] = {(Word)data, 1, 2};
        assert(write(feed, &byte, 1) == 1);
        Outcome r = hirsel_core_host_io(ctx, 32, 7, (Word)buf, 0, 0);
        assert(!r.status && !r.error && r.value == 1 && r.written == 1);
        assert(buf[1] == 2 && data[0] == 'x' && data[1] == byte);
        struct pollfd p = {.fd = 0, .events = POLLIN};
        assert(!poll(&p, 1, 0) && fcntl(0, F_GETFL) == flags);
    }
    char byte = '!';
    Word buf[] = {(Word)&byte, 0, 1};
    Word until[] = {(Word)buf, 3, 0};
    assert(write(feed, "z", 1) == 1);
    for (Word how = 0; how < 3; ++how) {
        Word value = 0, task = spawn(ctx, cancelled_read, how);
        hirsel_core_cancel(ctx, task);
        Join j = hirsel_core_join(ctx, task, &value, 1);
        assert(!j.status && j.kind == 2 && j.causes);
        hirsel_core_causes_drop(j.causes);
    }
    assert(hirsel_core_host_io(ctx, 32, 3, (Word)buf, 0, 0).error);
    assert(hirsel_core_host_io(ctx, 32, 7, (Word)until, 1, 0).error == 2);
    assert(!buf[1] && byte == '!');
    buf[2] = 0;
    Outcome full = hirsel_core_host_io(ctx, 32, 7, (Word)until, 1, 0);
    assert(full.error == 4 && !full.status && !full.value);
    assert(hirsel_core_host_io(ctx, 32, 7, (Word)buf, 0, 0).error == 4);
    assert(completed(ctx, spawn(ctx, one_byte, 3)) == 'z');
    Word first_read = spawn(ctx, one_byte, 3);
    Word next_read = spawn(ctx, one_byte, 3);
    assert(hirsel_core_direct_yield(ctx) && hirsel_core_direct_yield(ctx));
    assert(write(feed, "pq", 2) == 2);
    Word a = completed(ctx, first_read), b = completed(ctx, next_read);
    assert((a == 'p' && b == 'q') || (a == 'q' && b == 'p'));
    assert(!close(feed));
    buf[2] = 1;
    Outcome eof = hirsel_core_host_io(ctx, 32, 7, (Word)buf, 0, 0);
    assert(!eof.status && !eof.error && !eof.value && !buf[1] && byte == '!');
    return 0;
}

static void check_stdin(void) {
    int saved = dup(0);
    Word params[][2] = {{6, 0}, {2, 0}, {9, 0}};
    Word input[40] = {1048576, [5] = (1 << 6) | 4 | (1 << 9), [7] = (Word)params, [8] = 3};
    for (int i = 0; i < 2; ++i) {
        int fds[2];
        assert(!pipe(fds));
        feed = fds[1];
        if (fds[0] != 0) assert(dup2(fds[0], 0) == 0 && !close(fds[0]));
        if (i) assert(!fcntl(0, F_SETFL, O_NONBLOCK));
        flags = fcntl(0, F_GETFL);
        assert(flags >= 0);
        if (i) assert(!hirsel_core_os_run_with_sources(input, 0, 0, stdin_waits));
        else assert(!hirsel_core_os_run(input, 0, stdin_waits));
    }
    int calls[2];
    assert(!pipe(calls) && dup2(calls[0], 0) == 0 && !close(calls[0]));
    feed = calls[1];
    assert(!hirsel_core_os_run(input, 0, served_waits) && !close(feed));
    feed = posix_openpt(O_RDWR | O_NOCTTY);
    assert(feed >= 0 && !grantpt(feed) && !unlockpt(feed));
    int slave = open(ptsname(feed), O_RDWR | O_NOCTTY);
    assert(slave >= 0 && dup2(slave, 0) == 0 && !close(slave));
    assert(!hirsel_core_os_run(input, 0, cancel_secret));
    assert(!close(feed));
    if (saved >= 0) assert(dup2(saved, 0) == 0 && !close(saved));
    else assert(!close(0));
}

int main(void) {
    check_stdin();
    Word kinds[] = {2, 0, 9, 0};
    Word launch[40] = {1048576, [5]=4 | (1 << 9), [7]=(Word)kinds, [8]=2};
    Word simulated[40] = {1048576, [5]=1 << 9, [7]=(Word)(kinds + 2), [8]=1};
    assert(!hirsel_core_os_run_with_sources(simulated, 0, 0, supplied));
    assert(!hirsel_core_os_run(launch, 0, idle));
    foreign_grants();
    {
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            struct sigaction ign = {.sa_handler = SIG_IGN};
            struct sigaction dfl = {.sa_handler = SIG_DFL};
            assert(!sigaction(SIGINT, &ign, NULL) && !sigaction(SIGTERM, &dfl, NULL));
            Word p_params[][2] = {{8, 0}, {9, 0}};
            Word p_input[40] = {1048576, [5] = (1UL << 8) | (1UL << 9), [7] = (Word)p_params, [8] = 2};
            assert(!hirsel_core_os_run(p_input, 0, ignored_int_entry));
            struct sigaction after;
            assert(!sigaction(SIGINT, NULL, &after) && after.sa_handler == SIG_IGN);
            assert(!sigaction(SIGTERM, NULL, &after) && after.sa_handler == SIG_DFL);
            _exit(0);
        }
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
    }
    {
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            struct sigaction ign = {.sa_handler = SIG_IGN};
            assert(!sigaction(SIGINT, &ign, NULL));
            Word p_params[][2] = {{8, 0}, {9, 0}};
            Word p_input[40] = {1048576, [5] = (1UL << 8) | (1UL << 9), [7] = (Word)p_params, [8] = 2};
            hirsel_core_os_run(p_input, 0, ignored_end_by_entry);
            _exit(1);
        }
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 128 + SIGINT);
    }
    struct sigaction prior = {.sa_handler = prior_stop};
    assert(!sigaction(SIGINT, &prior, NULL) && !sigaction(SIGTERM, &prior, NULL));
    static const Word ops[10] = {[3] = (Word)add};
    assert(hirsel_core_observers_install(ops));
    Word params[][2] = {{1,0},{2,0},{3,0},{9,0},{8,0},{19,0},{0,0}};
    Word rules[11] = {[2] = 0x7f000001, [3] = 32 | (65535UL << 32)};
    Word mask = 14 | (1UL << 9) | (1UL << 8) | (1UL << 19);
    Word input[40] = {1048576, [5] = mask, [7] = (Word)params, [8] = 6, [9] = (Word)rules, [10] = 1};
    for (int i = 0; i < 2; i++) {
        first = i ? SIGTERM : SIGINT;
        assert(!hirsel_core_os_run(input, 0, mixed));
        unchanged();
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            second = i ? SIGINT : SIGTERM;
            assert(signal(second, SIG_DFL) != SIG_ERR);
            hirsel_core_os_run(input, 0, mixed);
            _exit(1);
        }
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFSIGNALED(status));
        assert(WTERMSIG(status) == (i ? SIGINT : SIGTERM));
    }
    {
        Word end_params[][2] = {{8, 0}, {9, 0}};
        Word end_input[40] = {1048576, [5] = (1UL << 8) | (1UL << 9), [7] = (Word)end_params, [8] = 2};
        assert(!hirsel_core_os_run(end_input, 0, queue_entry));
        int signals[] = {SIGINT, SIGTERM, SIGHUP, SIGQUIT};
        for (unsigned i = 0; i < 4; i++) {
            pid_t pid = fork();
            assert(pid >= 0);
            if (!pid) {
                first = signals[i];
                hirsel_core_os_run(end_input, 0, end_by_entry);
                _exit(1);
            }
            int status;
            assert(waitpid(pid, &status, 0) == pid && WIFSIGNALED(status));
            assert(WTERMSIG(status) == signals[i]);
        }
        int ready[2];
        assert(!pipe(ready));
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            assert(!close(ready[0]));
            stop_ready = ready[1];
            assert(!hirsel_core_os_run(end_input, 0, queued_second_stop_entry));
            _exit(0);
        }
        assert(!close(ready[1]));
        char byte;
        assert(read(ready[0], &byte, 1) == 1 && byte == 'r');
        assert(!kill(pid, SIGINT));
        assert(read(ready[0], &byte, 1) == 1 && byte == 'c' && !close(ready[0]));
        struct timespec gap = {.tv_sec = 0, .tv_nsec = 500000};
        assert(!nanosleep(&gap, NULL));
        assert(!kill(pid, SIGINT));
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
    }
    assert(entered == 2 && delivered == 2);
    assert(!hirsel_core_os_run(input, 0, stop_during_registration));
    unchanged();
    for (int i = 4; i <= 5; i++) {
        input[5] = mask ^ (1UL << params[i][0]);
        assert(hirsel_core_os_run(input, 0, mixed) == 103);
        input[5] = mask;
        input[8] = 7;
        params[6][0] = params[i][0];
        assert(hirsel_core_os_run(input, 0, mixed) == 103);
        input[8] = 6;
        unchanged();
    }
    params[5][0] = 20;
    input[5] = mask | (1UL << 20);
    assert(hirsel_core_os_run(input, 0, mixed) == 103 && entered == 2);
    unchanged();
    params[5][0] = 19;
    input[5] = mask;
    input[7] = (Word)&params[5];
    input[8] = 1;
    assert(!hirsel_core_os_run_with_sources(input, 0, 0, marker));
    Word dir[] = {(Word)"files", 5};
    input[3] = (Word)dir;
    input[4] = 1;
    params[6][0] = 0;
    input[8] = 2;
    assert(!hirsel_core_os_run(input, 0, marker) && entered == 4);
    int pipe_fds[2];
    assert(!pipe(pipe_fds));
    Word sim[][2] = {{6, 0}, {4, 0}};
    Word streams[40] = {1048576, [5] = (1UL << 6) | (1UL << 4), [6] = (Word)pipe_fds[1], [7] = (Word)sim};
    for (streams[8] = 1; streams[8] <= 2; streams[8]++)
        assert(!hirsel_core_os_run_with_sources(streams, 0, 0, piped) && entered == 4 + streams[8]);
    char got[3] = {0};
    assert(read(pipe_fds[0], got, sizeof got) == 2 && !memcmp(got, "ok", 2));
    puts("Direct real and supplied waits, Foreign, scoped Process, Telemetry and Sim Stdin grants, cancellation, signals and refusals passed");
}
