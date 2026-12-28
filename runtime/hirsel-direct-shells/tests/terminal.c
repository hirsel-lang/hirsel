#define _GNU_SOURCE
#include <assert.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <sys/wait.h>
#include <string.h>
#include <termios.h>
#include <time.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/ioctl.h>
#include <stdbool.h>
#ifdef __linux__
#include <sys/signalfd.h>
#endif
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_os_run_with_sources(Word *, Word, Word, Entry);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_provide_stdout(Word, Word, Word, Word);
extern Outcome hirsel_core_provide_stderr(Word, Word, Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);

static const Word terminal = 1UL << 32;
static const Word sized = (1UL << 32) | (37UL << 16) | 101;
static int slave, channel[2];
static unsigned runs;

static void check(Word ctx, Word id, Word operand, uint8_t mode, Word value, Word error) {
    Outcome r = hirsel_core_host_io(ctx, 233, id, operand, mode, 7);
    assert(!r.status && !r.kind && !r.written && r.error == error && r.value == value);
}

static void withdrawn(Word ctx, Word id, uint8_t mode) {
    Outcome r = hirsel_core_host_io(ctx, 233, id, 0, mode, 7);
    Word causes = hirsel_core_causes_take(ctx);
    assert(r.status == 1 && !r.value && !r.error && !r.written && causes);
    hirsel_core_causes_drop(causes);
}

static void provided(Word ctx, uint8_t mode, Word word) {
    Outcome (*provide)(Word, Word, Word, Word) =
        mode == 8 ? hirsel_core_provide_stdout : hirsel_core_provide_stderr;
    assert(hirsel_core_limit_enter(ctx, 4096).ptr);
    Outcome r = provide(ctx, 0, word, 7);
    assert(!r.status && !r.error && r.value && r.written);
    check(ctx, r.value, 0, mode, word, 0);
    check(ctx, r.value, 0, 17 - mode, 0, 1);
    check(ctx, r.value, 1, mode, 0, 1);
    Outcome clock = hirsel_core_provide_clock(ctx, 0, 0, 7);
    assert(!clock.status && !clock.error);
    check(ctx, clock.value, 0, mode, 0, 1);
    hirsel_core_hostfile_drop(ctx, r.written);
    assert(hirsel_core_limit_enter(ctx, 0).ptr);
    check(ctx, r.value, 0, mode, word, 0);
    hirsel_core_limit_exit(ctx);
    hirsel_core_limit_exit(ctx);
    // The next stream can take the freed memory but not the name.
    Outcome next = provide(ctx, 0, sized, 7);
    assert(!next.status && !next.error && next.value != r.value);
    withdrawn(ctx, r.value, mode);
    check(ctx, next.value, 0, mode, sized, 0);
}

static void resize(unsigned short rows, unsigned short cols) {
    struct winsize size = {.ws_row = rows, .ws_col = cols};
    assert(!ioctl(slave, TIOCSWINSZ, &size));
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    for (uint8_t mode = 8; mode <= 9; mode++) {
        provided(ctx, mode, 0);
        provided(ctx, mode, sized);
        provided(ctx, mode, terminal);
        provided(ctx, mode, terminal | 101);
        check(ctx, UINTPTR_MAX, 0, mode, 0, 1);
        check(ctx, 0, 1, mode, 0, 1);
        int fd = mode - 7, saved = dup(fd);
        assert(saved >= 0 && dup2(channel[1], fd) == fd);
        check(ctx, 0, 0, mode, 0, 0);
        assert(dup2(slave, fd) == fd);
        resize(0, 0);
        check(ctx, 0, 0, mode, terminal, 0);
        resize(37, 101);
        check(ctx, 0, 0, mode, sized, 0);
        assert(dup2(saved, fd) == fd);
        close(saved);
    }
    check(ctx, 0, 0, 7, 0, 1);
    check(ctx, 0, 0, 10, 0, 1);
    runs++;
    return 0;
}

static uint8_t configured(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    check(ctx, 0, 0, 8, 0, 0);
    check(ctx, 0, 0, 9, sized, 0);
    runs++;
    return 0;
}

