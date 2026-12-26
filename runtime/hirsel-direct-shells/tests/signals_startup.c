// Link with the Direct runtime.a and -pthread. Linux also needs strace.
#define _GNU_SOURCE
#include <assert.h>
#include <fcntl.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct {
    Word cwd;
    char **programs, **argv, **env;
    Word stdio[3], terminal, pid, watch;
} CommandPlan;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_host_command_start(CommandPlan *);
extern Word hirsel_core_host_command_event(Word, Word, Word, Word *);

static char *self;
static uint8_t run(Entry entry) {
    Word grants[] = {8, 0, 27, 0};
    Word input[40] = {1048576, [5] = (1 << 8) | (1 << 27), [7] = (Word)grants, [8] = 2};
    return hirsel_core_os_run(input, 0, entry);
}

static void succeeded(pid_t pid) {
    int status;
    assert(pid > 0 && waitpid(pid, &status, 0) == pid);
    assert(WIFEXITED(status) && !WEXITSTATUS(status));
}

#ifdef __linux__
static uint8_t idle(Word ctx, Word config, Word out) {
    (void)ctx; (void)config; (void)out;
    return 0;
}

static void startup(void) {
    int trace[2];
    assert(!pipe(trace));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        assert(!close(trace[0]) && dup2(trace[1], 2) == 2 && !close(trace[1]));
        assert(signal(SIGINT, SIG_DFL) != SIG_ERR && signal(SIGTERM, SIG_DFL) != SIG_ERR);
        execlp("strace", "strace", "-qq", "-e", "rt_sigaction", "--", self, "--idle", NULL);
        _exit(127);
    }
    assert(!close(trace[1]));
    FILE *stream = fdopen(trace[0], "r");
    assert(stream);
    char line[1024];
    unsigned calls = 0, early = 0;
    while (fgets(line, sizeof line, stream)) {
        if (!strncmp(line, "rt_sigaction(", 13)) ++calls;
        if (strstr(line, "(SIGBUS, NULL,")) early |= 1;
        if (strstr(line, "(SIGSEGV, NULL,")) early |= 2;
        if (strstr(line, "(SIGPIPE, NULL,")) early |= 4;
    }
    assert(!ferror(stream) && !fclose(stream));
    succeeded(pid);
    assert(early == 7 && calls == 11);
}
#endif

static int catchable(int sig) {
    if (sig == SIGKILL || sig == SIGSTOP) return 0;
#ifdef __linux__
    if (sig >= 32 && sig < SIGRTMIN) return 0;
#endif
    return 1;
}

static Word bit(int sig) { return (Word)1 << (sig - 1); }

static void check_child(Word ignored) {
    sigset_t mask;
    assert(!pthread_sigmask(SIG_SETMASK, NULL, &mask));
    for (int sig = 1; sig < NSIG; ++sig) {
        if (!catchable(sig)) continue;
        struct sigaction action;
        assert(!sigaction(sig, NULL, &action));
        int keep = sig != SIGCHLD && (ignored & bit(sig));
        assert(action.sa_handler == (keep ? SIG_IGN : SIG_DFL));
        assert(!sigismember(&mask, sig));
    }
}

enum { WORKERS = 8 };
static atomic_uint ready;
static char pattern[32];
static int cwd;

static void launch(void) {
    char *programs[] = {self, NULL}, *args[] = {self, "--child", pattern, NULL}, *env[] = {NULL};
    CommandPlan plan = {.cwd = cwd, .programs = programs, .argv = args, .env = env, .stdio = {0, 1, 2}};
    assert(!hirsel_core_host_command_start(&plan));
    Word event[2];
    assert(!hirsel_core_host_command_event(plan.pid, plan.watch, 2, event));
    assert(event[0] == 1 && event[1] == 0 && !close((int)plan.watch));
}

static void *race(void *unused) {
    sigset_t mask, after;
    assert(!sigemptyset(&mask) && !sigaddset(&mask, SIGHUP) && !sigaddset(&mask, SIGUSR1));
    assert(!pthread_sigmask(SIG_SETMASK, &mask, NULL));
    atomic_fetch_add(&ready, 1);
    while (atomic_load(&ready) != WORKERS) sched_yield();
    launch();
    assert(!pthread_sigmask(SIG_SETMASK, NULL, &after));
    for (int sig = 1; sig < NSIG; ++sig)
        assert(sigismember(&mask, sig) == sigismember(&after, sig));
    return unused;
}

static void caught(int sig) { (void)sig; }

static uint8_t concurrent(Word ctx, Word config, Word out) {
    (void)ctx; (void)config; (void)out;
    // As with contained faults, these handlers replace even an inherited SIG_IGN.
    assert(signal(SIGBUS, caught) != SIG_ERR && signal(SIGSEGV, caught) != SIG_ERR);
    cwd = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    assert(cwd >= 0);
    pthread_t workers[WORKERS];
    for (int i = 0; i < WORKERS; ++i) assert(!pthread_create(&workers[i], NULL, race, NULL));
    for (int i = 0; i < WORKERS; ++i) assert(!pthread_join(workers[i], NULL));
    // A later launch must reuse the snapshot published by the winning thread.
    assert(signal(SIGUSR1, strtoull(pattern, NULL, 16) & bit(SIGUSR1) ? SIG_DFL : SIG_IGN) != SIG_ERR);
    launch();
    assert(!close(cwd));
    return 0;
}

int main(int argc, char **argv) {
    self = argv[0];
    if (argc == 3 && !strcmp(argv[1], "--child")) {
        check_child(strtoull(argv[2], NULL, 16));
        return 0;
    }
#ifdef __linux__
    if (argc == 2 && !strcmp(argv[1], "--idle")) return run(idle);
#endif
    assert(argc == 1 && signal(SIGCHLD, SIG_DFL) != SIG_ERR);
#ifdef __linux__
    startup();
#endif
    for (unsigned i = 0; i < 32; ++i) {
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            Word ignored = i == 0 ? 0 : i == 1 ? UINT64_MAX : i * UINT64_C(0x9e3779b97f4a7c15);
            snprintf(pattern, sizeof pattern, "%lx", (unsigned long)ignored);
            for (int sig = 1; sig < NSIG; ++sig) {
                if (catchable(sig)) assert(signal(sig, ignored & bit(sig) ? SIG_IGN : SIG_DFL) != SIG_ERR);
            }
            _exit(run(concurrent));
        }
        succeeded(pid);
    }
    puts("Startup, inherited signal actions and masks passed in 32 concurrent first launches");
}
