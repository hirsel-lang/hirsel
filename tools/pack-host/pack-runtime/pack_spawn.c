#include "pack_runtime.h"
#include <signal.h>
#include <sys/resource.h>
#include <sys/wait.h>

#ifdef __linux__
#include <linux/sched.h>
#include <sys/prctl.h>
#define wait_child(pid, status, flags, usage) syscall(SYS_wait4, pid, status, flags, usage)
#else
#include <spawn.h>
#include <sys/event.h>
#define wait_child wait4
#endif

HIRSEL_ABI_TEXT

typedef struct {
    pid_t pid;
    int event;
} Child;

static int restrict_to(int kind, uint64_t value) {
    struct rlimit bound = {value, value};
#ifdef __linux__
    return syscall(SYS_prlimit64, 0, kind, &bound, NULL);
#else
    return setrlimit(kind, &bound);
#endif
}

int32_t hpr_harden(uint64_t data, uint64_t files) {
    if (restrict_to(RLIMIT_CORE, 0) || (data && restrict_to(RLIMIT_DATA, data)) ||
        (files && restrict_to(RLIMIT_NOFILE, files))) return errno;
#ifdef __linux__
    if (syscall(SYS_prctl, PR_SET_DUMPABLE, 0, 0, 0, 0)) return errno;
#endif
    return 0;
}

static char **words(const uint8_t *bytes, uint64_t n) {
    size_t count = 0;
    for (size_t i = 0; i < n; ++i) count += !bytes[i];
    char **v = calloc(count + 1, sizeof(*v));
    if (!v) return NULL;
    size_t j = 0;
    for (size_t i = 0; i < n; ++i)
        if (!i || !bytes[i - 1]) v[j++] = (char *)bytes + i;
    return v;
}

int32_t hpr_pid(void *p) { return ((Child *)p)->pid; }

int32_t hpr_signal(void *p, uint8_t force) {
    Child *child = p;
    if (child->pid <= 0) return ECHILD;
#ifdef __linux__
    if (syscall(SYS_pidfd_send_signal, child->event, force ? SIGKILL : SIGTERM, NULL, 0))
#else
    if (kill(force ? -child->pid : child->pid, force ? SIGKILL : SIGTERM))
#endif
        return errno == ESRCH ? 0 : errno;
    return 0;
}

void hpr_close(void *p) {
    Child *child = p;
    if (child->pid > 0) {
        hpr_signal(child, 1);
        while (wait_child(child->pid, NULL, 0, NULL) < 0 && errno == EINTR) {}
    }
    if (child->event >= 0) close(child->event);
    free(child);
}

static int exited(Child *child) {
    if (child->pid <= 0) return -ECHILD;
    siginfo_t info = {0};
    int flags = WEXITED | WNOWAIT | WNOHANG;
    int result;
    do {
#ifdef __linux__
        result = syscall(SYS_waitid, P_PIDFD, child->event, &info, flags, NULL);
#else
        result = waitid(P_PID, child->pid, &info, flags);
#endif
    } while (result < 0 && errno == EINTR);
    return result < 0 ? -errno : info.si_pid == child->pid;
}

int32_t hpr_observe(void *p, int32_t interrupt, int32_t ms) {
    Child *child = p;
    if (interrupt < -1 || ms < 0) return -EINVAL;
    int64_t start = millis();
    if (start < 0) return -errno;
    struct pollfd fds[] = {{child->event, POLLIN, 0}, {interrupt, POLLIN, 0}};
    for (;;) {
        int result = exited(child);
        if (result) return result;
        int64_t now = millis();
        if (now < 0) return -errno;
        int remaining = now >= start + ms ? 0 : start + ms - now;
        int ready = poll(fds, 2, remaining);
        if (ready < 0 && errno == EINTR && remaining) continue;
        if (ready < 0) return -errno;
        if (!ready) return 0;
        if ((fds[0].revents | fds[1].revents) & POLLNVAL) return -EBADF;
        if (fds[1].revents) return 2;
        return exited(child);
    }
}

static uint64_t micros(struct timeval t) {
    return (uint64_t)t.tv_sec * 1000000 + t.tv_usec;
}

