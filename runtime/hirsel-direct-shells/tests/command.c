#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>
#ifdef __APPLE__
#include <util.h>
#else
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <pty.h>
#include <stddef.h>
#include <sys/auxv.h>
#include <sys/prctl.h>
#endif

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { void *data; Word len, cap; } Buffer;
typedef struct { Outcome outcome; Word input, output, err; } Process;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Process hirsel_core_exec_spawn(Word, Word, Buffer *, Buffer *, Buffer *, Buffer *, Buffer *,
                                      uint8_t, uint16_t, uint16_t, Word);
extern Outcome hirsel_core_exec_signal(Word, Word, uint8_t, Word);
extern Outcome hirsel_core_exec_wait(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_ready(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern void hirsel_core_socket_drop(Word, Word);
extern void hirsel_core_media_drop(Word, Word);

enum { PATH, SEARCH, SHELL };
enum { CALLER, PIPE, DISCARD };
typedef struct {
    Buffer *program, *args;
    Word inherit;
    Buffer *set, *remove, *cwd;
    Word stdio[3], foreground, pipes[3];
} Command;
_Static_assert(sizeof(Command) == 104, "host command operand");

#define OTHER(code) (4 | (Word)(code) << 32)
#define SIGNALLED(n) (256 | (n))

#ifdef __linux__
// The shell reads its own state before it starts a child, because dash changes its signal mask
// around each one.
#define PROTECTED_SCRIPT \
    "while read -r l; do case $l in NoNewPrivs*|SigBlk*|SigIgn*) echo \"$l\"; esac; done </proc/$$/status; "
#define PROTECTED_TEXT "SigBlk:\t0000000000000000\nSigIgn:\t0000000000000000\nNoNewPrivs:\t1\n"
#else
#define PROTECTED_SCRIPT ""
#define PROTECTED_TEXT ""
#endif

extern char **environ;
static char home[1024];

static Buffer text(const char *s) { return (Buffer){(void *)s, strlen(s), 0}; }

static Word ok(Outcome r) {
    if (r.error || r.status) fprintf(stderr, "error %#lx status %u\n", r.error, r.status);
    assert(!r.error && !r.status);
    return r.value;
}

typedef struct {
    const char *args[4], *set[4], *remove[4], *cwd;
    Word clean, in, out, err, foreground;
} Options;

static Outcome start(Word ctx, uint8_t mode, const char *program, Options o, Word pipes[3]) {
    Buffer name = text(program), cwd = text(o.cwd ? o.cwd : ""), rows[3][4];
    const char **from[] = {o.args, o.set, o.remove};
    Buffer lists[3];
    for (int i = 0; i < 3; ++i) {
        Word n = 0;
        for (; n < 4 && from[i][n]; ++n) rows[i][n] = text(from[i][n]);
        lists[i] = (Buffer){rows[i], i == 1 ? n / 2 : n, 4};
    }
    Command c = {&name, &lists[0], !o.clean, &lists[1], &lists[2], &cwd,
                 {o.in, o.out, o.err}, o.foreground, {9, 9, 9}};
    Outcome r = hirsel_core_host_io(ctx, 253, 28, (Word)&c, mode, 0);
    if (!r.error && !r.status) memcpy(pipes, c.pipes, sizeof c.pipes);
    else assert(c.pipes[0] == 9 && c.pipes[1] == 9 && c.pipes[2] == 9);
    return r;
}

static Word wait_for(Word ctx, Word proc) {
    Word code = ok(hirsel_core_exec_wait(ctx, proc, 0, 0, 0, 0));
    assert(ok(hirsel_core_exec_wait(ctx, proc, 0, 0, 0, 0)) == code);
    hirsel_core_media_drop(ctx, proc);
    return code;
}

static const char *drain(Word ctx, Word pipe) {
    static char data[65536];
    Buffer buf = {data, 0, sizeof data - 1};
    while (ok(hirsel_core_host_recv_bounded(ctx, pipe, &buf, 4096, 0, 0, 0, 0))) {}
    hirsel_core_socket_drop(ctx, pipe);
    data[buf.len] = 0;
    return data;
}

static void prints(Word ctx, uint8_t mode, const char *program, Options o, const char *want) {
    Word pipes[3];
    o.in = DISCARD;
    o.out = PIPE;
    Word proc = ok(start(ctx, mode, program, o, pipes));
    assert(!pipes[0] && pipes[1] && !pipes[2]);
    const char *got = drain(ctx, pipes[1]);
    if (strcmp(got, want)) fprintf(stderr, "%s printed <%s>, expected <%s>\n", program, got, want);
    assert(!strcmp(got, want));
    assert(!wait_for(ctx, proc));
}

static void refuses(Word ctx, uint8_t mode, const char *program, Options o, Word error) {
    Word pipes[3];
    Outcome r = start(ctx, mode, program, o, pipes);
    if (r.error != error) fprintf(stderr, "%s returned %#lx, expected %#lx\n", program, r.error, error);
    assert(r.error == error && !r.status);
    assert(access("effect", F_OK) == -1 && errno == ENOENT);
}

static void write_file(const char *path, const char *data, mode_t mode) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0600);
    assert(fd >= 0 && write(fd, data, strlen(data)) == (ssize_t)strlen(data));
    assert(!fchmod(fd, mode) && !close(fd));
}

