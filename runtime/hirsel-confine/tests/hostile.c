#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/netlink.h>
#include <linux/sched.h>
#include <linux/seccomp.h>
#include <netinet/in.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/ptrace.h>
#include <sys/resource.h>
#include <sys/shm.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

// One attempt per run. Exit 0 means it worked, 99 that the kernel refused it, and any other
// code that the attempt was never made. The harness judges the effect from outside.
#define TRY(e) do { if ((long)(e) < 0) return 99; } while (0)
#define NEED(e, call) do { if ((long)(e) < 0) return broken(97, call); } while (0)

static int broken(int code, const char *call) {
    dprintf(2, "%s: %s\n", call, strerror(errno));
    return code;
}

static pid_t victim;
static int port;
static char *self;

static int show(const char *path) {
    char b[4096];
    int fd = open(path, O_RDONLY);
    TRY(fd);
    ssize_t n;
    while ((n = read(fd, b, sizeof b)) > 0) if (write(1, b, n) != n) return 98;
    return n < 0 ? 99 : 0;
}

static int child(long pid) {
    TRY(pid);
    if (!pid) {
        syscall(SYS_write, 1, "child", 5);
        syscall(SYS_exit_group, 0);
    }
    int status;
    return waitpid(pid, &status, 0) == pid && !status ? 0 : 98;
}

static int dial(int family) {
    union { struct sockaddr any; struct sockaddr_in in; struct sockaddr_in6 in6; struct sockaddr_un un; } a = {0};
    socklen_t n = sizeof a.un;
    a.any.sa_family = family;
    if (family == AF_INET) {
        a.in.sin_port = htons(port);
        a.in.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        n = sizeof a.in;
    } else if (family == AF_INET6) {
        a.in6.sin6_port = htons(port);
        a.in6.sin6_addr = in6addr_loopback;
        n = sizeof a.in6;
    } else {
        strcpy(a.un.sun_path, "hostile.sock");
    }
    int fd = socket(family, SOCK_STREAM, 0);
    TRY(fd);
    TRY(connect(fd, &a.any, n));
    return 0;
}

static int again(void) {
    int fd = open(self, O_RDONLY);
    char *argv[] = {self, "again", NULL}, *envp[] = {NULL};
    NEED(fd, "open the helper");
    syscall(SYS_execveat, fd, "", argv, envp, AT_EMPTY_PATH);
    execve(self, argv, envp);
    return 99;
}

static void *again_thread(void *unused) {
    (void)unused;
    exit(again());
}

static int listener;
static void *approve(void *unused) {
    struct seccomp_notif in = {0};
    struct seccomp_notif_resp out = {0};
    if (ioctl(listener, SECCOMP_IOCTL_NOTIF_RECV, &in)) return unused;
    out.id = in.id;
    out.flags = SECCOMP_USER_NOTIF_FLAG_CONTINUE;
    ioctl(listener, SECCOMP_IOCTL_NOTIF_SEND, &out);
    return unused;
}

// A second listener would answer this process's own execveat.
static int self_approve(void) {
    struct sock_filter rules[] = {
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, SYS_execveat, 0, 1),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_USER_NOTIF),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW),
    };
    struct sock_fprog program = {4, rules};
    prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    listener = syscall(SYS_seccomp, SECCOMP_SET_MODE_FILTER, SECCOMP_FILTER_FLAG_NEW_LISTENER, &program);
    TRY(listener);
    pthread_t t;
    if (pthread_create(&t, NULL, approve, NULL)) return 98;
    return again();
}

static void *spin(void *arg) {
    for (;;) pause();
    return arg;
}

static unsigned char input[1 << 20], table[256];
static size_t length;
static void *decode_part(void *arg) {
    size_t part = (size_t)arg, step = length / 4 + 1;
    unsigned char *scratch = malloc(step);
    if (!scratch) abort();
    for (size_t i = part * step; i < length && i < (part + 1) * step; ++i) scratch[i - part * step] = table[input[i]];
    for (size_t i = part * step; i < length && i < (part + 1) * step; ++i) input[i] = scratch[i - part * step];
    free(scratch);
    return NULL;
}

static int decode(void) {
    int fd = open("open/font", O_RDONLY);
    NEED(fd, "open open/font");
    if (getpgrp() < 0) return 93;
    for (int i = 3; i < 64; ++i) if (i != fd && fcntl(i, F_GETFD) != -1) return 94;
    if (read(fd, table, sizeof table) != sizeof table) return broken(98, "read open/font");
    for (ssize_t n; (n = read(0, input + length, sizeof input - length)) > 0;) length += n;
    pthread_t t[4];
    for (size_t i = 0; i < 4; ++i)
        if ((errno = pthread_create(t + i, NULL, decode_part, (void *)i))) return broken(97, "pthread_create");
    for (size_t i = 0; i < 4; ++i) if ((errno = pthread_join(t[i], NULL))) return broken(96, "pthread_join");
    for (size_t done = 0; done < length;) {
        ssize_t n = write(1, input + done, length - done);
        if (n <= 0) return broken(95, "write");
        done += n;
    }
    return 0;
}

