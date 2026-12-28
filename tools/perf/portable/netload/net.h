#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/perf_event.h>
#include <netinet/tcp.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/ioctl.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define CHECK(test)                                                                                \
    do {                                                                                           \
        if (!(test)) {                                                                             \
            fprintf(stderr, "%s:%d: %s failed (errno %d)\n", __FILE__, __LINE__, #test, errno);    \
            exit(1);                                                                               \
        }                                                                                          \
    } while (0)

typedef uint64_t u64;

static inline struct sockaddr_in loopback(int port) {
    return (struct sockaddr_in){.sin_family = AF_INET,
                                .sin_port = htons(port),
                                .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
}

/* Binds 127.0.0.1 on `port`, or on a free port when it is 0, and returns the port. */
static inline int bound(int type, int port, int *fd) {
    struct sockaddr_in a = loopback(port);
    socklen_t n = sizeof a;
    *fd = socket(AF_INET, type | SOCK_CLOEXEC, 0);
    CHECK(*fd >= 0 && !bind(*fd, (void *)&a, sizeof a) && !getsockname(*fd, (void *)&a, &n));
    if (type == SOCK_STREAM) CHECK(!listen(*fd, 1024));
    return ntohs(a.sin_port);
}

static inline void nodelay(int fd) {
    int on = 1;
    CHECK(!setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
}

static inline void many_files(void) {
    struct rlimit lim;
    CHECK(!getrlimit(RLIMIT_NOFILE, &lim));
    lim.rlim_cur = lim.rlim_max;
    CHECK(!setrlimit(RLIMIT_NOFILE, &lim));
}

/* The peer's side: starts the load program against `port` and returns its output pipe, which
 * reaches its end when the load has finished. */
static pid_t load_pid;

static inline int start_load(char **argv, int port) {
    int out[2];
    char at[16];
    snprintf(at, sizeof at, "%d", port);
    argv[1] = at;
    CHECK(!pipe2(out, O_CLOEXEC));
    load_pid = fork();
    CHECK(load_pid >= 0);
    if (!load_pid) {
        CHECK(dup2(out[1], 1) == 1);
        execv(argv[0], argv);
        _exit(127);
    }
    close(out[1]);
    return out[0];
}

static inline int finish_load(int fd) {
    char line[4096];
    ssize_t n;
    size_t size = 0;
    while (size < sizeof line && (n = read(fd, line + size, sizeof line - size)) > 0) size += n;
    int status;
    CHECK(waitpid(load_pid, &status, 0) == load_pid);
    if (!WIFEXITED(status) || WEXITSTATUS(status)) return 1;
    return fwrite(line, 1, size, stdout) != size;
}

/* The load's side. Only the server's work is measured: the counters of this control group on the one
 * processor the server is pinned to, which the load has left. Total instructions and cycles include
 * kernel work because syscall-heavy rows otherwise turn a small user wrapper into a false headline.
 * User-only instructions and cycles remain in the output as diagnostics. A program with the Exec
 * grant refuses counters on its own threads, and is not the load's parent. */
static int events[4] = {-1, -1, -1, -1}, user_events[2] = {-1, -1}, server_cpu = -1;
static int perf_mode;
static u64 wall_start, cpu_start;

static inline u64 clock_ns(clockid_t c) {
    struct timespec t;
    CHECK(!clock_gettime(c, &t));
    return t.tv_sec * 1000000000ull + t.tv_nsec;
}

/* Leaves the server's processor, and the one that shares its core, to the server alone. */
static inline void leave_server_core(void) {
    cpu_set_t server, mine;
    CPU_ZERO(&mine);
    CHECK(!sched_getaffinity(getppid(), sizeof server, &server));
    if (CPU_COUNT(&server) != 1) return;
    for (int i = 0; i < CPU_SETSIZE; ++i) CPU_SET(i, &mine);
    for (int i = 0; i < CPU_SETSIZE; ++i) {
        if (!CPU_ISSET(i, &server)) continue;
        server_cpu = i;
        char path[96], list[64] = "";
        snprintf(path, sizeof path, "/sys/devices/system/cpu/cpu%d/topology/thread_siblings_list", i);
        FILE *f = fopen(path, "r");
        CPU_CLR(i, &mine);
        if (!f) continue;
        if (fgets(list, sizeof list, f)) {
            int a, b, n = sscanf(list, "%d%*[-,]%d", &a, &b);
            if (n >= 1) CPU_CLR(a, &mine);
            if (n == 2) CPU_CLR(b, &mine);
        }
        fclose(f);
    }
    CHECK(!sched_setaffinity(0, sizeof mine, &mine));
}

static inline void load_begin(void) {
    CHECK(!prctl(PR_SET_PDEATHSIG, SIGKILL) && getppid() != 1);
    signal(SIGPIPE, SIG_IGN);
    alarm(100);
    many_files();
    leave_server_core();
}

static inline int control_group(void) {
    char line[1024], path[1100];
    FILE *f = fopen("/proc/self/cgroup", "r");
    CHECK(f);
    *path = 0;
    while (fgets(line, sizeof line, f)) {
        if (strncmp(line, "0::", 3)) continue;
        line[strcspn(line, "\n")] = 0;
        snprintf(path, sizeof path, "/sys/fs/cgroup%s", line + 3);
    }
    fclose(f);
    int fd = open(path, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    CHECK(fd >= 0);
    return fd;
}

/* Opens the server's counters. A cgroup is preferred because it includes every server thread,
 * but an unprivileged user cgroup may reject PERF_FLAG_PID_CGROUP even while ordinary perf stat
 * is allowed. The PID fallback follows the server with inheritance, including the load process
 * that the server spawned, and therefore keeps the same process-attachment contract. */
static inline int open_perf_set(pid_t server, int cpu, int group, int cgroup) {
    const u64 config[4] = {PERF_COUNT_HW_INSTRUCTIONS, PERF_COUNT_HW_CPU_CYCLES,
                           PERF_COUNT_HW_BRANCH_MISSES, PERF_COUNT_HW_CACHE_MISSES};
    const pid_t target = cgroup ? (pid_t)group : server;
    const int flags = cgroup ? PERF_FLAG_PID_CGROUP | PERF_FLAG_FD_CLOEXEC : PERF_FLAG_FD_CLOEXEC;
    for (int i = 0; i < 4; ++i) {
        struct perf_event_attr a = {.type = PERF_TYPE_HARDWARE,
                                    .size = sizeof a,
                                    .config = config[i],
                                    .read_format = PERF_FORMAT_TOTAL_TIME_ENABLED |
                                                   PERF_FORMAT_TOTAL_TIME_RUNNING,
                                    .inherit = cgroup ? 0 : 1,
                                    .exclude_hv = 1};
        events[i] = syscall(SYS_perf_event_open, &a, target, cpu, -1, flags);
        if (events[i] < 0) goto failed;
    }
    for (int i = 0; i < 2; ++i) {
        struct perf_event_attr a = {.type = PERF_TYPE_HARDWARE,
                                    .size = sizeof a,
                                    .config = config[i],
                                    .read_format = PERF_FORMAT_TOTAL_TIME_ENABLED |
                                                   PERF_FORMAT_TOTAL_TIME_RUNNING,
                                    .inherit = cgroup ? 0 : 1,
                                    .exclude_kernel = 1,
                                    .exclude_hv = 1};
        user_events[i] = syscall(SYS_perf_event_open, &a, target, cpu, -1, flags);
        if (user_events[i] < 0) goto failed;
    }
    return 1;
failed:
    for (int i = 0; i < 4; ++i) {
        if (events[i] >= 0) close(events[i]);
        events[i] = -1;
    }
    for (int i = 0; i < 2; ++i) {
        if (user_events[i] >= 0) close(user_events[i]);
        user_events[i] = -1;
    }
    return 0;
}

static inline void measure_start(void) {
    if (server_cpu >= 0) {
        int group = control_group();
        struct stat owner;
        CHECK(!fstat(group, &owner));
        if (owner.st_uid == getuid() && open_perf_set(getppid(), server_cpu, group, 1)) {
            perf_mode = 1;
        }
        close(group);
    }
    if (!perf_mode) {
        // PID inheritance is the portable fallback for user cgroups without cgroup PMU access.
        perf_mode = open_perf_set(getppid(), -1, -1, 0) ? 2 : 0;
    }
    wall_start = clock_ns(CLOCK_MONOTONIC);
    cpu_start = clock_ns(CLOCK_PROCESS_CPUTIME_ID);
}

static inline u64 event_value(int fd) {
    u64 got[3];
    CHECK(read(fd, got, sizeof got) == sizeof got);
    return got[1] == got[2] ? got[0] : 0;
}

static inline void measure_end(u64 ops, u64 bytes, u64 digest) {
    u64 wall = clock_ns(CLOCK_MONOTONIC) - wall_start;
    u64 cpu = clock_ns(CLOCK_PROCESS_CPUTIME_ID) - cpu_start;
    u64 total[4] = {0}, user_instructions = 0, user_cycles = 0;
    for (int i = 0; perf_mode && i < 4; ++i) {
        total[i] = event_value(events[i]);
    }
    if (perf_mode) {
        user_instructions = event_value(user_events[0]);
        user_cycles = event_value(user_events[1]);
    }
    printf("{\"ops\":%lu,\"bytes\":%lu,\"digest\":\"%016lx\",\"wall_ns\":%lu,\"server_ns\":%lu,"
           "\"instructions\":%lu,\"cycles\":%lu,\"instructions_user\":%lu,\"cycles_user\":%lu,"
           "\"branch_misses\":%lu,\"cache_misses\":%lu}\n",
           ops, bytes, digest, wall, cpu, total[0], total[1], user_instructions, user_cycles, total[2], total[3]);
    CHECK(!fflush(stdout));
}

static inline int dial(int type, int port) {
    struct sockaddr_in a = loopback(port);
    struct timeval t = {.tv_sec = 95};
    int fd = socket(AF_INET, type | SOCK_CLOEXEC, 0);
    CHECK(fd >= 0 && !connect(fd, (void *)&a, sizeof a));
    CHECK(!setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t));
    CHECK(!setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &t, sizeof t));
    if (type == SOCK_STREAM) nodelay(fd);
    return fd;
}

static inline void send_all(int fd, const void *data, size_t n) {
    for (const char *p = data; n;) {
        ssize_t sent = send(fd, p, n, MSG_NOSIGNAL);
        CHECK(sent > 0);
        p += sent;
        n -= sent;
    }
}

static inline void expect(int fd, const void *data, size_t n) {
    char got[65536];
    CHECK(n <= sizeof got && recv(fd, got, n, MSG_WAITALL) == (ssize_t)n && !memcmp(got, data, n));
}

static inline u64 fnv(u64 h, const void *data, size_t n) {
    for (const unsigned char *p = data; n--; ++p) h = (h ^ *p) * 1099511628211ull;
    return h;
}
