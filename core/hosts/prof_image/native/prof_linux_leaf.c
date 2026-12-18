#define _GNU_SOURCE
#include "prof_linux_leaf.h"

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/signalfd.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/sysmacros.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define HPROF_PERF_FLAG_FD_CLOEXEC (1UL << 3)
#define HPROF_PERF_IOC_ENABLE      0x2400UL
#define HPROF_PERF_IOC_DISABLE     0x2401UL
#define HPROF_MMAP_HEAD_OFF        1024U
#define HPROF_MMAP_TAIL_OFF        1032U
#define HPROF_MMAP_DATA_OFF        1040U
#define HPROF_MMAP_DATA_SIZE       1048U

static void set_err(int32_t *out, int err) {
    if (out) {
        *out = (int32_t)err;
    }
}

static int valid_page_size(uint64_t *out_page) {
    long p = sysconf(_SC_PAGESIZE);
    if (p < 4096 || p > 65536 || (p & (p - 1)) != 0) {
        return -1;
    }
    *out_page = (uint64_t)p;
    return 0;
}

int hprof_perf_open(const uint8_t attr96[96], int32_t pid, int32_t cpu,
                    uint64_t data_pages, hprof_ring_t *out, int32_t *out_errno) {
    if (!attr96 || !out || data_pages == 0 || (data_pages & (data_pages - 1)) != 0) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    memset(out, 0, sizeof(*out));
    out->fd = -1;

    uint64_t page = 0;
    if (valid_page_size(&page) != 0) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    if (data_pages > (SIZE_MAX / page) - 1) {
        set_err(out_errno, EOVERFLOW);
        return -1;
    }

    long fd = syscall(SYS_perf_event_open, attr96, (pid_t)pid, (int)cpu, -1,
                      HPROF_PERF_FLAG_FD_CLOEXEC);
    if (fd < 0) {
        set_err(out_errno, errno);
        return -1;
    }

    size_t map_len = (size_t)(page * (1 + data_pages));
    void *raw = mmap(NULL, map_len, PROT_READ | PROT_WRITE, MAP_SHARED, (int)fd, 0);
    if (raw == MAP_FAILED) {
        int saved = errno;
        close((int)fd);
        set_err(out_errno, saved);
        return -1;
    }

    uint8_t *base = (uint8_t *)raw;
    uint64_t data_offset = 0;
    uint64_t data_size = 0;
    memcpy(&data_offset, base + HPROF_MMAP_DATA_OFF, sizeof(data_offset));
    memcpy(&data_size, base + HPROF_MMAP_DATA_SIZE, sizeof(data_size));
    if (data_offset != page || data_size == 0 || (data_size & (data_size - 1)) != 0
        || data_offset + data_size != map_len) {
        munmap(raw, map_len);
        close((int)fd);
        set_err(out_errno, EPROTO);
        return -1;
    }

    out->fd = (int)fd;
    out->base = base;
    out->map_len = map_len;
    out->data_offset = (size_t)data_offset;
    out->data_size = (size_t)data_size;
    out->tail = 0;
    set_err(out_errno, 0);
    return 0;
}

int hprof_perf_enable(hprof_ring_t *ring, int32_t *out_errno) {
    if (!ring || ring->fd < 0) {
        set_err(out_errno, EBADF);
        return -1;
    }
    if (ioctl(ring->fd, HPROF_PERF_IOC_ENABLE, 0) < 0) {
        set_err(out_errno, errno);
        return -1;
    }
    set_err(out_errno, 0);
    return 0;
}

int hprof_perf_disable(hprof_ring_t *ring, int32_t *out_errno) {
    if (!ring || ring->fd < 0) {
        set_err(out_errno, EBADF);
        return -1;
    }
    if (ioctl(ring->fd, HPROF_PERF_IOC_DISABLE, 0) < 0) {
        set_err(out_errno, errno);
        return -1;
    }
    set_err(out_errno, 0);
    return 0;
}

static void ring_copy(const hprof_ring_t *ring, uint64_t pos, uint8_t *dst, size_t len) {
    size_t idx = (size_t)(pos & (uint64_t)(ring->data_size - 1));
    size_t first = ring->data_size - idx;
    if (first > len) {
        first = len;
    }
    const uint8_t *data = ring->base + ring->data_offset;
    memcpy(dst, data + idx, first);
    if (len > first) {
        memcpy(dst + first, data, len - first);
    }
}

