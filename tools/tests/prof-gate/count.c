// Runs a program and prints what the processor counted in it and its children, as
// `user instructions, user cycles, kernel cycles`. Exits 77 where the machine has no
// such counters, and prints 0 for the kernel where the host keeps those to itself. It shares nothing with `prof`, so it can check the answers `prof` gives.
#define _GNU_SOURCE
#include <errno.h>
#include <linux/perf_event.h>
#include <stdio.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

static int counter(pid_t pid, unsigned long what, int kernel) {
    struct perf_event_attr a = {.type = PERF_TYPE_HARDWARE, .size = sizeof a};
    a.config = what;
    a.disabled = 1;
    a.enable_on_exec = 1;
    a.inherit = 1;
    a.exclude_hv = 1;
    a.exclude_kernel = !kernel;
    a.exclude_user = kernel;
    a.read_format = PERF_FORMAT_TOTAL_TIME_ENABLED | PERF_FORMAT_TOTAL_TIME_RUNNING;
    return syscall(SYS_perf_event_open, &a, pid, -1, -1, 0);
}

int main(int argc, char **argv) {
    int go[2], status, fd[3];
    char c;
    if (argc < 2 || pipe(go))
        return 1;
    pid_t pid = fork();
    if (!pid) {
        close(go[1]);
        if (read(go[0], &c, 1) != 1)
            _exit(77);
        close(go[0]);
        execv(argv[1], argv + 1);
        _exit(127);
    }
    fd[0] = counter(pid, PERF_COUNT_HW_INSTRUCTIONS, 0);
    fd[1] = counter(pid, PERF_COUNT_HW_CPU_CYCLES, 0);
    fd[2] = counter(pid, PERF_COUNT_HW_CPU_CYCLES, 1);
    int open = fd[0] >= 0 && fd[1] >= 0;
    if (!open)
        fprintf(stderr, "no counters: %s\n", strerror(errno));
    else if (write(go[1], "x", 1) != 1)
        return 1;
    close(go[1]);
    if (pid < 0 || waitpid(pid, &status, 0) < 0)
        return 1;
    if (!open)
        return 77;
    if (!WIFEXITED(status))
        return 1;
    for (int i = 0; i < 3; i++) {
        unsigned long v[3] = {0};
        // A counter that shared its hardware saw only part of the run.
        if (fd[i] >= 0 && (read(fd[i], v, sizeof v) != sizeof v || !v[1] || v[1] != v[2]))
            return 77;
        printf(i < 2 ? "%lu " : "%lu\n", v[0]);
    }
    return WEXITSTATUS(status);
}
