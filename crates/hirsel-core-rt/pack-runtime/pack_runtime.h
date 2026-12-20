#ifndef HIRSEL_PACK_RUNTIME_H
#define HIRSEL_PACK_RUNTIME_H
#define _GNU_SOURCE
#include "native.h"
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#ifdef __linux__
#include <sys/syscall.h>
#include <sys/vfs.h>
#include <linux/magic.h>
#define file_stat(fd, s) syscall(SYS_fstat, fd, s)

static inline int cgroup_fd(int fd) {
    struct stat s;
    struct statfs fs;
    if (file_stat(fd, &s) || syscall(SYS_fstatfs, fd, &fs)) return errno;
    return S_ISDIR(s.st_mode) && fs.f_type == CGROUP2_SUPER_MAGIC ? 0 : ENODEV;
}
#else
#define file_stat fstat
#endif

static inline int64_t millis(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) return -1;
    return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}
#endif
