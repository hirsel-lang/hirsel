#define _GNU_SOURCE
#include "prof_linux_leaf.h"

#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static int find_own_vdso(uint64_t *out_start) {
    FILE *f = fopen("/proc/self/maps", "r");
    if (!f) return -1;
    char line[512];
    int found = 0;
    while (fgets(line, sizeof(line), f)) {
        if (strstr(line, "[vdso]")) {
            unsigned long long start = 0;
            if (sscanf(line, "%llx-", &start) == 1) {
                *out_start = (uint64_t)start;
                found = 1;
                break;
            }
        }
    }
    fclose(f);
    return found ? 0 : -1;
}

int main(void) {
    int32_t err = 0;

    /* 1. Monotonic clock + rlimits */
    uint64_t t0 = 0, t1 = 0;
    assert(hprof_monotonic_ns(&t0, &err) == 0 && err == 0 && t0 > 0);
    assert(hprof_monotonic_ns(&t1, &err) == 0 && t1 >= t0);
    uint64_t page = 0, r_as = 0, r_data = 0, r_mlock = 0, r_nofile = 0;
    assert(hprof_rlimits(&page, &r_as, &r_data, &r_mlock, &r_nofile) == 0);
    assert(page >= 4096 && (page & (page - 1)) == 0 && r_nofile > 0);

    /* 2. fd identity + /proc/self/mem reading live vDSO ELF magic */
    int self_fd = open("/proc/self/exe", O_RDONLY | O_CLOEXEC);
    assert(self_fd >= 0);
    uint32_t maj = 0, min = 0;
    uint64_t ino = 0;
    assert(hprof_fd_identity(self_fd, &maj, &min, &ino, &err) == 0 && ino != 0);
    close(self_fd);

    uint64_t vdso_addr = 0;
    if (find_own_vdso(&vdso_addr) == 0) {
        uint8_t magic[4] = {0};
        assert(hprof_proc_read_mem((uint32_t)getpid(), vdso_addr, magic, 4, &err) == 0);
        assert(magic[0] == 0x7f && magic[1] == 'E' && magic[2] == 'L' && magic[3] == 'F');
    }

    /* 3. Suspended launch -> verify paused before resume -> resume /bin/true -> exit 0 */
    char *argv_true[] = { "/bin/true", NULL };
    char *envp_empty[] = { NULL };
    hprof_child_t child;
    assert(hprof_launch_paused("/bin/true", argv_true, envp_empty, -1, -1, &child, &err) == 0);
    int exited = 1, raw_status = 0;
    assert(hprof_launch_wait(&child, 1, &exited, &raw_status, &err) == 0 && exited == 0);
    assert(hprof_launch_resume(&child, &err) == 0 && err == 0);
    assert(hprof_launch_wait(&child, 0, &exited, &raw_status, &err) == 0);
    assert(exited == 1 && WIFEXITED(raw_status) && WEXITSTATUS(raw_status) == 0);
    hprof_launch_close(&child);

    /* 4. Attach pidfd + sigint signalfd */
    int pfd = -1;
    assert(hprof_attach_pidfd((uint32_t)getpid(), &pfd, &err) == 0 && pfd >= 0);
    int ready = 1;
    assert(hprof_fd_ready(pfd, &ready, &err) == 0 && ready == 0);
    close(pfd);

    hprof_sigint_t sig;
    assert(hprof_attach_sigint_open(&sig, &err) == 0);
    int got_sig = 1;
    assert(hprof_attach_sigint_read(&sig, &got_sig, &err) == 0 && got_sig == 0);
    hprof_attach_sigint_close(&sig);

    /* 5. perf_event_open with dummy tracking attr (accepts either live ring or EACCES/EPERM/ENOSYS) */
    uint8_t attr[96];
    memset(attr, 0, sizeof(attr));
    uint32_t kind = 1;      /* PERF_TYPE_SOFTWARE */
    uint32_t size = 96;     /* PERF_ATTR_SIZE_VER3 */
    uint64_t config = 9;    /* PERF_COUNT_SW_DUMMY */
    uint64_t flags = 1ULL;  /* disabled */
    memcpy(attr + 0, &kind, 4);
    memcpy(attr + 4, &size, 4);
    memcpy(attr + 8, &config, 8);
    memcpy(attr + 40, &flags, 8);
    hprof_ring_t ring;
    int prc = hprof_perf_open(attr, 0, -1, 4, &ring, &err);
    if (prc == 0) {
        assert(hprof_perf_enable(&ring, &err) == 0);
        uint8_t buf[256];
        size_t got = 99;
        uint64_t pending = 99;
        assert(hprof_perf_drain(&ring, buf, sizeof(buf), &got, &pending) == 0);
        const hprof_ring_t *list[1] = { &ring };
        assert(hprof_perf_poll(list, 1, 0, &err) >= 0);
        assert(hprof_perf_disable(&ring, &err) == 0);
        hprof_perf_close(&ring);
        printf("PASS prof_linux_leaf (live perf ring + vdso mem + launch + pidfd + sigint)\n");
    } else {
        assert(err == EACCES || err == EPERM || err == ENOSYS);
        printf("PASS prof_linux_leaf (vdso mem + launch + pidfd + sigint; perf_event_open errno=%d)\n", err);
    }
    return 0;
}
