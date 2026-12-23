// Runs a program and prints what the processor counted in it and its children, as
// `user instructions, user cycles, kernel cycles`. Exits 77 where the machine has no
// such counters, and prints 0 for the kernel where the host keeps those to itself. It
// shares nothing with `prof`, so it can check the answers `prof` gives.
#define _GNU_SOURCE
#include <errno.h>
#include <linux/perf_event.h>
#include <stdio.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

// A processor with several kinds of core counts each kind by itself.
static const char *const kinds[] = {"cpu_core", "cpu_atom", "cpu_lowpower"};
enum { KINDS = 3 };

static unsigned long kind_type(int kind) {
    char path[80];
    unsigned long type = 0;
    snprintf(path, sizeof path, "/sys/bus/event_source/devices/%s/type", kinds[kind]);
    FILE *f = fopen(path, "r");
    if (f && fscanf(f, "%lu", &type) != 1)
        type = 0;
    if (f)
        fclose(f);
    return type;
}

static int counter(pid_t pid, unsigned long type, unsigned long what, int kernel) {
    struct perf_event_attr a = {.type = PERF_TYPE_HARDWARE, .size = sizeof a};
    a.config = type << 32 | what;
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
    static const int what[] = {PERF_COUNT_HW_INSTRUCTIONS, PERF_COUNT_HW_CPU_CYCLES,
                               PERF_COUNT_HW_CPU_CYCLES};
    int go[2], status, fd[3][KINDS], n = 0;
    unsigned long type[KINDS] = {0};
    char c;
    for (int k = 0; k < KINDS; k++)
        if ((type[n] = kind_type(k)))
            n++;
    n += !n;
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
    int open = 1;
    for (int i = 0; i < 3; i++)
        for (int k = 0; k < n; k++)
            if ((fd[i][k] = counter(pid, type[k], what[i], i == 2)) < 0 && i < 2)
                open = 0;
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
        unsigned long value = 0, enabled = 0, running = 0;
        for (int k = 0; k < n; k++) {
            unsigned long v[3] = {0};
            if (fd[i][k] < 0)
                continue;
            if (read(fd[i][k], v, sizeof v) != sizeof v)
                return 77;
            value += v[0];
            enabled = v[1] > enabled ? v[1] : enabled;
            running += v[2];
        }
        // Counters that shared their hardware saw only part of the run. A thousandth covers
        // the clock reads of a move between cores.
        if (fd[i][0] >= 0 && (!enabled || running < enabled - enabled / 1000)) {
            fprintf(stderr, "counted %lu of %lu ns\n", running, enabled);
            return 77;
        }
        printf(i < 2 ? "%lu " : "%lu\n", value);
    }
    return WEXITSTATUS(status);
}