static void modes(Word ctx) {
    prints(ctx, PATH, "./script", (Options){.args = {"a  b", "$HOME;touch effect", ""}},
           "[a  b][$HOME;touch effect][]");
    prints(ctx, SEARCH, "tool", (Options){.args = {"*"}}, "good *\n");
    prints(ctx, SHELL, "printf '%s,' \"$0\" \"$@\"; echo done", (Options){.args = {"zero", "a  b", "*"}},
           "zero,a  b,*,done\n");
    prints(ctx, SHELL, ". ./plain", (Options){.args = {"sh"}}, "plain\n");
    assert(!unlink("effect"));

    refuses(ctx, PATH, "./plain", (Options){0}, OTHER(ENOEXEC));
    refuses(ctx, SEARCH, "plain", (Options){0}, OTHER(ENOEXEC));
    refuses(ctx, PATH, "true; touch effect", (Options){0}, OTHER(ENOENT));
    refuses(ctx, SEARCH, "true; touch effect", (Options){0}, OTHER(ENOENT));
    refuses(ctx, PATH, "tool", (Options){0}, OTHER(ENOENT));
    refuses(ctx, SEARCH, "./script", (Options){0}, OTHER(EINVAL));

    prints(ctx, SEARCH, "tool", (Options){.set = {"PATH", "good"}}, "good \n");
    prints(ctx, SEARCH, "script", (Options){.set = {"PATH", "missing:"}, .args = {"x"}}, "[x]");
    prints(ctx, SEARCH, "script", (Options){.set = {"PATH", ""}, .args = {"x"}}, "[x]");
    refuses(ctx, SEARCH, "tool", (Options){.set = {"PATH", "refused:missing"}}, OTHER(EACCES));
    refuses(ctx, SEARCH, "tool", (Options){.remove = {"PATH"}}, OTHER(ENOENT));
    refuses(ctx, SEARCH, "tool", (Options){.clean = 1}, OTHER(ENOENT));
}

static void environment(Word ctx) {
    char inherited[8192], changed[8192];
    int n = snprintf(inherited, sizeof inherited, "PATH=%s/refused:%s/good:%s:/usr/bin:/bin\n", home, home, home);
    memcpy(changed, inherited, n + 1);
    strcat(inherited, "KEEP=1\nCHANGE=old\nDROP=2\n");
    strcat(changed, "KEEP=1\nCHANGE=new\nADD=a=b\n");
    // Only the environment at startup counts.
    assert(!setenv("LATE", "1", 1));
    prints(ctx, SEARCH, "env", (Options){0}, inherited);
    prints(ctx, SEARCH, "env", (Options){.set = {"CHANGE", "new", "ADD", "a=b"}, .remove = {"DROP", "ABSENT"}},
           changed);
    prints(ctx, PATH, "/usr/bin/env", (Options){.clean = 1, .set = {"ONLY", ""}}, "ONLY=\n");
    refuses(ctx, PATH, "./script", (Options){.set = {"A", "1", "A", "2"}}, OTHER(EINVAL));
    refuses(ctx, PATH, "./script", (Options){.set = {"A=B", "1"}}, OTHER(EINVAL));
    refuses(ctx, PATH, "./script", (Options){.set = {"A", "1"}, .remove = {"A"}}, OTHER(EINVAL));

    char here[1100];
    assert(!chdir("/"));
    snprintf(here, sizeof here, "%s\n", home);
    prints(ctx, PATH, "/bin/pwd", (Options){.args = {"-P"}}, here);
    snprintf(here, sizeof here, "%s/good\n", home);
    prints(ctx, PATH, "/bin/pwd", (Options){.args = {"-P"}, .cwd = "good"}, here);
    prints(ctx, PATH, "./tool", (Options){.cwd = "good"}, "good \n");
    prints(ctx, PATH, "/bin/pwd", (Options){.args = {"-P"}, .cwd = "/"}, "/\n");
    assert(!chdir(home));
    refuses(ctx, PATH, "/bin/pwd", (Options){.cwd = "missing"}, OTHER(ENOENT));
}