extern Outcome hirsel_core_stdin_read_secret(Word, Word, const Word *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_secret_seal(Word, const Word *, const Word *, Word);
extern Outcome hirsel_core_secret_jws_hmac_sign(Word, Word, const Word *, unsigned char *, Word, Word);
extern void hirsel_core_secret_drop(Word, Word);
static int master;
static Word mac[] = {(Word)"mac", 3, 0};

static Word deadline(void) {
    struct timespec t;
#ifdef __APPLE__
    assert(!clock_gettime(CLOCK_UPTIME_RAW, &t));
#else
    assert(!clock_gettime(CLOCK_MONOTONIC, &t));
#endif
    return (Word)t.tv_sec * 1000000000 + t.tv_nsec;
}

struct Line { const char *text; size_t len; };
static void *type_line(void *arg) {
    struct Line *line = arg;
    struct termios modes;
    Word until = deadline() + 3000000000;
    do {
        assert(!tcgetattr(slave, &modes));
        if (!(modes.c_lflag & ECHO)) break;
        assert(deadline() < until);
        usleep(1000);
    } while (1);
    assert(!(modes.c_lflag & (ECHONL | ICANON | IEXTEN)) && (modes.c_lflag & ISIG));
    assert(modes.c_cc[VMIN] == 1 && !modes.c_cc[VTIME]);
    if (!line) {
        assert(!raise(SIGHUP));
        _exit(1);
    }
    assert(write(master, line->text, line->len) == (ssize_t)line->len);
    if (line->text[line->len - 1] == '\n') {
        char echo[64];
        assert(read(master, echo, sizeof echo) == 2 && !memcmp(echo, "\r\n", 2));
    }
    return NULL;
}

static Word prompt(Word ctx, const char *text, size_t n, Word expected) {
    struct termios before = {0}, after = {0};
    assert(!tcgetattr(slave, &before) && (before.c_lflag & ECHO));
    struct Line line = {text, n};
    pthread_t writer;
    if (text) assert(!pthread_create(&writer, NULL, type_line, &line));
    Word until[] = {(Word)mac, 3, deadline() + (text ? 4000000000UL : 20000000UL)};
    Outcome r = hirsel_core_host_io(ctx, 182, 7, (Word)until, 1, 0);
    if (text) assert(!pthread_join(writer, NULL));
    assert(!tcgetattr(slave, &after) && !memcmp(&before, &after, sizeof before));
    assert(!r.status && !r.written && r.error == expected && !!r.value == !expected);
    return r.value;
}

static uint8_t hangup(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    pthread_t writer;
    assert(!pthread_create(&writer, NULL, type_line, NULL));
    hirsel_core_stdin_read_secret(ctx, 7, mac, 1, 3, deadline() + 4000000000UL, 0);
    return 1;
}

static uint8_t prompt_cases(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word small[] = {(Word)"redact(1023)", 12, 0};
    assert(hirsel_core_stdin_read_secret(ctx, 7, small, 0, 0, 0, 0).error == 0x100000009);
    assert(hirsel_core_limit_enter(ctx, 1055).ptr);
    Outcome full = hirsel_core_stdin_read_secret(ctx, 7, mac, 0, 0, 0, 0);
    assert(full.error == 0x200000009 && full.value == 1056 && full.written == 1055);
    hirsel_core_limit_exit(ctx);
    const char policy[] = "tls_send(example.com,127.0.0.1)";
    Word scoped[] = {(Word)policy, sizeof policy - 1, 0};
    assert(hirsel_core_limit_enter(ctx, 1135).ptr);
    full = hirsel_core_stdin_read_secret(ctx, 7, scoped, 0, 0, 0, 0);
    assert(full.error == 0x200000009 && full.value == 1136 && full.written == 1135);
    hirsel_core_limit_exit(ctx);
    assert(write(channel[1], "q", 1) == 1);
    assert(hirsel_core_stdin_read_secret(ctx, 7, mac, 0, 0, 0, 0).error == 1);
    char b;
    assert(read(0, &b, 1) == 1 && b == 'q');
    assert(dup2(slave, 0) == 0);
    prompt(ctx, NULL, 0, 6);
    prompt(ctx, "\n", 1, 3);
    prompt(ctx, "\004", 1, 5);
    char long_line[1027];
    memset(long_line, 'z', sizeof long_line);
    long_line[1026] = '\n';
    prompt(ctx, long_line, sizeof long_line, 4);
    long_line[1024] = '\177';
    Word h = prompt(ctx, long_line, sizeof long_line, 0);
    hirsel_core_secret_drop(ctx, h);
    const char expected[] = "0123456789abcdef0123456789abcdef";
    const char edited[] = "kill\0250123456789abcdef0123456789abcdef\xc3\xa9\177\n";
    assert(hirsel_core_limit_enter(ctx, 1056).ptr);
    h = prompt(ctx, edited, sizeof edited - 1, 0);
    assert(hirsel_core_stdin_read_secret(ctx, 7, mac, 0, 0, 0, 0).error == 0x200000009);
    unsigned char a[64], bmac[64];
    Word msg[] = {(Word)"test", 4, 0}, key[] = {(Word)expected, 32, 0};
    assert(!hirsel_core_secret_jws_hmac_sign(ctx, h, msg, a, 0, 0).error);
    hirsel_core_secret_drop(ctx, h);
    assert(hirsel_core_stdin_read_secret(ctx, 7, mac, 1, 3, 0, 0).error == 6);
    hirsel_core_limit_exit(ctx);
    Outcome sealed = hirsel_core_secret_seal(ctx, key, mac, 0);
    assert(!sealed.error && !hirsel_core_secret_jws_hmac_sign(ctx, sealed.value, msg, bmac, 0, 0).error);
    assert(!memcmp(a, bmac, 32));
    hirsel_core_secret_drop(ctx, sealed.value);
    return 0;
}

typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_raise_builtin(Word, uint8_t, Word);
extern bool hirsel_core_step_enter(Word, Word, Word);
extern uint8_t hirsel_core_work_steps(Word, Word, Word, Word, Word);
extern void hirsel_core_step_leave(Word);
static struct termios original;

static void modes(int reading) {
    struct termios live = {0}, expected = original;
    if (reading) {
        expected.c_lflag &= ~(ECHO | ECHONL | ICANON);
        expected.c_cc[VMIN] = 1;
        expected.c_cc[VTIME] = 0;
    }
    assert(!tcgetattr(slave, &live));
#ifdef __APPLE__
    live.c_lflag &= ~PENDIN;
    expected.c_lflag &= ~PENDIN;
#endif
    assert(!memcmp(&expected, &live, sizeof live));
}

static Outcome key(Word ctx, char *bytes, Word end) {
    Word buf[] = {(Word)bytes, 0, 32}, until[] = {(Word)buf, 3, end};
    Outcome r = hirsel_core_host_io(ctx, 217, 7, end ? (Word)until : (Word)buf, !!end, 9);
    assert(!r.status && !r.kind);
    assert(r.error ? !buf[1] && !r.written : buf[1] == 32 && r.written == 32);
    return r;
}

static void expect_key(Word ctx, const char *want) {
    char bytes[32];
    Outcome r = key(ctx, bytes, deadline() + 2000000000);
    modes(0);
    assert(!r.error && r.value == strlen(want) && !memcmp(bytes, want, r.value));
    for (Word i = r.value; i < 32; ++i) assert(!bytes[i]);
}

static void type_keys(const char *keys) {
    assert(write(master, keys, strlen(keys)) == (ssize_t)strlen(keys));
}

static void *split_key(void *unused) {
    (void)unused;
    Word end = deadline() + 2000000000;
    struct termios live;
    do {
        assert(!tcgetattr(slave, &live) && deadline() < end);
    } while (live.c_lflag & ICANON);
    modes(1);
    type_keys("\033");
    usleep(3000);
    type_keys("[D");
    return NULL;
}

static uint8_t key_cases(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    char bytes[32];
    assert(key(ctx, bytes, 0).error == 1);
    assert(dup2(slave, 0) == 0);
    const char *keys[] = {"z", "\xc3\xa9", "\xf0\x9f\x8c\x8d", "\033[A", "\033OP",
        "\033[1114111:1114111:1114111;25:3u", "\033[1114111:1114111:1114111;256:3u", "\033"};
    for (unsigned i = 0; i < sizeof keys / sizeof *keys; ++i) {
        type_keys(keys[i]);
        expect_key(ctx, keys[i]);
    }
    pthread_t writer;
    assert(!pthread_create(&writer, NULL, split_key, NULL));
    expect_key(ctx, "\033[D");
    assert(!pthread_join(writer, NULL));
    type_keys("\033[1114111:1114111:1114111;256:33u");
    expect_key(ctx, "\033[1114111:1114111:1114111;256:33");
    expect_key(ctx, "u");
    type_keys("\033x");
    expect_key(ctx, "\033");
    expect_key(ctx, "x");
    type_keys("\xc3");
    assert(key(ctx, bytes, deadline() + 20000000).error == 5);
    modes(0);
    type_keys("\xa9");
    expect_key(ctx, "\xc3\xa9");
    assert(key(ctx, bytes, deadline() + 20000000).error == 5);
    modes(0);
    type_keys("abtail\n");
    expect_key(ctx, "a");
    expect_key(ctx, "b");
    Word buf[] = {(Word)bytes, 0, 32}, until[] = {(Word)buf, 3, deadline() + 1000000000};
    Outcome r = hirsel_core_host_io(ctx, 32, 7, (Word)until, 1, 0);
    assert(!r.status && !r.error && r.value == 5 && !memcmp(bytes, "tail\n", 5));
    return 0;
}

enum action { Cancel, Trap, Steps, Signal, Held, EndBy, Suspend };
static enum action action;
static int sig;
static uint8_t waiting_key(Word ctx, Word *result, Word *arg) {
    (void)arg;
    char bytes[32];
    Outcome r = key(ctx, bytes, 0);
    *result = r.error;
    return 0;
}

static uint8_t interrupt_key(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word held = 0;
    if (action == Held || action == EndBy) {
        Outcome h = hirsel_core_host_io(ctx, 29, 9, 0, 0, 1);
        assert(!h.status && !h.error && h.value);
        held = h.value;
    }
    Value word = {8, 8, 8, 0};
    Word arg = 0;
    Spawn task = hirsel_core_spawn(ctx, 10, 4096, &arg, waiting_key, (Layout){word, word}, 1);
    assert(task.task && !task.status && hirsel_core_direct_yield(ctx));
    modes(1);
    char bytes[32];
    assert(key(ctx, bytes, 0).error == 2);
    assert(hirsel_core_host_io(ctx, 182, 7, (Word)mac, 0, 0).error == 2);
    if (action == EndBy) {
        hirsel_core_host_io(ctx, 31, held, 1, 0, 2);
        abort();
    } else if (action == Held || action == Signal) {
        assert(!raise(sig));
        assert(action == Held);
        Outcome got = hirsel_core_host_io(ctx, 30, held, 0, 0, 3);
        assert(!got.status && !got.error && got.value ==
            (sig == SIGINT ? 0u : sig == SIGTERM ? 1u : sig == SIGHUP ? 2u : 3u));
        modes(0);
    } else {
        if (action == Suspend) {
            assert(!raise(SIGTSTP));
            modes(1);
        } else if (action == Trap) {
            hirsel_core_raise_builtin(ctx, 1, 4);
        } else if (action == Steps) {
            Word bound[6];
            assert(hirsel_core_step_enter(ctx, (Word)bound, 1));
            assert(hirsel_core_work_steps(ctx, 2, 0, 0, 5) == 1);
            hirsel_core_step_leave(ctx);
        }
        hirsel_core_cancel(ctx, task.task);
    }
    Word value = 0;
    Join j = hirsel_core_join(ctx, task.task, &value, 1);
    modes(0);
    assert(!j.kind && value == 4);
    if (held) hirsel_core_hostfile_drop(ctx, held);
    if (action == Trap || action == Steps) {
        Word causes = hirsel_core_causes_take(ctx);
        assert(causes);
        hirsel_core_causes_drop(causes);
    }
    return 0;
}

static void endings(enum action what, int signal_number) {
    action = what;
    sig = signal_number;
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        alarm(5);
        assert(signal(sig, SIG_DFL) != SIG_ERR);
        Word grants[][2] = {{6, 0}, {9, 0}, {8, 0}};
        int process = what == Held || what == EndBy;
        Word input[40] = {1048576, [5] = 576u | (process ? 256u : 0u),
            [7] = (Word)grants, [8] = 2u + process};
        _exit(hirsel_core_os_run(input, 0, interrupt_key));
    }
    int status;
    if (what == Suspend) {
        assert(waitpid(pid, &status, WUNTRACED) == pid && WIFSTOPPED(status));
        modes(0);
        assert(!kill(pid, SIGCONT));
    }
    assert(waitpid(pid, &status, 0) == pid);
    modes(0);
    if (what == Signal || what == EndBy) {
        assert(WIFSIGNALED(status) && WTERMSIG(status) == sig);
    } else {
        assert(WIFEXITED(status) && WEXITSTATUS(status) == 0);
    }
}

