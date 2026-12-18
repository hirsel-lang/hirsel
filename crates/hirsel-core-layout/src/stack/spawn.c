#ifdef __linux__
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
enum { PIDFD_FLAG = 0x1000 }; // Linux CLONE_PIDFD
#include <signal.h>
#include <stdint.h>
#include <sys/ioctl.h>
#include <sys/prctl.h>

#pragma GCC visibility push(hidden)
struct hs_spawn_plan {
    int fds[5];
    int parent;
    // Bit 0 selects a terminal. Bits 1..31 hold the resolver fd plus one, or zero.
    uint32_t options;
    int failure;
    const char *program;
    const char *const *argv, *const *envp;
};
_Static_assert(sizeof(struct hs_spawn_plan) == 56, "spawn plan layout");
enum step { STDIO = 1, CWD, CLOSE, SIGNALS, EXEC, TERMINAL };

extern long hs_child_clone3(const uint64_t *, long);
extern long hs_child_close_range(unsigned, unsigned, unsigned);
extern long hs_child_fcntl(int, int, int);
extern long hs_child_dup3(int, int, int);
extern long hs_child_fchdir(int);
extern long hs_child_setsid(void);
extern long hs_child_action(int, const uint64_t *, void *, long);
extern long hs_child_mask(int, const uint64_t *, void *, long);
extern long hs_child_prctl(long, long, long, long, long);
extern long hs_child_getppid(void);
extern long hs_child_ioctl(int, long, long);
extern long hs_child_execve(const char *, const char *const *, const char *const *);
extern long hs_child_write(int, const void *, long);
extern _Noreturn void hs_child_exit(int);

static _Noreturn void failed(int report, enum step step, int error) {
    int message[2] = {step, error};
    while (hs_child_write(report, message, sizeof message) == -EINTR) {}
    hs_child_exit(127);
}

static long check(int report, enum step step, long rc) {
    if (rc < 0) failed(report, step, -rc);
    return rc;
}

int hs_spawn(const struct hs_spawn_plan *plan, int *pidfd) {
    uint64_t args[8] = {PIDFD_FLAG, (uintptr_t)pidfd, 0, 0, SIGCHLD};
    long pid = hs_child_clone3(args, sizeof args);
    if (pid != 0) return pid;

    int report = plan->fds[0], fd[5];
    if (plan->failure == STDIO) failed(report, STDIO, EIO);
    int resolver = (int)(plan->options >> 1) - 1;
    if (resolver >= 0 && resolver == report) failed(report, STDIO, EINVAL);
    if (resolver >= 0) check(report, STDIO, hs_child_fcntl(resolver, F_GETFD, 0));
    if (report <= 2 || (resolver >= 0 && report == 4))
        report = check(report, STDIO, hs_child_fcntl(report, F_DUPFD_CLOEXEC, resolver >= 0 ? 5 : 3));
    if (resolver >= 0 && resolver <= 2)
        resolver = check(report, STDIO, hs_child_fcntl(resolver, F_DUPFD_CLOEXEC, 5));
    for (int i = 1; i < 5; ++i) {
        fd[i] = plan->fds[i];
        if (fd[i] <= 2)
            fd[i] = check(report, STDIO, hs_child_fcntl(fd[i], F_DUPFD_CLOEXEC, 3));
    }
    for (int i = 0; i < 3; ++i)
        check(report, STDIO, hs_child_dup3(fd[i + 2], i, 0));
    if (plan->failure == CWD) failed(report, CWD, EIO);
    check(report, CWD, hs_child_fchdir(fd[1]));
    if (plan->failure == CLOSE) failed(report, CLOSE, EIO);
    unsigned first = report, last = report;
    if (resolver >= 0) {
        if (resolver == 4)
            check(report, CLOSE, hs_child_fcntl(4, F_SETFD, 0));
        else
            check(report, CLOSE, hs_child_dup3(resolver, 4, 0));
        if (report < 4) last = 4;
        else first = 4;
    }
    if (first > 3) check(report, CLOSE, hs_child_close_range(3, first - 1, 0));
    if (last > first + 1) check(report, CLOSE, hs_child_close_range(first + 1, last - 1, 0));
    check(report, CLOSE, hs_child_close_range(last + 1, UINT32_MAX, 0));

    if (plan->failure == SIGNALS) failed(report, SIGNALS, EIO);
    check(report, SIGNALS, hs_child_setsid());
    // Drop pending group interrupts while blocked, then reset even libc's reserved signals.
    uint64_t action[4] = {1};
    check(report, SIGNALS, hs_child_action(SIGINT, action, 0, 8));
    check(report, SIGNALS, hs_child_action(SIGQUIT, action, 0, 8));
    check(report, SIGNALS, hs_child_action(SIGTSTP, action, 0, 8));
    action[0] = 0;
    for (int sig = 1; sig <= 64; ++sig)
        if (sig != SIGKILL && sig != SIGSTOP)
            check(report, SIGNALS, hs_child_action(sig, action, 0, 8));
    check(report, SIGNALS, hs_child_prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0));
    check(report, SIGNALS, hs_child_prctl(PR_SET_PDEATHSIG, SIGKILL, 0, 0, 0));
    if (hs_child_getppid() != plan->parent) failed(report, SIGNALS, ECHILD);
    if (plan->options & 1) {
        if (plan->failure == TERMINAL) failed(report, TERMINAL, EIO);
        check(report, TERMINAL, hs_child_ioctl(0, TIOCSCTTY, 0));
    }
    uint64_t empty = 0;
    check(report, SIGNALS, hs_child_mask(SIG_SETMASK, &empty, 0, 8));
    if (plan->failure == EXEC) failed(report, EXEC, EIO);
    failed(report, EXEC, -hs_child_execve(plan->program, plan->argv, plan->envp));
}
#pragma GCC visibility pop
#endif
