#define _GNU_SOURCE
#include "prof_linux_leaf.h"

#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

/* Pre-main supervisor thread mimicking the runtime Exec supervisor. */
static int sup_req_pipe[2] = { -1, -1 };
static int sup_rep_pipe[2] = { -1, -1 };
static int32_t sup_tid = -1;
static pthread_t sup_thread;

static void *supervisor_main(void *arg) {
    (void)arg;
    int32_t tid = (int32_t)syscall(SYS_gettid);
    assert(write(sup_rep_pipe[1], &tid, sizeof(tid)) == (ssize_t)sizeof(tid));
    char cmd = 0;
    while (read(sup_req_pipe[0], &cmd, 1) == 1) {
        if (cmd == 'Q') break;
        pid_t pid = fork();
        assert(pid >= 0);
        if (pid == 0) {
            char *argv[] = {
                "/bin/sh", "-c",
                "i=0; while [ $i -lt 30000 ]; do i=$((i+1)); done",
                NULL
            };
            char *envp[] = { NULL };
            execve("/bin/sh", argv, envp);
            _exit(127);
        }
        int status = 0;
        assert(waitpid(pid, &status, 0) == pid);
        int32_t child = (int32_t)pid;
        assert(write(sup_rep_pipe[1], &child, sizeof(child)) == (ssize_t)sizeof(child));
    }
    return NULL;
}

__attribute__((constructor))
static void start_pre_main_supervisor(void) {
    assert(pipe2(sup_req_pipe, O_CLOEXEC) == 0);
    assert(pipe2(sup_rep_pipe, O_CLOEXEC) == 0);
    assert(pthread_create(&sup_thread, NULL, supervisor_main, NULL) == 0);
    assert(read(sup_rep_pipe[0], &sup_tid, sizeof(sup_tid)) == (ssize_t)sizeof(sup_tid));
    assert(sup_tid > 0);
}

static int32_t run_child_via_supervisor(void) {
    char cmd = 'R';
    assert(write(sup_req_pipe[1], &cmd, 1) == 1);
    int32_t child = -1;
    assert(read(sup_rep_pipe[0], &child, sizeof(child)) == (ssize_t)sizeof(child));
    assert(child > 0);
    return child;
}

static size_t list_self_tids(int32_t *out, size_t cap) {
    DIR *d = opendir("/proc/self/task");
    assert(d != NULL);
    size_t n = 0;
    struct dirent *de;
    while ((de = readdir(d)) != NULL) {
        if (de->d_name[0] < '0' || de->d_name[0] > '9') continue;
        assert(n < cap);
        out[n++] = atoi(de->d_name);
    }
    closedir(d);
    return n;
}

static void build_inherit_attr(uint8_t attr[96], int with_inherit) {
    memset(attr, 0, 96);
    uint32_t kind = 1;      /* PERF_TYPE_SOFTWARE */
    uint32_t size = 96;     /* PERF_ATTR_SIZE_VER3 */
    uint64_t config = 0;    /* PERF_COUNT_SW_CPU_CLOCK */
    uint64_t freq = 4000;
    /* IP | TID | TIME | CPU */
    uint64_t sample_type = (1ULL << 0) | (1ULL << 1) | (1ULL << 2) | (1ULL << 7);
    /* disabled | exclude_kernel | exclude_hv | mmap | comm | freq | enable_on_exec | task | sample_id_all | comm_exec */
    uint64_t flags = (1ULL << 0) | (1ULL << 5) | (1ULL << 6) | (1ULL << 8)
                   | (1ULL << 9) | (1ULL << 10) | (1ULL << 12) | (1ULL << 13)
                   | (1ULL << 18) | (1ULL << 24);
    if (with_inherit) flags |= (1ULL << 1);
    memcpy(attr + 0, &kind, 4);
    memcpy(attr + 4, &size, 4);
    memcpy(attr + 8, &config, 8);
    memcpy(attr + 16, &freq, 8);
    memcpy(attr + 24, &sample_type, 8);
    memcpy(attr + 40, &flags, 8);
}