static void key_tests(Word *input) {
    assert(!tcgetattr(slave, &original));
    struct termios saved = original;
    original.c_lflag |= ECHONL | ISIG | IEXTEN;
    original.c_cc[VMIN] = 3;
    original.c_cc[VTIME] = 7;
    assert(!tcsetattr(slave, TCSANOW, &original));
    assert(!tcgetattr(slave, &original));
    assert(!hirsel_core_os_run(input, 0, key_cases));
    endings(Cancel, SIGTERM);
    endings(Trap, SIGTERM);
    endings(Steps, SIGTERM);
    endings(Suspend, SIGTSTP);
    endings(EndBy, SIGTERM);
    int signals[] = {SIGINT, SIGTERM, SIGHUP, SIGQUIT};
    for (unsigned i = 0; i < sizeof signals / sizeof *signals; ++i) {
        endings(Signal, signals[i]);
        endings(Held, signals[i]);
    }
    assert(!tcsetattr(slave, TCSANOW, &saved));
    assert(dup2(channel[0], 0) == 0);
}

#ifdef __linux__
static int hup_pending(void) {
    sigset_t set;
    assert(!sigpending(&set));
    return sigismember(&set, SIGHUP);
}

static void queue_hup(int marker) {
    assert(!sigqueue(getpid(), SIGHUP, (union sigval){.sival_int = marker}));
}

