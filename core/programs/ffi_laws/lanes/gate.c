#define _GNU_SOURCE
#include "gate.h"

#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <unistd.h>
#ifdef __linux__
#include <sys/syscall.h>
#endif

HIRSEL_ABI_TEXT

static atomic_uint_fast64_t held;
static int shared_pipe[2];
#ifdef __linux__
__attribute__((tls_model("local-exec")))
#endif
static _Thread_local _Alignas(64) uint64_t cell;

static int make_pipe(int pair[2]) {
#ifdef __linux__
    return (int)syscall(SYS_pipe2, pair, 0);
#else
    return pipe(pair);
#endif
}

uint64_t hfg_pipe(void) {
    int pair[2];
    if (make_pipe(pair) != 0) abort();
    return ((uint64_t)(uint32_t)pair[1] << 32) | (uint32_t)pair[0];
}

int32_t hfg_read(int32_t fd) {
    char value;
    ssize_t count;
    do {
        count = read(fd, &value, 1);
    } while (count < 0 && errno == EINTR);
    return count == 1 ? value : -1;
}

int32_t hfg_write(int32_t fd, uint8_t value) {
    return write(fd, &value, 1) == 1 ? 0 : -1;
}

int32_t hfg_shared_start(void) {
    return make_pipe(shared_pipe);
}

int32_t hfg_shared_hold(void) {
    atomic_fetch_add_explicit(&held, 1, memory_order_release);
    return hfg_read(shared_pipe[0]);
}

uint64_t hfg_shared_held(void) {
    return atomic_load_explicit(&held, memory_order_acquire);
}

int32_t hfg_shared_open(void) {
    return hfg_write(shared_pipe[1], 29);
}

uint64_t hfg_shared_ping(void) {
    return 35;
}

static uint64_t read_cell(void) {
    if (((uintptr_t)&cell & 63) != 0) abort();
    return cell;
}

int32_t hfg_cell_set(uint64_t value) {
    cell = value;
    return 0;
}

uint64_t hfg_cell(void) {
    return read_cell();
}

uint64_t hfg_cell_w(void) {
    return read_cell();
}

static int file_status(int fd, struct stat *out) {
#ifdef __linux__
    return (int)syscall(SYS_fstat, fd, out);
#else
    return fstat(fd, out);
#endif
}

static int64_t own_directory(uint32_t before, int d_fd, uint32_t d_flags, uint64_t after) {
    struct stat entry;
    int descriptor = fcntl(d_fd, F_GETFD);
    int status = fcntl(d_fd, F_GETFL);
    if (descriptor < 0 || status < 0 || file_status(d_fd, &entry) != 0) return -1;
    if (!(descriptor & FD_CLOEXEC) || (status & O_ACCMODE) != O_RDONLY) return -2;
    if (!S_ISDIR(entry.st_mode) || fsync(d_fd) != 0) return -3;
    if (close(d_fd) != 0) return -4;
    return (int64_t)before * 100 + d_flags * 10 + (int64_t)after;
}

int64_t hfg_directory(uint32_t before, int d_fd, uint32_t d_flags, uint64_t after) {
    return own_directory(before, d_fd, d_flags, after);
}

int64_t hfg_directory_w(uint32_t before, int d_fd, uint32_t d_flags, uint64_t after) {
    return own_directory(before, d_fd, d_flags, after);
}

static void *fault(void *unused) {
    (void)unused;
    // A real hardware fault with a runtime signal handler already installed.
    volatile int *bad = (volatile int *)(uintptr_t)1;
    *bad = 1;
    return NULL;
}

int32_t hfg_fault(void) {
    pthread_t thread;
    if (pthread_create(&thread, NULL, fault, NULL) != 0) abort();
    if (pthread_join(thread, NULL) != 0) abort();
    return -1;
}