static void streams(Word ctx) {
    Word pipes[3];
    Options piped = {.in = PIPE, .out = PIPE, .err = PIPE};
    Word proc = ok(start(ctx, SHELL, "cat; echo oops >&2; exit 7", piped, pipes));
    assert(pipes[0] && pipes[1] && pipes[2]);
    Buffer rest = text("abcd"), empty = {0};
    while (rest.len) {
        Word sent = ok(hirsel_core_host_send_pair(ctx, pipes[0], &rest, &empty, 0, 0, 0, 0));
        assert(sent && sent <= rest.len);
        rest = (Buffer){(char *)rest.data + sent, rest.len - sent, 0};
    }
    hirsel_core_socket_drop(ctx, pipes[0]);
    assert(!strcmp(drain(ctx, pipes[1]), "abcd"));
    assert(!strcmp(drain(ctx, pipes[2]), "oops\n"));
    assert(wait_for(ctx, proc) == 7);

    // The caller's own streams, an open descriptor that must not leak, and the caller's umask.
    int saved = dup(1), leaked = open("/dev/null", O_RDWR);
    assert(saved > 2 && leaked > 2 && leaked < 10);
    int file = open("caller", O_RDWR | O_CREAT | O_TRUNC, 0600);
    assert(file >= 0 && dup2(file, 1) == 1);
    char script[512], data[256] = {0};
    snprintf(script, sizeof script, "read x; echo \"in:$x\"; %s(: <&%d) || umask", PROTECTED_SCRIPT, leaked);
    proc = ok(start(ctx, SHELL, script, (Options){.in = DISCARD, .err = DISCARD}, pipes));
    assert(!pipes[0] && !pipes[1] && !pipes[2]);
    assert(!wait_for(ctx, proc));
    assert(dup2(saved, 1) == 1 && !close(saved) && !close(leaked));
    assert(pread(file, data, sizeof data - 1, 0) > 0 && !close(file));
    assert(!strcmp(data, "in:\n" PROTECTED_TEXT "0027\n"));
}

static Word now(void) {
    struct timespec t;
    assert(!clock_gettime(CLOCK_MONOTONIC, &t));
    return t.tv_sec * 1000000000UL + t.tv_nsec;
}

static Word spent(void) {
    struct timespec t;
    assert(!clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &t));
    return t.tv_sec * 1000000000UL + t.tv_nsec;
}

static uint8_t wait_task(Word ctx, Word *out, Word *arg) {
    *out = ok(hirsel_core_exec_wait(ctx, *arg, 0, 0, 0, 0));
    return 0;
}

// Two parked waits must not keep each other running.
static void idle(Word ctx) {
    Word pipes[3], code = 0;
    Options sleeps = {.args = {"100"}, .in = DISCARD};
    Word first = ok(start(ctx, PATH, "/bin/sleep", sleeps, pipes));
    Word second = ok(start(ctx, PATH, "/bin/sleep", sleeps, pipes));
    Value word = {8, 8, 8, 0};
    Spawn task = hirsel_core_spawn(ctx, 10, 65536, &first, wait_task, (Layout){word, word}, 0);
    assert(task.task && !task.status);
    Word cpu = spent(), due = now() + 300000000;
    assert(hirsel_core_exec_wait(ctx, second, 1, 3, due, 0).error == 2);
    assert(now() >= due && spent() - cpu < 100000000);
    ok(hirsel_core_exec_signal(ctx, first, 1, 0));
    Join j = hirsel_core_join(ctx, task.task, &code, 0);
    assert(!j.status && !j.kind && code == SIGNALLED(SIGTERM));
    hirsel_core_media_drop(ctx, first);
    hirsel_core_media_drop(ctx, second);
}

static unsigned answered;