static void *late_hup(void *arg) {
    (void)arg;
    usleep(20000);
    queue_hup(2);
    return NULL;
}

static void reload_record(Word ctx, uint32_t marker) {
    struct signalfd_siginfo record;
    Word bytes[] = {(Word)&record, 0, sizeof record};
    Outcome r = hirsel_core_host_io(ctx, 32, 7, (Word)bytes, 0, 0);
    assert(!r.status && !r.error && r.value == 128 && bytes[1] == 128);
    assert(record.ssi_signo == SIGHUP && record.ssi_int == (int32_t)marker);
    assert(!hup_pending());
}

static uint8_t reloading(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Outcome held = hirsel_core_host_io(ctx, 29, 9, 0, 0, 0);
    assert(!held.status && !held.error && held.value);
    queue_hup(1);
    for (int i = 0; i < 8; i++) assert(!kill(getpid(), SIGHUP));
    assert(hup_pending());
    reload_record(ctx, 1);
    pthread_t sender;
    assert(!pthread_create(&sender, NULL, late_hup, NULL));
    reload_record(ctx, 2);
    assert(!pthread_join(sender, NULL));
    assert(!kill(getpid(), SIGHUP) && !kill(getpid(), SIGTERM));
    Outcome r = hirsel_core_host_io(ctx, 30, held.value, 0, 0, 0);
    assert(!r.status && !r.error && r.value == 1 && hup_pending());
    hirsel_core_hostfile_drop(ctx, held.value);
    return 0;
}

