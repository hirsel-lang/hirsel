/* Minimal Linux OS leaf for checked Hirsel profiling capture, attach & procfs.
 * Policy (perf_event_attr construction, ring sizing, record decoding, sorting,
 * /proc parsing, detached debug discovery) lives in checked Hirsel.
 * No general syscall wrapper is exposed.
 */
#ifndef HIRSEL_PROF_LINUX_LEAF_H
#define HIRSEL_PROF_LINUX_LEAF_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    int fd;
    uint8_t *base;
    size_t map_len;
    size_t data_offset;
    size_t data_size;
    uint64_t tail;
} hprof_ring_t;

typedef struct {
    int pid;
    int resume_write_fd;
    int exec_error_fd;
} hprof_child_t;

typedef struct {
    int fd;
    uint64_t saved_mask[16];
    int active;
} hprof_sigint_t;

/* perf_event_open + mmap + ioctl + raw ring drain (zero record decoding). */
int hprof_perf_open(const uint8_t attr96[96], int32_t pid, int32_t cpu,
                    uint64_t data_pages, hprof_ring_t *out, int32_t *out_errno);
int hprof_perf_enable(hprof_ring_t *ring, int32_t *out_errno);
int hprof_perf_disable(hprof_ring_t *ring, int32_t *out_errno);
/* Copies complete raw perf records (including their 8-byte headers) into out_buf
 * without decoding them; returns 0 on success, -1 on invalid kernel ring header.
 */
int hprof_perf_drain(hprof_ring_t *ring, uint8_t *out_buf, size_t out_cap,
                     size_t *out_len, uint64_t *out_pending);
int hprof_perf_poll(const hprof_ring_t *const *rings, size_t count,
                    int timeout_ms, int32_t *out_errno);
void hprof_perf_close(hprof_ring_t *ring);

/* Suspended child launch for enable-on-exec capture. */
int hprof_launch_paused(const char *exe, char *const argv[], char *const envp[],
                        int stdout_fd, int stderr_fd,
                        hprof_child_t *out, int32_t *out_errno);
int hprof_launch_resume(hprof_child_t *child, int32_t *exec_errno);
int hprof_launch_wait(hprof_child_t *child, int nonblocking,
                      int *out_exited, int *out_raw_status, int32_t *out_errno);
void hprof_launch_close(hprof_child_t *child);

/* Attach liveness & SIGINT delivery. */
int hprof_attach_pidfd(uint32_t pid, int *out_fd, int32_t *out_errno);
int hprof_attach_sigint_open(hprof_sigint_t *out, int32_t *out_errno);
int hprof_attach_sigint_read(hprof_sigint_t *sig, int *out_received, int32_t *out_errno);
void hprof_attach_sigint_close(hprof_sigint_t *sig);
int hprof_fd_ready(int fd, int *out_ready, int32_t *out_errno);

/* Minimal procfs / clock / rlimit primitives. */
int hprof_proc_read_mem(uint32_t pid, uint64_t addr, uint8_t *out, size_t len,
                        int32_t *out_errno);
int hprof_fd_identity(int fd, uint32_t *out_major, uint32_t *out_minor,
                      uint64_t *out_inode, int32_t *out_errno);
int hprof_monotonic_ns(uint64_t *out_ns, int32_t *out_errno);
int hprof_rlimits(uint64_t *out_page_size, uint64_t *out_rlim_as,
                  uint64_t *out_rlim_data, uint64_t *out_rlim_memlock,
                  uint64_t *out_rlim_nofile);

#ifdef __cplusplus
}
#endif

#endif