int32_t hpr_reap(void *p, uint64_t *usage, uint64_t n) {
    if (n != 5) return -EINVAL;
    Child *child = p;
    int ready = exited(child);
    if (ready <= 0) return ready;
    struct rusage ru;
    int status, result;
    do {
        result = wait_child(child->pid, &status, WNOHANG, &ru);
    } while (result < 0 && errno == EINTR);
    if (result <= 0) return result ? -errno : 0;
    child->pid = 0;
    usage[0] = WIFEXITED(status) ? WEXITSTATUS(status) : 0;
    usage[1] = WIFSIGNALED(status) ? WTERMSIG(status) : 0;
    usage[2] = micros(ru.ru_utime);
    usage[3] = micros(ru.ru_stime);
    usage[4] = ru.ru_maxrss;
#ifdef __linux__
    usage[4] *= 1024;
#endif
    return 1;
}

typedef struct {
    int image, dir, group, floor;
    char **argv, **env;
    const int *map;
    size_t n;
    uint64_t data, files;
} Launch;

#ifdef __linux__
static _Noreturn void failed(int report, int error) {
    while (write(report, &error, sizeof(error)) < 0 && errno == EINTR) {}
    syscall(SYS_exit_group, 127);
    __builtin_unreachable();
}

static _Noreturn void execute(const Launch *l, int report, pid_t parent) {
    if (syscall(SYS_prctl, PR_SET_PDEATHSIG, SIGKILL, 0, 0, 0) ||
        syscall(SYS_prctl, PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) ||
        syscall(SYS_setsid) < 0 || syscall(SYS_fchdir, l->dir)) failed(report, errno);
    if (syscall(SYS_getppid) != parent) failed(report, ESRCH);
    uint64_t clear = 0;
    uint64_t action[4] = {0};
    if (syscall(SYS_rt_sigaction, SIGPIPE, action, NULL, sizeof(clear)) ||
        syscall(SYS_rt_sigprocmask, SIG_SETMASK, &clear, NULL, sizeof(clear)) ||
        syscall(SYS_close_range, 0, UINT_MAX, 1U << 2)) failed(report, errno);
    for (size_t i = 0; i < l->n; i += 2)
        if (syscall(SYS_dup3, l->map[i], l->map[i+1], 0) < 0) failed(report, errno);
    int error = hpr_harden(l->data, l->files);
    if (error) failed(report, error);
    syscall(SYS_execveat, l->image, "", l->argv, l->env, AT_EMPTY_PATH);
    failed(report, errno);
}

