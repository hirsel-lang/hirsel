#define _GNU_SOURCE
#include "native.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/sendfile.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

// Container filters answer ENOSYS to clone3. The latest filter wins.
static void refuse_clone3(int error) {
    struct sock_filter rules[] = {
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, SYS_clone3, 0, 1),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ERRNO|error),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW),
    };
    struct sock_fprog program = {sizeof rules / sizeof *rules, rules};
    assert(!prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0));
    // The runtime launches from its own thread, so filter every thread.
    assert(!syscall(SYS_seccomp, SECCOMP_SET_MODE_FILTER, SECCOMP_FILTER_FLAG_TSYNC, &program));
}

static int sealed_cat(void) {
    // Ubuntu 26.04's cat is one binary for every name and cannot run from a descriptor.
    int from = open("/usr/bin/gnucat", O_RDONLY|O_CLOEXEC);
    if (from < 0) from = open("/bin/cat", O_RDONLY|O_CLOEXEC);
    int to = memfd_create("cat", MFD_CLOEXEC|MFD_ALLOW_SEALING);
    struct stat st;
    assert(from >= 0 && to >= 0 && !fstat(from, &st));
    assert(sendfile(to, from, NULL, st.st_size) == st.st_size && !fchmod(to, 0500));
    assert(!fcntl(to, F_ADD_SEALS, F_SEAL_SEAL|F_SEAL_SHRINK|F_SEAL_GROW|F_SEAL_WRITE));
    close(from);
    return to;
}

// The launch error, with what cat printed from its own /proc/self/cgroup.
static int member(int image, int32_t group, char *shown, size_t size) {
    static uint8_t argv[] = "cat\0/proc/self/cgroup";
    int out[2], error = 0, dir = open("/", O_RDONLY|O_DIRECTORY|O_CLOEXEC);
    assert(dir >= 0 && !pipe2(out, O_CLOEXEC));
    int32_t map[] = {out[1], 1};
    void *child = hpr_spawn(image, NULL, 0, dir, group, map, 2, argv, sizeof argv,
                            NULL, 0, 0, 64, &error, 1);
    close(out[1]);
    close(dir);
    size_t used = 0;
    ssize_t n;
    while ((n = read(out[0], shown + used, size - 1 - used)) > 0) used += n;
    shown[used] = 0;
    close(out[0]);
    assert(!child == !!error);
    if (child) hpr_close(child);
    return error;
}

int main(void) {
    char own[4096], path[8192], want[8192], shown[8192];
    int image = sealed_cat();
    assert(!member(image, -1, own, sizeof own));
    char *line = strstr(own, "0::/");
    if (!line) {
        fprintf(stderr, "retire requires a delegated cgroup v2\n");
        return 2;
    }
    line[strcspn(line, "\n")] = 0;
    snprintf(path, sizeof path, "/sys/fs/cgroup%s/pack-launch-%d", line + 3, getpid());
    snprintf(want, sizeof want, "%s%spack-launch-%d\n", line, line[4] ? "/" : "", getpid());
    for (int filtered = 0; filtered < 2; filtered++) {
        if (filtered) refuse_clone3(ENOSYS);
        assert(!member(image, -1, shown, sizeof shown) && strstr(shown, line));
        if (mkdir(path, 0700) != 0) {
            if (!filtered && (errno == EACCES || errno == EPERM || errno == EROFS)) {
                fprintf(stderr, "retire requires a delegated cgroup v2: cannot create %s (%s)\n",
                        path, strerror(errno));
                return 2;
            }
            assert(!"mkdir failed");
        }
        int group = open(path, O_RDONLY|O_DIRECTORY|O_CLOEXEC);
        assert(group >= 0 && !member(image, group, shown, sizeof shown) && strstr(shown, want));
        assert(!rmdir(path));
        // A removed group takes nobody, and the program must not run outside it.
        assert(member(image, group, shown, sizeof shown) && !*shown);
        close(group);
    }
    // A denial is no missing call, so the launch reports it and nothing runs.
    refuse_clone3(EPERM);
    assert(!mkdir(path, 0700));
    int group = open(path, O_RDONLY|O_DIRECTORY|O_CLOEXEC);
    assert(group >= 0 && member(image, group, shown, sizeof shown) == EPERM && !*shown);
    assert(!close(group) && !rmdir(path));
    assert(!member(image, -1, shown, sizeof shown) && strstr(shown, line));
    puts("Launches entered their cgroup with and without clone3, and never ran outside it or past a denial");
}