static uint8_t ordinary_hup(Word ctx, Word cfg, Word out) {
    (void)ctx;
    (void)cfg;
    (void)out;
    assert(!kill(getpid(), SIGHUP));
    return 0;
}

static int reload_launch(const char *name, const char *listener, uint8_t direction, Word argc,
    const char *command, Entry entry) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        sigset_t signals;
        assert(!sigemptyset(&signals) && !sigaddset(&signals, SIGHUP) && !sigaddset(&signals, SIGTERM));
        assert(signal(SIGHUP, SIG_DFL) != SIG_ERR && signal(SIGTERM, SIG_DFL) != SIG_ERR);
        assert(!sigprocmask(SIG_UNBLOCK, &signals, NULL));
        int null = open("/dev/null", O_RDONLY);
        assert(null >= 0 && dup2(null, 0) == 0);
        Word argv[][2] = {{(Word)command, strlen(command)}, {(Word)"more", 4}};
        Word params[][2] = {{8, 0}, {6, 0}, {1, 0}};
        Word names[][2] = {{(Word)"life", 4}, {(Word)name, strlen(name)}, {(Word)"net", 3}};
        Word rule[11] = {4 | (Word)direction << 8, 7, [4] = (Word)listener, [5] = strlen(listener)};
        Word input[40] = {1048576, (Word)argv, argc, [5] = 1UL << 8 | 1UL << 6 | 1UL << 1,
            [7] = (Word)params, [8] = 3, [9] = (Word)rule, [10] = 1};
        _exit(hirsel_core_os_run(input, (Word)names, entry));
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid);
    return status;
}

