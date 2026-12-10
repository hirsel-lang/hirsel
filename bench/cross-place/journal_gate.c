/* A one-write gate for the fixture's private fuse-overlayfs process. libfuse
 * copies a FUSE write to the upper file with splice or pwrite64. Only the
 * journal inode armed by the controller stops, before that copy starts. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <poll.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

static void before_write(int fd) {
    const char *path = getenv("HIRSEL_LAW_JOURNAL");
    struct stat target, actual;
    if (!path || stat(path, &target) || fstat(fd, &actual)
        || target.st_dev != actual.st_dev || target.st_ino != actual.st_ino
        || unlink(path)) return;
    int ctl = atoi(getenv("HIRSEL_LAW_GATE_FD"));
    struct pollfd release = { .fd = ctl, .events = POLLIN };
    char ack;
    if (send(ctl, "W", 1, MSG_NOSIGNAL) != 1 || poll(&release, 1, 15000) != 1
        || recv(ctl, &ack, 1, 0) != 1 || ack != 'R') _exit(70);
}

ssize_t pwrite64(int fd, const void *buf, size_t count, off64_t offset) {
    before_write(fd);
    return syscall(SYS_pwrite64, fd, buf, count, offset);
}

ssize_t splice(int src, loff_t *at, int dst, loff_t *to, size_t count, unsigned flags) {
    before_write(dst);
    return syscall(SYS_splice, src, at, dst, to, count, flags);
}