static uint8_t ready_task(Word ctx, Word *out, Word *arg) {
    Outcome r = hirsel_core_host_recv_ready(ctx, *arg, 0, 0, 0, 0);
    assert(!r.status);
    ++answered;
    *out = r.error;
    return 0;
}

static Word parked_ready(Word ctx, Word proc, Word pipe) {
    Value word = {8, 8, 8, 0};
    Spawn task = hirsel_core_spawn(ctx, 10, 65536, &pipe, ready_task, (Layout){word, word}, 0);
    assert(task.task && !task.status);
    answered = 0;
    Word cpu = spent(), due = now() + 300000000;
    assert(hirsel_core_exec_wait(ctx, proc, 1, 3, due, 0).error == 2);
    assert(!answered && now() >= due && spent() - cpu < 100000000);
    return task.task;
}

static Word ready_result(Word ctx, Word task) {
    Word error = 0;
    Join j = hirsel_core_join(ctx, task, &error, 0);
    assert(!j.status && !j.kind && answered == 1);
    return error;
}

static void readiness(Word ctx) {
    Word pipes[3];
    Options piped = {.in = PIPE, .out = PIPE, .err = DISCARD};
    Word proc = ok(start(ctx, SHELL, "read a; printf late; read b; exec >&-; read c; exit 0", piped, pipes));
    Buffer line = text("\n"), none = {0};
    char data[8];
    Buffer buf = {data, 0, sizeof data};

    Word cpu = spent(), due = now() + 300000000;
    Outcome silent = hirsel_core_host_recv_ready(ctx, pipes[1], 1, 3, due, 0);
    if (silent.error != 6) fprintf(stderr, "silent child: error %#lx\n", silent.error);
    assert(!silent.status && silent.error == 6);
    assert(now() >= due && spent() - cpu < 100000000);

    Word task = parked_ready(ctx, proc, pipes[1]);
    hirsel_core_cancel(ctx, task);
    assert(ready_result(ctx, task) == 7);

    task = parked_ready(ctx, proc, pipes[1]);
    assert(ok(hirsel_core_host_send_pair(ctx, pipes[0], &line, &none, 0, 0, 0, 0)) == 1);
    assert(!ready_result(ctx, task));
    ok(hirsel_core_host_recv_ready(ctx, pipes[1], 0, 0, 0, 0));
    assert(ok(hirsel_core_host_recv_bounded(ctx, pipes[1], &buf, 8, 0, 0, 0, 0)) == 4);
    assert(!memcmp(data, "late", 4));

    assert(ok(hirsel_core_host_send_pair(ctx, pipes[0], &line, &none, 0, 0, 0, 0)) == 1);
    for (int i = 0; i < 2; ++i) ok(hirsel_core_host_recv_ready(ctx, pipes[1], 0, 0, 0, 0));
    assert(!ok(hirsel_core_host_recv_bounded(ctx, pipes[1], &buf, 1, 0, 0, 0, 0)));
    assert(hirsel_core_exec_wait(ctx, proc, 1, 3, now() + 20000000, 0).error == 2);
    hirsel_core_socket_drop(ctx, pipes[1]);
    assert(hirsel_core_host_recv_ready(ctx, pipes[1], 0, 0, 0, 0).error == 1);
    hirsel_core_socket_drop(ctx, pipes[0]);
    assert(!wait_for(ctx, proc));
}

static uint8_t cancelled_start(Word ctx, Word *out, Word *arg) {
    (void)out;
    Outcome r = start(ctx, SHELL, "touch effect", (Options){0}, (Word *)*arg);
    assert(r.status == 1);
    return r.status;
}

