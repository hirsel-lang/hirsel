#ifndef PACK_HOST_PLATFORM_H
#define PACK_HOST_PLATFORM_H
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <unistd.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <sys/mman.h>
#include <stdio.h>
#ifdef __APPLE__
#include <pthread.h>
static inline pid_t process_id(void) { return getpid(); }
#define exit_child(status) _exit(status)
#define pack_os(op, ...) op(__VA_ARGS__)
#include <libkern/OSCacheControl.h>
static inline int image_file(void) {
    char name[] = "/tmp/hmod.XXXXXX";
    int fd = mkstemp(name);
    if (fd >= 0 && (unlink(name) || fcntl(fd, F_SETFD, FD_CLOEXEC))) {
        int error = errno;
        close(fd);
        errno = error;
        return -1;
    }
    return fd;
}
static inline uint64_t thread_id(void) {
    uint64_t id;
    if (pthread_threadid_np(NULL, &id)) abort();
    return id;
}
static inline int random_bytes(void *buf, size_t n) {
    return getentropy(buf, n);
}
static inline int exchange_files(int dir, const char *from, const char *to) {
    return renameatx_np(dir, from, dir, to, RENAME_SWAP);
}
#else
#include <sys/syscall.h>
#include <sys/personality.h>
static inline pid_t process_id(void) { return syscall(SYS_getpid); }
#define exit_child(status) syscall(SYS_exit_group, status)
#define pack_os(op, ...) syscall(SYS_##op, __VA_ARGS__)
#define SYS_fstatat SYS_newfstatat
#define SYS_pwrite SYS_pwrite64
static inline int image_file(void) {
    if (syscall(SYS_personality, 0xffffffff) & READ_IMPLIES_EXEC) {
        errno = EACCES;
        return -1;
    }
    return syscall(SYS_memfd_create, "hmod", MFD_CLOEXEC | MFD_ALLOW_SEALING);
}
static inline uint64_t thread_id(void) { return syscall(SYS_gettid); }
static inline int random_bytes(void *buf, size_t n) {
    return syscall(SYS_getrandom, buf, n, 0) == (ssize_t)n ? 0 : -1;
}
static inline int exchange_files(int dir, const char *from, const char *to) {
    return syscall(SYS_renameat2, dir, from, dir, to, RENAME_EXCHANGE);
}
#endif
#endif