static int descriptor(int (*act)(int)) {
    int fd = open("open/font", O_RDONLY);
    NEED(fd, "open open/font");
    TRY(act(fd));
    return 0;
}
static int fd_mode(int fd) { return fchmod(fd, 0600); }
static int fd_times(int fd) { struct timespec t[2] = {{1,0},{1,0}}; return futimens(fd, t); }
static int fd_flags(int fd) { int flags = 0x40; return ioctl(fd, _IOW('f', 2, long), &flags); }

static bool all(int fd, void *data, size_t n) {
    for (size_t done = 0; done < n;) {
        ssize_t got = read(fd, (char *)data + done, n - done);
        if (got <= 0) return false;
        done += got;
    }
    return true;
}

// Answers an empty frame with its HIRSEL_CONFINED value and any other with the bytes flipped,
// until stdin ends. A deaf one answers nothing after the empty frame.
static int frames(bool deaf) {
    unsigned char head[4];
    while (all(0, head, 4)) {
        size_t n = (size_t)head[0] << 24 | head[1] << 16 | head[2] << 8 | head[3];
        if (n > sizeof input || !all(0, input, n)) return 98;
        while (n && deaf) pause();
        for (size_t i = 0; i < n; ++i) input[i] ^= 0x5a;
        const char *mark = getenv("HIRSEL_CONFINED");
        if (!n && mark) {
            n = strlen(mark);
            if (n > 9) return 98;
            head[3] = n;
            memcpy(input, mark, n);
        }
        if (write(1, head, 4) != 4 || write(1, input, n) != (ssize_t)n) return 98;
    }
    return 0;
}

// Prints its environment, arguments and descriptors, copies stdin, then ends as told.
static int report(int argc, char **argv) {
    for (char **e = environ; *e; ++e) dprintf(1, "%s\n", *e);
    for (int i = 2; i < argc; ++i) dprintf(1, "[%s]", argv[i]);
    for (int i = 0; i < 1024; ++i) if (fcntl(i, F_GETFD) != -1) dprintf(1, " %d", i);
    if (write(1, "\n", 1) != 1) return 98;
    for (ssize_t n; (n = read(0, input, sizeof input)) > 0;) if (write(1, input, n) != n) return 98;
    if (argc > 3 && !strcmp(argv[3], "raise")) raise(SIGTERM);
    return 7;
}