static void lifetime(Word ctx) {
    Word pipes[3], at = (Word)pipes, value;
    Layout word = {{8, 8, 8, 0}, {8, 8, 8, 0}};
    Spawn task = hirsel_core_spawn(ctx, 10, 65536, &at, cancelled_start, word, 0);
    assert(task.task && !task.status);
    hirsel_core_cancel(ctx, task.task);
    Join j = hirsel_core_join(ctx, task.task, &value, 0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    Word proc = ok(start(ctx, PATH, "/bin/sleep", (Options){.args = {"100"}, .in = DISCARD}, pipes));
    assert(hirsel_core_exec_wait(ctx, proc, 1, 3, now() + 20000000, 0).error == 2);
    ok(hirsel_core_exec_signal(ctx, proc, 1, 0));
    assert(wait_for(ctx, proc) == SIGNALLED(SIGTERM));

    // Dropping the process stops its descendants, so the last writer goes away.
    proc = ok(start(ctx, SHELL, "sleep 100 & echo up; wait", (Options){.in = DISCARD, .out = PIPE}, pipes));
    char data[8];
    Buffer buf = {data, 0, sizeof data};
    assert(ok(hirsel_core_host_recv_bounded(ctx, pipes[1], &buf, 3, 0, 0, 0, 0)) == 3);
    hirsel_core_media_drop(ctx, proc);
    assert(!*drain(ctx, pipes[1]));
    assert(hirsel_core_exec_wait(ctx, proc, 0, 0, 0, 0).error == 1);

    proc = ok(start(ctx, SHELL, "sleep 100 & sleep 100", (Options){.in = DISCARD}, pipes));
    refuses(ctx, PATH, "./script", (Options){.foreground = 1}, OTHER(ENOTTY));
}

static uint8_t live(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    modes(ctx);
    environment(ctx);
    streams(ctx);
    lifetime(ctx);
    idle(ctx);
    readiness(ctx);
    return 0;
}

static struct rlimit files;

static void few_files(void) {
    assert(!getrlimit(RLIMIT_NOFILE, &files));
    files.rlim_cur = 200;
    assert(!setrlimit(RLIMIT_NOFILE, &files));
}

static uint8_t limited(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    struct rlimit now;
    assert(!getrlimit(RLIMIT_NOFILE, &now) && now.rlim_max == files.rlim_max);
#ifdef __linux__
    assert(now.rlim_cur == files.rlim_max);
#else
    assert(now.rlim_cur >= (files.rlim_max < 10240 ? files.rlim_max : 10240));
#endif
    char want[64] = "200\nunlimited\n";
    if (files.rlim_max != RLIM_INFINITY)
        snprintf(want, sizeof want, "200\n%llu\n", (unsigned long long)files.rlim_max);
    prints(ctx, SHELL, "ulimit -Sn; ulimit -Hn", (Options){0}, want);
    return 0;
}

// A grant for one kind of child process never opens the other kind.
static uint8_t isolated(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Buffer name = text("exec.hdata worker"), empty = {0};
    assert(hirsel_core_exec_spawn(ctx, 14, &name, &empty, &empty, &empty, &empty, 0, 0, 0, 0).outcome.error == 1);
    prints(ctx, PATH, "./script", (Options){0}, "");
    return 0;
}

static uint8_t denied(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    for (uint8_t mode = PATH; mode <= SHELL; ++mode)
        refuses(ctx, mode, "/usr/bin/touch", (Options){.args = {"effect"}}, 1);
    return 0;
}

static uint8_t entered(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)cfg; (void)out;
    write_file("effect", "", 0600);
    return 0;
}

static Entry running;
static Word input[40] = {1048576};
static Word rows[] = {2, 0, 27, 0};

static void grant(void) {
    input[5] = 1 << 27 | 1 << 2;
    input[7] = (Word)rows;
    input[8] = 2;
}

static void background_signals(void) {
    assert(signal(SIGINT, SIG_IGN) != SIG_ERR && signal(SIGQUIT, SIG_IGN) != SIG_ERR);
}
static void ignore_pipe(void) {
    assert(signal(SIGINT, SIG_DFL) != SIG_ERR && signal(SIGPIPE, SIG_IGN) != SIG_ERR);
}
static void default_signals(void) {
    assert(signal(SIGINT, SIG_DFL) != SIG_ERR && signal(SIGQUIT, SIG_DFL) != SIG_ERR);
    assert(signal(SIGPIPE, SIG_DFL) != SIG_ERR);
}
static void ignore_chld(void) {
    assert(signal(SIGCHLD, SIG_IGN) != SIG_ERR);
}

static uint8_t kept_background_signals(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Word pipes[3];
    prints(ctx, SHELL, "kill -2 $$; kill -3 $$; echo kept", (Options){0}, "kept\n");
    Word proc = ok(start(ctx, SHELL, "kill -13 $$; echo kept", (Options){.in = DISCARD, .out = DISCARD}, pipes));
    assert(wait_for(ctx, proc) == SIGNALLED(SIGPIPE));
    return 0;
}