static int launch(Child *child, const Launch *l, const uint8_t *path, size_t length) {
    (void)path;
    if (length || l->group < -1) return EINVAL;
    int seals = fcntl(l->image, F_GET_SEALS);
    int required = F_SEAL_SEAL | F_SEAL_SHRINK | F_SEAL_GROW | F_SEAL_WRITE;
    if (seals < 0 || (seals & required) != required) return EPERM;
    if (l->group != -1) {
        int error = cgroup_fd(l->group);
        if (error) return error;
    }
    int pipefd[2];
    if (syscall(SYS_pipe2, pipefd, O_CLOEXEC)) return errno;
    int report = fcntl(pipefd[1], F_DUPFD_CLOEXEC, l->floor);
    int error = report < 0 ? errno : 0;
    close(pipefd[1]);
    if (report >= 0) {
        pid_t parent = syscall(SYS_getpid);
        struct clone_args args = {.flags = CLONE_PIDFD, .pidfd = (uintptr_t)&child->event,
                                  .exit_signal = SIGCHLD};
        if (l->group >= 0) {
            args.flags |= CLONE_INTO_CGROUP;
            args.cgroup = l->group;
        }
        pid_t pid = syscall(SYS_clone3, &args, sizeof(args));
        if (!pid) execute(l, report, parent);
        if (pid < 0) error = errno;
        else child->pid = pid;
        close(report);
        if (!error) {
            ssize_t n;
            do { n = read(pipefd[0], &error, sizeof(error)); } while (n < 0 && errno == EINTR);
            if (n < 0) error = errno;
            else if (n && n != sizeof(error)) error = EIO;
        }
    }
    close(pipefd[0]);
    return error;
}
#else
static int launch(Child *child, const Launch *l, const uint8_t *path, size_t length) {
    if (l->group != -1 || l->data || l->files) return ENOTSUP;
    char name[PATH_MAX];
    if (!length || length >= sizeof(name) || path[0] != '/' || memchr(path, 0, length))
        return EINVAL;
    memcpy(name, path, length);
    name[length] = 0;
    struct stat pinned, named;
    if (fstat(l->image, &pinned) || lstat(name, &named)) return errno;
    if (named.st_dev != pinned.st_dev || named.st_ino != pinned.st_ino || named.st_nlink != 1)
        return ESTALE;
    child->event = kqueue();
    if (child->event < 0 || fcntl(child->event, F_SETFD, FD_CLOEXEC)) return errno;
    posix_spawnattr_t attr;
    posix_spawn_file_actions_t actions;
    int error = posix_spawnattr_init(&attr);
    if (error) return error;
    error = posix_spawn_file_actions_init(&actions);
    if (!error) {
        sigset_t defaults, mask;
        sigemptyset(&defaults);
        sigaddset(&defaults, SIGPIPE);
        sigemptyset(&mask);
        error = posix_spawnattr_setflags(&attr, POSIX_SPAWN_CLOEXEC_DEFAULT |
            POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK);
        if (!error) error = posix_spawnattr_setpgroup(&attr, 0);
        if (!error) error = posix_spawnattr_setsigdefault(&attr, &defaults);
        if (!error) error = posix_spawnattr_setsigmask(&attr, &mask);
        if (!error) error = posix_spawn_file_actions_addfchdir_np(&actions, l->dir);
        for (size_t i = 0; !error && i < l->n; i += 2)
            error = posix_spawn_file_actions_adddup2(&actions, l->map[i], l->map[i+1]);
        pid_t pid;
        if (!error) error = posix_spawn(&pid, name, &actions, &attr, l->argv, l->env);
        if (!error) {
            child->pid = pid;
            struct kevent ev;
            EV_SET(&ev, pid, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
            if (kevent(child->event, &ev, 1, NULL, 0, NULL) < 0) {
                error = errno;
                if (error == ESRCH && exited(child) == 1) error = 0;
            }
        }
        posix_spawn_file_actions_destroy(&actions);
    }
    posix_spawnattr_destroy(&attr);
    return error;
}
#endif

void *hpr_spawn(int32_t image, const uint8_t *path, uint64_t length, int32_t directory,
                int32_t group, const int32_t *map, uint64_t n, const uint8_t *argv,
                uint64_t argc, const uint8_t *env, uint64_t envc, uint64_t data,
                uint64_t files, int32_t *error, uint64_t count) {
    if (count != 1) return NULL;
    *error = EINVAL;
    if (!argc || !argv[0] || argv[argc-1] || (envc && env[envc-1]) || n % 2) return NULL;
    struct stat s;
    if (file_stat(image, &s) || !S_ISREG(s.st_mode) || (s.st_mode & 07777) != 0500 ||
#ifdef __linux__
        s.st_uid != syscall(SYS_geteuid) ||
#else
        s.st_uid != geteuid() ||
#endif
        file_stat(directory, &s) || !S_ISDIR(s.st_mode)) return NULL;
    int floor = 3;
    for (size_t i = 0; i < n; i += 2) {
        int dst = map[i+1];
        if (map[i] < 0 || dst < 0 || dst == INT_MAX || (files && (uint64_t)dst >= files) ||
            fcntl(map[i], F_GETFD) < 0) return NULL;
        for (size_t j = 0; j < i; j += 2) if (map[j+1] == dst) return NULL;
        if (dst >= floor) floor = dst + 1;
    }
    *error = ENOMEM;
    Child *child = calloc(1, sizeof(*child));
    if (!child) return NULL;
    child->event = -1;
    int *dup = calloc(n, sizeof(*dup));
    Launch l = {fcntl(image, F_DUPFD_CLOEXEC, floor), directory, group, floor,
                words(argv, argc), words(env, envc), dup, n, data, files};
    size_t made = 0;
    if (l.image < 0) *error = errno;
    else if (l.argv && l.env && (!n || dup)) {
        // Copy every source above all destinations before changing any descriptor.
        for (; made < n; made += 2) {
            dup[made] = fcntl(map[made], F_DUPFD_CLOEXEC, floor);
            if (dup[made] < 0) break;
            dup[made+1] = map[made+1];
        }
        *error = made == n ? launch(child, &l, path, length) : errno;
    }
    for (size_t i = 0; i < made; i += 2) close(dup[i]);
    if (l.image >= 0) close(l.image);
    free(l.argv);
    free(l.env);
    free(dup);
    if (!*error) return child;
    hpr_close(child);
    return NULL;
}