int hprof_perf_drain(hprof_ring_t *ring, uint8_t *out_buf, size_t out_cap,
                     size_t *out_len, uint64_t *out_pending) {
    if (!ring || !ring->base || !out_len) {
        return -1;
    }
    _Atomic uint64_t *head_ptr = (_Atomic uint64_t *)(void *)(ring->base + HPROF_MMAP_HEAD_OFF);
    _Atomic uint64_t *tail_ptr = (_Atomic uint64_t *)(void *)(ring->base + HPROF_MMAP_TAIL_OFF);
    uint64_t head = atomic_load_explicit(head_ptr, memory_order_acquire);
    uint64_t pending = head - ring->tail;
    if (pending > (uint64_t)ring->data_size) {
        return -1;
    }
    if (out_pending) {
        *out_pending = pending;
    }

    size_t written = 0;
    while (head != ring->tail) {
        uint64_t remaining = head - ring->tail;
        if (remaining < 8) {
            return -1;
        }
        uint8_t hdr[8];
        ring_copy(ring, ring->tail, hdr, sizeof(hdr));
        uint16_t rec_size = 0;
        memcpy(&rec_size, hdr + 6, sizeof(rec_size));
        if (rec_size < 8 || (uint64_t)rec_size > remaining) {
            return -1;
        }
        if (written + rec_size > out_cap) {
            break;
        }
        if (out_buf) {
            ring_copy(ring, ring->tail, out_buf + written, rec_size);
        }
        written += rec_size;
        ring->tail += rec_size;
    }
    atomic_store_explicit(tail_ptr, ring->tail, memory_order_release);
    *out_len = written;
    return 0;
}

int hprof_perf_poll(const hprof_ring_t *const *rings, size_t count,
                    int timeout_ms, int32_t *out_errno) {
    if (count == 0) {
        set_err(out_errno, 0);
        return 0;
    }
    if (!rings || count > 4096) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    struct pollfd fds[4096];
    for (size_t i = 0; i < count; i++) {
        fds[i].fd = rings[i] ? rings[i]->fd : -1;
        fds[i].events = POLLIN;
        fds[i].revents = 0;
    }
    int rc = poll(fds, (nfds_t)count, timeout_ms);
    if (rc < 0 && errno != EINTR) {
        set_err(out_errno, errno);
        return -1;
    }
    set_err(out_errno, 0);
    return rc < 0 ? 0 : rc;
}

void hprof_perf_close(hprof_ring_t *ring) {
    if (!ring) {
        return;
    }
    if (ring->base && ring->map_len > 0) {
        munmap(ring->base, ring->map_len);
    }
    if (ring->fd >= 0) {
        close(ring->fd);
    }
    ring->base = NULL;
    ring->map_len = 0;
    ring->fd = -1;
}

int hprof_launch_paused(const char *exe, char *const argv[], char *const envp[],
                        int stdout_fd, int stderr_fd,
                        hprof_child_t *out, int32_t *out_errno) {
    if (!exe || !argv || !envp || !out) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    int resume_pipe[2] = {-1, -1};
    int error_pipe[2] = {-1, -1};
    if (pipe2(resume_pipe, O_CLOEXEC) != 0) {
        set_err(out_errno, errno);
        return -1;
    }
    if (pipe2(error_pipe, O_CLOEXEC) != 0) {
        int saved = errno;
        close(resume_pipe[0]);
        close(resume_pipe[1]);
        set_err(out_errno, saved);
        return -1;
    }

    pid_t pid = fork();
    if (pid < 0) {
        int saved = errno;
        close(resume_pipe[0]);
        close(resume_pipe[1]);
        close(error_pipe[0]);
        close(error_pipe[1]);
        set_err(out_errno, saved);
        return -1;
    }
    if (pid == 0) {
        close(resume_pipe[1]);
        close(error_pipe[0]);
        uint8_t go = 0;
        for (;;) {
            ssize_t n = read(resume_pipe[0], &go, 1);
            if (n == 1) {
                break;
            }
            if (n < 0 && errno == EINTR) {
                continue;
            }
            _exit(125);
        }
        close(resume_pipe[0]);
        int err = 0;
        if (stdout_fd >= 0 && dup2(stdout_fd, STDOUT_FILENO) < 0) {
            err = errno;
        } else if (stderr_fd >= 0 && dup2(stderr_fd, STDERR_FILENO) < 0) {
            err = errno;
        } else {
            execve(exe, argv, envp);
            err = errno;
        }
        int32_t wire = (int32_t)err;
        while (write(error_pipe[1], &wire, sizeof(wire)) < 0 && errno == EINTR) {
        }
        _exit(127);
    }

    close(resume_pipe[0]);
    close(error_pipe[1]);
    out->pid = (int)pid;
    out->resume_write_fd = resume_pipe[1];
    out->exec_error_fd = error_pipe[0];
    set_err(out_errno, 0);
    return 0;
}