static uint8_t kept_pipe(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Word pipes[3];
    prints(ctx, SHELL, "kill -13 $$; echo kept", (Options){0}, "kept\n");
    Word proc = ok(start(ctx, SHELL, "kill -2 $$; echo kept", (Options){.in = DISCARD, .out = DISCARD}, pipes));
    assert(wait_for(ctx, proc) == SIGNALLED(SIGINT));
    return 0;
}

static uint8_t ended_signals(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Word pipes[3];
    Word proc = ok(start(ctx, SHELL, "kill -2 $$; echo kept", (Options){.in = DISCARD, .out = DISCARD}, pipes));
    assert(wait_for(ctx, proc) == SIGNALLED(SIGINT));
    proc = ok(start(ctx, SHELL, "kill -13 $$; echo kept", (Options){.in = DISCARD, .out = DISCARD}, pipes));
    assert(wait_for(ctx, proc) == SIGNALLED(SIGPIPE));
    return 0;
}

static uint8_t reaped_chld(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    prints(ctx, SHELL, "echo ok", (Options){0}, "ok\n");
    return 0;
}

static void started(void) {}
static void launcher(void) { assert(!setenv("HIRSEL_PLACES", "3", 1)); }
static const char *served_name;
// The descriptor is one that a launcher could hand over, so nothing else refuses the start.
static void served(void) {
    int pair[2];
    char value[16];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    snprintf(value, sizeof value, "%d", pair[0]);
    assert(!setenv(served_name, value, 1));
}
static void managed(void) { assert(!setenv("HIRSEL_HOST_IMAGE", "1", 1)); }
static void closed_stdin(void) { assert(!close(0)); }
static void closed_stdout(void) { assert(!close(1)); }
static void closed_stderr(void) { assert(!close(2)); }
#ifdef __linux__
static void old_kernel(void) {
    struct sock_filter code[] = {
        BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, 436, 0, 1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | ENOSYS),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
    };
    struct sock_fprog filter = {sizeof code / sizeof *code, code};
    assert(!prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0));
    assert(!prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &filter));
}
// An ordinary user whose permitted capabilities outlived the change from root.
static void capable(void) {
    assert(!prctl(PR_SET_KEEPCAPS, 1, 0, 0, 0));
    assert(!setresgid(1, 1, 1) && !setresuid(1, 1, 1));
}
static void raised_user(void) { assert(!setresuid(1, 0, 0)); }
static void raised_group(void) { assert(!setresgid(1, 0, 0)); }
static void other_group(void) { assert(!setresgid(1, 1, 1)); }
// The kernel marks this start as secure, and the new image then evens out its IDs.
static void secure(void) {
    raised_user();
    execl("/proc/self/exe", "command", running == entered ? "entered" : "denied", NULL);
    assert(!"exec");
}
#endif
static void both_kinds(void) { input[5] |= 1 << 13; }
static void no_row(void) { input[8] = 1; }
static void no_mask(void) { input[5] = 1 << 2; }

// Runs one startup in a fork and returns what it wrote to standard error.
static const char *startup(void (*change)(void), Entry entry, int want) {
    static char data[4096];
    int ends[2], status;
    running = entry;
    assert(!pipe(ends));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        assert(dup2(ends[1], 2) == 2);
        close(ends[0]);
        close(ends[1]);
        change();
        _exit(hirsel_core_os_run(input, 0, entry));
    }
    close(ends[1]);
    size_t n = 0;
    ssize_t got;
    while ((got = read(ends[0], data + n, sizeof data - 1 - n)) > 0) n += got;
    data[n] = 0;
    close(ends[0]);
    assert(waitpid(pid, &status, 0) == pid);
    if (!WIFEXITED(status) || WEXITSTATUS(status) != want)
        fprintf(stderr, "startup ended with %#x, expected %d: %s\n", status, want, data);
    assert(WIFEXITED(status) && WEXITSTATUS(status) == want);
    return data;
}

static void refused(void (*change)(void), const char *reason) {
    const char *said = startup(change, entered, 103);
    if (reason && strcmp(said, reason)) fprintf(stderr, "startup said <%s>, expected <%s>\n", said, reason);
    assert(!reason || !strcmp(said, reason));
    assert(access("effect", F_OK) == -1);
}

// The run completes with no message, and no launch in it has an effect.
static void launches_nothing(void (*change)(void)) {
    assert(!*startup(change, entered, 0));
    assert(!unlink("effect"));
    assert(!*startup(change, denied, 0));
}

static struct termios saved_modes;