static void reloads(void) {
    const char *socket = "controlreload.sock";
    assert(reload_launch("reload_wake", socket, 1, 1, "--serve", reloading) == 0);
#define ORDINARY(...) do { \
        int status = reload_launch(__VA_ARGS__, ordinary_hup); \
        assert(WIFSIGNALED(status) && WTERMSIG(status) == SIGHUP); \
    } while (0)
    ORDINARY("reload_wake", socket, 1, 1, "--check-config");
    ORDINARY("reload_wake", socket, 1, 2, "--serve");
    ORDINARY("user_input", socket, 1, 1, "--serve");
    ORDINARY("reload_wake", "controlreload.sick", 1, 1, "--serve");
    ORDINARY("reload_wake", socket, 0, 1, "--serve");
#undef ORDINARY
}

#endif

int main(void) {
#ifdef __linux__
    reloads();
#endif
    master = posix_openpt(O_RDWR | O_NOCTTY);
    assert(master >= 0 && !grantpt(master) && !unlockpt(master));
    slave = open(ptsname(master), O_RDWR | O_NOCTTY);
    assert(slave >= 0 && !pipe(channel));
    Word input[40] = {1048576};
    assert(!hirsel_core_os_run(input, 0, exercise));
    Word params[][2] = {{4, 0}, {5, 0}};
    Word streams[40] = {1048576, [5] = (1UL << 4) | (1UL << 5),
        [6] = (Word)channel[1] | ((Word)slave << 32), [7] = (Word)params, [8] = 2};
    assert(!hirsel_core_os_run_with_sources(streams, 0, 0, configured));
    assert(runs == 2);
    int saved = dup(0);
    assert(saved >= 0 && dup2(channel[0], 0) == 0);
    Word grants[][2] = {{6, 0}, {2, 0}};
    Word read_input[40] = {1048576, [5] = 68, [7] = (Word)grants, [8] = 2};
    key_tests(read_input);
    int flags = fcntl(master, F_GETFL);
    assert(flags >= 0 && !fcntl(master, F_SETFL, flags | O_NONBLOCK));
    char echo[256];
    while (read(master, echo, sizeof echo) > 0) {}
    assert(!fcntl(master, F_SETFL, flags));
    puts("Terminal key input, lookahead and mode restoration passed");
    fflush(stdout);
    assert(!hirsel_core_os_run(read_input, 0, prompt_cases));
    struct termios before = {0}, after = {0};
    assert(!tcgetattr(slave, &before));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        assert(signal(SIGHUP, SIG_DFL) != SIG_ERR);
        _exit(hirsel_core_os_run(read_input, 0, hangup));
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFSIGNALED(status) && WTERMSIG(status) == SIGHUP);
    assert(!tcgetattr(slave, &after) && !memcmp(&before, &after, sizeof before));
    assert(dup2(saved, 0) == 0 && !close(saved));
    close(channel[1]);
    char byte;
    assert(read(channel[0], &byte, 1) == 0);
    close(channel[0]);
    close(slave);
    close(master);
    puts("Provided and live Direct terminal queries passed");
    return 0;
}