static void scan_rings(hprof_ring_t *rings, size_t nrings, int32_t self_pid,
                       int32_t child_pid, int *found_exec, char comm[32],
                       uint64_t *child_samples, uint64_t *self_samples) {
    static uint8_t buf[65536];
    for (size_t i = 0; i < nrings; i++) {
        for (;;) {
            size_t got = 0;
            uint64_t pending = 0;
            assert(hprof_perf_drain(&rings[i], buf, sizeof(buf), &got, &pending) == 0);
            size_t pos = 0;
            while (pos + 8 <= got) {
                uint32_t rtype = 0;
                uint16_t rmisc = 0, rsize = 0;
                memcpy(&rtype, buf + pos, 4);
                memcpy(&rmisc, buf + pos + 4, 2);
                memcpy(&rsize, buf + pos + 6, 2);
                assert(rsize >= 8 && pos + rsize <= got);
                if (rtype == 3 && (rmisc & (1U << 13)) && rsize > 16) {
                    uint32_t pid = 0;
                    memcpy(&pid, buf + pos + 8, 4);
                    if ((int32_t)pid == child_pid) {
                        *found_exec = 1;
                        size_t clen = rsize - 16;
                        if (clen >= 32) clen = 31;
                        memcpy(comm, buf + pos + 16, clen);
                        comm[clen] = '\0';
                    }
                } else if (rtype == 9 && rsize >= 24) {
                    uint32_t pid = 0;
                    memcpy(&pid, buf + pos + 16, 4);
                    if ((int32_t)pid == child_pid) (*child_samples)++;
                    else if ((int32_t)pid == self_pid) (*self_samples)++;
                }
                pos += rsize;
            }
            if (pending == 0 || got == 0) break;
        }
    }
}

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

        /* 6. Red-first pre-main-thread inheritance law (per-CPU /proc/self/task). */
        uint8_t iattr[96];
        build_inherit_attr(iattr, 1);
        hprof_ring_t bad_ring;
        int32_t berr = 0;
        assert(hprof_perf_open(iattr, sup_tid, -1, 4, &bad_ring, &berr) == -1 && berr == EINVAL);

        long ncpu_l = sysconf(_SC_NPROCESSORS_ONLN);
        assert(ncpu_l > 0);
        size_t ncpu = (size_t)ncpu_l;
        int32_t self_pid = (int32_t)getpid();
        int32_t main_tid = (int32_t)syscall(SYS_gettid);
        assert(main_tid != sup_tid);

        /* Red baseline: opening only on main_tid misses the child spawned by sup_tid. */
        hprof_ring_t *mrings = calloc(ncpu, sizeof(hprof_ring_t));
        assert(mrings != NULL);
        for (size_t c = 0; c < ncpu; c++) {
            assert(hprof_perf_open(iattr, main_tid, (int32_t)c, 8, &mrings[c], &err) == 0);
        }
        int32_t red_child = run_child_via_supervisor();
        int red_exec = 0;
        char red_comm[32] = {0};
        uint64_t red_cs = 0, red_ss = 0;
        scan_rings(mrings, ncpu, self_pid, red_child, &red_exec, red_comm, &red_cs, &red_ss);
        for (size_t c = 0; c < ncpu; c++) hprof_perf_close(&mrings[c]);
        free(mrings);
        assert(red_exec == 0 && red_cs == 0);

        /* Green: enumerate /proc/self/task and open per-CPU inherit=1 rings on every TID. */
        int32_t tids[64];
        size_t ntids = list_self_tids(tids, 64);
        assert(ntids >= 2);
        size_t total = ntids * ncpu;
        hprof_ring_t *rings = calloc(total, sizeof(hprof_ring_t));
        assert(rings != NULL);
        for (size_t t = 0; t < ntids; t++) {
            for (size_t c = 0; c < ncpu; c++) {
                assert(hprof_perf_open(iattr, tids[t], (int32_t)c, 8, &rings[t * ncpu + c], &err) == 0);
            }
        }
        int32_t child = run_child_via_supervisor();
        int found_exec = 0;
        char comm[32] = {0};
        uint64_t cs = 0, ss = 0;
        scan_rings(rings, total, self_pid, child, &found_exec, comm, &cs, &ss);
        for (size_t i = 0; i < total; i++) hprof_perf_close(&rings[i]);
        free(rings);
        assert(found_exec == 1 && strcmp(comm, "sh") == 0 && cs > 0 && ss == 0);
        printf("PASS prof_run_inherit (cpu=-1 EINVAL=22; main-only red_exec=0 red_samples=0; ntids=%zu rings=%zu pid=%d comm=%s samples=%llu self=%llu)\n",
               ntids, total, child, comm, (unsigned long long)cs, (unsigned long long)ss);
    } else {
        assert(err == EACCES || err == EPERM || err == ENOSYS);
        printf("PASS prof_linux_leaf (vdso mem + launch + pidfd + sigint; perf_event_open errno=%d)\n", err);
    }
    char quit = 'Q';
    assert(write(sup_req_pipe[1], &quit, 1) == 1);
    pthread_join(sup_thread, NULL);
    close(sup_req_pipe[0]); close(sup_req_pipe[1]);
    close(sup_rep_pipe[0]); close(sup_rep_pipe[1]);
    return 0;
}