static void restored(void) {
    struct termios now;
    assert(!tcgetattr(0, &now));
    // Leaving raw mode makes a BSD terminal mark its queued input for retyping.
    tcflag_t changed = (now.c_lflag ^ saved_modes.c_lflag) & ~(tcflag_t)PENDIN;
    if (changed) fprintf(stderr, "local modes changed by %#lx\n", (unsigned long)changed);
    assert(!changed && now.c_iflag == saved_modes.c_iflag && now.c_oflag == saved_modes.c_oflag);
    assert(tcgetpgrp(0) == getpgrp());
}

static uint8_t interactive(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Word pipes[3];
    Options front = {.foreground = 1};
    assert(!tcgetattr(0, &saved_modes));

    Word proc = ok(start(ctx, SHELL, "stty -echo -icrnl; echo ready; exec sleep 100", front, pipes));
    refuses(ctx, PATH, "./script", front, OTHER(EBUSY));
    assert(wait_for(ctx, proc) == SIGNALLED(SIGINT));
    restored();

    proc = ok(start(ctx, SHELL, "stty -echo; echo stopping; read x; echo \"got $x\"", front, pipes));
    assert(!wait_for(ctx, proc));
    restored();

    assert(!mkfifo("raw_ready", 0600));
    proc = ok(start(ctx, SHELL, "stty raw -echo; echo dropped; : > raw_ready; exec sleep 100", front, pipes));
    int ready = open("raw_ready", O_RDONLY);
    assert(ready >= 0);
    char ch;
    assert(read(ready, &ch, 1) == 0 && !close(ready) && !unlink("raw_ready"));
    struct termios now;
    assert(!tcgetattr(0, &now) && !(now.c_lflag & ECHO));
    hirsel_core_media_drop(ctx, proc);
    restored();

    proc = ok(start(ctx, SHELL, "read x", (Options){0}, pipes));
    assert(hirsel_core_exec_wait(ctx, proc, 0, 0, 0, 0).error == OTHER(ENOTTY));
    hirsel_core_media_drop(ctx, proc);
    restored();
    puts("finished");
    fflush(stdout);
    return 0;
}

// Plays an interactive shell: one job in its own foreground group, stopped and continued.
static int job_shell(void) {
    signal(SIGTTOU, SIG_IGN);
    pid_t job = fork();
    assert(job >= 0);
    if (!job) {
        assert(!setpgid(0, 0) && !tcsetpgrp(0, getpid()));
        signal(SIGTTOU, SIG_DFL);
        _exit(hirsel_core_os_run(input, 0, interactive));
    }
    setpgid(job, job);
    int status;
    assert(!tcgetattr(0, &saved_modes));
    assert(waitpid(job, &status, WUNTRACED) == job);
    assert(WIFSTOPPED(status) && WSTOPSIG(status) == SIGTSTP);
    struct termios now;
    assert(tcgetpgrp(0) == job && !tcgetattr(0, &now) && now.c_lflag & ECHO);
    assert(!tcsetpgrp(0, getpgrp()));
    puts("suspended");
    fflush(stdout);
    assert(!tcsetpgrp(0, job) && !kill(-job, SIGCONT));
    assert(waitpid(job, &status, WUNTRACED) == job);
    return !(WIFEXITED(status) && !WEXITSTATUS(status));
}

static void expect_text(int fd, const char *want) {
    static char seen[8192];
    static size_t n;
    char *at;
    while (!(at = strstr(seen, want))) {
        assert(n < sizeof seen - 1);
        ssize_t got = read(fd, seen + n, sizeof seen - 1 - n);
        if (got <= 0) fprintf(stderr, "terminal ended before <%s>: <%s>\n", want, seen);
        assert(got > 0);
        seen[n += got] = 0;
    }
    at += strlen(want);
    n -= at - seen;
    memmove(seen, at, n + 1);
}

static void terminal(void) {
    int fd, status;
    pid_t pid = forkpty(&fd, NULL, NULL, NULL);
    assert(pid >= 0);
    if (!pid) _exit(job_shell());
    expect_text(fd, "ready");
    assert(write(fd, "\3", 1) == 1);
    expect_text(fd, "stopping");
    assert(write(fd, "\32", 1) == 1);
    expect_text(fd, "suspended");
    // The command's own modes are back once it runs again, so its input is not echoed.
    assert(write(fd, "typed\n", 6) == 6);
    expect_text(fd, "got typed");
    expect_text(fd, "finished");
    assert(waitpid(pid, &status, 0) == pid);
    assert(WIFEXITED(status) && !WEXITSTATUS(status));
    close(fd);
}

