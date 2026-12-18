// The observer is a grandparent. Only the fixture helper can reap the
// selected process. A pipe handshake orders exit/exec without signals.
#define _GNU_SOURCE
#include "../self-hosting/prof_target.h"
#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static int descriptors(void) {
    DIR *dir = opendir("/proc/self/fd");
    assert(dir);
    int n = 0;
    while (readdir(dir)) n++;
    assert(!closedir(dir));
    return n;
}

static void reap(pid_t pid) {
    int status;
    assert(waitpid(pid, &status, 0) == pid);
    assert(WIFEXITED(status) && !WEXITSTATUS(status));
}

static void fixture(int command, int reply) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        assert(!prctl(PR_SET_NAME, "x) y\n) R (z", 0, 0, 0));
        pid = getpid();
        assert(write(reply, &pid, sizeof(pid)) == sizeof(pid));
        char c;
        if (read(command, &c, 1) == 1) {
            assert(c == 'e');
            assert(dup2(command, 0) == 0 && dup2(reply, 1) == 1);
            execl("/bin/sh", "sh", "-c", "printf x; read end || exit 0", (char *)0);
            _exit(70);
        }
        _exit(0);
    }
    close(command);
    reap(pid);
    assert(write(reply, "r", 1) == 1);
    _exit(0);
}

static uint64_t ticks(pid_t pid) {
    char path[64], data[8192];
    snprintf(path, sizeof(path), "/proc/%d/stat", pid);
    FILE *f = fopen(path, "r");
    assert(f);
    size_t n = fread(data, 1, sizeof(data) - 1, f);
    assert(feof(f) && !fclose(f));
    data[n] = 0;
    char *p = strrchr(data, ')');
    assert(p);
    for (int field = 3; field <= 22; field++) {
        p = strchr(p, ' ');
        assert(p);
        p++;
    }
    return strtoull(p, NULL, 10);
}

static void observe(int change) {
    int command[2], reply[2];
    assert(!pipe(command) && !pipe(reply));
    pid_t helper = fork();
    assert(helper >= 0);
    if (!helper) {
        close(command[1]);
        close(reply[0]);
        fixture(command[0], reply[1]);
    }
    close(command[0]);
    close(reply[1]);
    pid_t pid;
    assert(read(reply[0], &pid, sizeof(pid)) == sizeof(pid));
    char path[64], c;
    snprintf(path, sizeof(path), "/proc/%d/exe", pid);
    struct stat st;
    assert(!stat(path, &st));
    uint64_t start = ticks(pid);
    hirsel_prof_lifetime changed[] = {
        HIRSEL_PROF_SELECTED(pid, start + 1, st.st_dev, st.st_ino),
        HIRSEL_PROF_SELECTED(pid, start, st.st_dev + 1, st.st_ino),
        HIRSEL_PROF_SELECTED(pid, start, st.st_dev, st.st_ino + 1),
    };
    for (unsigned i = 0; i < 3; i++) {
        assert(hirsel_kernel_prof_open(&changed[i]) == -ESTALE);
        assert(hirsel_kernel_prof_open(&changed[i]) == -EINVAL);
        assert(hirsel_kernel_prof_ready(&changed[i]) == -EINVAL);
    }
    hirsel_prof_lifetime target = HIRSEL_PROF_SELECTED(pid, start, st.st_dev, st.st_ino);
    assert(hirsel_kernel_prof_ready(&target) == -EINVAL);
    int64_t rc = hirsel_kernel_prof_open(&target);
    if (rc) fprintf(stderr, "open returned %" PRId64 "\n", rc);
    assert(!rc);
    assert(hirsel_kernel_prof_open(&target) == -EINVAL);
    assert(hirsel_kernel_prof_ready(&target) == 0);
    if (change) {
        assert(write(command[1], "e", 1) == 1);
        assert(read(reply[0], &c, 1) == 1 && c == 'x');
        assert(hirsel_kernel_prof_ready(&target) == -ESTALE);
        assert(hirsel_kernel_prof_ready(&target) == -EINVAL);
    }
    close(command[1]);
    assert(read(reply[0], &c, 1) == 1 && c == 'r');
    close(reply[0]);
    reap(helper);
    if (!change) {
        assert(hirsel_kernel_prof_ready(&target) == 1);
        assert(!hirsel_kernel_prof_close(&target));
    }
    assert(hirsel_kernel_prof_close(&target) == -EINVAL);
    hirsel_prof_lifetime gone = HIRSEL_PROF_SELECTED(pid, start, st.st_dev, st.st_ino);
    assert(hirsel_kernel_prof_open(&gone) < 0);
}

int main(void) {
    int n = descriptors();
    observe(0);
    observe(1);
    assert(descriptors() == n);
    puts("profiler non-child exit, changed image, stale identity and cleanup passed");
}