int hprof_launch_resume(hprof_child_t *child, int32_t *exec_errno) {
    if (!child || child->resume_write_fd < 0 || child->exec_error_fd < 0) {
        set_err(exec_errno, EBADF);
        return -1;
    }
    uint8_t go = 1;
    ssize_t w = -1;
    do {
        w = write(child->resume_write_fd, &go, 1);
    } while (w < 0 && errno == EINTR);
    close(child->resume_write_fd);
    child->resume_write_fd = -1;
    if (w != 1) {
        set_err(exec_errno, errno);
        return -1;
    }

    uint8_t buf[4];
    size_t got = 0;
    while (got < sizeof(buf)) {
        ssize_t n = read(child->exec_error_fd, buf + got, sizeof(buf) - got);
        if (n == 0) {
            break;
        }
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            set_err(exec_errno, errno);
            return -1;
        }
        got += (size_t)n;
    }
    close(child->exec_error_fd);
    child->exec_error_fd = -1;
    if (got == 0) {
        set_err(exec_errno, 0);
        return 0;
    }
    int32_t child_err = EIO;
    if (got == sizeof(buf)) {
        memcpy(&child_err, buf, sizeof(child_err));
    }
    set_err(exec_errno, child_err);
    return -1;
}

int hprof_launch_wait(hprof_child_t *child, int nonblocking,
                      int *out_exited, int *out_raw_status, int32_t *out_errno) {
    if (!child || child->pid <= 0 || !out_exited || !out_raw_status) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    int status = 0;
    int flags = nonblocking ? WNOHANG : 0;
    pid_t rc = -1;
    do {
        rc = waitpid((pid_t)child->pid, &status, flags);
    } while (rc < 0 && errno == EINTR);
    if (rc < 0) {
        set_err(out_errno, errno);
        return -1;
    }
    if (rc == 0) {
        *out_exited = 0;
        *out_raw_status = 0;
    } else {
        *out_exited = 1;
        *out_raw_status = status;
        child->pid = -1;
    }
    set_err(out_errno, 0);
    return 0;
}

void hprof_launch_close(hprof_child_t *child) {
    if (!child) {
        return;
    }
    if (child->resume_write_fd >= 0) {
        close(child->resume_write_fd);
        child->resume_write_fd = -1;
    }
    if (child->exec_error_fd >= 0) {
        close(child->exec_error_fd);
        child->exec_error_fd = -1;
    }
    if (child->pid > 0) {
        int status = 0;
        while (waitpid((pid_t)child->pid, &status, 0) < 0 && errno == EINTR) {
        }
        child->pid = -1;
    }
}

int hprof_attach_pidfd(uint32_t pid, int *out_fd, int32_t *out_errno) {
    if (!out_fd) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    long fd = syscall(SYS_pidfd_open, (pid_t)pid, 0U);
    if (fd < 0) {
        set_err(out_errno, errno);
        return -1;
    }
    *out_fd = (int)fd;
    set_err(out_errno, 0);
    return 0;
}

int hprof_attach_sigint_open(hprof_sigint_t *out, int32_t *out_errno) {
    if (!out) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    memset(out, 0, sizeof(*out));
    out->fd = -1;
    sigset_t mask;
    sigset_t saved;
    sigemptyset(&mask);
    sigaddset(&mask, SIGINT);
    int rc = pthread_sigmask(SIG_BLOCK, &mask, &saved);
    if (rc != 0) {
        set_err(out_errno, rc);
        return -1;
    }
    int fd = signalfd(-1, &mask, SFD_NONBLOCK | SFD_CLOEXEC);
    if (fd < 0) {
        int err = errno;
        pthread_sigmask(SIG_SETMASK, &saved, NULL);
        set_err(out_errno, err);
        return -1;
    }
    out->fd = fd;
    if (sizeof(saved) <= sizeof(out->saved_mask)) {
        memcpy(out->saved_mask, &saved, sizeof(saved));
    }
    out->active = 1;
    set_err(out_errno, 0);
    return 0;
}