int main(int argc, char **argv) {
    default_signals();
    alarm(60);
#ifdef __linux__
    if (argc > 1) {
        assert(getauxval(AT_SECURE) && !setresuid(0, 0, 0));
        grant();
        return hirsel_core_os_run(input, 0, strcmp(argv[1], "entered") ? denied : entered);
    }
#else
    (void)argc; (void)argv;
#endif
    if (setsid() == -1) {
        pid_t pid = fork();
        assert(pid >= 0);
        if (pid) {
            int status;
            assert(waitpid(pid, &status, 0) == pid);
            return !(WIFEXITED(status) && !WEXITSTATUS(status));
        }
        alarm(60);
        assert(setsid() != -1);
    }
    char dir[] = "command.XXXXXX", path[8192];
    assert(mkdtemp(dir) && !chdir(dir) && getcwd(home, sizeof home));
    umask(027);
    assert(!mkdir("refused", 0700) && !mkdir("good", 0700));
    write_file("refused/tool", "#!/bin/sh\necho refused\n", 0600);
    write_file("good/tool", "#!/bin/sh\necho \"good $*\"\n", 0700);
    write_file("script", "#!/bin/sh\nfor x; do printf '[%s]' \"$x\"; done\n", 0700);
    write_file("plain", "echo plain\ntouch effect\n", 0700);
    snprintf(path, sizeof path, "%s/refused:%s/good:%s:/usr/bin:/bin", home, home, home);
    environ = (char *[]){NULL};
    assert(!setenv("PATH", path, 1) && !setenv("KEEP", "1", 1));
    assert(!setenv("CHANGE", "old", 1) && !setenv("DROP", "2", 1));

    assert(!*startup(started, denied, 0));
    grant();
    assert(!*startup(started, isolated, 0));
    refused(launcher, "not started: Exec=host runs only as a standalone executable, outside a launcher\n");
    refused(managed, "not started: Exec=host runs only as a standalone executable, outside a launcher\n");
    const char *names[] = {
        "HIRSEL_RESOLVER_INSTANCE", "HIRSEL_COMPILER", "HIRSEL_PLACES", "HIRSEL_STORE",
        "HIRSEL_ASSETS", "HIRSEL_SECRET_RIGHTS", "HIRSEL_CONTROL_FD", "HIRSEL_HOST_IMAGE",
        "HIRSEL_RETENTION", "HIRSEL_INGRESS", "HIRSEL_JOURNAL", "HIRSEL_FLEET_UDP", "HIRSEL_FLEET_STREAM",
        "HIRSEL_LOG",
    };
    for (size_t i = 0; i < sizeof names / sizeof *names; i++) {
        served_name = names[i];
        refused(served, "not started: Exec=host runs only as a standalone executable, outside a launcher\n");
    }
    launches_nothing(closed_stdin);
    launches_nothing(closed_stdout);
    launches_nothing(closed_stderr);
#ifdef __linux__
    launches_nothing(old_kernel);
    if (!getuid()) {
        // The changed IDs still have to reach the working directory.
        assert(!chmod(".", 0777));
        launches_nothing(capable);
        launches_nothing(raised_user);
        launches_nothing(raised_group);
        launches_nothing(other_group);
        launches_nothing(secure);
    }
#endif
    refused(both_kinds, "not started: Exec=host has a malformed binding\n");
    refused(no_row, "not started: Exec=host has a malformed binding\n");
    refused(no_mask, NULL);
    assert(!*startup(few_files, limited, 0));
    assert(!*startup(background_signals, kept_background_signals, 0));
    assert(!*startup(ignore_pipe, kept_pipe, 0));
    assert(!*startup(default_signals, ended_signals, 0));
    assert(!*startup(ignore_chld, reaped_chld, 0));
    assert(!*startup(started, live, 0));
    terminal();
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    assert(!chdir(".."));
    const char *left[] = {"refused/tool", "good/tool", "refused", "good", "script", "plain", "caller", ""};
    for (unsigned i = 0; i < sizeof left / sizeof *left; ++i) {
        snprintf(path, sizeof path, "%s/%s", home, left[i]);
        assert(!remove(path));
    }
    puts("Host commands kept their launch mode, environment, streams, terminal, limits and isolation");
}
