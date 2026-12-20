#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_os_run_with_sources(Word *, Word, Word, Entry);
extern uint8_t hirsel_core_os_run_without_digest(Word *, Word, Word, Entry);
extern uint8_t hirsel_core_foreign_call(Word, Word *, Word *, Word *, Word);
extern void *hirsel_core_foreign_resolve(Word, const char *, const char *, const char *);
extern Word hirsel_core_causes_take(Word);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_observers_install(const Word *);
extern void hirsel_core_telemetry_add(uint32_t, Word);

static unsigned entered, delivered;
static int first, second;
static void add(uint32_t cell, Word amount) {
    assert(cell == 7 && amount == 42);
    delivered++;
}

static void unchanged(void) {
    struct sigaction action;
    assert(!sigaction(SIGINT, NULL, &action) && action.sa_handler == SIG_IGN);
    assert(!sigaction(SIGTERM, NULL, &action) && action.sa_handler == SIG_IGN);
}

static uint8_t notify(Word ctx, Word *result, Word *input) {
    (void)ctx;
    assert(!raise((int)*input));
    *result = 1;
    return 0;
}

static uint8_t waiter(Word ctx, Word *result, Word *input) {
    (void)result;
    Outcome wait = hirsel_core_host_io(ctx, 28, *input, 0, 0, 17);
    assert(wait.status == 1);
    return wait.status;
}

static Word spawn(Word ctx, Body body, Word arg) {
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 4096, &arg, body, (Layout){word, word}, 1);
    assert(s.task && !s.status);
    return s.task;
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
    assert(hirsel_core_host_io(ctx, 28, telemetry, 0, 0, 0).error);
    hirsel_core_telemetry_add(7, 42);

    Word pending = spawn(ctx, waiter, process);
    assert(hirsel_core_direct_yield(ctx));
    hirsel_core_cancel(ctx, pending);
    Word value = 0;
    Join j = hirsel_core_join(ctx, pending, &value, 1);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);

    Word task = 0;
    if (first == SIGINT) assert(!raise(first));
    else task = spawn(ctx, notify, first);
    for (unsigned i = 0; i < 2; i++) {
        Outcome wait = hirsel_core_host_io(ctx, 28, process, 0, 0, 2);
        assert(!wait.status && !wait.error);
    }
    if (task) {
        j = hirsel_core_join(ctx, task, &value, 2);
        assert(!j.status && !j.kind && value == 1);
    }
    if (second) raise(second);
    return 0;
}

static uint8_t marker(Word ctx, Word cfg, Word out) {
    (void)out;
    entered++;
    unchanged();
    assert(hirsel_core_entry_grant(cfg, 19, 0) == 20);
    assert(!hirsel_core_entry_grant(cfg, 8, 0));
    assert(hirsel_core_host_io(ctx, 28, 9, 0, 0, 0).error);
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    assert(!dir || dir > 20);
    return 0;
}

// Sim binds Stdin beside Stdout; only the latter writes through the shell.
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
    assert(hirsel_core_foreign_resolve(ctx, NULL, "strlen", NULL));
    Word call[5] = {(Word)add_one}, args[2] = {41}, result = 0;
    assert(!hirsel_core_foreign_call(ctx, call, args, &result, 7) && result == 42);
    call[4] = 1UL << 8; // waiting call
    result = 0;
    assert(!hirsel_core_foreign_call(ctx, call, args, &result, 8) && result == 42);
    return 0;
}

static uint8_t tasks_only(Word ctx, Word cfg, Word out) {
    (void)out;
    assert(!hirsel_core_entry_grant(cfg, 12, 0));
    assert(!hirsel_core_foreign_resolve(ctx, NULL, "strlen", NULL));
    Word call[5] = {(Word)add_one}, args[2] = {41}, result = 99;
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

int main(void) {
    foreign_grants();
    struct sigaction ignore = {.sa_handler = SIG_IGN};
    assert(!sigaction(SIGINT, &ignore, NULL) && !sigaction(SIGTERM, &ignore, NULL));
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
            hirsel_core_os_run(input, 0, mixed);
            _exit(1);
        }
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFSIGNALED(status));
        assert(WTERMSIG(status) == (i ? SIGINT : SIGTERM));
    }
    assert(entered == 2 && delivered == 2);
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
    puts("Foreign, scoped Process, Telemetry and Sim Stdin grants, cancellation, signals and refusals passed");
}