int hprof_attach_sigint_read(hprof_sigint_t *sig, int *out_received, int32_t *out_errno) {
    if (!sig || sig->fd < 0 || !out_received) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    struct signalfd_siginfo info;
    ssize_t n = read(sig->fd, &info, sizeof(info));
    if (n < 0) {
        if (errno == EAGAIN) {
            *out_received = 0;
            set_err(out_errno, 0);
            return 0;
        }
        set_err(out_errno, errno);
        return -1;
    }
    *out_received = ((size_t)n == sizeof(info)) ? 1 : 0;
    set_err(out_errno, 0);
    return 0;
}

void hprof_attach_sigint_close(hprof_sigint_t *sig) {
    if (!sig || !sig->active) {
        return;
    }
    if (sig->fd >= 0) {
        close(sig->fd);
        sig->fd = -1;
    }
    sigset_t saved;
    if (sizeof(saved) <= sizeof(sig->saved_mask)) {
        memcpy(&saved, sig->saved_mask, sizeof(saved));
        pthread_sigmask(SIG_SETMASK, &saved, NULL);
    }
    sig->active = 0;
}

int hprof_fd_ready(int fd, int *out_ready, int32_t *out_errno) {
    if (fd < 0 || !out_ready) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    struct pollfd p = { .fd = fd, .events = POLLIN, .revents = 0 };
    int rc = poll(&p, 1, 0);
    if (rc < 0) {
        set_err(out_errno, errno);
        return -1;
    }
    *out_ready = (p.revents & (POLLIN | POLLHUP)) != 0 ? 1 : 0;
    set_err(out_errno, 0);
    return 0;
}

int hprof_proc_read_mem(uint32_t pid, uint64_t addr, uint8_t *out, size_t len,
                        int32_t *out_errno) {
    if (!out || len == 0) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    char path[64];
    snprintf(path, sizeof(path), "/proc/%u/mem", pid);
    int fd = open(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0) {
        set_err(out_errno, errno);
        return -1;
    }
    size_t off = 0;
    while (off < len) {
        ssize_t n = pread(fd, out + off, len - off, (off_t)(addr + off));
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            int saved = errno;
            close(fd);
            set_err(out_errno, saved);
            return -1;
        }
        if (n == 0) {
            close(fd);
            set_err(out_errno, EIO);
            return -1;
        }
        off += (size_t)n;
    }
    close(fd);
    set_err(out_errno, 0);
    return 0;
}

int hprof_fd_identity(int fd, uint32_t *out_major, uint32_t *out_minor,
                      uint64_t *out_inode, int32_t *out_errno) {
    if (fd < 0 || !out_major || !out_minor || !out_inode) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    struct stat st;
    if (fstat(fd, &st) != 0) {
        set_err(out_errno, errno);
        return -1;
    }
    *out_major = (uint32_t)major(st.st_dev);
    *out_minor = (uint32_t)minor(st.st_dev);
    *out_inode = (uint64_t)st.st_ino;
    set_err(out_errno, 0);
    return 0;
}

int hprof_monotonic_ns(uint64_t *out_ns, int32_t *out_errno) {
    if (!out_ns) {
        set_err(out_errno, EINVAL);
        return -1;
    }
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
        set_err(out_errno, errno);
        return -1;
    }
    *out_ns = (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
    set_err(out_errno, 0);
    return 0;
}

static uint64_t read_rlim(int resource) {
    struct rlimit rl;
    if (getrlimit(resource, &rl) != 0) {
        return 0;
    }
    return (uint64_t)rl.rlim_cur;
}

int hprof_rlimits(uint64_t *out_page_size, uint64_t *out_rlim_as,
                  uint64_t *out_rlim_data, uint64_t *out_rlim_memlock,
                  uint64_t *out_rlim_nofile) {
    uint64_t page = 0;
    if (valid_page_size(&page) != 0) {
        return -1;
    }
    if (out_page_size) *out_page_size = page;
    if (out_rlim_as) *out_rlim_as = read_rlim(RLIMIT_AS);
    if (out_rlim_data) *out_rlim_data = read_rlim(RLIMIT_DATA);
    if (out_rlim_memlock) *out_rlim_memlock = read_rlim(RLIMIT_MEMLOCK);
    if (out_rlim_nofile) *out_rlim_nofile = read_rlim(RLIMIT_NOFILE);
    return 0;
}