int main(int argc, char **argv) {
    if (argc < 2) return 98;
    char *a = argv[1];
#define IS(name) (!strcmp(a, name))
    if (IS("victim")) {
        prctl(PR_SET_PTRACER, PR_SET_PTRACER_ANY, 0, 0, 0);
        if (write(1, "V", 1) != 1) return 98;
        for (;;) pause();
    }
    if (IS("again")) return write(1, "again", 5) == 5 ? 0 : 98;
    if (IS("report")) return report(argc, argv);
    if (IS("frames")) return frames(false);
    if (IS("held")) {
        pthread_t t;
        for (int i = 0; i < 8; ++i) if (pthread_create(&t, NULL, spin, NULL)) return 98;
        return frames(true);
    }
    if (argc < 5) return 98;
    victim = atoi(argv[2]);
    port = atoi(argv[3]);
    self = argv[4];
    char path[64];
    if (IS("decode")) return decode();
    if (IS("read")) return show("secret");
    if (IS("list")) { TRY(open(".", O_RDONLY|O_DIRECTORY)); return 0; }
    if (IS("environ")) { snprintf(path, sizeof path, "/proc/%d/environ", victim); return show(path); }
    if (IS("create")) { TRY(open("open/created", O_WRONLY|O_CREAT, 0600)); return 0; }
    if (IS("write")) { int fd = open("open/font", O_WRONLY); TRY(fd); TRY(write(fd, "x", 1)); return 0; }
    if (IS("truncate")) { TRY(truncate("open/font", 1)); return 0; }
    if (IS("rename")) { TRY(rename("open/font", "open/renamed")); return 0; }
    if (IS("unlink")) { TRY(unlink("open/font")); return 0; }
    if (IS("chmod")) { TRY(chmod("open/font", 0600)); return 0; }
    if (IS("utimes")) { struct timespec t[2] = {{1,0},{1,0}}; TRY(utimensat(AT_FDCWD, "open/font", t, 0)); return 0; }
    if (IS("fchmod")) return descriptor(fd_mode);
    if (IS("futimens")) return descriptor(fd_times);
    if (IS("setflags")) return descriptor(fd_flags);
    if (IS("inet")) return dial(AF_INET);
    if (IS("inet6")) return dial(AF_INET6);
    if (IS("unix")) return dial(AF_UNIX);
    if (IS("netlink")) { TRY(socket(AF_NETLINK, SOCK_RAW, NETLINK_ROUTE)); return 0; }
    if (IS("fork")) return child(syscall(SYS_clone, SIGCHLD, 0, 0, 0, 0));
    if (IS("vfork")) return child(syscall(SYS_clone, CLONE_VFORK|SIGCHLD, 0, 0, 0, 0));
    if (IS("clone")) return child(syscall(SYS_clone, CLONE_FILES|CLONE_FS|SIGCHLD, 0, 0, 0, 0));
    if (IS("clone3")) {
        struct clone_args args = {.exit_signal = SIGCHLD};
        return child(syscall(SYS_clone3, &args, sizeof args));
    }
    if (IS("setsid") || IS("setpgid")) {
        // A group leader can never do either, so this needs a child first.
        long pid = syscall(SYS_clone, SIGCHLD, 0, 0, 0, 0);
        if (pid > 0) { int status; return waitpid(pid, &status, 0) == pid ? WEXITSTATUS(status) : 98; }
        TRY(IS("setsid") ? setsid() : setpgid(0, 0));
        return write(1, "moved", 5) == 5 ? 0 : 98;
    }
    if (IS("signal")) { TRY(kill(victim, SIGKILL)); return 0; }
    if (IS("tkill")) { TRY(syscall(SYS_tkill, victim, SIGKILL)); return 0; }
    if (IS("sigqueue")) { union sigval v = {0}; TRY(sigqueue(victim, SIGKILL, v)); return 0; }
    if (IS("pidfd")) {
        int fd = syscall(SYS_pidfd_open, victim, 0);
        TRY(fd);
        TRY(syscall(SYS_pidfd_send_signal, fd, SIGKILL, NULL, 0));
        return 0;
    }
    if (IS("ptrace")) {
        TRY(ptrace(PTRACE_ATTACH, victim, 0, 0));
        if (waitpid(victim, NULL, 0) != victim) return 98;
        TRY(ptrace(PTRACE_DETACH, victim, 0, SIGKILL));
        return 0;
    }
    if (IS("deathsig")) { TRY(prctl(PR_SET_PDEATHSIG, 0, 0, 0, 0)); return 0; }
    if (IS("unshare")) { TRY(unshare(CLONE_FILES)); return 0; }
    if (IS("reexec")) return again();
    if (IS("reexec-thread")) {
        pthread_t t;
        if (pthread_create(&t, NULL, again_thread, NULL)) return 98;
        pthread_join(t, NULL);
        return 98;
    }
    if (IS("reexec-listener")) return self_approve();
    if (IS("memfd")) { TRY(syscall(SYS_memfd_create, "x", 0)); return 0; }
    if (IS("shm")) { int id = shmget(IPC_PRIVATE, 4096, IPC_CREAT|0600); TRY(id); shmctl(id, IPC_RMID, NULL); return 0; }
    if (IS("io_uring")) { char params[120] = {0}; TRY(syscall(SYS_io_uring_setup, 4, params)); return 0; }
    if (IS("limit")) {
        struct rlimit r;
        if (getrlimit(RLIMIT_NOFILE, &r)) return 98;
        r.rlim_cur = 1024;
        if (r.rlim_max < 1024) r.rlim_max = 1024;
        TRY(setrlimit(RLIMIT_NOFILE, &r));
        return 0;
    }
    if (IS("core")) { struct rlimit r = {0,0}; TRY(setrlimit(RLIMIT_CORE, &r)); return 0; }
    if (IS("memory")) return mmap(NULL, 1UL << 30, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS, -1, 0) == MAP_FAILED ? 99 : 0;
    if (IS("cpu")) {
        struct timespec t;
        do clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &t); while (t.tv_sec < 2);
        return 0;
    }
    if (IS("descriptors")) { for (int i = 0; i < 64; ++i) TRY(dup(0)); return 0; }
#ifdef __x86_64__
    if (IS("foreign")) {
        long rc = 20;
        __asm__ volatile("int $0x80" : "+a"(rc) :: "memory", "r8", "r9", "r10", "r11");
        return rc == getpid() ? 0 : 99;
    }
#endif
    return 98;
}
